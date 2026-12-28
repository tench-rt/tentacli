//! Stable packet IDs and two visible timelines over a bounded cache of pages.
//! An Activity cursor points into the same row as the packet cursor.

use anyhow::Result;
use chrono::{Local, TimeZone};
use crossterm::event::KeyCode;
use ratatui::widgets::ListItem;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::mem::size_of;
use std::sync::Arc;
use tokio::sync::oneshot;

use super::{
    DetailScope, LogViewer, Selection,
    activity::{self, ActivityLog},
    archive::{Archive, Location},
};
use crate::client::{
    Activity, ActivityTransition, Packet, PacketActivity, PacketOpcode, ServerLabel,
};
use crate::plugins::ui::tui::components::{app::OutputItem, list::ItemType, objects::Exclusions};
use crate::plugins::utils::recording::{Mode, Settings};

/// Inclusive bounds in the same Unix milliseconds as the stored rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeRange {
    pub start: i64,
    pub end: i64,
}

impl TimeRange {
    pub fn label(self, dates: bool) -> String {
        let render = |timestamp| {
            Local
                .timestamp_millis_opt(timestamp)
                .single()
                .map(|t| {
                    let format = if dates {
                        "%Y-%m-%d %H:%M:%S%.3f"
                    } else {
                        "%H:%M:%S%.3f"
                    };
                    t.format(format).to_string()
                })
                .unwrap_or_default()
        };
        format!("{} – {}", render(self.start), render(self.end))
    }

    fn contains(self, timestamp: i64) -> bool {
        (self.start..=self.end).contains(&timestamp)
    }

    fn extend(&mut self, other: Self) {
        self.start = self.start.min(other.start);
        self.end = self.end.max(other.end);
    }
}

#[derive(Clone, Default)]
pub struct Query {
    pub target: Option<(ServerLabel, u64)>,
    pub exclusions: Arc<Exclusions>,
    pub range: Option<TimeRange>,
}

impl Query {
    pub fn matches(&self, label: ServerLabel, ids: &[u64]) -> bool {
        self.target
            .is_none_or(|(name, id)| name == label && ids.contains(&id))
    }

    pub fn matches_event(&self, label: ServerLabel, ids: &[u64], object_only: bool) -> bool {
        (!object_only || self.target.is_some()) && self.matches(label, ids)
    }

    fn includes(&self, timestamp: i64) -> bool {
        self.range.is_none_or(|range| range.contains(timestamp))
    }
}

pub struct Row {
    pub label: ServerLabel,
    pub timestamp: i64,
    pub item: OutputItem,
    pub ids: Vec<u64>,
    pub events: Vec<Activity>,
}

pub fn time(ms: i64) -> String {
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|t| t.format("%H:%M:%S%.3f").to_string())
        .unwrap_or_default()
}

impl Row {
    fn kind(&self) -> ItemType {
        match &self.item {
            OutputItem::Message(m) => ItemType::Message(m.msg_type),
            OutputItem::Packet(p) => ItemType::Packet(p.metadata.packet_type),
        }
    }

    fn item(&self, event: Option<&Activity>) -> ListItem<'static> {
        let time = time(self.timestamp);
        let text = match &self.item {
            OutputItem::Packet(p) => {
                if let Some(event) = event {
                    return activity::item(&time, p.metadata.packet_type, event);
                }
                p.metadata.packet_name.clone()
            }
            OutputItem::Message(m) => m.text.clone(),
        };
        LogViewer::make_item(self.kind(), text, format!("[{time}]"))
    }

    fn visible<'a>(&'a self, query: &Query) -> impl Iterator<Item = (usize, &'a Activity)> {
        self.events
            .iter()
            .enumerate()
            .filter_map(move |(n, event)| {
                let visible = query.exclusions.visible_event(self.label, event)?;
                query
                    .matches_event(self.label, &visible.objects, event.object_only)
                    .then_some((n, visible))
            })
    }

    fn counts(&self, query: &Query) -> [usize; 2] {
        if !query.includes(self.timestamp) {
            return [0; 2];
        }
        [
            usize::from(query.matches(self.label, &self.ids)),
            self.visible(query).count(),
        ]
    }

    // Charge owned capacities, including field-name allocations in both maps.
    // The limit concerns retained history, not the current packet being parsed.
    pub(super) fn cost(&self) -> usize {
        fn map_size<T>(map: &HashMap<String, T>) -> usize {
            map.capacity() * (size_of::<(String, T)>() + 16)
                + map.keys().map(String::capacity).sum::<usize>()
        }
        fn event_size(a: &Activity) -> usize {
            a.text.capacity()
                + a.path.capacity()
                + a.objects.capacity() * 8
                + match &a.object_types {
                    std::borrow::Cow::Owned(types) => types.capacity() * size_of::<&str>(),
                    std::borrow::Cow::Borrowed(_) => 0,
                }
                + a.fallback
                    .as_deref()
                    .map_or(0, |f| size_of::<Activity>() + event_size(f))
        }
        let payload = match &self.item {
            OutputItem::Message(m) => m.text.capacity(),
            OutputItem::Packet(Packet { metadata, content }) => {
                let opcode = match &metadata.opcode {
                    PacketOpcode::Text(text) => text.capacity(),
                    PacketOpcode::Raw(bytes) => bytes.capacity(),
                    _ => 0,
                };
                opcode
                    + metadata.packet_name.capacity()
                    + content.body.capacity()
                    + content.encoded_body.as_deref().map_or(0, <[u8]>::len)
                    + content.json.capacity()
                    + map_size(&metadata.offsets_info)
                    + map_size(&metadata.bit_ranges)
            }
        };
        2 * size_of::<Row>()
            + payload
            + self.ids.capacity() * 8
            + self.events.capacity() * size_of::<Activity>()
            + self.events.iter().map(event_size).sum::<usize>()
    }
}

#[derive(Default)]
pub struct Page {
    pub rows: Vec<Row>,
    pub(super) bytes: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Key {
    pub packet: usize,
    pub event: Option<usize>,
}

impl Page {
    fn entries<'a>(
        &'a self,
        first: usize,
        query: &Query,
        mode: usize,
    ) -> impl Iterator<Item = (Key, &'a Row, Option<&'a Activity>)> {
        self.rows
            .iter()
            .enumerate()
            .filter(move |(_, row)| query.includes(row.timestamp))
            .flat_map(move |(i, row)| {
                let packet = first + i;
                let single = (mode == 0 && query.matches(row.label, &row.ids)).then_some((
                    Key {
                        packet,
                        event: None,
                    },
                    row,
                    None,
                ));
                let events = row
                    .visible(query)
                    .take(if mode == 1 { usize::MAX } else { 0 })
                    .map(move |(index, event)| {
                        (
                            Key {
                                packet,
                                event: Some(index),
                            },
                            row,
                            Some(event),
                        )
                    });
                single.into_iter().chain(events)
            })
    }

    fn counts(&self, query: &Query) -> [usize; 2] {
        self.rows.iter().fold([0; 2], |[a, b], row| {
            let [p, e] = row.counts(query);
            [a + p, b + e]
        })
    }
}

enum Storage {
    Hot(Arc<Page>),
    Cold(Location),
}

struct Segment {
    first: usize,
    times: TimeRange,
    total: [usize; 2],
    visible: [usize; 2],
    storage: Storage,
}

impl Segment {
    fn new(first: usize, times: TimeRange) -> Self {
        Self {
            first,
            times,
            total: [0; 2],
            visible: [0; 2],
            storage: Storage::Hot(Arc::default()),
        }
    }
}

struct Cursor {
    rank: Option<usize>,
    start: usize,
    auto: bool,
    first_on_load: bool,
    count: usize,
}

impl Default for Cursor {
    fn default() -> Self {
        Self {
            rank: None,
            start: 0,
            auto: true,
            first_on_load: false,
            count: 0,
        }
    }
}

impl Cursor {
    fn extend(&mut self, n: usize) -> bool {
        if n == 0 {
            return false;
        }
        let first = self.count;
        self.count += n;
        if self.rank.is_none() || self.auto {
            self.rank = Some(if self.auto { self.count - 1 } else { first });
            return true;
        }
        false
    }

    fn remove(&mut self, at: usize, n: usize) -> bool {
        self.count -= n;
        let shift = |rank: usize| rank - (rank.saturating_sub(at)).min(n);
        self.start = shift(self.start);
        let removed = self.rank.is_some_and(|rank| (at..at + n).contains(&rank));
        self.rank = self
            .rank
            .and_then(|rank| self.count.checked_sub(1).map(|last| shift(rank).min(last)));
        removed
    }
}

type Matches = Vec<(usize, [usize; 2])>;

struct Window {
    mode: usize,
    start: usize,
    items: Vec<ListItem<'static>>,
}

#[derive(Default)]
pub struct History {
    pub settings: Settings,
    pub query: Query,
    pub counter: HashMap<ItemType, usize>,
    pub error: Option<String>,
    pages: VecDeque<Segment>,
    bounds: Option<TimeRange>,
    labels: Vec<ServerLabel>,
    cursors: [Cursor; 2],
    first_hot: usize,
    bytes: usize,
    disk_bytes: u64,
    next: usize,
    expired: usize,
    archive: Archive,
    cache: VecDeque<(usize, Arc<Page>)>,
    search: Option<oneshot::Receiver<Result<Matches>>>,
    window: Option<Window>,
    pending: HashMap<(ServerLabel, u64), usize>,
    // Packet IDs stay stable across filtering, disk paging and reconnects.
    names: BTreeMap<(usize, u64), String>,
}

impl History {
    pub fn reset_names(&mut self, label: ServerLabel) {
        self.pending.retain(|(source, _), _| *source != label);
    }

    pub fn identify(&mut self, label: ServerLabel, activity: &PacketActivity) -> bool {
        // Local TUI limits for unanswered queries and late labels. The
        // protocol can keep introducing objects without ever naming them.
        const MAX_PENDING: usize = 4096;
        const MAX_NAMES: usize = 16_384;
        for event in &activity.events {
            if matches!(
                event.transition,
                ActivityTransition::LeftView | ActivityTransition::Destroyed
            ) {
                for id in &event.objects {
                    self.pending.remove(&(label, *id));
                }
            }
            if let Some(id) = event.awaiting_name {
                if self.pending.len() >= MAX_PENDING {
                    self.pending.retain(|_, packet| *packet >= self.expired);
                }
                if self.pending.len() < MAX_PENDING {
                    self.pending.insert((label, id), self.next);
                }
            }
        }
        if let Some((id, name)) = &activity.identified
            && !name.is_empty()
            && name.len() <= 256
            && !name.chars().any(char::is_control)
            && let Some(packet) = self.pending.remove(&(label, *id))
            && packet >= self.expired
        {
            self.names.insert((packet, *id), name.clone());
            while self.names.len() > MAX_NAMES
                || self
                    .names
                    .first_key_value()
                    .is_some_and(|((p, _), _)| *p < self.expired)
            {
                self.names.pop_first();
            }
            self.window = None;
            return true;
        }
        false
    }

    fn named(&self, packet: usize, event: &Activity) -> Option<Activity> {
        let name = self.names.get(&(packet, event.awaiting_name?))?;
        let mut entry = event.clone();
        if entry.text.split(" · ").next() != Some(name.as_str()) {
            entry.text = format!("{name} · {}", event.text);
        }
        Some(entry)
    }

    pub fn count(&self, mode: usize) -> usize {
        self.cursors[mode].count
    }

    #[cfg(all(test, any(feature = "wow-wotlk", feature = "uo", feature = "oa")))]
    pub fn retained(&self) -> usize {
        self.next - self.discarded()
    }

    pub fn discarded(&self) -> usize {
        self.expired
    }

    #[cfg(all(test, feature = "oa"))]
    pub fn usage(&self) -> (usize, u64, usize) {
        (self.bytes, self.disk_bytes, self.pages.len())
    }

    pub fn searching(&self) -> bool {
        self.search.is_some()
    }

    pub fn times(&mut self) -> Option<TimeRange> {
        // Avoid walking the page directory every frame while the dialog is open.
        if self.bounds.is_none() {
            self.bounds = self.pages.iter().map(|p| p.times).reduce(|mut span, page| {
                span.extend(page);
                span
            });
        }
        self.bounds
    }

    pub async fn push(&mut self, row: Row, mode: usize) -> bool {
        *self.counter.entry(row.kind()).or_default() += 1;
        if !self.labels.contains(&row.label) {
            self.labels.push(row.label);
        }
        let cost = row.cost();
        let budget = self.settings.memory_bytes();
        let page_size = (budget / 16).min(512 * 1024);
        let rollover = match self.pages.back().map(|s| &s.storage) {
            Some(Storage::Hot(page)) => page.rows.len() >= 256 || page.bytes + cost > page_size,
            _ => true,
        };
        let times = TimeRange {
            start: row.timestamp,
            end: row.timestamp,
        };
        if rollover {
            self.pages.push_back(Segment::new(self.next, times));
        }
        let segment = self.pages.back_mut().unwrap();
        segment.times.extend(times);
        if let Some(bounds) = &mut self.bounds {
            bounds.extend(times);
        }
        let Storage::Hot(page) = &mut segment.storage else {
            unreachable!()
        };
        let mut moved = false;
        segment.total[0] += 1;
        // Clearing the filter can restore an entire archived page from this count.
        segment.total[1] += row.events.iter().filter(|event| !event.object_only).count();
        for (i, n) in row.counts(&self.query).into_iter().enumerate() {
            segment.visible[i] += n;
            moved |= self.cursors[i].extend(n) && mode == i;
        }
        let page = Arc::get_mut(page).expect("Only the TUI owns the current history page");
        page.rows.push(row);
        page.bytes += cost;
        self.bytes += cost;
        self.next += 1;
        // Reserve headroom for a recording prefix, the cold page cache and index.
        while self.bytes > budget / 2 && self.first_hot + 1 < self.pages.len() {
            moved |= self.evict(mode).await;
        }
        moved
    }

    async fn evict(&mut self, mode: usize) -> bool {
        let Storage::Hot(page) = &self.pages[self.first_hot].storage else {
            unreachable!()
        };
        let bytes = page.bytes;
        let mut moved = false;
        if self.settings.mode != Mode::Memory {
            let limit = self.settings.disk_bytes();
            match self
                .archive
                .store(page.clone(), self.labels.clone(), limit)
                .await
            {
                Ok(location) => {
                    self.disk_bytes += location.bytes();
                    self.pages[self.first_hot].storage = Storage::Cold(location);
                    self.first_hot += 1;
                    self.bytes -= bytes;
                    // Bound the page directory too, including many oversized rows.
                    while self.disk_bytes > limit
                        || self.first_hot * size_of::<Segment>() > self.settings.memory_bytes() / 8
                    {
                        let Some(Storage::Cold(old)) = self.pages.front().map(|s| &s.storage)
                        else {
                            break;
                        };
                        let old = old.clone();
                        while matches!(self.pages.front().map(|s|&s.storage),Some(Storage::Cold(part)) if part.same_file(&old))
                        {
                            moved |= self.expire(0, mode);
                        }
                    }
                    return moved;
                }
                Err(error) => self.error = Some(format!("History cache: {error}")),
            }
        }
        // A failed page write should only expire that page. Previously indexed
        // packets remain searchable, and the next page can retry the disk.
        self.expire(self.first_hot, mode)
    }

    fn expire(&mut self, index: usize, mode: usize) -> bool {
        self.window = None;
        self.bounds = None;
        let segment = self.pages.remove(index).unwrap();
        self.expired += segment.total[0];
        match segment.storage {
            Storage::Cold(part) => {
                self.first_hot -= 1;
                self.disk_bytes -= part.bytes();
                self.cache.retain(|(first, _)| *first != segment.first);
            }
            Storage::Hot(page) => self.bytes -= page.bytes,
        }
        let mut moved = false;
        for (i, count) in segment.visible.into_iter().enumerate() {
            let at = if index == 0 {
                0
            } else {
                let later: usize = self.pages.range(index..).map(|s| s.visible[i]).sum();
                self.cursors[i].count - later - count
            };
            moved |= self.cursors[i].remove(at, count) && mode == i;
        }
        moved
    }

    fn page(&mut self, index: usize, activity: &ActivityLog) -> Option<Arc<Page>> {
        let segment = self.pages.get(index)?;
        let location = match &segment.storage {
            Storage::Hot(page) => return Some(page.clone()),
            Storage::Cold(location) => location,
        };
        if let Some((_, page)) = self.cache.iter().find(|(id, _)| *id == segment.first) {
            return Some(page.clone());
        }
        match location.load(&self.labels, activity) {
            Ok(page) => {
                let page = Arc::new(page);
                let limit = self.settings.memory_bytes() / 8;
                let mut bytes =
                    page.bytes + self.cache.iter().map(|(_, page)| page.bytes).sum::<usize>();
                while self.cache.len() >= 3 || bytes > limit {
                    let Some((_, old)) = self.cache.pop_front() else {
                        break;
                    };
                    bytes -= old.bytes;
                }
                self.cache.push_back((segment.first, page.clone()));
                Some(page)
            }
            Err(error) => {
                self.error = Some(format!("Read history: {error}"));
                None
            }
        }
    }

    // Locate by rank among visible rows. Prefer the nearer end, so following
    // the live tail never walks a day of page headers.
    fn locate(&self, mode: usize, rank: usize) -> Option<(usize, usize)> {
        let count = self.cursors[mode].count;
        if rank >= count {
            return None;
        }
        if rank < count / 2 {
            let mut first = 0;
            for (i, page) in self.pages.iter().enumerate() {
                if rank < first + page.visible[mode] {
                    return Some((i, rank - first));
                }
                first += page.visible[mode];
            }
        } else {
            let mut end = count;
            for (i, page) in self.pages.iter().enumerate().rev() {
                end -= page.visible[mode];
                if rank >= end {
                    return Some((i, rank - end));
                }
            }
        }
        None
    }

    pub fn selected(&mut self, mode: usize, activity: &ActivityLog) -> Option<Key> {
        let (index, rank) = self.locate(mode, self.cursors[mode].rank?)?;
        let page = self.page(index, activity)?;
        let first = self.pages[index].first;
        if mode == 0 && self.query.target.is_none() && self.query.range.is_none() {
            return Some(Key {
                packet: first + rank,
                event: None,
            });
        }
        page.entries(first, &self.query, mode)
            .nth(rank)
            .map(|(key, ..)| key)
    }

    pub fn details(&mut self, key: Key, activity: &ActivityLog) -> Option<Selection> {
        let index = self
            .pages
            .partition_point(|p| p.first <= key.packet)
            .checked_sub(1)?;
        let page = self.page(index, activity)?;
        let row = page.rows.get(key.packet - self.pages[index].first)?;
        let mut scope = DetailScope::Packet;
        let activity = if let Some(n) = key.event {
            let original = row.events.get(n)?;
            let event = self.query.exclusions.visible_event(row.label, original)?;
            if !std::ptr::eq(original, event) {
                scope = DetailScope::Fallback;
            } else if self.query.target.is_some() || !self.query.exclusions.is_empty() {
                scope = DetailScope::Record;
            }
            Some(
                self.named(key.packet, event)
                    .unwrap_or_else(|| event.clone()),
            )
        } else {
            None
        };
        Some(Selection {
            label: row.label,
            item: row.item.clone(),
            activity,
            scope,
        })
    }

    pub fn jump(
        &mut self,
        mode: usize,
        timestamp: i64,
        activity: &ActivityLog,
    ) -> Result<(), &'static str> {
        let mut rank = 0;
        // Different streams may arrive out of timestamp order. Skip whole pages
        // by their upper bound, then take the first visible packet in log order.
        for index in 0..self.pages.len() {
            let segment = &self.pages[index];
            let count = segment.visible[mode];
            if count > 0 && segment.times.end >= timestamp {
                let first = segment.first;
                let page = self
                    .page(index, activity)
                    .ok_or("Could not read the selected page")?;
                let offset = page
                    .entries(first, &self.query, mode)
                    .position(|(_, row, _)| {
                        row.timestamp >= timestamp && matches!(row.item, OutputItem::Packet(_))
                    });
                if let Some(offset) = offset {
                    let cursor = &mut self.cursors[mode];
                    cursor.rank = Some(rank + offset);
                    cursor.start = (rank + offset).saturating_sub(2);
                    cursor.auto = false;
                    cursor.first_on_load = false;
                    return Ok(());
                }
            }
            rank += count;
        }
        Err("No visible entry at or after this time")
    }

    pub fn navigate(&mut self, mode: usize, code: KeyCode) -> bool {
        let cursor = &mut self.cursors[mode];
        let Some(rank) = cursor.rank else {
            return false;
        };
        cursor.auto = match code {
            KeyCode::Esc | KeyCode::End => true,
            KeyCode::Home
            | KeyCode::Up
            | KeyCode::Down
            | KeyCode::Right
            | KeyCode::PageUp
            | KeyCode::PageDown => false,
            _ => return false,
        };
        cursor.first_on_load = false;
        cursor.rank = Some(match code {
            KeyCode::Home => 0,
            KeyCode::End => cursor.count - 1,
            KeyCode::Up => rank.checked_sub(1).unwrap_or(cursor.count - 1),
            KeyCode::Down => (rank + 1) % cursor.count,
            _ => return false,
        });
        true
    }

    pub fn window(
        &mut self,
        mode: usize,
        height: usize,
        activity: &ActivityLog,
    ) -> (Vec<ListItem<'static>>, Option<usize>) {
        let cursor = &mut self.cursors[mode];
        let Some(rank) = cursor.rank else {
            return (Vec::new(), None);
        };
        cursor.start = cursor
            .start
            .min(cursor.count.saturating_sub(height))
            .min(rank)
            .max((rank + 1).saturating_sub(height));
        let start = cursor.start;
        // A sparse filter can span dozens of cold pages in one viewport.
        // Moving the selection inside it must not decompress every page again.
        if let Some(window) = &self.window
            && window.mode == mode
            && window.start == start
            && window.items.len() == height.min(cursor.count - start)
        {
            return (window.items.clone(), rank.checked_sub(start));
        }
        let Some((mut index, mut offset)) = self.locate(mode, start) else {
            return (Vec::new(), None);
        };
        let mut items = Vec::with_capacity(height);
        while index < self.pages.len() && items.len() < height {
            if self.pages[index].visible[mode] != 0
                && let Some(page) = self.page(index, activity)
            {
                items.extend(
                    page.entries(self.pages[index].first, &self.query, mode)
                        .skip(offset)
                        .take(height - items.len())
                        .map(|(key, row, event)| {
                            let named = event.and_then(|e| self.named(key.packet, e));
                            row.item(named.as_ref().or(event))
                        }),
                );
                offset = 0;
            }
            index += 1;
        }
        self.window = Some(Window {
            mode,
            start,
            items: items.clone(),
        });
        (items, rank.checked_sub(start))
    }
}

impl History {
    /// Keep a selected packet or activity when it matches the new filter. The
    /// short lookup for each older page is searched separately from the UI.
    pub fn filter(&mut self, query: Query, activity: &ActivityLog, exclusions_only: bool) {
        self.window = None;
        let new_range = query.range.is_some() && self.query.range != query.range;
        let saved = if new_range {
            [None; 2]
        } else {
            [self.selected(0, activity), self.selected(1, activity)]
        };
        let mut jobs = Vec::new();
        let mut positions = [None, None];
        let mut totals = [0; 2];
        self.search = None;
        for i in 0..self.pages.len() {
            let first = self.pages[i].first;
            let total = self.pages[i].total;
            let times = self.pages[i].times;
            let outside = query
                .range
                .is_some_and(|r| r.end < times.start || r.start > times.end);
            let partial = !query.includes(times.start) || !query.includes(times.end);
            let includes = |key: Key| (first..first + total[0]).contains(&key.packet);
            let wanted = saved.iter().flatten().copied().any(includes);
            let counts = if outside {
                [0; 2]
            } else if !wanted && !partial && query.target.is_none() && query.exclusions.is_empty() {
                total
            } else if !wanted && let Storage::Cold(ref location) = self.pages[i].storage {
                jobs.push((first, total, location.clone(), partial));
                [
                    if !partial && query.target.is_none() {
                        total[0]
                    } else {
                        0
                    },
                    0,
                ]
            } else if let Some(page) = self.page(i, activity) {
                for (mode, key) in saved.iter().enumerate() {
                    if let Some(key) = key
                        && includes(*key)
                    {
                        positions[mode] = page
                            .entries(first, &query, mode)
                            .position(|(id, ..)| id == *key)
                            .map(|offset| totals[mode] + offset);
                    }
                }
                page.counts(&query)
            } else {
                [0; 2]
            };
            self.pages[i].visible = counts;
            for mode in 0..2 {
                totals[mode] += counts[mode];
            }
        }
        for (i, cursor) in self.cursors.iter_mut().enumerate() {
            cursor.count = totals[i];
            cursor.auto &= exclusions_only;
            cursor.first_on_load = new_range && !jobs.is_empty();
            cursor.rank = if new_range {
                (totals[i] > 0).then_some(0)
            } else {
                positions[i].or_else(|| totals[i].checked_sub(1))
            };
            cursor.start = 0;
        }
        self.query = query.clone();
        if jobs.is_empty() {
            return;
        }
        let (sender, receiver) = oneshot::channel();
        self.search = Some(receiver);
        let labels = self.labels.clone();
        let decoder = activity.decoder();
        tokio::task::spawn_blocking(move || {
            let result = (|| -> Result<Matches> {
                let mut hits = Vec::with_capacity(jobs.len());
                for (first, total, part, partial) in jobs {
                    if sender.is_closed() {
                        break;
                    }
                    // The compact ID index covers whole pages. Only decode pages
                    // that straddle a time boundary, off the UI thread.
                    let counts = if partial {
                        part.load(&labels, &decoder)?.counts(&query)
                    } else {
                        part.count(&query, &labels, total)?
                    };
                    hits.push((first, counts));
                }
                Ok(hits)
            })();
            let _ = sender.send(result);
        });
    }

    pub fn poll(&mut self, mode: usize) -> bool {
        let Some(rx) = &mut self.search else {
            return false;
        };
        let result = match rx.try_recv() {
            Err(oneshot::error::TryRecvError::Empty) => return false,
            Err(_) => Err(anyhow::anyhow!("History search interrupted")),
            Ok(result) => result,
        };
        self.search = None;
        self.window = None;
        let hits = match result {
            Ok(hits) => hits,
            Err(error) => {
                self.error = Some(format!("Search history: {error}"));
                return false;
            }
        };
        let mut selected = [None, None];
        for (i, cursor) in self.cursors.iter().enumerate() {
            selected[i] = cursor.rank.and_then(|rank| self.locate(i, rank));
        }
        let mut hits = hits.into_iter().peekable();
        let mut totals = [0; 2];
        let mut moved = false;
        for (index, page) in self.pages.iter_mut().enumerate() {
            while hits.peek().is_some_and(|(first, _)| *first < page.first) {
                hits.next();
            }
            if let Some((_, visible)) = hits.next_if(|(first, _)| *first == page.first) {
                page.visible = visible;
            }
            for i in 0..2 {
                if let Some((at, offset)) = selected[i]
                    && at == index
                {
                    self.cursors[i].rank = Some(totals[i] + offset);
                }
                totals[i] += page.visible[i];
            }
        }
        for (i, cursor) in self.cursors.iter_mut().enumerate() {
            cursor.count = totals[i];
            if std::mem::take(&mut cursor.first_on_load) {
                cursor.rank = (cursor.count > 0).then_some(0);
                cursor.start = 0;
                moved |= mode == i;
            } else if cursor.rank.is_none() {
                cursor.rank = cursor.count.checked_sub(1);
                moved |= cursor.rank.is_some() && mode == i;
            }
        }
        moved
    }
}
