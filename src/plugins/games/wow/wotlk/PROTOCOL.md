# World of Warcraft WotLK

The default build enables `wow-wotlk` and `tui`. The plugin targets WoW 3.3.5a (build 12340).

## Connecting

Copy [connection.toml](connection.toml) to `$HOME/.config/tentacli/wow/wotlk/connection.toml`.
In this private copy, set `host` (login host and port), `account_name` and
`password` under `[connection]`. To prevent automatic character creation on
an empty realm, set `create_character_if_empty = false` under `[common]`.

Run this command from the repository root.

```sh
TENTACLI_CONFIG_DIR="$HOME/.config/tentacli" cargo run
```

Tentacli authenticates on `login` and connects to the selected realm on `world`.
Under `[autoselect]`, leave `realm_name` and `character_name` empty to choose
in the TUI, or use regular expressions such as `^MyRealm$` for an exact match.
See the `[reconnect]` section in [connection.toml](connection.toml).

## Following an object

One `SMSG_UPDATE_OBJECT` packet can describe several objects. Select a block's
`guid` in JSON and press `F` to find packets referencing that GUID. Press `O`
to inspect the object's accumulated state.

| Block or packet | Effect in Object Viewer |
| --- | --- |
| `CreateObject`, `CreateObject2` | Add or replace the object for this GUID. |
| `Values`, `Movement` | Update an existing object. Omitted fields keep their previous values. |
| `OutOfRangeObjects`, `SMSG_DESTROY_OBJECT` | Remove the object from view. A pin keeps its last known state. |

## Activity

Press `A` on the world connection to follow gameplay. Select a row to see
the packet name, field path and highlighted bytes. Press `→` to inspect the
full JSON. Use `F` on a participant's GUID to filter the log.

Set `TENTACLI_WOW_DBC_DIR` to the directory containing build 12340
`Spell.dbc`, `Achievement.dbc`, `SpellItemEnchantment.dbc`, `Map.dbc` and
`AreaTable.dbc`. With the variable unset, Tentacli checks `./dbc` and then
`~/cmangos/run/bin/dbc`. Names use the configured game locale when available.
Each table is optional. Unknown entries keep their numeric IDs. Item and
creature names come from server replies.

- `SPELL_START` marks the start of a cast. `SPELL_GO` marks its launch.
  Damage, healing and unsuccessful casts have their own messages. Each
  miss and each periodic damage, healing or power effect points to its own record.
- `HIDDEN_SPELL` groups non-item starts and launches marked `HIDDEN_COMBATLOG`. Servers can
  use this flag for [aura triggers](https://github.com/cmangos/mangos-wotlk/blob/846d352eb9cc0109d47bdf25beafd36e571fb28c/src/game/Spells/Spell.cpp#L4565-L4566)
  such as repeated visual effects. The flag alone does not establish a manual cast.
- `AURA_UPDATE` groups changes by recipient. `AURA_STATE` lists an existing
  effect from a snapshot. `AURA_REMOVED` identifies the slot cleared by the
  server. Durations use milliseconds. `POWER_UPDATE` includes absolute values
  and spell gains, identified separately as `ENERGIZE`.
- `APPEARED` and `LEFT_VIEW` mark nearby players entering or leaving view.
  A later name reply can fill in an appearance in the viewer.
- `TELEPORT` and `NEW_WORLD` show destinations. `SUMMON_REQUEST` shows the
  summoner and zone. Accepting or declining a summon is a separate action.
  A GM can move a player immediately. Only recognized server notices identify
  the GM action as `GM_SUMMON`, `GM_APPEAR` or `GM_TELEPORT`.
- `CHAT` and `EMOTE` show speech, channel messages, gestures and NPC dialogue.
  Other system notices and addon payloads stay in the packet log. `ACHIEVEMENT`
  uses the earned packet so the chat announcement adds no duplicate.
- Press `Enter` on `MOVEMENT` to see movers, then on a mover to see each update.
  `MONSTER_MOVE` shows one row per route with duration in milliseconds.
  A cyclic route has no final destination. A transport uses relative
  coordinates. `MOVE_STOP` shows the stop position. Player movement includes
  turns, jumps, landings and position heartbeats.
- `USE_REQUEST` shows an outgoing `CMSG_USE_ITEM` when present in the log.
  [Item-sourced spells](https://github.com/cmangos/mangos-wotlk/blob/846d352eb9cc0109d47bdf25beafd36e571fb28c/src/game/Spells/Spell.cpp#L4590-L4608)
  show up as `ITEM_CAST` and `ITEM_USE`. Known build 12340 consumable spells
  give `EAT`, `DRINK` or `POTION` at launch. A spell ID alone cannot
  establish item use. The item can remain in inventory.
- `CREATE_ITEM` links to the item entry in a spell effect. `CRAFT` records
  delivery and quantity when the server sets the creation flag in
  `SMSG_ITEM_PUSH_RESULT`. Loot and purchases lack this flag. `ENCHANT`
  links to the enchantment ID. In `SMSG_ENCHANTMENTLOG`, the first packed
  GUID identifies the item owner and the second identifies the caster.
  Activity shows the caster pointing to the owner when they differ.
- `GOSSIP`, `QUEST_LIST` and `VENDOR` identify the source of a menu.
  A game object can also provide a gossip menu. Outgoing requests and
  menu choices appear separately when recorded.

Names in `object_names` come from the cache at packet time. Select the
numeric GUID to see its bytes. Activity uses explicit combat messages
and leaves HP changes from object updates in Object Observer (`H`).

## Matching JSON to HEX

A [packed GUID](realm/object/types/packed_guid.rs) starts with a byte mask.
For `05 34 12`, mask `05` selects byte positions 0 and 2, counting from the
least significant byte. The decoded GUID is `0x120034` (`1179700` in JSON).
[`SMSG_DESTROY_OBJECT`](realm/object/destroy_object.rs) carries the full eight-byte GUID.

For [`SMSG_COMPRESSED_UPDATE_OBJECT`](realm/object/update_object.rs), the plugin
checks the four-byte size prefix against the expanded zlib data.
`DECOMPRESSED HEX` starts at the first byte of the expanded update.

## Offline playback

By default, [session recording](../../../utils/recording/README.md) starts at
`SMSG_LOGIN_VERIFY_WORLD`. Replay also accepts MaNGOS-style `World.log` files.
The [text logger](../logger/logger.toml) is optional and configured separately.
