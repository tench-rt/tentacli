use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::sync::Arc;

use super::types::MessageState;
use super::{Service, ServiceHandler};
use crate::plugins::games::openarena::decode::{CONFIGSTRING_BYTES, Decoder, MAX_STRING_CHARS};
use crate::plugins::games::openarena::{Session, world};

pub(super) struct Handler;

impl ServiceHandler for Handler {
    fn handle(&self, service: Service<'_, '_>) -> Result<()> {
        service.append("commands", command)
    }
}

fn command(d: &mut Decoder, session: &mut Session, result: &mut MessageState) -> Result<Value> {
    // Reliable server command number acknowledged by command_ack in the next reply. A
    // datagram can carry several of these records.
    let number = d.number("sequence", 32)?;
    let start = d.input.decoded.bit;
    // NUL-terminated command line. The first token chooses the argument format, for example
    // chat text or a cs index followed by its new value.
    let text = d.string("text", MAX_STRING_CHARS)?;
    let (cmd, args) = text.split_once(' ').unwrap_or((&text, ""));
    d.substring("command", start, 0..cmd.len());
    let mut row = json!({"sequence": number, "command": cmd, "text": text});
    // Reliable commands can be retransmitted. Show duplicates, but never
    // apply a map restart or a configstring fragment a second time.
    if number <= session.server_command_seq {
        row["repeated"] = true.into();
        return Ok(row);
    }
    session.server_command_seq = number;
    session.server_command = Arc::from(text.as_str());
    match cmd {
        "cs" | "bcs0" | "bcs1" | "bcs2" => {
            configstring(d, session, &mut row, start, cmd, args)?;
        }
        "chat" | "tchat" => {
            let begin = text.len() - args.trim_start_matches('"').len();
            let message = args.trim_matches('"');
            d.substring("message", start, begin..begin + message.len());
            row["message"] = world::plain(message).into();
        }
        "disconnect" => result.disconnect = Some(args.trim_matches('"').to_owned()),
        "map_restart" => session.reset_map(),
        _ => {}
    }
    Ok(row)
}

fn configstring(
    d: &mut Decoder,
    session: &mut Session,
    row: &mut Value,
    start: usize,
    cmd: &str,
    args: &str,
) -> Result<()> {
    let (slot, raw) = args
        .split_once(' ')
        .ok_or_else(|| anyhow::anyhow!("Missing configstring"))?;
    // Index in the same table populated by SVC_CONFIGSTRING. A player slot is the index minus
    // CS_PLAYERS.
    let index = slot.parse::<u16>()?;
    let index_start = cmd.len() + 1;
    let value_start = index_start + args.len() - raw.trim_start().trim_start_matches('"').len();
    let text = raw.trim().trim_matches('"');
    let Some(value) = join_configstring(session, index, cmd, text)? else {
        return Ok(());
    };
    if let Some(game) = &mut session.game {
        if (world::PLAYERS..world::PLAYERS + world::MAX_CLIENTS).contains(&index) {
            // A nonempty replacement may be a rename, team or score change.
            let old = game.config(index);
            if old.is_empty() != value.is_empty() {
                row["player_change"] = if value.is_empty() {
                    row["previous_name"] = game.player_name(index - world::PLAYERS).into();
                    "PLAYER_LEFT"
                } else {
                    "PLAYER_JOINED"
                }
                .into();
            }
        }
        Arc::make_mut(game).update(index, &value)?;
    }
    row["config"] = world::config_json(index, &value);
    d.substring("config/index", start, index_start..index_start + slot.len());
    // A reassembled value spans multiple packets. Only a complete cs record
    // has a single contiguous range in the displayed datagram.
    if cmd == "cs" {
        let end = value_start + value.len();
        d.substring("config", start, index_start..end);
        d.substring("config/value", start, value_start..end);
        d.scope("config", |d| {
            d.config_fields(&row["config"], &value, start + value_start * 8)
        });
    }
    Ok(())
}

// bcs0 starts a value, bcs1 appends a fragment, and bcs2 commits it.
// Only the final fragment may change the observed player or map state.
fn join_configstring(
    session: &mut Session,
    index: u16,
    cmd: &str,
    text: &str,
) -> Result<Option<String>> {
    let value = match cmd {
        "cs" => return Ok(Some(text.to_owned())),
        "bcs0" => text.to_owned(),
        "bcs1" | "bcs2" => {
            let (slot, mut value) = session
                .long_config
                .take()
                .ok_or_else(|| anyhow::anyhow!("Missing configstring start"))?;
            ensure!(
                slot == index && value.len() + text.len() < CONFIGSTRING_BYTES,
                "Invalid configstring continuation"
            );
            value.push_str(text);
            if cmd == "bcs2" {
                return Ok(Some(value));
            }
            value
        }
        _ => anyhow::bail!("Unknown configstring command {cmd}"),
    };
    session.long_config = Some((index, value));
    Ok(None)
}
