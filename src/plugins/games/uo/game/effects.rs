use crate::client::Packet;
use crate::plugins::games::uo::config::Config;
use crate::plugins::games::uo::opcodes::Opcode;
use crate::plugins::games::uo::protocol::{self, Fields, layout};

use super::processors::Decode;

pub(super) fn handler(opcode: u8) -> Option<Decode> {
    Some(Decode(match opcode {
        Opcode::ANIMATION => animation,
        Opcode::EFFECT | Opcode::HUED_EFFECT | Opcode::PARTICLE_EFFECT => {
            |packet, _| protocol::read(packet, effect)
        }
        Opcode::CONTROL_ANIMATION
        | Opcode::EXPLOSION
        | Opcode::NEW_CONTEXT_EFFECT
        | Opcode::UPDATE_CONTEXT_EFFECT => protocol::inspect,
        _ => return None,
    }))
}

fn animation(packet: &mut Packet, _: &Config) -> anyhow::Result<()> {
    protocol::read(packet, |f, _| {
        layout!(
            f,
            serial: u32,
            action: u16,
            frames: u16,
            repeats: u16,
            reverse: boolean,
            repeat: boolean
        );
        // ClassicUO adds (steps + 1) base intervals to the initial 80 ms.
        let steps = u32::from(f.u8("frame_delay_steps")?);
        f.derived_from(
            "classicuo_frame_interval_ms",
            "frame_delay_steps",
            (steps + 2) * 80,
        );
        Ok(())
    })
}

fn effect(f: &mut Fields, opcode: u8) -> anyhow::Result<()> {
    layout!(
        f,
        kind: u8,
        source: serial,
        target: serial,
        graphic: u16,
        source_x: u16,
        source_y: u16,
        source_z: i8,
        target_x: u16,
        target_y: u16,
        target_z: i8,
        speed: u8,
        duration_ticks: u8,
        reserved: u16,
        fixed_direction: boolean,
        explode: boolean
    );
    if opcode != Opcode::EFFECT {
        layout!(f, hue: u32, render_mode: u32);
    }
    if opcode == Opcode::PARTICLE_EFFECT {
        layout!(
            f,
            effect: u16,
            explosion: u16,
            explosion_sound: u16,
            serial: u32,
            layer: u8,
            unknown: u16
        );
    }
    Ok(())
}
