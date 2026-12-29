use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::sync::Arc;

use super::snapshot::{append_fields, describe};
use super::{Service, ServiceHandler};
use crate::plugins::games::openarena::Session;
use crate::plugins::games::openarena::decode::Decoder;
use crate::plugins::games::openarena::opcodes::ServerOpcode as Opcode;
use crate::plugins::games::openarena::world::{GameState, MAX_CLIENTS};

pub(super) struct Handler;

impl ServiceHandler for Handler {
    fn handle(&self, service: Service<'_, '_>) -> Result<()> {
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
    // CL_ParseGamestate installs this server-command sequence as the starting point for
    // reliable commands on the new map.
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
                super::configstring::read(d, start, &mut game, &mut configs, &mut size)?
            }
            Opcode::SVC_BASELINE => super::baseline::read(d, start, &mut game, &mut baseline_ids)?,
            Opcode::SVC_EOF => {
                d.field_from("gamestate_end", start, |_| Ok(()))?;
                break;
            }
            unknown => anyhow::bail!("Unexpected gamestate opcode {unknown}"),
        }
    }
    // Slot assigned to this connection. The player in a follow-camera snapshot may have
    // another client_id.
    let client = d.number("client_id", 32)?;
    ensure!(client < MAX_CLIENTS.into(), "Invalid client slot {client}");
    game.client_id = client as u16;
    // Server-provided seed for the map and package checksum checks. It follows the client
    // slot even when the baseline list is empty.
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
