use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::sync::Arc;

use super::decode::{CONFIGSTRING_BYTES, Decoder};
use super::message::{Service, ServiceProcessor};
use super::opcodes::ServerOpcode as Opcode;
use super::snapshot::{append_fields, describe};
use super::world::{self, GameState, MAX_CLIENTS, WORLD};
use super::{Session, delta};

pub(super) struct GameStateProcessor;

impl ServiceProcessor for GameStateProcessor {
    fn process(&self, service: Service<'_, '_>) -> Result<()> {
        ensure!(
            service.state.feed.is_none(),
            "Duplicate OpenArena gamestate"
        );
        let (state, feed) = service
            .decoder
            .field_from("gamestate", service.start, |d| {
                gamestate(d, service.session)
            })?;
        service.state.feed = Some(feed);
        service.data["gamestate"] = state;
        Ok(())
    }
}

fn gamestate(d: &mut Decoder, session: &mut Session) -> Result<(Value, u32)> {
    let mut game = GameState::default();
    let command_seq = d.number("server_command_sequence", 32)?;
    if command_seq != session.server_command_seq {
        session.server_command_seq = command_seq;
        session.server_command = "".into();
    }
    let mut configs = Vec::new();
    let mut baseline_ids = Vec::new();
    let mut size = 0;
    // This inner EOF closes only the baseline/configstring list. The client
    // slot and checksum feed follow before the outer service stream resumes.
    loop {
        let start = d.input.decoded.bit;
        match d.input.byte()? {
            Opcode::SVC_CONFIGSTRING => {
                let key = format!("configstrings/{}", configs.len());
                let (index, text_start, text) = d.field_from(&key, start, |d| {
                    let index = d.number("index", 16)? as u16;
                    let text_start = d.input.decoded.bit;
                    Ok((index, text_start, d.string("value", CONFIGSTRING_BYTES)?))
                })?;
                // MAX_GAMESTATE_CHARS counts the NUL byte of each configstring.
                size += text.len() + 1;
                ensure!(
                    size <= 16000,
                    "OpenArena gamestate exceeds MAX_GAMESTATE_CHARS"
                );
                game.update(index, &text)?;
                let config = world::config_json(index, &text);
                d.scope(&key, |d| d.config_fields(&config, &text, text_start));
                if index == 0 {
                    d.alias(&format!("{key}/map"), "map");
                } else if index == 1
                    && let Some(range) = world::info_range(&text, "sv_serverid")
                {
                    d.substring("server_id", text_start, range);
                }
                configs.push(config);
            }
            Opcode::SVC_BASELINE => {
                let key = format!("baselines/{}", baseline_ids.len());
                baseline_ids.push(d.field_from(&key, start, |d| {
                    let id = d.number("entity_id", 10)? as u16;
                    ensure!(
                        id < WORLD && !game.baselines.contains_key(&id),
                        "Invalid entity baseline {id}"
                    );
                    let state = delta::entity(d)?
                        .ok_or_else(|| anyhow::anyhow!("Removed baseline {id}"))?;
                    game.baselines.insert(id, Arc::new(state));
                    Ok(id)
                })?);
            }
            Opcode::SVC_EOF => {
                d.field_from("gamestate_end", start, |_| Ok(()))?;
                break;
            }
            unknown => anyhow::bail!("Unexpected gamestate opcode {unknown}"),
        }
    }
    let client = d.number("client_id", 32)?;
    ensure!(client < MAX_CLIENTS.into(), "Invalid client slot {client}");
    game.client_id = client as u16;
    let feed = d.number("checksum_feed", 32)?;
    // A portal may reference a later camera. Label both in wire order.
    game.link_cameras();
    let mut baselines = Vec::with_capacity(baseline_ids.len());
    for (i, id) in baseline_ids.into_iter().enumerate() {
        let fields = game.baselines[&id].as_ref();
        baselines.push(d.scope(&format!("baselines/{i}"), |d| {
            let mut row = describe(d, &game, id, fields, fields);
            append_fields(d, &mut row, Some(fields), fields.clone());
            row
        }));
    }
    let result = json!({
        "server_command_sequence": command_seq,
        "map": game.map(),
        "server_id": game.server_id,
        "client_id": client,
        "checksum_feed": feed,
        "configstrings": configs,
        "baselines": baselines,
        "gamestate_end": "SVC_EOF",
    });
    session.game = Some(Arc::new(game));
    session.reset_map();
    session.long_config = None;
    Ok((result, feed))
}
