use async_trait::async_trait;
use binrw::BinRead;
use serde::Serialize;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::client::prelude::*;
use crate::enum_field;

#[derive(Packet, BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    message_type: MessageType,
    language: u32,
    sender_guid: u64,
    skip: u32,
    // NPC speech includes the sender's name before the target GUID. String
    // lengths are byte counts including the terminating NUL, even for UTF-8.
    #[br(if(message_type.has_sender_name()))]
    #[serde(skip_serializing_if = "Option::is_none")]
    sender_name_length: Option<u32>,
    #[br(if(sender_name_length.is_some()))]
    #[serde(skip_serializing_if = "Option::is_none")]
    sender_name: Option<NullTerminated<String>>,
    #[br(if(message_type == MessageType::Channel))]
    #[serde(skip_serializing_if = "Option::is_none")]
    channel_name: Option<NullTerminated<String>>,
    target_guid: u64,
    #[br(if(message_type.has_target_name(target_guid)))]
    #[serde(skip_serializing_if = "Option::is_none")]
    target_name_length: Option<u32>,
    #[br(if(target_name_length.is_some()))]
    #[serde(skip_serializing_if = "Option::is_none")]
    target_name: Option<NullTerminated<String>>,
    message_length: u32,
    message: NullTerminated<String>,
    chat_tag: u8,
    #[br(if(matches!(message_type, MessageType::Achievement | MessageType::GuildAchievement)))]
    #[serde(skip_serializing_if = "Option::is_none")]
    achievement_id: Option<u32>,
}

pub struct Handler;
#[async_trait]
impl PacketHandler for Handler {
    async fn handle(
        &mut self,
        packet: &mut Packet,
        _: Arc<RwLock<CtxMap>>,
    ) -> anyhow::Result<Vec<HandlerOutput>> {
        let _ = Incoming::unpack(packet)?;
        Ok(vec![])
    }
}

enum_field! {
    pub enum MessageType: u8 {
        System            = 0x00,
        Say               = 0x01,
        Party             = 0x02,
        Raid              = 0x03,
        Guild             = 0x04,
        Officer           = 0x05,
        Yell              = 0x06,
        Whisper           = 0x07,
        WhisperForeign    = 0x08,
        WhisperInform     = 0x09,
        Emote             = 0x0A,
        TextEmote         = 0x0B,
        MonsterSay        = 0x0C,
        MonsterParty      = 0x0D,
        MonsterYell       = 0x0E,
        MonsterWhisper    = 0x0F,
        MonsterEmote      = 0x10,
        Channel           = 0x11,
        ChannelJoin       = 0x12,
        ChannelLeave      = 0x13,
        ChannelList       = 0x14,
        ChannelNotice     = 0x15,
        ChannelNoticeUser = 0x16,
        Afk               = 0x17,
        Dnd               = 0x18,
        Ignored           = 0x19,
        Skill             = 0x1A,
        Loot              = 0x1B,
        Money             = 0x1C,
        Opening           = 0x1D,
        BgSystemNeutral   = 0x24,
        BgSystemAlliance  = 0x25,
        BgSystemHorde     = 0x26,
        RaidLeader        = 0x27,
        RaidWarning       = 0x28,
        RaidBossEmote     = 0x29,
        RaidBossWhisper   = 0x2A,
        Battleground      = 0x2C,
        BattlegroundLeader = 0x2D,
        BattleNet         = 0x2F,
        Achievement       = 0x30,
        GuildAchievement  = 0x31,
        PartyLeader       = 0x33,
    }
}

impl MessageType {
    fn has_sender_name(self) -> bool {
        matches!(
            self,
            Self::MonsterSay
                | Self::MonsterParty
                | Self::MonsterYell
                | Self::MonsterWhisper
                | Self::MonsterEmote
                | Self::RaidBossEmote
                | Self::RaidBossWhisper
                | Self::WhisperForeign
                | Self::BattleNet
        )
    }

    fn has_target_name(self, guid: u64) -> bool {
        // BuildChatPacket omits player names and usually pet names as well.
        // CMaNGOS uses high GUID 0x000 for players and 0xF14 for pets.
        match guid >> 52 {
            0x000 | 0x070 => false,
            _ if matches!(
                self,
                Self::BgSystemNeutral | Self::BgSystemAlliance | Self::BgSystemHorde
            ) =>
            {
                true
            }
            0xF14 | 0xF54 => false,
            _ => self.has_sender_name() && self != Self::WhisperForeign,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn string(body: &mut Vec<u8>, value: &str) {
        body.extend((value.len() as u32 + 1).to_le_bytes());
        body.extend(value.as_bytes());
        body.push(0);
    }

    #[test]
    fn chat_named_senders_and_targets_keep_their_own_byte_ranges() -> anyhow::Result<()> {
        for (target, named) in [
            (0u64, false),
            (42, false),
            (0xF140_0000_0000_0042, false),
            (0xF130_0000_0000_0042, true),
        ] {
            let mut body = vec![0x0C]; // MONSTER_SAY
            body.extend([0; 4]);
            body.extend(0xF130_0000_0000_0012u64.to_le_bytes());
            body.extend([0; 4]);
            string(&mut body, "Страж");
            let target_start = body.len() * 8;
            body.extend(target.to_le_bytes());
            if named {
                string(&mut body, "Scout");
            }
            let message_start = (body.len() + 4) * 8;
            string(&mut body, "Привет");
            body.push(0);
            let mut packet = Packet::default();
            packet.set_body(body);
            let data = Incoming::unpack(&mut packet)?;
            assert_eq!(data.sender_name.unwrap().as_ref(), "Страж");
            assert_eq!(data.target_guid, target);
            assert_eq!(data.target_name.is_some(), named);
            assert_eq!(data.message.as_ref(), "Привет");
            assert_eq!(
                packet.field_bits("target_guid"),
                Some(target_start..target_start + 64)
            );
            assert_eq!(
                packet.field_bits("message"),
                Some(message_start..message_start + 13 * 8)
            );
            assert!(packet.field_bits("channel_name").is_none());
        }
        Ok(())
    }

    #[test]
    fn chat_achievements_keep_the_id_after_the_tag() -> anyhow::Result<()> {
        let mut body = vec![0x30];
        body.extend([0; 16]);
        body.extend(42u64.to_le_bytes());
        string(&mut body, "Done");
        body.push(0);
        body.extend(1234u32.to_le_bytes());
        let mut packet = Packet::default();
        packet.set_body(body);
        let data = Incoming::unpack(&mut packet)?;
        assert_eq!(data.achievement_id, Some(1234));
        assert_eq!(packet.field_bits("target_guid"), Some(136..200));
        assert_eq!(packet.field_bits("achievement_id"), Some(280..312));
        Ok(())
    }
}
