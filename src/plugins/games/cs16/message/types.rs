use super::super::goldsrc::opcodes::Service;
use super::super::{
    Game,
    goldsrc::{state::State, stream::Stream},
};
use crate::client::prelude::*;
use anyhow::Result;
use serde_json::{Value, json};

// Private to one channel datagram. The outer context remains readable by
// Object Observer until all the enclosed commands have been consumed.
pub(in crate::plugins::games::cs16) struct Batch {
    pub input: Stream,
    pub engine: State,
    pub game: Game,
    pub value: Value,
}

// Only user messages have an explicit length. A failed engine service
// consumes the undecoded tail because guessing the next byte boundary
// can turn arbitrary payload bytes into game events.
pub(super) struct Command {
    pub code: u8,
    pub name: String,
    pub opcode: PacketOpcode,
    pub truncated: bool,
    start: usize,
    epoch: u32,
}

impl Command {
    pub fn bounded(&self) -> bool {
        matches!(self.opcode, PacketOpcode::Text(_))
    }
}

impl Batch {
    pub(super) fn begin(&mut self, index: usize, displayed: usize) -> Result<Option<Command>> {
        let input = &mut self.input;
        if input.remaining() == 0 {
            return Ok(None);
        }
        let code = input.take(8)? as u8;
        let mut truncated = false;
        let (name, opcode) = if let Some(reg) = self.engine.registered.get(&code) {
            // SV_SendUserReg uses 255 for a per-occurrence one-byte size.
            let size = match reg.size {
                255 if input.remaining() == 0 => {
                    truncated = true;
                    0
                }
                255 => input.take(8)? as usize,
                n => usize::from(n),
            };
            truncated |= size > input.remaining();
            input.end = input.end.min(input.bit + size * 8);
            (reg.name.clone(), PacketOpcode::Text(reg.name.clone()))
        } else {
            let name = Service::get_opcode_name(code)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("UNREGISTERED_{code}"));
            (name, code.into())
        };
        let start = input.bit / 8;
        input.skipped = start - displayed;
        input.prefix = format!("commands/{index}/{name}");
        Ok(Some(Command {
            code,
            name,
            opcode,
            truncated,
            start,
            epoch: self.engine.epoch,
        }))
    }

    pub(super) fn finish(
        &mut self,
        cmd: &Command,
        result: Result<()>,
        body: &mut Vec<u8>,
        outputs: &mut Vec<HandlerOutput>,
    ) -> Result<Value> {
        let input = &mut self.input;
        input.align();
        let mut value = std::mem::take(&mut self.value);
        if let Err(error) = result {
            let text = format!("{} at byte {}: {error}", cmd.name, cmd.start);
            outputs.push(HandlerOutput::Messages(vec![Message {
                msg_type: MsgType::Error,
                text: text.clone(),
            }]));
            input.rewind_command(cmd.start);
            value = json!({"decode_error":text});
            if matches!(
                cmd.code,
                Service::SVC_PACKETENTITIES | Service::SVC_DELTAPACKETENTITIES
            ) {
                self.engine.want_full = true;
            }
        }
        // Keep unknown messages and extension bytes after a known prefix.
        if value.is_null()
            || value.get("decode_error").is_some()
            || (cmd.bounded() && input.remaining() != 0)
        {
            value["raw"] = json!(input.raw("raw", input.remaining())?);
        }
        input.end = input.bytes.len() * 8;
        body.extend_from_slice(&input.bytes[cmd.start..input.bit / 8]);
        if self.engine.epoch != cmd.epoch {
            self.game = Game::default();
        }
        if matches!(
            cmd.code,
            Service::SVC_PACKETENTITIES | Service::SVC_DELTAPACKETENTITIES
        ) && value.get("decode_error").is_none()
        {
            self.game.match_hostages(&self.engine);
            self.game.relate_objectives(&self.engine, &mut value);
        }
        if cmd.code == Service::SVC_UPDATEUSERINFO
            && (value["left"] == true || value["reused"] == true)
            && let Some(slot) = value["player_id"].as_u64()
        {
            if let Some(team) = self
                .game
                .stats
                .get(&(slot as u16))
                .and_then(|p| p.team_id(&self.engine))
            {
                value["previous_team_object_id"] = json!(team);
                value["previous_team_kind"] = json!("Team");
            }
            self.game.clear_slot(slot as u16);
        }
        if let Some(slot) = value["player_id"]
            .as_u64()
            .or_else(|| value["entity_id"].as_u64())
            && (1..=2047).contains(&slot)
            && value.get("object_id").is_none()
        {
            self.engine.identify(slot as u16, &mut value);
            if value.get("name").is_none() {
                value["name"] = json!(self.engine.name(slot as u16));
            }
        }
        Ok(value)
    }
}
