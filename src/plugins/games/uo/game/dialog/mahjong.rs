use anyhow::Result;
use async_trait::async_trait;

use super::super::processors::{Inspect, SharedLayout, observe};
use crate::client::SharedContext;
use crate::client::prelude::*;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::inspection::masks;
use crate::plugins::games::uo::protocol::{Fields, layout};

fn mahjong_tile(f: &mut Fields) -> Result<()> {
    layout!(
        f,
        // Tile identity on this table. value is the face shown on the tile, so several tiles
        // can have the same value.
        number: u8,
        value: u8,
        // Board positions arrive Y then X. level distinguishes tiles stacked at the same
        // position.
        y: i16,
        x: i16,
        level: u8,
        direction: u8,
        // 0x10 flips the tile. The preceding direction byte controls rotation.
        flags: mask(1, &[(0x10, "FLIPPED")])
    );
    Ok(())
}

fn mahjong(f: &mut Fields) -> Result<()> {
    layout!(f, serial: u32, reserved: u8);
    // The serial names the table. The command selects a full snapshot or a change to a seat,
    // tile, wall or rule.
    let command = f.u8("command")?;
    f.label(
        "command",
        match command {
            0x02 => "PLAYERS",
            0x03 => "TILE",
            0x04 => "TILES",
            0x05 => "STATE",
            0x06 => "EXIT_GAME",
            0x0A => "GIVE_POINTS",
            0x0B => "ROLL_DICE",
            0x0C => "BUILD_WALLS",
            0x0D => "RESET_SCORES",
            0x0F => "ASSIGN_DEALER",
            0x10 => "OPEN_SEAT",
            0x11 => "CHANGE_OPTION",
            0x15 => "MOVE_WALL",
            0x16 => "PUBLIC_HAND",
            0x17 => "MOVE_TILE",
            0x18 => "MOVE_DEALER",
            0x19 => "JOIN_GAME",
            0x1A => "RELIEVE",
            _ => "UNKNOWN",
        },
    );
    match command {
        0x02 => {
            layout!(f, flags: u8);
            let seats = f.count("seat_count", 1, "seats")?;
            f.list("seats", seats, |f| {
                layout!(
                    f,
                    serial: u32,
                    dealer: u8,
                    seat: u8,
                    score: i32,
                    reserved: reserved(3),
                    // Expose this hand to other players. The absent flag tracks seat
                    // occupancy separately.
                    public: boolean,
                    name: fixed(30),
                    absent: boolean
                );
                Ok(())
            })?;
        }
        0x03 => mahjong_tile(f)?,
        0x04 => {
            let count = f.count("tile_count", 2, "tiles")?;
            f.list("tiles", count, mahjong_tile)?;
        }
        0x05 => {
            layout!(
                f,
                reserved2: reserved(3),
                // Bit 0 shows scores. Bit 1 enables spectator vision.
                options: mask(1, masks::MAHJONG_OPTIONS),
                die1: u8,
                die2: u8,
                wind: u8,
                dealer_y: i16,
                dealer_x: i16,
                direction: u8,
                wall_y: i16,
                wall_x: i16
            )
        }
        0x06 | 0x0B..=0x0D | 0x19 | 0x1A => {}
        0x0A => layout!(f, seat: u8, points: i32),
        0x0F | 0x10 => layout!(f, seat: u8),
        0x11 => layout!(f, reserved2: reserved(3), options: mask(1, masks::MAHJONG_OPTIONS)),
        0x15 => layout!(f, y: i16, x: i16),
        0x16 => layout!(f, reserved2: reserved(3), public: boolean),
        0x17 => layout!(
            f,
            tile: u8,
            // A move gives both orientations and both positions. Keep the old Y/X/level
            // triple distinct from the destination triple.
            old_direction: u8,
            direction: u8,
            unknown: u8,
            flip: boolean,
            old_y: i16,
            old_x: i16,
            old_level: u8,
            y: i16,
            x: i16,
            level: u8
        ),
        0x18 => layout!(f, direction: u8, wind: u8, y: i16, x: i16),
        _ => f.tail("data")?,
    }
    Ok(())
}

pub(super) struct Handler;

impl SharedLayout for Handler {
    fn fields(&self, f: &mut Fields, _: u8, _: bool) -> anyhow::Result<()> {
        mahjong(f)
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
