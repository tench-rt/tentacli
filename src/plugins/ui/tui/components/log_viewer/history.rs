//! Stable packet IDs and two visible timelines over a bounded cache of pages.
//! An Activity cursor points into the same row as the packet cursor.

use anyhow::Result;
use chrono::{Local, TimeZone};
use crossterm::event::KeyCode;
use ratatui::widgets::ListItem;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::mem::size_of;
use std::sync::Arc;
use tokio::sync::oneshot;

use super::{
    DetailScope, LogViewer, Selection,
    activity::{self, ActivityLog},
    archive::{Archive, Location},
};
use crate::client::{
    Activity, ActivityTransition, ObjectRow, Packet, PacketActivity, PacketOpcode, ServerLabel,
};
use crate::plugins::ui::tui::components::{app::OutputItem, list::ItemType, objects::Exclusions};
use crate::plugins::utils::recording::{Mode, Settings};

mod objects;
mod tree;
pub(in crate::plugins::ui::tui::components) use objects::{
    ObjectHistory, ObjectTrace, ObjectWindow,
};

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

    pub fn contains(self, timestamp: i64) -> bool {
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
    pub states: Vec<Snapshot>,
}

// Kind names are static plugin strings. Keep their indexes in the temporary
// page archive so restoring a page never needs to leak or intern user input.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct Snapshot {
    pub(super) id: u64,
    kind: usize,
    name: String,
    position: Option<[f32; 3]>,
    fields: Vec<u8>,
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

    fn packet_item(&self, compact: bool) -> ListItem<'static> {
        let time = (!compact).then(|| format!("[{}]", time(self.timestamp)));
        let text = match &self.item {
            OutputItem::Packet(p) => p.metadata.packet_name.clone(),
            OutputItem::Message(m) => m.text.clone(),
        };
        LogViewer::make_item(self.kind(), text, time)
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
                + a.group.as_deref().map_or(0, |group| {
                    size_of_val(group)
                        + group.name.capacity()
                        + group.position.as_ref().map_or(0, String::capacity)
                })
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
            + self.states.capacity() * size_of::<Snapshot>()
            + self
                .states
                .iter()
                .map(|s| s.name.capacity() + s.fields.capacity())
                .sum::<usize>()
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

    fn counts(&self, query: &Query) -> Counts {
        let mut counts = Counts::default();
        for row in self.rows.iter().filter(|row| query.includes(row.timestamp)) {
            counts.rows[0] += usize::from(query.matches(row.label, &row.ids));
            for (_, event) in row.visible(query) {
                counts.event(row.label, event);
            }
        }
        counts
    }
}

// A filtered page often contains only one mover. Its whole contribution to
// a group can then be read from the index without decoding the packets.
#[derive(Clone, Default)]
pub(super) struct Counts {
    rows: [usize; 2],
    uniform: Option<Arc<(ServerLabel, String, u64)>>,
}

impl Counts {
    pub(super) fn packets(n: usize) -> Self {
        Self {
            rows: [n, 0],
            uniform: None,
        }
    }

    fn event(&mut self, label: ServerLabel, event: &Activity) {
        self.add(
            label,
            event.group.as_ref().map(|g| (g.action, g.subject)),
            1,
        );
    }

    pub(super) fn add(&mut self, label: ServerLabel, group: Option<(&str, u64)>, n: usize) {
        if self.rows[1] == 0 {
            self.uniform = group.map(|(action, id)| Arc::new((label, action.to_owned(), id)));
        } else if let Some((source, action, id)) = self.uniform.as_deref()
            && (*source != label || group != Some((action.as_str(), *id)))
        {
            self.uniform = None;
        }
        self.rows[1] += n;
    }
}

#[derive(Clone)]
enum Storage {
    Hot(Arc<Page>),
    Cold(Location),
}

struct Segment {
    first: usize,
    times: TimeRange,
    total: Counts,
    visible: Counts,
    storage: Storage,
}

impl Segment {
    fn new(first: usize, times: TimeRange) -> Self {
        Self {
            first,
            times,
            total: Counts::default(),
            visible: Counts::default(),
            storage: Storage::Hot(Arc::default()),
        }
    }
}

struct Cursor {
    rank: Option<usize>,
    // Resizes may clip this window. Commit the clipped position only on navigation.
    start: usize,
    displayed_start: Option<usize>,
    auto: bool,
    preview: bool,
    first_on_load: bool,
    count: usize,
}

impl Default for Cursor {
    fn default() -> Self {
        Self {
            rank: None,
            start: 0,
            displayed_start: None,
            auto: true,
            preview: false,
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
        if self.rank.is_none() || (self.auto && !self.preview) {
            self.rank = Some(if self.auto { self.count - 1 } else { first });
            return true;
        }
        false
    }

    fn remove(&mut self, at: usize, n: usize) -> bool {
        self.count -= n;
        let shift = |rank: usize| rank - (rank.saturating_sub(at)).min(n);
        self.start = shift(self.start);
        self.displayed_start = self.displayed_start.map(shift);
        let removed = self.rank.is_some_and(|rank| (at..at + n).contains(&rank));
        self.rank = self
            .rank
            .and_then(|rank| self.count.checked_sub(1).map(|last| shift(rank).min(last)));
        removed
    }
}

type Matches = Vec<(usize, Counts)>;

struct Window {
    mode: usize,
    compact: bool,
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
    kinds: Vec<&'static str>,
    pub object_revision: usize,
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
    tree: tree::Tree,
    sessions: BTreeMap<ServerLabel, BTreeSet<usize>>,
    pending: HashMap<(ServerLabel, u64), usize>,
    // Packet IDs stay stable across filtering, disk paging and reconnects.
    names: BTreeMap<(usize, u64), String>,
}

impl History {
    pub(super) fn states(&mut self, mut states: Vec<(ObjectRow, Vec<u8>)>) -> Vec<Snapshot> {
        states.sort_unstable_by_key(|(row, _)| row.id);
        states
            .into_iter()
            .map(|(row, fields)| {
                let kind = self
                    .kinds
                    .iter()
                    .position(|&s| s == row.kind)
                    .unwrap_or_else(|| {
                        self.kinds.push(row.kind);
                        self.kinds.len() - 1
                    });
                Snapshot {
                    id: row.id,
                    kind,
                    name: row.name,
                    position: row.position,
                    fields,
                }
            })
            .collect()
    }

    // Keep consuming and evicting records while Settings owns the keyboard.
    // A held cursor still moves with the retained window if its row expires.
    pub fn preview(&mut self, mode: usize, active: bool) {
        self.cursors[mode].preview = active;
    }

    pub fn reset_session(&mut self, label: ServerLabel) {
        self.pending.retain(|(source, _), _| *source != label);
        self.sessions.entry(label).or_default().insert(self.next);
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
            self.tree.clear_items();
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

    #[cfg(all(
        test,
        any(
            feature = "barony",
            feature = "cs16",
            feature = "mindustry",
            feature = "necesse",
            feature = "terraria",
            feature = "tes3mp",
            feature = "windward",
            feature = "wow-wotlk",
            feature = "uo",
            feature = "oa"
        )
    ))]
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
            // A background range projection can still be reading the last page.
            Some(Storage::Hot(page)) => {
                Arc::strong_count(page) > 1
                    || page.rows.len() >= 256
                    || page.bytes + cost > page_size
            }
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
        segment.total.rows[0] += 1;
        // Clearing the filter can restore an entire archived page from this count.
        for event in row.events.iter().filter(|event| !event.object_only) {
            segment.total.event(row.label, event);
        }
        let before = segment.visible.rows;
        if self.query.includes(row.timestamp) {
            if self.query.range.is_some() && (!row.ids.is_empty() || !row.events.is_empty()) {
                self.object_revision += 1;
            }
            segment.visible.rows[0] += usize::from(self.query.matches(row.label, &row.ids));
            for (offset, (_, event)) in row.visible(&self.query).enumerate() {
                segment.visible.event(row.label, event);
                self.tree.append(
                    self.cursors[1].count + offset,
                    row.label,
                    event,
                    self.sessions
                        .get(row.label)
                        .and_then(BTreeSet::last)
                        .copied()
                        .unwrap_or_default(),
                );
            }
        }
        for (i, previous) in before.into_iter().enumerate() {
            let n = segment.visible.rows[i] - previous;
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
        if self
            .query
            .range
            .is_some_and(|range| segment.times.start <= range.end)
        {
            self.object_revision += 1;
        }
        if index == 0 {
            for starts in self.sessions.values_mut() {
                while starts
                    .first()
                    .is_some_and(|&packet| packet <= segment.first + segment.total.rows[0])
                {
                    starts.pop_first();
                }
            }
        }
        self.expired += segment.total.rows[0];
        match segment.storage {
            Storage::Cold(part) => {
                self.first_hot -= 1;
                self.disk_bytes -= part.bytes();
                self.cache.retain(|(first, _)| *first != segment.first);
            }
            Storage::Hot(page) => self.bytes -= page.bytes,
        }
        let mut moved = false;
        for (i, count) in segment.visible.rows.into_iter().enumerate() {
            let at = if index == 0 {
                0
            } else {
                let later: usize = self.pages.range(index..).map(|s| s.visible.rows[i]).sum();
                self.cursors[i].count - later - count
            };
            let selected = self.cursors[i].rank;
            let removed = self.cursors[i].remove(at, count);
            if i == 1 && count > 0 {
                self.tree.invalidate(selected.filter(|_| !removed));
            }
            moved |= removed && mode == i;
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
                if rank < first + page.visible.rows[mode] {
                    return Some((i, rank - first));
                }
                first += page.visible.rows[mode];
            }
        } else {
            let mut end = count;
            for (i, page) in self.pages.iter().enumerate().rev() {
                end -= page.visible.rows[mode];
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
            let count = segment.visible.rows[mode];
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
                    cursor.displayed_start = None;
                    cursor.auto = false;
                    cursor.first_on_load = false;
                    if mode == 1 {
                        self.reveal(rank + offset, activity);
                    }
                    return Ok(());
                }
            }
            rank += count;
        }
        Err("No visible entry at or after this time")
    }

    pub fn pause(&mut self, mode: usize) {
        let cursor = &mut self.cursors[mode];
        cursor.auto = false;
        cursor.first_on_load = false;
    }

    pub fn navigate(&mut self, mode: usize, code: KeyCode, activity: &ActivityLog) -> bool {
        if mode == 1 {
            return self.navigate_tree(code, activity);
        }
        let cursor = &mut self.cursors[mode];
        let Some(rank) = cursor.rank else {
            return false;
        };
        cursor.auto = match code {
            KeyCode::Esc | KeyCode::End => true,
            KeyCode::Home | KeyCode::Up | KeyCode::Down => false,
            _ => return false,
        };
        cursor.first_on_load = false;
        if matches!(code, KeyCode::Up | KeyCode::Down)
            && let Some(start) = cursor.displayed_start.take()
        {
            cursor.start = start;
        }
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
        compact: bool,
        activity: &ActivityLog,
    ) -> (Vec<ListItem<'static>>, Option<usize>) {
        if height == 0 {
            return (Vec::new(), None);
        }
        if mode == 1 {
            return self.tree_window(height, compact, activity);
        }
        let cursor = &mut self.cursors[mode];
        let Some(rank) = cursor.rank else {
            return (Vec::new(), None);
        };
        let start = cursor
            .start
            .min(cursor.count.saturating_sub(height))
            .min(rank)
            .max((rank + 1).saturating_sub(height));
        if !cursor.preview {
            cursor.displayed_start = Some(start);
            if cursor.auto {
                cursor.start = start;
            }
        }
        // A sparse filter can span dozens of cold pages in one viewport.
        // Moving the selection inside it must not decompress every page again.
        if let Some(window) = &self.window
            && window.mode == mode
            && window.compact == compact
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
            if self.pages[index].visible.rows[mode] != 0
                && let Some(page) = self.page(index, activity)
            {
                items.extend(
                    page.entries(self.pages[index].first, &self.query, mode)
                        .skip(offset)
                        .take(height - items.len())
                        .map(|(_, row, _)| row.packet_item(compact)),
                );
                offset = 0;
            }
            index += 1;
        }
        self.window = Some(Window {
            mode,
            compact,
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
            let total = self.pages[i].total.rows;
            let times = self.pages[i].times;
            let outside = query
                .range
                .is_some_and(|r| r.end < times.start || r.start > times.end);
            let partial = !query.includes(times.start) || !query.includes(times.end);
            let includes = |key: Key| (first..first + total[0]).contains(&key.packet);
            let wanted = saved.iter().flatten().copied().any(includes);
            let counts = if outside {
                Counts::default()
            } else if !wanted && !partial && query.target.is_none() && query.exclusions.is_empty() {
                self.pages[i].total.clone()
            } else if !wanted && let Storage::Cold(ref location) = self.pages[i].storage {
                jobs.push((first, total, location.clone(), partial));
                Counts::packets(if !partial && query.target.is_none() {
                    total[0]
                } else {
                    0
                })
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
                Counts::default()
            };
            for (total, n) in totals.iter_mut().zip(counts.rows) {
                *total += n;
            }
            self.pages[i].visible = counts;
        }
        self.tree.invalidate(positions[1].and(self.cursors[1].rank));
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
            cursor.displayed_start = None;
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
        self.tree.invalidate(self.cursors[1].rank);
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
                totals[i] += page.visible.rows[i];
            }
        }
        for (i, cursor) in self.cursors.iter_mut().enumerate() {
            cursor.count = totals[i];
            if std::mem::take(&mut cursor.first_on_load) {
                cursor.rank = (cursor.count > 0).then_some(0);
                cursor.start = 0;
                cursor.displayed_start = None;
                moved |= mode == i;
            } else if cursor.rank.is_none() {
                cursor.rank = cursor.count.checked_sub(1);
                moved |= cursor.rank.is_some() && mode == i;
            }
        }
        moved
    }
}
