use async_trait::async_trait;
use binrw::BinWrite;
use serde::Serialize;

use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::terraria::fields::Text;
use crate::plugins::games::terraria::opcodes::Opcode;

#[derive(Packet, BinWrite, Serialize, FieldsMetadata)]
#[name(HELLO)]
#[opcode(U8(Opcode::HELLO))]
#[bw(little)]
pub(crate) struct Hello {
    // MessageBuffer.GetData compares "Terraria" + Main.curRelease, not
    // the dotted product version or the Steam build number.
    version: Text,
}

impl Default for Hello {
    fn default() -> Self {
        Self {
            version: Text("Terraria329".into()),
        }
    }
}

#[async_trait]
impl OutputBuilder for Hello {
    async fn build(&mut self, _: SharedContext) -> anyhow::Result<Vec<HandlerOutput>> {
        Ok(vec![HandlerOutput::Packets(vec![self.pack()?])])
    }
}
