//! GoldSrc protocol 48. Engine services use fixed byte opcodes, while
//! messages supplied by the game DLL are dispatched by their registered name.
pub mod bsp;
pub mod channel;
pub mod connection;
pub mod control;
pub mod delta;
pub mod effects;
pub mod entities;
pub mod network;
pub mod opcodes;
pub mod resources;
pub mod server;
pub mod state;
pub mod stream;
pub mod users;

mod idle;
mod munge;
