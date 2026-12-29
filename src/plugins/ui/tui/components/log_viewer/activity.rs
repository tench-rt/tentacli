use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::ListItem;
use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

use crate::client::{
    Activity, ActivitySource, ActivityTransition, Packet, PacketActivity, PacketType, PluginLoader,
    ProcessorPlugin, ServerLabel,
};
use crate::plugins::ui::tui::theme::{HEADER_FG, MUTED, PIN_FG, activity_color};

pub fn event_item(
    time: Option<String>,
    direction: PacketType,
    event: &Activity,
    nested: bool,
) -> ListItem<'static> {
    let color = activity_color(event.transition);
    let arrow = match direction {
        PacketType::Incoming => Span::raw(" ↓ ").fg(PIN_FG),
        PacketType::Outgoing => Span::raw(" ↑ ").fg(Color::LightBlue),
    };
    // The symbol remains distinct under the list selection style.
    let symbol = match event.transition {
        ActivityTransition::Appeared => "+",
        ActivityTransition::LeftView => "−",
        ActivityTransition::Destroyed => "×",
        ActivityTransition::Other => " ",
    };
    let compact = time.is_none();
    ListItem::new(Line::from(vec![
        Span::raw(time.unwrap_or_default()).fg(MUTED),
        arrow,
        Span::raw(if compact {
            format!("{}{} ", if nested { "  " } else { symbol }, event.kind)
        } else if nested {
            format!("      {:<10} ", event.kind)
        } else {
            format!("{symbol} {:<14} ", event.kind)
        })
        .fg(color)
        .bold(),
        Span::raw(event.text.clone()).fg(HEADER_FG),
    ]))
}

pub fn summary(
    time: Option<String>,
    title: String,
    text: String,
    open: bool,
    subject: bool,
) -> ListItem<'static> {
    let indent = match (time.is_none(), subject) {
        (true, false) => "",
        (true, true) => "  ",
        (false, true) => "      ",
        (false, false) => "   ",
    };
    let icon = if open { "▾" } else { "▸" };
    ListItem::new(Line::from(vec![
        Span::raw(time.unwrap_or_default()).fg(MUTED),
        Span::raw(format!("{indent}{icon} ")).fg(PIN_FG),
        Span::raw(format!("{title}  "))
            .fg(if subject {
                Color::LightBlue
            } else {
                Color::Cyan
            })
            .bold(),
        Span::raw(text).fg(HEADER_FG),
    ]))
}

#[derive(Default)]
pub struct ActivityLog {
    pub enabled: bool,
    pub available: bool,
    sources: BTreeMap<ServerLabel, ActivitySource>,
    traffic: BTreeMap<&'static str, VecDeque<Instant>>,
}

impl ActivityLog {
    pub fn new() -> Self {
        let sources = inventory::iter::<PluginLoader<dyn ProcessorPlugin>>
            .into_iter()
            .filter_map(|loader| {
                let plugin = (loader.load)();
                Some((plugin.label(), plugin.activity_source()?))
            })
            .collect();
        Self {
            sources,
            ..Self::default()
        }
    }

    pub fn push(
        &mut self,
        label: ServerLabel,
        packet: &Packet,
        captured: Option<PacketActivity>,
    ) -> PacketActivity {
        let activity = match (captured, self.sources.get(label)) {
            (Some(activity), _) => activity,
            (None, Some(source)) => source(packet),
            (None, None) => return PacketActivity::default(),
        };
        self.available |= self.sources.contains_key(label) || !activity.events.is_empty();
        if let Some(key) = activity.traffic {
            let samples = self.traffic.entry(key).or_default();
            let now = Instant::now();
            prune(samples, now);
            samples.push_back(now);
        }

        activity
    }

    pub fn decoder(&self) -> Self {
        Self {
            sources: self.sources.clone(),
            ..Self::default()
        }
    }

    pub fn restore(&self, label: ServerLabel, packet: &Packet) -> Vec<Activity> {
        self.sources
            .get(label)
            .map(|src| src(packet).events)
            .unwrap_or_default()
    }

    pub fn rates(&mut self) -> String {
        let now = Instant::now();
        self.traffic
            .iter_mut()
            .map(|(key, samples)| {
                prune(samples, now);
                format!("{} {key}/s", samples.len())
            })
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

fn prune(samples: &mut VecDeque<Instant>, now: Instant) {
    while samples
        .front()
        .is_some_and(|&time| now.duration_since(time) >= Duration::from_secs(1))
    {
        samples.pop_front();
    }
}
