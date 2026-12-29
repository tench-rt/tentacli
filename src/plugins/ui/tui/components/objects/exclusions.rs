use crossterm::event::KeyCode;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::{Key, Objects};
use crate::client::{Activity, ServerLabel};
use crate::plugins::ui::tui::components::app::events::{ClearFilter, ExclusionsChanged};
use crate::plugins::ui::tui::events::traits::EventsRuntime;

// Keep names for the restore list even after an object has left the world.
#[derive(Clone, Default)]
pub struct Exclusions {
    objects: BTreeMap<Key, (String, String)>,
    types: BTreeMap<ServerLabel, BTreeSet<String>>,
}

impl Exclusions {
    pub fn len(&self) -> usize {
        self.objects.len() + self.types.values().map(BTreeSet::len).sum::<usize>()
    }

    pub fn is_empty(&self) -> bool {
        self.objects.is_empty() && self.types.is_empty()
    }

    pub fn hides(&self, key: Key, kind: &str) -> bool {
        self.objects.contains_key(&key)
            || self
                .types
                .get(key.0)
                .is_some_and(|kinds| kinds.contains(kind))
    }

    pub fn visible_event<'a>(
        &self,
        label: ServerLabel,
        event: &'a Activity,
    ) -> Option<&'a Activity> {
        if !self.hides_event(label, event) {
            return Some(event);
        }
        event
            .fallback
            .as_deref()
            .filter(|alt| !self.hides_event(label, alt))
    }

    fn hides_event(&self, label: ServerLabel, event: &Activity) -> bool {
        self.hides_participants(label, &event.objects, &event.object_types)
    }

    pub fn hides_participants(
        &self,
        label: ServerLabel,
        ids: &[u64],
        types: &[impl AsRef<str>],
    ) -> bool {
        (!self.objects.is_empty()
            && ids
                .iter()
                .any(|&id| self.objects.contains_key(&(label, id))))
            || self
                .types
                .get(label)
                .is_some_and(|kinds| types.iter().any(|kind| kinds.contains(kind.as_ref())))
    }

    pub fn entries(&self) -> impl Iterator<Item = (ServerLabel, Option<u64>, &str, &str)> {
        let kinds = self.types.iter().flat_map(|(&label, types)| {
            types
                .iter()
                .map(move |kind| (label, None, kind.as_str(), "All objects of this type"))
        });
        kinds.chain(
            self.objects.iter().map(|(&(label, id), (kind, name))| {
                (label, Some(id), kind.as_str(), name.as_str())
            }),
        )
    }

    fn remove(&mut self, index: usize) {
        let Some((label, id, kind)) = self
            .entries()
            .nth(index)
            .map(|(label, id, kind, _)| (label, id, kind.to_owned()))
        else {
            return;
        };
        if let Some(id) = id {
            self.objects.remove(&(label, id));
        } else if let Some(types) = self.types.get_mut(label) {
            types.remove(&kind);
            if types.is_empty() {
                self.types.remove(label);
            }
        }
    }
}

impl Objects {
    pub fn exclusions(&self) -> Arc<Exclusions> {
        self.exclusions.clone()
    }

    pub async fn exclude(&mut self, whole_type: bool) -> anyhow::Result<()> {
        let (key, kind, name) = if self.observing {
            let Some(pin) = self.pins.get(self.current) else {
                return Ok(());
            };
            (pin.key, pin.kind.clone(), pin.name.clone())
        } else {
            let Some(row) = self.rows.get(self.selected) else {
                return Ok(());
            };
            (
                row.key(),
                row.object.kind.to_owned(),
                row.object.name.clone(),
            )
        };
        let rules = Arc::make_mut(&mut self.exclusions);
        if whole_type {
            rules.types.entry(key.0).or_default().insert(kind);
        } else {
            rules.objects.insert(key, (kind, name));
        }
        self.exclusions_changed().await
    }

    pub async fn excluded_key(&mut self, code: KeyCode) -> anyhow::Result<()> {
        match code {
            KeyCode::Esc | KeyCode::Char('e' | 'E') | KeyCode::Tab | KeyCode::BackTab => {
                self.show_excluded = false;
            }
            KeyCode::Char('o' | 'O') => self.close(),
            KeyCode::Enter | KeyCode::Char('x' | 'X' | 'c' | 'C')
                if !self.exclusions.is_empty() =>
            {
                if matches!(code, KeyCode::Char('c' | 'C')) {
                    self.exclusions = Arc::default();
                } else {
                    Arc::make_mut(&mut self.exclusions).remove(self.excluded_index);
                }
                self.excluded_index = self
                    .excluded_index
                    .min(self.exclusions.len().saturating_sub(1));
                self.show_excluded = !self.exclusions.is_empty();
                self.exclusions_changed().await?;
            }
            _ => self.scroll(code, 1),
        }
        Ok(())
    }

    async fn exclusions_changed(&mut self) -> anyhow::Result<()> {
        let selected = self.pins.get(self.current).map(|p| p.key);
        let mut clear_filter = false;
        let previous = self.pins.len();
        let mut retained = 0;
        let mut active = Vec::new();
        let mut paused = Vec::new();
        for (index, pin) in self.pins.drain(..).chain(self.paused.drain(..)).enumerate() {
            if self.exclusions.hides(pin.key, &pin.kind) {
                clear_filter |= self.filter == Some(pin.key);
                if !pin.temporary {
                    paused.push(pin);
                }
            } else {
                if index < previous {
                    retained += 1;
                }
                active.push(pin);
            }
        }
        self.pins = active;
        self.paused = paused;
        self.current = self
            .pins
            .iter()
            .position(|pin| Some(pin.key) == selected)
            .unwrap_or_else(|| self.current.min(self.pins.len().saturating_sub(1)));
        if self.pins.get(self.current).map(|pin| pin.key) != selected {
            self.reset_scroll();
        }
        if retained != previous || retained != self.pins.len() {
            // Stop polling excluded pins. Resuming takes one current sample
            // under the same lock as installing the context observer.
            let mut ctx = self.context.write().await;
            for pin in &self.pins[retained..] {
                pin.capture(self.sources[&pin.key.0])(pin.key.0, &ctx);
            }
            self.watch_pins(&mut ctx);
        }
        for pin in &mut self.pins[retained..] {
            pin.live().drain();
        }
        self.refresh();
        if clear_filter {
            self.emit_up(ClearFilter).await?;
        }
        self.emit_up(ExclusionsChanged).await
    }
}
