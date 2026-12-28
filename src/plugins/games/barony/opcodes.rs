//! Four-byte Direct-IP tags in Barony v5.0.2. The game and lobby have
//! separate client/server dispatch tables in net.cpp and ui/MainMenu.cpp.
//! A tag can have different layouts and meanings in the two directions.

use super::super::opcodes::opcodes;
use crate::client::PacketType;

opcodes! {
    pub struct Opcode(&str) {
        // Delivery and lobby tags handled directly in at least one direction.
        /// Deliver a packet reliably using a sequence number
        pub const SAFE: &'static str = "SAFE";
        /// Acknowledge a reliable packet by sequence number
        pub const GOTP: &'static str = "GOTP";
        /// Accept a lobby join or report a rejection
        pub const HELO: &'static str = "HELO";
        /// Announce a new lobby player
        pub const JOIN: &'static str = "JOIN";
        /// Advertise a LAN lobby
        pub const SCAN: &'static str = "SCAN";

        // Bidirectional messages
        /// Close the assistance shrine
        pub const ASCL: &'static str = "ASCL";
        /// Change class or race at an assistance shrine
        pub const ASSC: &'static str = "ASSC";
        /// Update the blessing or curse on equipped gear
        pub const BEAT: &'static str = "BEAT";
        /// Relay a player callout
        pub const CALL: &'static str = "CALL";
        /// Close the cauldron
        pub const CAUC: &'static str = "CAUC";
        /// Close a chest
        pub const CCLS: &'static str = "CCLS";
        /// Add an item to the open chest view
        pub const CITM: &'static str = "CITM";
        /// Receive a compendium update
        pub const CMPD: &'static str = "CMPD";
        /// Receive a lobby chat message
        pub const CMSG: &'static str = "CMSG";
        /// Receive part of a custom game scenario
        pub const CSCN: &'static str = "CSCN";
        /// Disconnect a player from the session
        pub const DISC: &'static str = "DISC";
        /// Unequip and remove an item
        pub const DROP: &'static str = "DROP";
        /// Update the gremlin's breakable object counter
        pub const GBRK: &'static str = "GBRK";
        /// Change a ghost's sneak state
        pub const GHOD: &'static str = "GHOD";
        /// Correct the ghost's position
        pub const GMOV: &'static str = "GMOV";
        /// Synchronize player gameplay preferences
        pub const GPPR: &'static str = "GPPR";
        /// Report details of an item on the ground
        pub const ITMU: &'static str = "ITMU";
        /// Keep the connection alive
        pub const KPAL: &'static str = "KPAL";
        /// Consume a key after unlocking a wall lock
        pub const LKEY: &'static str = "LKEY";
        /// Close the mailbox
        pub const MBXC: &'static str = "MBXC";
        /// Receive chat or a system message
        pub const MSGS: &'static str = "MSGS";
        /// Synchronize spell overcharge
        pub const OVRC: &'static str = "OVRC";
        /// Pause the game
        pub const PAUS: &'static str = "PAUS";
        /// Reply to a manual ping
        pub const PING: &'static str = "PING";
        /// Update a lobby character
        pub const PLYR: &'static str = "PLYR";
        /// Place a ping on the minimap
        pub const PMAP: &'static str = "PMAP";
        /// Correct the player's position
        pub const PMOV: &'static str = "PMOV";
        /// Reply to an automatic latency probe
        pub const PNGR: &'static str = "PNGR";
        /// Send an automatic latency probe
        pub const PNGU: &'static str = "PNGU";
        /// Change a player's ready state
        pub const REDY: &'static str = "REDY";
        /// Synchronize a spellcasting animation
        pub const SANM: &'static str = "SANM";
        /// Raise or lower a shield
        pub const SHLD: &'static str = "SHLD";
        /// Close a shop
        pub const SHPC: &'static str = "SHPC";
        /// Start or stop sneaking
        pub const SNEK: &'static str = "SNEK";
        /// Update server rules
        pub const SVFL: &'static str = "SVFL";
        /// Stop channeling a spell
        pub const UNCH: &'static str = "UNCH";
        /// Resume the game
        pub const UNPS: &'static str = "UNPS";
        /// Transmit voice chat audio
        pub const VOIP: &'static str = "VOIP";
        /// Close the workbench
        pub const WRKC: &'static str = "WRKC";

        // Host to client
        /// Create a light source
        pub const ALIT: &'static str = "ALIT";
        /// Update the condition of equipped armor
        pub const ARMR: &'static str = "ARMR";
        /// Learn a spell
        pub const ASPL: &'static str = "ASPL";
        /// Open an assistance shrine
        pub const ASSO: &'static str = "ASSO";
        /// Update a player's assistance points
        pub const ASSU: &'static str = "ASSU";
        /// Pull an item toward an entity
        pub const ATTI: &'static str = "ATTI";
        /// Update player attributes, level, HP and MP
        pub const ATTR: &'static str = "ATTR";
        /// Spawn an impact flash
        pub const BANG: &'static str = "BANG";
        /// Announce a boss death
        pub const BDTH: &'static str = "BDTH";
        /// Assign entity IDs to body parts
        pub const BDYI: &'static str = "BDYI";
        /// Release an item or gold from a bell
        pub const BELI: &'static str = "BELI";
        /// Bless one piece of equipment
        pub const BLE1: &'static str = "BLE1";
        /// Bless equipped gear
        pub const BLES: &'static str = "BLES";
        /// Update whether a player wears a bounty hat
        pub const BNTH: &'static str = "BNTH";
        /// Set a player's bounty targets
        pub const BNTY: &'static str = "BNTY";
        /// Release an item or gold from a broken object
        pub const BREK: &'static str = "BREK";
        /// Trigger controller vibration
        pub const BRRR: &'static str = "BRRR";
        /// Display a speech bubble over an entity
        pub const BUBL: &'static str = "BUBL";
        /// Open the cauldron
        pub const CAUO: &'static str = "CAUO";
        /// Start channeling a spell
        pub const CHAN: &'static str = "CHAN";
        /// Update progress toward a challenge
        pub const CHCT: &'static str = "CHCT";
        /// Open a chest
        pub const CHST: &'static str = "CHST";
        /// Reveal a compendium entry
        pub const CMPU: &'static str = "CMPU";
        /// Apply a command spell
        pub const COMD: &'static str = "COMD";
        /// Update a run conduct or challenge
        pub const COND: &'static str = "COND";
        /// Open the remove curse screen
        pub const CRCU: &'static str = "CRCU";
        /// Set the custom game seed
        pub const CSEE: &'static str = "CSEE";
        /// Activate the Daedalus shrine pointing to the floor exit
        pub const DAED: &'static str = "DAED";
        /// Show where damage came from
        pub const DAMI: &'static str = "DAMI";
        /// Apply dash momentum
        pub const DASH: &'static str = "DASH";
        /// Submit the final score
        pub const DEND: &'static str = "DEND";
        /// Display damage, healing or a miss
        pub const DMGG: &'static str = "DMGG";
        /// Delete a multiplayer save
        pub const DSAV: &'static str = "DSAV";
        /// Update active effects on an entity
        pub const EFFE: &'static str = "EFFE";
        /// Update a floating-point entity skill
        pub const ENFS: &'static str = "ENFS";
        /// Update the target health bar
        pub const ENHP: &'static str = "ENHP";
        /// Change an entity stat flag
        pub const ENSF: &'static str = "ENSF";
        /// Update ensemble music for players
        pub const ENSM: &'static str = "ENSM";
        /// Change an entity sprite
        pub const ENTA: &'static str = "ENTA";
        /// Update a body part's sprite and flags
        pub const ENTB: &'static str = "ENTB";
        /// Remove an entity
        pub const ENTD: &'static str = "ENTD";
        /// Set or clear an entity flag
        pub const ENTF: &'static str = "ENTF";
        /// Update an integer entity skill
        pub const ENTS: &'static str = "ENTS";
        /// Update an entity's appearance, position and motion
        pub const ENTU: &'static str = "ENTU";
        /// Spawn an explosion
        pub const EXPL: &'static str = "EXPL";
        /// Spawn an explosion with a custom sprite
        pub const EXPS: &'static str = "EXPS";
        /// Spawn a moving focus fragment
        pub const FOCI: &'static str = "FOCI";
        /// Open the item selection screen for a spell
        pub const FXSP: &'static str = "FXSP";
        /// Play a ghost bounce effect
        pub const GHFS: &'static str = "GHFS";
        /// Move an item touched by a ghost
        pub const GHOI: &'static str = "GHOI";
        /// Set the player's gold balance
        pub const GOLD: &'static str = "GOLD";
        /// Update game settings
        pub const GOPT: &'static str = "GOPT";
        /// Request a player's gameplay preferences
        pub const GPPU: &'static str = "GPPU";
        /// Update a gameplay statistic
        pub const GPST: &'static str = "GPST";
        /// Update the player's hunger
        pub const HNGR: &'static str = "HNGR";
        /// Open the item identification screen
        pub const IDEN: &'static str = "IDEN";
        /// Receive an inventory item
        pub const ITEM: &'static str = "ITEM";
        /// Pick up an item for equipment
        pub const ITEQ: &'static str = "ITEQ";
        /// Remove a player from the session
        pub const KICK: &'static str = "KICK";
        /// Apply a directional knockback
        pub const KINE: &'static str = "KINE";
        /// Remove a follower
        pub const LDEL: &'static str = "LDEL";
        /// Add a follower
        pub const LEAD: &'static str = "LEAD";
        /// Scatter leaves
        pub const LEAF: &'static str = "LEAF";
        /// Lock or unlock a lobby slot
        pub const LOCK: &'static str = "LOCK";
        /// Change dungeon level
        pub const LVLC: &'static str = "LVLC";
        /// Update level-up icon timers
        pub const LVLI: &'static str = "LVLI";
        /// Reload the current dungeon level
        pub const LVLR: &'static str = "LVLR";
        /// Spawn magical bell particles
        pub const MAGB: &'static str = "MAGB";
        /// Spawn magic particles
        pub const MAGE: &'static str = "MAGE";
        /// Update a map tile and its flags
        pub const MAPT: &'static str = "MAPT";
        /// Open the mailbox
        pub const MBXO: &'static str = "MBXO";
        /// Reveal food on the map
        pub const MFOD: &'static str = "MFOD";
        /// Start a mid-game cutscene
        pub const MIDG: &'static str = "MIDG";
        /// Record a kill by monster type
        pub const MKIL: &'static str = "MKIL";
        /// Reveal the level map
        pub const MMAP: &'static str = "MMAP";
        /// Set whether mods disable achievements
        pub const MODS: &'static str = "MODS";
        /// Switch combat music on or off
        pub const MUSM: &'static str = "MUSM";
        /// Flash the low mana warning
        pub const NOMP: &'static str = "NOMP";
        /// Update follower stats after a level change
        pub const NPCI: &'static str = "NPCI";
        /// Update follower health
        pub const NPCU: &'static str = "NPCU";
        /// Project the player's spirit
        pub const PROJ: &'static str = "PROJ";
        /// Spawn a puff of particles
        pub const PUFF: &'static str = "PUFF";
        /// Restart the game in the current lobby
        pub const RSTR: &'static str = "RSTR";
        /// Unlock a Steam achievement
        pub const SACH: &'static str = "SACH";
        /// Change a character class through a script
        pub const SCRC: &'static str = "SCRC";
        /// Update player attributes through a script
        pub const SCRU: &'static str = "SCRU";
        /// Update character sex
        pub const SEXU: &'static str = "SEXU";
        /// Shake the screen
        pub const SHAK: &'static str = "SHAK";
        /// Open a shop
        pub const SHOP: &'static str = "SHOP";
        /// Update shopkeeper hostility toward a player
        pub const SHPH: &'static str = "SHPH";
        /// Add an item to the shop inventory
        pub const SHPI: &'static str = "SHPI";
        /// Open a full-screen sign
        pub const SIGN: &'static str = "SIGN";
        /// Update proficiency and its notification flag
        pub const SKIL: &'static str = "SKIL";
        /// Spawn a status sprite
        pub const SLEM: &'static str = "SLEM";
        /// Show a sleeping indicator
        pub const SLEZ: &'static str = "SLEZ";
        /// Play a global sound
        pub const SNDG: &'static str = "SNDG";
        /// Play a notification sound
        pub const SNDN: &'static str = "SNDN";
        /// Play a sound at world coordinates
        pub const SNDP: &'static str = "SNDP";
        /// Play a sound attached to an entity
        pub const SNEL: &'static str = "SNEL";
        /// Spawn a debris fragment
        pub const SPGB: &'static str = "SPGB";
        /// Spawn particles on an entity
        pub const SPPE: &'static str = "SPPE";
        /// Spawn particles at a fixed location
        pub const SPPL: &'static str = "SPPL";
        /// Update a Steam statistic
        pub const SSTA: &'static str = "SSTA";
        /// Update party health and mana
        pub const STAT: &'static str = "STAT";
        /// Remove stolen armor
        pub const STLA: &'static str = "STLA";
        /// Start the game from the lobby
        pub const STRT: &'static str = "STRT";
        /// Spawn a summoned monster
        pub const SUMM: &'static str = "SUMM";
        /// Synchronize the player's summoned creature stats
        pub const SUMS: &'static str = "SUMS";
        /// Teleport the player to a tile and facing angle
        pub const TELE: &'static str = "TELE";
        /// Move the player to the center of a tile
        pub const TELM: &'static str = "TELM";
        /// Degrade the tinkering kit after use
        pub const TKIT: &'static str = "TKIT";
        /// Burn out a torch
        pub const TORC: &'static str = "TORC";
        /// Notify the client of the player's death
        pub const UDIE: &'static str = "UDIE";
        /// Update player effects, duration flags and strengths
        pub const UPEF: &'static str = "UPEF";
        /// Update player health
        pub const UPHP: &'static str = "UPHP";
        /// Update party levels
        pub const UPLV: &'static str = "UPLV";
        /// Update player mana
        pub const UPMP: &'static str = "UPMP";
        /// Destroy a wall and ceiling
        pub const WACD: &'static str = "WACD";
        /// Create a wall
        pub const WALC: &'static str = "WALC";
        /// Destroy a wall
        pub const WALD: &'static str = "WALD";
        /// End the game with a victory sequence
        pub const WING: &'static str = "WING";
        /// Open the workbench
        pub const WRKO: &'static str = "WRKO";

        // Client to host
        /// Place a dropped item at a target tile
        pub const ADOR: &'static str = "ADOR";
        /// Issue a command to a follower
        pub const ALLY: &'static str = "ALLY";
        /// Apply an item to an entity
        pub const APIT: &'static str = "APIT";
        /// Use a lockpick on a wall
        pub const APIW: &'static str = "APIW";
        /// Claim assistance items
        pub const ASSI: &'static str = "ASSI";
        /// Attack with a weapon and charge level
        pub const ATAK: &'static str = "ATAK";
        /// Report a failed alchemy attempt
        pub const BOOM: &'static str = "BOOM";
        /// Interact with an entity within reach
        pub const CKIR: &'static str = "CKIR";
        /// Select an entity out of reach
        pub const CKOR: &'static str = "CKOR";
        /// Request a player level increase
        pub const CLVL: &'static str = "CLVL";
        /// Consume a torch while cooking
        pub const COOK: &'static str = "COOK";
        /// Request a skill increase
        pub const CSKL: &'static str = "CSKL";
        /// Throw a duck
        pub const DCKA: &'static str = "DCKA";
        /// Drop gold
        pub const DGLD: &'static str = "DGLD";
        /// Drop an item on death
        pub const DIEI: &'static str = "DIEI";
        /// Schedule a duck event
        pub const DUCK: &'static str = "DUCK";
        /// Play an emote sound
        pub const EMOT: &'static str = "EMOT";
        /// Check whether an entity still exists
        pub const ENTE: &'static str = "ENTE";
        /// Change an equipped item's appearance
        pub const EQUA: &'static str = "EQUA";
        /// Equip a weapon
        pub const EQUI: &'static str = "EQUI";
        /// Equip an item in another gear slot
        pub const EQUM: &'static str = "EQUM";
        /// Equip a shield
        pub const EQUS: &'static str = "EQUS";
        /// Change an equipped item's type
        pub const EQUT: &'static str = "EQUT";
        /// Feed an item to an automaton
        pub const FODA: &'static str = "FODA";
        /// Report gold spent on an effect
        pub const FXGD: &'static str = "FXGD";
        /// Spawn a player ghost
        pub const GHOS: &'static str = "GHOS";
        /// Cast a spell as a ghost
        pub const GHSP: &'static str = "GHSP";
        /// Drop an item that slipped from greasy hands
        pub const GRES: &'static str = "GRES";
        /// Report a player's death
        pub const IDIE: &'static str = "IDIE";
        /// Interact with a wall lock without a key
        pub const LNOK: &'static str = "LNOK";
        /// Open a loot bag
        pub const LOOT: &'static str = "LOOT";
        /// Break a mirror
        pub const MIRR: &'static str = "MIRR";
        /// Stop sending updates for an entity
        pub const NOUP: &'static str = "NOUP";
        /// Confirm the result of a wall key check
        pub const OKEY: &'static str = "OKEY";
        /// Feed a rat
        pub const RATF: &'static str = "RATF";
        /// Take an item from a chest
        pub const RCIT: &'static str = "RCIT";
        /// Remove a curse from equipment
        pub const RCUR: &'static str = "RCUR";
        /// Repair or modify equipment
        pub const REPA: &'static str = "REPA";
        /// Repair a tinkering bot
        pub const REPT: &'static str = "REPT";
        /// Revive a player
        pub const REZZ: &'static str = "REZZ";
        /// Salvage an item for tinkering
        pub const SALV: &'static str = "SALV";
        /// Buy an item from a shop
        pub const SHPB: &'static str = "SHPB";
        /// Sell an item to a shop
        pub const SHPS: &'static str = "SHPS";
        /// Cast a spell
        pub const SPEL: &'static str = "SPEL";
        /// Report a spell effect event
        pub const SPLV: &'static str = "SPLV";
        /// Examine an entity
        pub const SPOT: &'static str = "SPOT";
        /// Use an inventory item
        pub const USEI: &'static str = "USEI";
        /// Remove the vampiric aura
        pub const VAMP: &'static str = "VAMP";
    }
}

impl Opcode {
    /// For request/reply pairs the doc comment describes what the host sends.
    pub fn opcode_meaning(tag: &str, direction: PacketType) -> Option<&'static str> {
        if direction == PacketType::Incoming {
            return Self::meaning(tag);
        }

        match tag {
            Self::BEAT => Some("Report a blessing or curse change on equipped gear"),
            Self::CITM => Some("Put an item in a chest"),
            Self::CMPD => Some("Acknowledge a compendium update"),
            Self::CMSG => Some("Send a lobby chat message"),
            Self::CSCN => Some("Request the custom game scenario"),
            Self::DROP => Some("Drop an inventory item"),
            Self::GMOV => Some("Report ghost movement"),
            Self::ITMU => Some("Request details of an item on the ground"),
            Self::JOIN => Some("Request a player slot in the lobby"),
            Self::LKEY => Some("Use a key on a wall lock"),
            Self::MSGS => Some("Send an in-game chat message"),
            Self::PING => Some("Send a manual ping"),
            Self::PMOV => Some("Report player movement"),
            Self::SCAN => Some("Search for LAN lobbies"),
            Self::SVFL => Some("Request the current server rules"),
            _ => Self::meaning(tag),
        }
    }
}

// Preserve unknown printable tags, including spaces, for packet inspection.
// Non-text headers are kept as PacketOpcode::Raw by the decoder.
pub fn opcode(bytes: &[u8]) -> Option<&str> {
    let header = bytes.get(..4)?;
    if !header
        .iter()
        .all(|byte| byte.is_ascii_graphic() || *byte == b' ')
    {
        return None;
    }

    std::str::from_utf8(header).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opcode_names_match_the_four_bytes_on_the_wire() {
        for &tag in Opcode::ALL {
            assert_eq!(tag.len(), 4);
            assert_eq!(Opcode::get_opcode_name(tag), Some(tag));
            for direction in [PacketType::Incoming, PacketType::Outgoing] {
                assert!(
                    Opcode::opcode_meaning(tag, direction).is_some_and(|s| !s.is_empty()),
                    "{tag}"
                );
            }
        }
        assert_eq!(Opcode::get_opcode_name("WXYZ"), None);
        assert_eq!(Opcode::opcode_meaning("WXYZ", PacketType::Incoming), None);
        assert_eq!(opcode(b"WXYZpayload"), Some("WXYZ"));
    }
}
