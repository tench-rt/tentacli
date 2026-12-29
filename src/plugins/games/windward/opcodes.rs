use super::super::opcodes::opcodes;

// TNet.Packet from the original Windward Steam client, build 1897873.
// Requests and responses share the same one-byte namespace in protocol 12.
opcodes! {
    pub struct Opcode(u8) {
        pub const EMPTY: u8 = 0;
        pub const ERROR: u8 = 1;
        pub const DISCONNECT: u8 = 2;
        pub const REQUEST_ID: u8 = 3;
        pub const REQUEST_PING: u8 = 4;
        pub const REQUEST_SET_UDP: u8 = 5;
        pub const REQUEST_JOIN_CHANNEL: u8 = 6;
        pub const REQUEST_LEAVE_CHANNEL: u8 = 7;
        pub const REQUEST_CLOSE_CHANNEL: u8 = 8;
        pub const REQUEST_SET_PLAYER_LIMIT: u8 = 9;
        pub const REQUEST_LOAD_LEVEL: u8 = 10;
        pub const REQUEST_SET_NAME: u8 = 11;
        pub const REQUEST_SET_HOST: u8 = 12;
        pub const REQUEST_REMOVE_RFC: u8 = 13;
        pub const REQUEST_CREATE: u8 = 14;
        pub const REQUEST_DESTROY: u8 = 15;
        pub const REQUEST_SAVE_FILE: u8 = 16;
        pub const REQUEST_LOAD_FILE: u8 = 17;
        pub const REQUEST_DELETE_FILE: u8 = 18;
        pub const REQUEST_NO_DELAY: u8 = 19;
        pub const REQUEST_SET_CHANNEL_DATA: u8 = 20;
        pub const REQUEST_CHANNEL_LIST: u8 = 21;
        pub const RESPONSE_ID: u8 = 22;
        pub const RESPONSE_PING: u8 = 23;
        pub const RESPONSE_SET_UDP: u8 = 24;
        pub const RESPONSE_PLAYER_LEFT: u8 = 25;
        pub const RESPONSE_PLAYER_JOINED: u8 = 26;
        pub const RESPONSE_JOINING_CHANNEL: u8 = 27;
        pub const RESPONSE_JOIN_CHANNEL: u8 = 28;
        pub const RESPONSE_LEAVE_CHANNEL: u8 = 29;
        pub const RESPONSE_RENAME_PLAYER: u8 = 30;
        pub const RESPONSE_SET_HOST: u8 = 31;
        pub const RESPONSE_LOAD_LEVEL: u8 = 32;
        pub const RESPONSE_CREATE: u8 = 33;
        pub const RESPONSE_DESTROY: u8 = 34;
        pub const RESPONSE_LOAD_FILE: u8 = 35;
        pub const RESPONSE_SET_CHANNEL_DATA: u8 = 36;
        pub const RESPONSE_CHANNEL_LIST: u8 = 37;
        pub const FORWARD_TO_ALL: u8 = 38;
        pub const FORWARD_TO_ALL_SAVED: u8 = 39;
        pub const FORWARD_TO_OTHERS: u8 = 40;
        pub const FORWARD_TO_OTHERS_SAVED: u8 = 41;
        pub const FORWARD_TO_HOST: u8 = 42;
        pub const FORWARD_TO_PLAYER: u8 = 43;
        pub const FORWARD_TO_PLAYER_SAVED: u8 = 44;
        pub const REQUEST_ADD_SERVER: u8 = 45;
        pub const REQUEST_REMOVE_SERVER: u8 = 46;
        pub const REQUEST_SERVER_LIST: u8 = 47;
        pub const RESPONSE_SERVER_LIST: u8 = 48;
        pub const REQUEST_SET_TIMEOUT: u8 = 49;
        pub const BROADCAST: u8 = 50;
        pub const REQUEST_ACTIVATE_UDP: u8 = 51;
        pub const SYNC_PLAYER_DATA: u8 = 52;
        pub const FORWARD_BY_NAME: u8 = 53;
        pub const FORWARD_TARGET_NOT_FOUND: u8 = 54;
        pub const SERVER_LOG: u8 = 55;
        pub const REQUEST_DELETE_CHANNEL: u8 = 56;
        pub const REQUEST_VERIFY_ADMIN: u8 = 57;
        pub const REQUEST_CREATE_ADMIN: u8 = 58;
        pub const REQUEST_REMOVE_ADMIN: u8 = 59;
        pub const REQUEST_KICK: u8 = 60;
        pub const REQUEST_BAN: u8 = 61;
        pub const REQUEST_SET_ALIAS: u8 = 62;
        pub const REQUEST_UNBAN: u8 = 63;
        pub const REQUEST_LOG_PLAYERS: u8 = 64;
        pub const REQUEST_SET_BAN_LIST: u8 = 65;
        pub const RESPONSE_RELOAD_SERVER_CONFIG: u8 = 66;
        pub const REQUEST_SET_SERVER_OPTION: u8 = 67;
        pub const RESPONSE_SET_SERVER_OPTION: u8 = 68;
        pub const REQUEST_RELOAD_SERVER_CONFIG: u8 = 69;
        pub const BROADCAST_ADMIN: u8 = 70;
        pub const RESPONSE_VERIFY_ADMIN: u8 = 71;
        pub const REQUEST_GET_FILE_LIST: u8 = 72;
        pub const RESPONSE_GET_FILE_LIST: u8 = 73;
        pub const REQUEST_LOCK_CHANNEL: u8 = 74;
        pub const RESPONSE_LOCK_CHANNEL: u8 = 75;
        pub const PLAYER_CONNECTED: u8 = 76;
        pub const PLAYER_DISCONNECTED: u8 = 77;
        pub const REQUEST_HTTP_GET: u8 = 78;
        pub const USER_PACKET: u8 = 128;
    }
}

// Windward's [RCC] creation functions and [RFC] instance calls have
// overlapping IDs. Widen RCC to U16 only for local processor dispatch.
// Both selectors occupy one byte on the wire, and TNet stays the packet ID.
opcodes! {
    pub struct Create(u16) {
        /// Instantiate a prefab with its default transform
        pub const PREFAB: u16 = 0;
        /// Instantiate a prefab at a world transform
        pub const PLACED_PREFAB: u16 = 1;
        /// Instantiate a prefab with initial velocity
        pub const MOVING_PREFAB: u16 = 2;
        /// Spawn an NPC ship with default combat multipliers
        pub const NPC_SHIP_LEGACY: u16 = 9;
        /// Create a town without a founder field
        pub const TOWN_LEGACY: u16 = 10;
        /// Create a town with its founder and resources
        pub const TOWN: u16 = 11;
        /// Spawn a ship with its owner's faction
        pub const PLAYER_SHIP_LEGACY: u16 = 12;
        /// Create a targeted world effect
        pub const PROJECTILE_EFFECT: u16 = 13;
        /// Place a building or construction site
        pub const BUILDING: u16 = 14;
        /// Clear terrain around a position
        pub const CLEAR_SAND: u16 = 17;
        /// Spawn the ship belonging to a TNet player
        pub const PLAYER_SHIP: u16 = 22;
        /// Spawn a named non-player ship
        pub const NPC_SHIP: u16 = 29;
        /// Create an effect attached to a unit
        pub const UNIT_EFFECT: u16 = 38;
    }
}

opcodes! {
    pub struct Call(u8) {
        /// Update the position and rotation of a physics body
        pub const RIGID_BODY: u8 = 1;
        /// Update vehicle axes and brake state
        pub const STEERING: u8 = 10;
        /// Turn a weapon toward its target direction
        pub const AIM: u8 = 12;
        /// Synchronize a ship on the water plane
        pub const SHIP_MOVE: u8 = 16;
        /// Synchronize both unit health fractions
        pub const HEALTH: u8 = 17;
        /// Synchronize a land-capable ship's full rotation
        pub const LAND_MOVE: u8 = 18;
        /// Fire a projectile from a muzzle
        pub const FIRE: u8 = 20;
        /// Request a signed change to unit health
        pub const ADJUST_HP: u8 = 21;
        /// Apply a temporary unit effect
        pub const BUFF: u8 = 22;
        /// Synchronize active unit effects
        pub const BUFFS: u8 = 23;
        /// Synchronize an airship including altitude
        pub const AIR_MOVE: u8 = 26;
        /// Fire the named projectile from a muzzle
        pub const FIRE_PREFAB: u8 = 40;
        /// Synchronize a vehicle's transform and velocities
        pub const VEHICLE_MOVE: u8 = 111;
    }
}

// A zero RFC selector is followed by the case-sensitive .NET method name.
opcodes! {
    pub struct Method(&str) {
        /// Receive the saved world map
        pub const MAP: &'static str = "OnSync";
        /// Load the region and starting challenge level of this zone
        pub const REGION: &'static str = "SetZD";
        /// Receive world generation and gameplay options
        pub const OPTIONS: &'static str = "OnOptions";
        /// Update world generation lock
        pub const MAP_LOCK: &'static str = "OnLock";
        /// Broadcast the population and faction totals of a zone
        pub const ZONE_DATA: &'static str = "OnZD";
        /// Update wind angle and strength
        pub const WIND: &'static str = "OnWind";
        /// Set the zone challenge level
        pub const LEVEL: &'static str = "SetCL";
        /// Set procedural terrain seeds
        pub const NOISE: &'static str = "SetNoise";
        /// Set the zone reward multiplier
        pub const REWARD: &'static str = "SetReward";
        /// Finish procedural zone initialization
        pub const READY: &'static str = "SetReady";
        /// Set the start of the game clock
        pub const START_TIME: &'static str = "SetStartTime";
        /// Set raid start and end times
        pub const RAID: &'static str = "SetRaidTime";
        /// Set war status and deadline
        pub const WAR: &'static str = "OnWar";
        /// Start a faction war in a zone
        pub const WAR_START: &'static str = "StartWar";
        /// Announce the winning faction in a zone
        pub const WAR_END: &'static str = "EndWar";
        /// Update faction war status
        pub const WAR_STATE: &'static str = "SetWar";
        /// Change the faction controlling a unit
        pub const FACTION: &'static str = "OnFaction";
        /// Rename a unit or town
        pub const RENAME: &'static str = "SetName";
        /// Update a unit's discovery state
        pub const DISCOVERY: &'static str = "SetDisc";
        /// Update a unit's kill count
        pub const KILLS: &'static str = "OnKillCount";
        /// Announce the victor and victim
        pub const KILL: &'static str = "OnKillMsg";
        /// Select or clear a repair target
        pub const REPAIR: &'static str = "OnSetRepair";
        /// Refresh town size, production, demand and market
        pub const TOWN: &'static str = "OnSyncTown3";
        /// Refresh legacy town inventory and reset time
        pub const TOWN_V2: &'static str = "OnSyncTown2";
        /// Refresh legacy town inventory
        pub const TOWN_V1: &'static str = "OnSyncTown";
        /// Update remaining town tasks
        pub const TOWN_PROGRESS: &'static str = "SetQR";
        /// Report the previous and capturing factions
        pub const CAPTURE: &'static str = "CaptureMsg2";
        /// Report the previous faction
        pub const CAPTURE_LEGACY: &'static str = "CaptureMsg";
        /// Update capture progress by faction
        pub const CONTROL: &'static str = "OnCaptureTick";
        /// Synchronize the ship animation clocks
        pub const SHIP_TIME: &'static str = "SetTO";
        /// Set vehicle transform and active state
        pub const STATE: &'static str = "SetState";
        /// Update player away status
        pub const AFK: &'static str = "SetAFK";
        /// Announce whether the player needs a spawn point
        pub const READY_TO_RESPAWN: &'static str = "ReadyToRespawn";
        /// Receive a spawn point from the zone host
        pub const RESPAWN: &'static str = "Respawn";
        /// Replace saved data on a zone or unit
        pub const OBJECT_DATA: &'static str = "OnSetData";
        /// Synchronize player data for the current region
        pub const REGIONAL_DATA: &'static str = "OnSetR2";
        /// Refresh the player's combat and capture totals
        pub const SUMMARY: &'static str = "OnSS";
        /// Set the player's initial faction
        pub const START_FACTION: &'static str = "SetStartingFaction";
        /// Deliver zone chat
        pub const LOCAL: &'static str = "OnMsg";
        /// Deliver zone chat
        pub const LOCAL_ALT: &'static str = "OnMsg2";
        /// Deliver global chat
        pub const GLOBAL: &'static str = "OnGbl";
        /// Deliver global chat
        pub const GLOBAL_ALT: &'static str = "OnGbl2";
        /// Deliver a private message
        pub const WHISPER: &'static str = "OnPM";
        /// Deliver a faction or zone notification
        pub const NOTICE: &'static str = "OnNoti";
    }
}

use crate::client::prelude::PacketOpcode;

pub(super) fn describe(selector: &PacketOpcode) -> Option<(&'static str, &'static str)> {
    match selector {
        PacketOpcode::U16(id) => Some((Create::get_opcode_name(*id)?, Create::meaning(*id)?)),
        PacketOpcode::U8(id) => Some((Call::get_opcode_name(*id)?, Call::meaning(*id)?)),
        PacketOpcode::Text(name) => Some((Method::get_opcode_name(name)?, Method::meaning(name)?)),
        _ => None,
    }
}
