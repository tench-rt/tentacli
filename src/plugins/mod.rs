//! Built-in plugins.
//!
//! This module contains first-party plugins shipped with Tentacli.
//!
//! - `wow` — World of Warcraft protocol implementations
//! - `uo` — Ultima Online Classic protocol (feature: `uo`)
//! - `openarena` — OpenArena spectator protocol (feature: `oa`)
//! - `core` — Core system plugin (request handling, echo dispatch, shutdown wiring)
//! - `tui` — Terminal UI frontend (feature: `tui`)
//! - `dbg_ui` — Debug UI frontend (feature: `dbg-ui`)
//! - `recording` — Live capture and session snapshots.
//! - `replay` — Offline packet replay plugin.
//!   Replays .ten sessions or TrinityCore/MaNGOS-style `World.log` files
//!   through the normal processing pipeline.
//! - `websocket` — Broadcasts TUI-visible output to WebSocket clients.

pub mod core;
#[cfg(feature = "dbg-ui")]
pub mod dbg_ui;
#[cfg(feature = "oa")]
pub mod openarena;
#[cfg(feature = "recording")]
pub mod recording;
#[cfg(feature = "replay")]
pub mod replay;
#[cfg(any(feature = "recording", feature = "replay"))]
pub mod session;
#[cfg(feature = "tui")]
pub mod tui;
#[cfg(feature = "uo")]
pub mod uo;
#[cfg(feature = "websocket")]
pub mod websocket;
pub mod wow;
