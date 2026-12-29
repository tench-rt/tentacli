use crate::client::prelude::FieldsMetadata;
use crate::plugins::games::cs16::goldsrc::stream::Text;
use crate::plugins::games::cs16::message::command_handler;
use binrw::BinRead;
use serde::Serialize;

// Server::ParseMoveVars transmits little-endian floats except footsteps.
// Distances are map units, speeds are units/s, gravity is units/s².
#[derive(BinRead, Serialize, FieldsMetadata)]
#[br(little)]
struct Incoming {
    gravity: f32,
    stop_speed: f32,
    max_speed: f32,
    spectator_max_speed: f32,
    accelerate: f32,
    air_accelerate: f32,
    water_accelerate: f32,
    friction: f32,
    edge_friction: f32,
    water_friction: f32,
    entity_gravity: f32,
    bounce: f32,
    step_size: f32,
    max_velocity: f32,
    sky_distance: f32,
    wave_height: f32,
    footsteps: u8,
    // Camera roll around the forward axis, followed by sky RGB and direction.
    roll_angle: f32,
    roll_speed: f32,
    sky_color: [f32; 3],
    sky_direction: [f32; 3],
    sky: Text,
}

command_handler!(Incoming);
