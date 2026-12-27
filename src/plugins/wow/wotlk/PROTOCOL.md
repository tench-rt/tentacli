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
See [reconnect settings](../../../client/RECONNECTING.md#wotlk).

## Following an object

One `SMSG_UPDATE_OBJECT` packet can describe several objects. Select a block's
`guid` in JSON and press `F` to find packets referencing that GUID. Press `O`
to inspect the object's accumulated state.

| Block or packet | Effect in Object Viewer |
| --- | --- |
| `CreateObject`, `CreateObject2` | Add or replace the object for this GUID. |
| `Values`, `Movement` | Update an existing object. Omitted fields keep their previous values. |
| `OutOfRangeObjects`, `SMSG_DESTROY_OBJECT` | Remove the object from view. A pin keeps its last known state. |

## Matching JSON to HEX

A [packed GUID](realm/object/types/packed_guid.rs) starts with a byte mask.
For `05 34 12`, mask `05` selects byte positions 0 and 2, counting from the
least significant byte. The decoded GUID is `0x120034` (`1179700` in JSON).
[`SMSG_DESTROY_OBJECT`](realm/object/destroy_object.rs) carries the full eight-byte GUID.

For [`SMSG_COMPRESSED_UPDATE_OBJECT`](realm/object/update_object.rs), the plugin
checks the four-byte size prefix against the expanded zlib data.
`DECOMPRESSED HEX` starts at the first byte of the expanded update.

## Offline playback

By default, [session recording](../../recording/README.md) starts at
`SMSG_LOGIN_VERIFY_WORLD`. Replay also accepts MaNGOS-style `World.log` files.
The [text logger](../logger/logger.toml) is optional and configured separately.
