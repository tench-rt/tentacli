//! Fold only adjacent observations. All cursor positions still refer to the
//! original event timeline, including several observations in one packet.
use super::{Activity, ActivityLog, History, KeyCode, ListItem, ServerLabel, activity, time};
use std::collections::{BTreeMap, HashMap, VecDeque};

type Action = (ServerLabel, &'static str, usize);

#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
enum Level {
    #[default]
    Action,
    Subject(usize),
    Event(usize, usize),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Node {
    rank: usize,
    level: Level,
}

#[derive(Default)]
struct Subject {
    id: u64,
    count: usize,
    spans: Vec<Span>,
    open: bool,
}

// One span per uninterrupted sequence for this object. Even a day of moves
// filtered down to one object only needs a single span.
struct Span {
    rank: usize,
    offset: usize,
}

impl Subject {
    fn extend(&mut self, rank: usize, n: usize) {
        if self.count == 0 || self.rank(self.count - 1) + 1 != rank {
            self.spans.push(Span {
                rank,
                offset: self.count,
            });
        }
        self.count += n;
    }

    fn rank(&self, n: usize) -> usize {
        let i = self.spans.partition_point(|span| span.offset <= n);
        let span = &self.spans[i - 1];
        span.rank + (n - span.offset)
    }

    fn offset(&self, rank: usize) -> Option<usize> {
        let i = self.spans.partition_point(|span| span.rank <= rank);
        let span = self.spans.get(i.checked_sub(1)?)?;
        let offset = span.offset + (rank - span.rank);
        (offset < self.count && self.rank(offset) == rank).then_some(offset)
    }

    fn header(&self, index: usize) -> Node {
        Node {
            rank: self.rank(self.count - 1),
            level: Level::Subject(index),
        }
    }

    fn event(&self, index: usize, n: usize) -> Node {
        Node {
            rank: self.rank(n),
            level: Level::Event(index, n),
        }
    }

    fn last(&self, index: usize) -> Node {
        if self.open {
            self.event(index, self.count - 1)
        } else {
            self.header(index)
        }
    }
}

struct Run {
    action: Option<Action>,
    start: usize,
    end: usize,
    open: bool,
    subjects: Vec<Subject>,
    by_id: HashMap<u64, usize>,
}

impl Run {
    fn new(start: usize, action: Option<Action>) -> Self {
        Self {
            action,
            start,
            end: start + usize::from(action.is_none()),
            open: false,
            subjects: Vec::new(),
            by_id: HashMap::new(),
        }
    }

    fn extend(&mut self, id: u64, n: usize) {
        let index = *self.by_id.entry(id).or_insert_with(|| {
            self.subjects.push(Subject {
                id,
                ..Subject::default()
            });
            self.subjects.len() - 1
        });
        self.subjects[index].extend(self.end, n);
        self.end += n;
    }

    fn size(&self) -> usize {
        self.end - self.start
    }

    fn header(&self) -> Node {
        Node {
            rank: self.end - 1,
            level: Level::Action,
        }
    }

    fn last(&self) -> Node {
        if self.open {
            self.subjects.last().unwrap().last(self.subjects.len() - 1)
        } else {
            self.header()
        }
    }

    fn step(&self, level: Level, forward: bool) -> Option<Node> {
        let i = match (forward, level) {
            (false, Level::Action) => return None,
            (true, Level::Action) => return self.open.then(|| self.subjects[0].header(0)),
            (false, Level::Subject(0)) => return Some(self.header()),
            (false, Level::Subject(i)) => return Some(self.subjects[i - 1].last(i - 1)),
            (false, Level::Event(i, 0)) => return Some(self.subjects[i].header(i)),
            (false, Level::Event(i, n)) => return Some(self.subjects[i].event(i, n - 1)),
            (true, Level::Subject(i)) if self.subjects[i].open => {
                return Some(self.subjects[i].event(i, 0));
            }
            (true, Level::Event(i, n)) if n + 1 < self.subjects[i].count => {
                return Some(self.subjects[i].event(i, n + 1));
            }
            (true, Level::Subject(i) | Level::Event(i, _)) => i,
        };
        self.subjects.get(i + 1).map(|s| s.header(i + 1))
    }

    fn toggle(&mut self, level: Level, left: bool) -> Option<Node> {
        match level {
            Level::Action if self.size() > 1 && (!left || self.open) => {
                self.open = !self.open;
                Some(self.header())
            }
            Level::Subject(i) if left && !self.subjects[i].open => Some(self.header()),
            Level::Subject(i) => {
                self.subjects[i].open = !self.subjects[i].open;
                Some(self.subjects[i].header(i))
            }
            Level::Event(i, _) if left => Some(self.subjects[i].header(i)),
            _ => None,
        }
    }
}

enum Reopen {
    Action,
    Subject { open: bool },
    Event,
}

#[derive(Default)]
pub(super) struct Tree {
    level: Level,
    reopen: Option<Reopen>,
    line: usize,
    displayed_line: Option<usize>,
    height: usize,
    compact: bool,
    // Keep indexes and rendered rows for the viewport only. An archived run
    // can span many pages, but we retain no packet data here.
    runs: BTreeMap<usize, Run>,
    items: HashMap<Node, ListItem<'static>>,
}

impl Tree {
    // Filtering and eviction can renumber every event. Keep only the depth
    // of a surviving selection and resolve its new indices on the next draw.
    pub(super) fn invalidate(&mut self, selected: Option<usize>) {
        self.reopen = selected.and_then(|rank| {
            if let Some(pending) = self.reopen.take() {
                return Some(pending);
            }
            let (_, run) = self.runs.range(..=rank).next_back()?;
            if rank >= run.end || !run.open {
                return None;
            }
            Some(match self.level {
                Level::Action => Reopen::Action,
                Level::Subject(i) => Reopen::Subject {
                    open: run.subjects[i].open,
                },
                Level::Event(..) => Reopen::Event,
            })
        });
        self.level = Level::Action;
        self.runs.clear();
        self.clear_items();
    }

    pub(super) fn clear_items(&mut self) {
        self.items.clear();
    }

    pub(super) fn append(
        &mut self,
        rank: usize,
        label: ServerLabel,
        event: &Activity,
        session: usize,
    ) {
        let Some(group) = &event.group else { return };
        if let Some(mut last) = self.runs.last_entry() {
            let run = last.get_mut();
            if run.end == rank && run.action == Some((label, group.action, session)) {
                // A paused header can still preview an earlier packet in the run.
                let subject = run.by_id.get(&group.subject).copied();
                self.items.retain(|node, _| {
                    node.rank < run.start
                        || match node.level {
                            Level::Action => false,
                            Level::Subject(i) => Some(i) != subject,
                            Level::Event(..) => true,
                        }
                });
                run.extend(group.subject, 1);
            }
        }
    }
}

impl History {
    pub fn group_subject(&self) -> Option<(ServerLabel, u64)> {
        let rank = self.cursors[1].rank?;
        let (_, run) = self.tree.runs.range(..=rank).next_back()?;
        if rank >= run.end {
            return None;
        }
        let index = match self.tree.level {
            Level::Subject(i) | Level::Event(i, _) => i,
            Level::Action if run.subjects.len() == 1 => 0,
            Level::Action => return None,
        };
        Some((run.action?.0, run.subjects[index].id))
    }

    // Start anywhere in the group (including a time jump), walking each
    // neighboring page at most once until a distinct visible action.
    fn build_run(&mut self, rank: usize, activity: &ActivityLog) -> Option<Run> {
        let (index, offset) = self.locate(1, rank)?;
        let page = self.page(index, activity)?;
        let first = self.pages[index].first;
        let (key, row, event) = page.entries(first, &self.query, 1).nth(offset)?;
        let Some(group) = &event?.group else {
            return Some(Run::new(rank, None));
        };
        let action = (row.label, group.action, self.session(row.label, key.packet));
        let mut spans = VecDeque::from([(group.subject, 1)]);
        let mut start = rank;
        for forward in [false, true] {
            let mut add = |id, size| {
                if forward {
                    spans.push_back((id, size));
                } else {
                    start -= size;
                    spans.push_front((id, size));
                }
            };
            let mut at = index;
            'pages: loop {
                let segment = &self.pages[at];
                let count = segment.visible.rows[1];
                let range = match (at == index, forward) {
                    (false, _) => 0..count,
                    (true, true) => offset + 1..count,
                    (true, false) => 0..offset,
                };
                if !range.is_empty() {
                    let first = segment.first;
                    if let Some((label, kind, id)) = segment.visible.uniform.as_deref()
                        && self.session(label, first)
                            == self.session(label, first + segment.total.rows[0] - 1)
                    {
                        if action != (*label, kind.as_str(), self.session(label, first)) {
                            break;
                        }
                        add(*id, range.len());
                    } else {
                        let part = if at == index {
                            page.clone()
                        } else {
                            self.page(at, activity)?
                        };
                        let mut ids = part
                            .entries(first, &self.query, 1)
                            .skip(range.start)
                            .take(range.len())
                            .map(|(key, row, event)| {
                                let group = event?.group.as_ref()?;
                                (action
                                    == (
                                        row.label,
                                        group.action,
                                        self.session(row.label, key.packet),
                                    ))
                                    .then_some(group.subject)
                            })
                            .collect::<Vec<_>>();
                        if !forward {
                            ids.reverse();
                        }
                        for id in ids {
                            let Some(id) = id else { break 'pages };
                            add(id, 1);
                        }
                    }
                }
                if forward && at + 1 < self.pages.len() {
                    at += 1;
                } else if !forward && at > 0 {
                    at -= 1;
                } else {
                    break;
                }
            }
        }
        let mut run = Run::new(start, Some(action));
        for (id, n) in spans {
            run.extend(id, n);
        }
        Some(run)
    }

    fn session(&self, label: ServerLabel, packet: usize) -> usize {
        self.sessions
            .get(label)
            .and_then(|starts| starts.range(..=packet).next_back())
            .copied()
            .unwrap_or_default()
    }

    fn run(&mut self, rank: usize, activity: &ActivityLog) -> Option<&mut Run> {
        let cached = self
            .tree
            .runs
            .range(..=rank)
            .next_back()
            .filter(|(_, run)| rank < run.end)
            .map(|(&start, _)| start);
        let start = if let Some(start) = cached {
            start
        } else {
            let run = self.build_run(rank, activity)?;
            let start = run.start;
            self.tree.runs.insert(start, run);
            start
        };
        self.tree.runs.get_mut(&start)
    }

    fn step_node(&mut self, node: Node, forward: bool, activity: &ActivityLog) -> Option<Node> {
        let count = self.cursors[1].count;
        let run = self.run(node.rank, activity)?;
        if let Some(next) = run.step(node.level, forward) {
            return Some(next);
        }
        let rank = if forward {
            (run.end < count).then_some(run.end)?
        } else {
            run.start.checked_sub(1)?
        };
        let other = self.run(rank, activity)?;
        Some(if forward {
            other.header()
        } else {
            other.last()
        })
    }

    pub(super) fn reveal(&mut self, rank: usize, activity: &ActivityLog) {
        self.tree.reopen = Some(Reopen::Event);
        self.tree.line = 2;
        self.tree.displayed_line = None;
        self.tree.clear_items();
        self.reopen(rank, activity);
    }

    fn reopen(&mut self, rank: usize, activity: &ActivityLog) {
        let Some(focus) = self.tree.reopen.take() else {
            return;
        };
        self.tree.level = Level::Action;
        if let Some(run) = self.run(rank, activity)
            && run.size() > 1
        {
            run.open = true;
            for (i, subject) in run.subjects.iter_mut().enumerate() {
                if let Some(n) = subject.offset(rank) {
                    self.tree.level = match focus {
                        Reopen::Action => Level::Action,
                        Reopen::Subject { open } => {
                            subject.open = open;
                            Level::Subject(i)
                        }
                        Reopen::Event => {
                            subject.open = true;
                            Level::Event(i, n)
                        }
                    };
                    break;
                }
            }
        }
    }

    pub(super) fn navigate_tree(&mut self, code: KeyCode, activity: &ActivityLog) -> bool {
        let Some(rank) = self.cursors[1].rank else {
            return false;
        };
        self.reopen(rank, activity);
        let current = Node {
            rank,
            level: self.tree.level,
        };
        let follow = matches!(code, KeyCode::End | KeyCode::Esc);
        if matches!(
            code,
            KeyCode::Up | KeyCode::Down | KeyCode::Left | KeyCode::Enter
        ) && let Some(line) = self.tree.displayed_line.take()
        {
            self.tree.line = line;
        }
        let next = match code {
            KeyCode::End | KeyCode::Esc | KeyCode::Home => {
                self.tree = Tree::default();
                Some(Node {
                    rank: if follow { self.cursors[1].count - 1 } else { 0 },
                    level: Level::Action,
                })
            }
            KeyCode::Up | KeyCode::Down => {
                let forward = code == KeyCode::Down;
                if let Some(next) = self.step_node(current, forward, activity) {
                    self.tree.line =
                        self.tree
                            .line
                            .saturating_add_signed(if forward { 1 } else { -1 });
                    Some(next)
                } else {
                    self.tree.line = if forward { 0 } else { usize::MAX };
                    let end = self.cursors[1].count - 1;
                    self.run(if forward { 0 } else { end }, activity)
                        .map(|r| if forward { r.header() } else { r.last() })
                }
            }
            KeyCode::Enter | KeyCode::Left => {
                let next = self
                    .run(rank, activity)
                    .and_then(|r| r.toggle(current.level, code == KeyCode::Left));
                if next.is_some() {
                    self.tree.clear_items();
                    self.tree.line = self.tree.line.min(self.tree.height.saturating_sub(3));
                }
                next
            }
            _ => return false,
        };
        let Some(next) = next else {
            return false;
        };
        self.cursors[1].rank = Some(next.rank);
        self.cursors[1].auto = follow;
        self.cursors[1].first_on_load = false;
        self.tree.level = next.level;
        true
    }
}

impl History {
    fn tree_item(&mut self, node: Node, activity: &ActivityLog) -> Option<ListItem<'static>> {
        let (index, offset) = self.locate(1, node.rank)?;
        let page = self.page(index, activity)?;
        let (key, row, event) = page
            .entries(self.pages[index].first, &self.query, 1)
            .nth(offset)?;
        let event = event?;
        let timestamp = (!self.tree.compact).then(|| time(row.timestamp));
        if let Some(group) = &event.group {
            let run = self.run(node.rank, activity)?;
            match node.level {
                Level::Action if run.size() > 1 => {
                    let title = format!("{} ×{}", group.action, run.size());
                    let count = run.subjects.len();
                    let text = match count {
                        1 if !group.name.is_empty() => format!("1 object · {}", group.name),
                        1 => "1 object".to_owned(),
                        _ => format!("{count} objects"),
                    };
                    return Some(activity::summary(timestamp, title, text, run.open, false));
                }
                Level::Subject(i) => {
                    let subject = &run.subjects[i];
                    let first = subject.rank(0);
                    let open = subject.open;
                    let name = if group.name.is_empty() {
                        format!("#{}", group.subject)
                    } else {
                        group.name.clone()
                    };
                    let title = format!("{name} ×{}", subject.count);
                    let mut text = String::new();
                    if let Some(end) = &group.position {
                        if let Some(start) = self.position(first, activity)
                            && &start != end
                        {
                            text.push_str(&format!("{start} → "));
                        }
                        text.push_str(end);
                    }
                    if !name.contains('#') && !name.contains("0x") {
                        if !text.is_empty() {
                            text.push_str(" · ");
                        }
                        text.push_str(&format!("#{}", group.subject));
                    }
                    return Some(activity::summary(timestamp, title, text, open, true));
                }
                _ => {}
            }
        }
        let super::OutputItem::Packet(packet) = &row.item else {
            return None;
        };
        let named = self.named(key.packet, event);
        Some(activity::event_item(
            timestamp,
            packet.metadata.packet_type,
            named.as_ref().unwrap_or(event),
            matches!(node.level, Level::Event(..)),
        ))
    }

    fn position(&mut self, rank: usize, activity: &ActivityLog) -> Option<String> {
        let (index, offset) = self.locate(1, rank)?;
        let page = self.page(index, activity)?;
        let (_, _, event) = page
            .entries(self.pages[index].first, &self.query, 1)
            .nth(offset)?;
        event?.group.as_ref()?.position.clone()
    }

    pub(super) fn tree_window(
        &mut self,
        height: usize,
        compact: bool,
        activity: &ActivityLog,
    ) -> (Vec<ListItem<'static>>, Option<usize>) {
        let Some(rank) = self.cursors[1].rank.filter(|_| height > 0) else {
            return (Vec::new(), None);
        };
        let preview = self.cursors[1].preview;
        if self.tree.compact != compact {
            self.tree.clear_items();
            self.tree.compact = compact;
        }
        if !preview {
            self.tree.height = height;
        }
        self.reopen(rank, activity);
        let selected = Node {
            rank,
            level: self.tree.level,
        };
        let mut nodes = VecDeque::from([selected]);
        let line = if self.cursors[1].auto {
            height - 1
        } else {
            self.tree.line.min(height - 1)
        };
        let mut before = 0;
        // Prefer the previous screen position, then fill any space at either edge.
        for (forward, limit) in [(false, line + 1), (true, height), (false, height)] {
            while nodes.len() < limit {
                let at = if forward { nodes.back() } else { nodes.front() };
                let Some(next) = self.step_node(*at.unwrap(), forward, activity) else {
                    break;
                };
                if forward {
                    nodes.push_back(next);
                } else {
                    nodes.push_front(next);
                    before += 1;
                }
            }
        }
        if !preview {
            self.tree.displayed_line = Some(before);
            if self.cursors[1].auto {
                self.tree.line = before;
            }
        }
        let mut previous = std::mem::take(&mut self.tree.items);
        let mut items = Vec::with_capacity(nodes.len());
        let mut lower = rank;
        let mut upper = rank;
        for node in nodes {
            lower = lower.min(node.rank);
            upper = upper.max(node.rank);
            let item = previous
                .remove(&node)
                .or_else(|| self.tree_item(node, activity));
            if let Some(item) = item {
                self.tree.items.insert(node, item.clone());
                items.push(item);
            }
        }
        self.tree
            .runs
            .retain(|_, r| r.end > lower && r.start <= upper);
        (items, Some(before))
    }
}
