//! Private scratch storage for already decoded rows. A page is independent of
//! the live game context. Reading it never runs network handlers or observers.

use anyhow::{Context, Result, ensure};
use bincode::Options;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::sync::{Arc, Mutex};

use super::activity::ActivityLog;
use super::history::{Counts, Page, Query, Row};
use crate::client::{Activity, Packet, ServerLabel};
use crate::plugins::ui::tui::components::app::OutputItem;
use crate::plugins::utils::session::{self, ten};

#[derive(Default, Serialize, Deserialize)]
struct Lookup {
    // One count per distinct ID in a page. An ID in two fields is one packet.
    packets: BTreeMap<(u16, u64), usize>,
    states: BTreeSet<(u16, u64)>,
    events: BTreeMap<(u16, Participants, Option<Participants>), usize>,
}

#[derive(Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
struct Participants {
    objects: Vec<u64>,
    types: Vec<String>,
    object_only: bool,
    group: Option<(String, u64)>,
}

impl From<&Activity> for Participants {
    fn from(event: &Activity) -> Self {
        Self {
            objects: event.objects.clone(),
            types: event.object_types.iter().map(|s| s.to_string()).collect(),
            object_only: event.object_only,
            group: event
                .group
                .as_ref()
                .map(|g| (g.action.to_owned(), g.subject)),
        }
    }
}

impl Lookup {
    fn add(&mut self, label: u16, row: &Row) {
        for &id in &row.ids {
            *self.packets.entry((label, id)).or_default() += 1;
        }
        for event in &row.events {
            let group = (
                label,
                Participants::from(event),
                event.fallback.as_deref().map(Participants::from),
            );
            *self.events.entry(group).or_default() += 1;
        }
    }

    fn count(&self, query: &Query, labels: &[ServerLabel], total: [usize; 2]) -> Counts {
        let packets = query.target.map_or(total[0], |(label, id)| {
            labels
                .iter()
                .position(|&s| s == label)
                .and_then(|i| self.packets.get(&(i as u16, id)))
                .copied()
                .unwrap_or_default()
        });
        let mut counts = Counts::packets(packets);
        for ((key, main, fallback), num) in &self.events {
            let label = labels[*key as usize];
            let visible = [Some(main), fallback.as_ref()]
                .into_iter()
                .flatten()
                .find(|p| {
                    !query
                        .exclusions
                        .hides_participants(label, &p.objects, &p.types)
                });
            if let Some(p) = visible
                && query.matches_event(label, &p.objects, main.object_only)
            {
                let group = p.group.as_ref().map(|(action, id)| (action.as_str(), *id));
                counts.add(label, group, *num);
            }
        }
        counts
    }
}

fn codec() -> impl Options {
    bincode::DefaultOptions::new().with_limit(32 * 1024 * 1024)
}

struct Packed {
    data: Vec<u8>,
    lookup: Vec<u8>,
}

type PacketFilters = HashMap<ServerLabel, fn(&Packet) -> bool>;

impl Packed {
    fn encode(page: &Page, labels: &[ServerLabel], filters: &PacketFilters) -> Result<Self> {
        let mut lookup = Lookup::default();
        let mut writer = ten::Writer::new(Vec::new(), 0)?;
        for (index, row) in page.rows.iter().enumerate() {
            let key = labels
                .iter()
                .position(|&s| s == row.label)
                .context("Missing history label")?
                .try_into()?;
            lookup.add(key, row);
            // Do not spill login payloads or unregistered protocol data. Keep
            // the packet's place in the log without persisting its credentials.
            let redacted;
            let (item, states) = match &row.item {
                OutputItem::Packet(p)
                    if filters.get(row.label).is_none_or(|allowed| !allowed(p)) =>
                {
                    let mut summary = Packet::default();
                    summary.set_type(p.metadata.packet_type);
                    summary.set_packet_name(p.metadata.packet_name.clone());
                    summary.set_json(r#"{"history":"Private payload omitted"}"#.into());
                    redacted = OutputItem::Packet(summary);
                    (&redacted, &[][..])
                }
                item => (item, row.states.as_slice()),
            };
            lookup
                .states
                .extend(states.iter().map(|state| (key, state.id)));
            let data = codec().serialize(&(row.timestamp, item, &row.ids, states))?;
            writer.push(ten::Record {
                elapsed_ms: index as u64,
                stream: key,
                tag: 1,
                data: &data,
            })?;
        }
        Ok(Self {
            data: writer.finish()?,
            lookup: codec().serialize(&lookup)?,
        })
    }
}

#[derive(Clone)]
pub struct Location {
    file: Arc<Mutex<File>>,
    offset: u64,
    index_size: usize,
    data_size: usize,
}

impl Location {
    fn read(&self, offset: u64, len: usize) -> Result<Vec<u8>> {
        let mut buf = vec![0; len];
        let mut file = self
            .file
            .lock()
            .map_err(|_| anyhow::anyhow!("History file unavailable"))?;
        file.seek(SeekFrom::Start(offset))?;
        file.read_exact(&mut buf)?;
        Ok(buf)
    }

    pub fn same_file(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.file, &other.file)
    }

    pub fn bytes(&self) -> u64 {
        (self.data_size + self.index_size) as u64
    }

    fn lookup(&self) -> Result<Lookup> {
        Ok(codec().deserialize(&self.read(self.offset, self.index_size)?)?)
    }

    // Unknown references can otherwise force a decode of the entire archive
    // just to find a last known state preceding a short, recent interval.
    pub fn has_state(
        &self,
        labels: &[ServerLabel],
        missing: &BTreeSet<(ServerLabel, u64)>,
    ) -> Result<bool> {
        Ok(self.lookup()?.states.iter().any(|&(label, id)| {
            labels
                .get(label as usize)
                .is_some_and(|&label| missing.contains(&(label, id)))
        }))
    }

    pub fn count(
        &self,
        query: &Query,
        labels: &[ServerLabel],
        total: [usize; 2],
    ) -> Result<Counts> {
        Ok(self.lookup()?.count(query, labels, total))
    }

    pub fn load(&self, labels: &[ServerLabel], activity: &ActivityLog) -> Result<Page> {
        let raw = self.read(self.offset + self.index_size as u64, self.data_size)?;
        let mut reader = ten::Reader::open(Cursor::new(raw))?;
        let mut page = Page::default();
        for index in 0..reader.index().len() {
            for entry in reader.read_block(index)?.records() {
                let (timestamp, item, ids, states): (i64, OutputItem, Vec<u64>, Vec<_>) =
                    codec().deserialize(entry.data)?;
                let label = *labels
                    .get(entry.stream as usize)
                    .context("Invalid history label")?;
                let events = match &item {
                    OutputItem::Packet(p) => activity.restore(label, p),
                    _ => Vec::new(),
                };
                let row = Row {
                    label,
                    timestamp,
                    item,
                    ids,
                    events,
                    states,
                };
                page.bytes += row.cost();
                page.rows.push(row);
            }
        }
        Ok(page)
    }
}

/// Rotate anonymous files in groups, so reaching the disk budget releases the
/// oldest pages without copying the rest or pausing capture to compact a file.
pub struct Archive {
    last: Option<Location>,
    filters: Arc<PacketFilters>,
}

impl Default for Archive {
    fn default() -> Self {
        let filters = session::networks()
            .map(|(network, profile)| (network.label(), profile.allowed))
            .collect();
        Self {
            last: None,
            filters: Arc::new(filters),
        }
    }
}

impl Archive {
    pub async fn store(
        &mut self,
        page: Arc<Page>,
        labels: Vec<ServerLabel>,
        limit: u64,
    ) -> Result<Location> {
        let previous = self.last.clone();
        let filters = self.filters.clone();
        let location = tokio::task::spawn_blocking(move || -> Result<Location> {
            let Packed { data, lookup } = Packed::encode(&page, &labels, &filters)?;
            let len = (data.len() + lookup.len()) as u64;
            ensure!(len <= limit, "Packet page exceeds history disk limit");
            let (file, offset) = match previous {
                Some(prev)
                    if prev.offset + prev.bytes() + len <= (limit / 16).min(16 * 1024 * 1024) =>
                {
                    let end = prev.offset + prev.bytes();
                    (prev.file, end)
                }
                _ => (Arc::new(Mutex::new(tempfile::tempfile()?)), 0),
            };
            {
                let mut out = file
                    .lock()
                    .map_err(|_| anyhow::anyhow!("History file unavailable"))?;
                out.seek(SeekFrom::Start(offset))?;
                out.write_all(&lookup)?;
                out.write_all(&data)?;
            }
            Ok(Location {
                file,
                offset,
                index_size: lookup.len(),
                data_size: data.len(),
            })
        })
        .await??;
        self.last = Some(location.clone());
        Ok(location)
    }
}
