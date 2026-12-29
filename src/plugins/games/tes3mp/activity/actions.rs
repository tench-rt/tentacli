use super::super::opcodes::Opcode as Op;
use serde_json::Value;

// (Action, field relative to the updated record). Keep gameplay events
// visible even when the object has not delivered its name yet.
pub(super) fn action(op: u8, root: &Value, row: &Value) -> Option<(&'static str, &'static str)> {
    Some(match op {
        Op::ID_USER_DISCONNECTED => ("Player left", "guid"),
        Op::ID_CHAT_MESSAGE => ("Chat", "message"),
        Op::ID_GUI_MESSAGEBOX => ("Server dialog", "label"),
        Op::ID_PLAYER_BASEINFO => ("Player identity", "name"),
        Op::ID_PLAYER_CHARGEN => ("Character creation", "character_generation/current"),
        Op::ID_PLAYER_SPELLS_ACTIVE | Op::ID_ACTOR_SPELLS_ACTIVE => {
            ("Active spells", "spells/0/id")
        }
        Op::ID_PLAYER_ANIM_FLAGS | Op::ID_ACTOR_ANIM_FLAGS => ("Movement state", "movement_flags"),
        Op::ID_PLAYER_ANIM_PLAY | Op::ID_ACTOR_ANIM_PLAY | Op::ID_OBJECT_ANIM_PLAY => {
            ("Animation", "animation")
        }
        Op::ID_PLAYER_ATTACK | Op::ID_ACTOR_ATTACK => ("Attack", "attack_type"),
        Op::ID_PLAYER_ATTRIBUTE => ("Attributes", "attributes/0"),
        Op::ID_PLAYER_BOOK => ("Books read", "books/0/id"),
        Op::ID_PLAYER_BOUNTY => ("Bounty", "bounty"),
        Op::ID_PLAYER_CELL_CHANGE => ("Player changed cell", "cell/name"),
        Op::ID_PLAYER_CELL_STATE if row["action"] == 1 => ("Cell unloaded", "cell/name"),
        Op::ID_PLAYER_CELL_STATE => ("Cell loaded", "cell/name"),
        Op::ID_PLAYER_CHARCLASS => ("Character class", "class_id"),
        Op::ID_PLAYER_DEATH | Op::ID_ACTOR_DEATH => ("Death", "death_state"),
        Op::ID_PLAYER_EQUIPMENT | Op::ID_ACTOR_EQUIPMENT => ("Equipment", "equipment/0/ref_id"),
        Op::ID_PLAYER_FACTION => ("Faction", "factions/0/id"),
        Op::ID_PLAYER_INVENTORY => ("Inventory", "items/0/ref_id"),
        Op::ID_PLAYER_JAIL => ("Jail", "days"),
        Op::ID_PLAYER_JOURNAL => ("Quest journal", "entries/0/quest"),
        Op::ID_WORLD_KILL_COUNT => ("Kill count", "ref_id"),
        Op::ID_PLAYER_LEVEL => ("Level", "level"),
        Op::ID_PLAYER_MISCELLANEOUS if row.get("mark_cell").is_some() => {
            ("Mark set", "mark_cell/name")
        }
        Op::ID_PLAYER_MISCELLANEOUS => ("Spell selected", "selected_spell"),
        Op::ID_PLAYER_MOMENTUM => ("Momentum", "momentum/x"),
        Op::ID_PLAYER_POSITION => ("Player moved", "position/x"),
        Op::ID_PLAYER_QUICKKEYS => ("Quick keys", "keys/0/slot"),
        Op::ID_WORLD_REGION_AUTHORITY => ("Weather authority", "region"),
        Op::ID_PLAYER_REPUTATION => ("Reputation", "reputation"),
        Op::ID_PLAYER_RESURRECT => ("Resurrection", "destination"),
        Op::ID_PLAYER_SHAPESHIFT => ("Shapeshift", "creature"),
        Op::ID_PLAYER_SKILL => ("Skills", "skills/0"),
        Op::ID_PLAYER_SPEECH | Op::ID_ACTOR_SPEECH => ("Speech", "sound"),
        Op::ID_PLAYER_SPELLBOOK => ("Spellbook", "spellbook/0/id"),
        Op::ID_PLAYER_STATS_DYNAMIC => ("Player vitals", "dynamic_stats/0"),
        Op::ID_PLAYER_TOPIC => ("Dialogue topics", "topics/0/id"),
        Op::ID_ACTOR_LIST if root["action"] == 2 => ("Actor left", "ref_id"),
        Op::ID_ACTOR_LIST if root["action"] == 1 => ("Actor added", "ref_id"),
        Op::ID_ACTOR_LIST => ("Actor list", "ref_id"),
        Op::ID_ACTOR_AUTHORITY => ("Actor authority", "cell/name"),
        Op::ID_ACTOR_AI => ("Actor AI", "ai_action"),
        Op::ID_ACTOR_CELL_CHANGE => ("Actor changed cell", "new_cell/name"),
        Op::ID_ACTOR_CAST | Op::ID_PLAYER_CAST if row.get("item").is_some() => {
            ("Enchanted item cast", "item")
        }
        Op::ID_ACTOR_CAST | Op::ID_PLAYER_CAST => ("Spell cast", "spell"),
        Op::ID_ACTOR_POSITION => ("Actor moved", "position/x"),
        Op::ID_ACTOR_STATS_DYNAMIC => ("Actor vitals", "stats"),
        Op::ID_OBJECT_ACTIVATE => ("Activated", "activator/player"),
        Op::ID_OBJECT_ATTACH => ("Attached", "ref_id"),
        Op::ID_OBJECT_SOUND => ("Sound", "sound"),
        Op::ID_OBJECT_DELETE => ("Deleted", "ref_id"),
        Op::ID_OBJECT_LOCK => ("Lock changed", "lock_level"),
        Op::ID_OBJECT_MOVE => ("Object moved", "position/x"),
        Op::ID_OBJECT_PLACE => ("Placed", "ref_id"),
        Op::ID_OBJECT_HIT => ("Hit", "success"),
        Op::ID_OBJECT_ROTATE => ("Rotated", "rotation/z"),
        Op::ID_OBJECT_SCALE => ("Scaled", "scale"),
        Op::ID_OBJECT_SPAWN => ("Spawned", "ref_id"),
        Op::ID_OBJECT_STATE if row["enabled"] == true => ("Enabled", "enabled"),
        Op::ID_OBJECT_STATE => ("Disabled", "enabled"),
        Op::ID_OBJECT_TRAP => ("Trap", "disarmed"),
        Op::ID_CONSOLE_COMMAND => ("Console", "/command"),
        Op::ID_CONTAINER => ("Container", "items/0/ref_id"),
        Op::ID_DOOR_DESTINATION => ("Door destination", "teleport"),
        Op::ID_DOOR_STATE => ("Door state", "door_state"),
        Op::ID_MUSIC_PLAY => ("Music", "file"),
        Op::ID_VIDEO_PLAY => ("Video", "file"),
        Op::ID_CLIENT_SCRIPT_LOCAL => ("Local variables", "variables/0/value"),
        Op::ID_OBJECT_DIALOGUE_CHOICE => ("Dialogue choice", "choice"),
        Op::ID_OBJECT_MISCELLANEOUS => ("Merchant gold", "gold_pool"),
        Op::ID_CLIENT_SCRIPT_GLOBAL => ("Global variable", "id"),
        Op::ID_OBJECT_RESTOCK => ("Restock", "ref_id"),
        Op::ID_GAME_SETTINGS => ("Game rules", "difficulty"),
        Op::ID_CLIENT_SCRIPT_SETTINGS => ("Synchronized scripts", "scripts_count"),
        Op::ID_CELL_RESET => ("Cell reset", "cell/name"),
        Op::ID_RECORD_DYNAMIC => ("Dynamic records", "record_type"),
        Op::ID_WORLD_COLLISION_OVERRIDE => ("Collision rules", "players"),
        Op::ID_WORLD_MAP => ("Map tile", "x"),
        Op::ID_WORLD_WEATHER => ("Weather changed", "region"),
        Op::ID_PLAYER_ITEM_USE => ("Item used", "ref_id"),
        Op::ID_PLAYER_ALLY => ("Allies", "allies/0/guid"),
        Op::ID_WORLD_DESTINATION_OVERRIDE => ("Destination override", "from"),
        Op::ID_PLAYER_COOLDOWNS => ("Cooldowns", "powers/0/id"),
        // Handshake, clock synchronization, transport, test packets and
        // unused placeholders in NetworkMessages.hpp stay in Packets.
        _ => return None,
    })
}
