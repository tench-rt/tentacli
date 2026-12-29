use anyhow::Result;
use serde_json::Value;
use std::sync::Arc;

use crate::plugins::games::openarena::decode::Decoder;
use crate::plugins::games::openarena::world::info;
use crate::plugins::games::openarena::{Phase, Session, pure};

#[derive(Default)]
pub(super) struct MessageState {
    // Map checksum seed read after the gamestate terminator. It stays absent on ordinary
    // updates.
    pub(super) feed: Option<u32>,
    // Reason carried by a reliable disconnect command, acted on after the datagram parses.
    pub(super) disconnect: Option<String>,
}

impl MessageState {
    pub(super) async fn prepare(
        self,
        session: &mut Session,
        data: &mut Value,
    ) -> Result<Option<String>> {
        if let Some(reason) = self.disconnect {
            return Ok(Some(format!("OpenArena disconnected: {reason}")));
        }
        let Some(game) = &mut session.game else {
            return Ok(None);
        };
        if info(game.player(game.client_id), "t").is_some_and(|team| team != "3") {
            return Ok(Some(
                "OpenArena server assigned a playing team instead of spectator".into(),
            ));
        }
        let Some(feed) = self.feed else {
            return Ok(None);
        };
        let state = game.clone();
        let config = session.config.clone();
        let assets =
            tokio::task::spawn_blocking(move || pure::load(&config.game, &state, feed)).await?;
        let (command, map_data) = match assets {
            Ok(assets) => assets,
            Err(error) => return Ok(Some(format!("OpenArena PK3: {error}"))),
        };
        Arc::make_mut(game).map_data = Arc::new(map_data);
        // The checksum feed follows the baselines. Only now can the first
        // packet use the same local map details as subsequent snapshots.
        game.annotate_map(data, session.snapshots.back().map(Arc::as_ref));
        if let Some(command) = command
            && session.phase != Phase::Replay
        {
            session.queue(command)?;
        }
        Ok(None)
    }
}

// A service has no independent length or byte alignment. Its handler
// consumes exactly one record and leaves the cursor on the next service.
// Session changes remain local until the whole datagram reaches SVC_EOF.
pub(super) struct Service<'a, 'wire> {
    // Service tag at the current position in the server bit stream.
    pub(super) opcode: u8,
    // Bit offset of the tag in the decompressed view, before any body fields.
    pub(super) start: usize,
    // Shared cursor. A service may finish in the middle of a byte.
    pub(super) decoder: &'a mut Decoder<'wire>,
    pub(super) session: &'a mut Session,
    pub(super) state: &'a mut MessageState,
    pub(super) data: &'a mut Value,
}

impl Service<'_, '_> {
    // Repeated commands have independent paths even when separated by other
    // service types. Each enclosing range begins at its own opcode bit.
    pub(super) fn append(
        self,
        field: &str,
        read: impl FnOnce(&mut Decoder, &mut Session, &mut MessageState) -> Result<Value>,
    ) -> Result<()> {
        let index = self.data[field].as_array().map_or(0, Vec::len);
        let key = format!("{field}/{index}");
        let record = self
            .decoder
            .field_from(&key, self.start, |d| read(d, self.session, self.state))?;
        match &mut self.data[field] {
            Value::Null => self.data[field] = Value::Array(vec![record]),
            Value::Array(records) => records.push(record),
            _ => anyhow::bail!("Invalid OpenArena record list {field}"),
        }
        Ok(())
    }
}
