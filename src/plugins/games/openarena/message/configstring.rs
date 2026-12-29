use anyhow::{Result, ensure};
use serde_json::Value;

use crate::plugins::games::openarena::decode::{CONFIGSTRING_BYTES, Decoder};
use crate::plugins::games::openarena::world::{self, GameState};

pub(super) fn read(
    d: &mut Decoder,
    start: usize,
    game: &mut GameState,
    configs: &mut Vec<Value>,
    size: &mut usize,
) -> Result<()> {
    let key = format!("configstrings/{}", configs.len());
    let (index, text_start, text) = d.field_from(&key, start, |d| {
        // Configstring slots give meaning to the following NUL-terminated value. Slot 0 holds
        // server info, 1 system info, 32 starts models and 544 starts players.
        let index = d.number("index", 16)? as u16;
        let text_start = d.input.decoded.bit;
        Ok((index, text_start, d.string("value", CONFIGSTRING_BYTES)?))
    })?;
    // MAX_GAMESTATE_CHARS counts the NUL byte of each configstring.
    *size += text.len() + 1;
    ensure!(
        *size <= 16000,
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
    Ok(())
}
