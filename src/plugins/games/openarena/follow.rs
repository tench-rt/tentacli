use rand::seq::IteratorRandom;

use super::config::{OnMissing, Spectator};
use super::world::{self, Fields, GameState, MAX_CLIENTS, PLAYERS};

// Use accepted snapshots for both the camera identity and the rotation clock.
// A reliable acknowledgement alone does not mean the server allowed the switch.
#[derive(Clone, Default)]
pub struct Follow {
    current: Option<u16>,
    since_ms: u32,
    last_request_ms: Option<u32>,
    rotating: bool,
}

impl Follow {
    pub fn command(
        &mut self,
        config: &Spectator,
        game: &GameState,
        state: &Fields,
        now: u32,
    ) -> Option<String> {
        // Cmd_Follow_f can move a participant to the spectator team. Only
        // issue it after the server has confirmed our own spectator slot.
        if world::info(game.player(game.client_id), "t") != Some("3") || game.config(22) == "1" {
            return None;
        }
        let current = world::followed_id(state);
        if current != self.current {
            self.current = current;
            self.since_ms = now;
            self.last_request_ms = None;
        }
        // Some modes refuse to follow eliminated players. Do not retry at
        // snapshot frequency while the server is still showing the same view.
        if self
            .last_request_ms
            .is_some_and(|sent| now.wrapping_sub(sent) < 1000)
        {
            return None;
        }

        let map = game.map();
        let rule = config
            .targets
            .iter()
            .find(|r| r.map.trim().eq_ignore_ascii_case(map));
        let nickname = rule
            .map(|r| r.nickname.as_str())
            .or(config.nickname.as_deref());
        let on_missing = rule.and_then(|r| r.on_missing).unwrap_or(config.on_missing);
        let players = game
            .configs
            .range(PLAYERS..PLAYERS + MAX_CLIENTS)
            .filter_map(|(&index, profile)| {
                let id = index - PLAYERS;
                (id != game.client_id && matches!(world::info(profile, "t"), Some("0" | "1" | "2")))
                    .then_some(id)
            });
        let named = nickname.and_then(|name| {
            let name = world::plain(name);
            players.clone().find(|&id| {
                game.player_name(id)
                    .trim()
                    .eq_ignore_ascii_case(name.trim())
            })
        });

        // Rotation among stand-ins must not cancel the original preference.
        if named.is_none() {
            self.rotating = false;
        }
        let due = rule.is_none()
            && current.is_some()
            && config
                .switch_interval_secs
                .is_some_and(|secs| now.wrapping_sub(self.since_ms) >= secs * 1000);
        let watching = current.is_some_and(|id| players.clone().any(|slot| slot == id));
        let next = if nickname.is_some() && named.is_none() && on_missing == OnMissing::Free {
            None
        } else if named.is_some() && (!watching || !self.rotating && named != current) {
            named
        } else if watching && !due {
            current
        } else {
            let other = players
                .filter(|&id| Some(id) != current)
                .choose(&mut rand::rng());
            if due && other.is_some() && named.is_some() {
                self.rotating = true;
            }
            // With a single eligible player, keep watching and wait for another.
            other.or(current.filter(|_| watching))
        };
        if next == current {
            return None;
        }
        self.last_request_ms = Some(now);
        // Only a numeric server slot goes on the wire. Bare follow releases the camera.
        Some(next.map_or_else(|| "follow".into(), |id| format!("follow {id}")))
    }
}
