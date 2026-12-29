use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;

use super::super::processors::{Inspect, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(big)]
struct Incoming {
    // 0x00 and 0x02 are full lists. 0xFF and 0xDF update one skill. The latter member of each
    // pair includes a cap.
    update_type: u8,
    // Only the full form ends with a zero ID. See read_skills for the different ID bases.
    #[br(parse_with = read_skills, args(update_type))]
    skills: Vec<Skill>,
    // Only full lists consume a zero skill ID in read_skills.
    #[br(calc = (!is_delta(update_type)).then_some(0))]
    #[serde(skip_serializing_if = "Option::is_none")]
    terminator: Option<u16>,
}

#[derive(Serialize, FieldsMetadata)]
struct Skill {
    // One-based in a list and zero-based in a delta. Skill 0 is valid in a delta.
    id: u16,
    // Effective skill in tenths of a point. For example, 725 displays as 72.5.
    current: u16,
    // Unmodified skill in the same scale before equipment and other effects.
    base: u16,
    // Training direction. 0 allows gains, 1 permits losses, 2 freezes the skill.
    lock: u8,
    // Maximum trainable value in tenths. Present for 0x02 and 0xDF only.
    cap: Option<u16>,
}

fn is_delta(update_type: u8) -> bool {
    // Lists use one-based IDs with a zero terminator. Delta packets contain
    // one zero-based ID, so a zero ID there is a real skill.
    matches!(update_type, 0xDF | 0xFF)
}

#[binrw::parser(reader, endian)]
fn read_skills(update_type: u8) -> binrw::BinResult<Vec<Skill>> {
    let delta = is_delta(update_type);
    let capped = matches!(update_type, 0x02 | 0xDF);
    let mut skills = Vec::new();
    loop {
        let id = u16::read_options(reader, endian, ())?;
        if !delta && id == 0 {
            break;
        }
        skills.push(Skill {
            id,
            current: u16::read_options(reader, endian, ())?,
            base: u16::read_options(reader, endian, ())?,
            lock: u8::read_options(reader, endian, ())?,
            cap: if capped {
                Some(u16::read_options(reader, endian, ())?)
            } else {
                None
            },
        });
        if delta {
            break;
        }
    }
    Ok(skills)
}

pub(super) struct Handler;

impl Inspect for Handler {
    fn decode(&self, packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
        Incoming::unpack(packet).map(drop)
    }
}

#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        context: SharedContext,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let config = Config::shared(&*context.read().await)?.clone();
        self.decode(packet, &config)?;
        observe(packet, context, &config).await
    }
}
