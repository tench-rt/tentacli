# OpenArena

The default server is `127.0.0.1:27960` (UDP).

```bash
cargo run --no-default-features --features oa,tui
```

For another server, copy [connection.toml](connection.toml) to
`$TENTACLI_CONFIG_DIR/openarena/connection.toml` in a private directory.
Set `connection.host` to `host:port` and choose a spectator name under `game`.
The plugin generates a client GUID once per run. You can set a stable
32-digit hexadecimal `connection.guid` and an optional `connection.password`.
Both are masked in the outgoing JSON and HEX views. The game protocol
sends the userinfo without transport encryption.

| Server channel | `game.protocol` | `game.legacy` |
| --- | ---: | --- |
| OpenArena (default) | 71 | true |
| ioquake3 | 71 | false |
| Quake III compatible | 68 | true |

Pure servers require matching local PK3s. Set `game.pak_dir` to the directory
containing them if automatic lookup fails. No server files are installed.
Custom game modules may change the item, event or configstring tables.

## Watching a match

The camera starts in `FREE` mode. Pinning a player leaves the camera in place.

Set `follow = true` under `[spectator]` to watch a player. `switch_interval_secs`
rotates to a different player. Each `[[spectator.targets]]` block locks one
map to a nickname and disables rotation there. If the player is absent,
`on_missing = "random"` (default) follows a stand-in until the player returns.
Use `"free"` to wait in free camera mode.

The Observer shows movement, visible powerups and ground contact. `WORLD`
means static map geometry. A moving platform has its own entity ID. Only
the player in `FOLLOW` has full health, armor and ammo data. `FIRE_WEAPON`
shows the snapshot's ammo count on the last shot in that snapshot.
For other players, `PAIN` reports HP at the time of the hit.

Player slots, including slot 0, can be reused. Activity groups movement by
player, shots by shooter and impacts by target. Filtering by entity keeps
only that entity's events in Activity and the full matching snapshots in
Packets. Excluding a killer hides their identity but preserves the victim's
death and its cause.

## Object descriptions

The server sends entity states. Tentacli derives `description` from the
[OpenArena 0.8.8 game code](https://github.com/OpenArena/legacy/tree/master/game_code/oa-0.8.8/code/game).
The original `entity_type` stays in the packet. For example, a dead body
in slots 64–71 can have type 10 (`ET_INVISIBLE`). Its `client_id` identifies
the player, while its `entity_id` identifies the reusable body slot.
An invisible entity may still be in the snapshot. **Out of view** means
the server stopped including it. Tentacli links a portal to its camera
only when their position and roll identify a unique pair in the baselines.

At map load the plugin reads the local BSP entity and model tables from a
matching PK3. The session keeps a lookup for doors, buttons, lifts, teleporters
and jump pads. `map_center` locates a brush on the map. Its network coordinates
are offsets. `targets` and `triggered_by` describe static links. Only entities
the server sends appear in the viewer. Missing map data leaves wire decoding intact.

Pin a button, door, lift, teleporter or jump pad to follow its use. Each
observed activation increments `activation_count` and updates `last_trigger_ms`
with the server time in milliseconds. The count resets on a new gamestate or
map restart. When the player is known, `last_actor` and `last_actor_id` identify them.

- `ACTIVATED` marks the outward trip of a button, door or lift. The return
  trip does not increment the count. The mover's trajectory carries no actor ID.
- `JUMP_PAD` uses the player's `jump_pad_entity_id` when available. Otherwise,
  Tentacli checks the player's position against jump pad bounds.
- `TELEPORT_OUT` uses the departure position. `TELEPORT_IN` can also mean
  a spawn, so it never increments a teleporter's count.

Matches by map bounds are marked `inferred` in Activity and `map bounds` in
`last_match`. They require a single matching trigger in the current or previous
snapshot. A matched trigger appears in the event's `trigger_id` and can be
selected with `F`. If the match is ambiguous, the original event stays visible
without a trigger ID.

On stock and custom maps, `description` explains standard OpenArena behavior
using the object's class, spawn parameters and links. Authored text stays
in `map_message` or `map_description`. For a button or door, `movement_duration_ms` in the
Observer measures one trip. `return_delay_ms` is the pause before it returns.

Item descriptions use the pickup values in [bg_itemlist](https://github.com/OpenArena/legacy/blob/master/game_code/oa-0.8.8/code/game/bg_misc.c).
For a unique match by class and original BSP position, `map_count` shows
the map's override. Weapon ammo is a base value. The actual gain depends
on the player's reserve and game mode. Dropped powerups carry their remaining
time, which snapshots omit.

`ITEM_PICKUP` carries an item type. Tentacli adds `matched_item_id` and
`item_description` only when one stationary item of that type leaves view
within pickup range in the same snapshot and only one player can account for it.

## Reading the wire fields

`SVC_GAMESTATE` establishes the map, player slots and entity baselines.
This is the default [recording](../../utils/recording/README.md) start.
`SVC_SNAPSHOT` lists the entity changes relative to `base_sequence`.
An empty `entities` array means no entity records were sent. The player
state can still change. If a base is missing, Tentacli requests a full
snapshot and keeps the last valid state.

The HEX pane shows the reassembled, decompressed message. For example,
`reliable_ack = 1` appears as `01 00 00 00`. Flags and entity IDs keep their
bit widths. An underline marks a partially selected hex digit. The footer
shows the exact bits. For packed fields up to 64 bits, `Extracted` shows
the selected bits shifted down to bit zero, before decoding flags, labels
or coordinate offsets. Amber marks the selected Activity event even when
the cursor is on a field with no bytes.

`entities_end` is the entity list terminator (1023). `message_end` marks
the end of the command stream. `padding_bits` describes the compressed
datagram. Padding and inherited values have no bytes in this view.

[Engine protocol](https://github.com/ioquake/ioq3/blob/c0f2964/code/qcommon/qcommon.h) ·
[Game definitions](https://github.com/OpenArena/legacy/blob/master/game_code/oa-0.8.8/code/game/bg_public.h)
