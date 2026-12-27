use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::ListItem;
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::client::{
    Activity, ActivitySource, ActivityTransition, Packet, PacketType, PluginLoader,
    ProcessorPlugin, ServerLabel,
};
use crate::plugins::tui::components::list::{ItemType, StyledList};
use crate::plugins::tui::components::objects::Exclusions;
use crate::plugins::tui::theme::{HEADER_FG, MUTED, PIN_FG, activity_color};

pub struct Link {
    pub packet: usize,
    pub event: Activity,
    pub time: String,
    pub label: ServerLabel,
    direction: PacketType,
}

impl Link {
    pub fn visible_event(&self, rules: &Exclusions) -> Option<&Activity> {
        rules.visible_event(self.label, &self.event)
    }

    pub fn matches(&self, event: &Activity, filter: Option<(ServerLabel, u64)>) -> bool {
        filter.is_none_or(|(label, id)| self.label == label && event.objects.contains(&id))
    }

    pub fn item(&self, event: &Activity) -> ListItem<'static> {
        let color = activity_color(event.transition);
        let arrow = match self.direction {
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
        ListItem::new(Line::from(vec![
            Span::raw(self.time.clone()).fg(MUTED),
            arrow,
            Span::raw(format!("{symbol} {:<14} ", event.kind))
                .fg(color)
                .bold(),
            Span::raw(event.text.clone()).fg(HEADER_FG),
        ]))
    }
}

#[derive(Default)]
pub struct ActivityLog {
    pub enabled: bool,
    pub available: bool,
    pub links: Vec<Link>,
    pub exclusions: Arc<Exclusions>,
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
        label: &str,
        packet: &Packet,
        index: usize,
        timestamp: &str,
        filter: Option<(ServerLabel, u64)>,
        list: &mut StyledList,
    ) -> bool {
        let Some((&label, source)) = self.sources.get_key_value(label) else {
            return false;
        };
        self.available = true;
        let activity = source(packet);
        if let Some(key) = activity.traffic {
            let samples = self.traffic.entry(key).or_default();
            let now = Instant::now();
            prune(samples, now);
            samples.push_back(now);
        }

        let direction = packet.metadata.packet_type;
        let mut moved = false;
        for event in activity.events {
            // Many events can point to the same packet. Keep only the link and
            // the participants in this event, never another copy of the payload.
            let link = Link {
                packet: index,
                event,
                time: timestamp.into(),
                label,
                direction,
            };
            let event = link.visible_event(&self.exclusions);
            let item = link.item(event.unwrap_or(&link.event));
            let matches = event.is_some_and(|event| link.matches(event, filter));
            self.links.push(link);
            moved |= list.add_item(ItemType::Packet(direction), item, matches);
        }
        moved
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
