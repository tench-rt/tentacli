# Ultima Online Classic

## Connecting to a shard

Use a dedicated account on a trusted shard. Classic login sends the password
in clear text to both servers. The plugin supports shards that accept
unencrypted connections. It has been tested with ServUO 57.4 and RunUO 2.7
using client version 7.0.115.0.

Copy [connection.toml](connection.toml) to `$TENTACLI_CONFIG_DIR/uo/connection.toml`
or `~/.config/tentacli/uo/connection.toml` on Linux. Set the host, credentials
and client version in your private copy. The sample targets `127.0.0.1:2593`.
Use `connection.game_host` to override the address returned by the shard.

Run UO alone with the terminal interface or the debug UI. The default
features also start WotLK.

```bash
cargo run --no-default-features --features uo,tui
cargo run --no-default-features --features uo,dbg-ui
```

`uo-login` selects a shard and `uo-game` selects a character. The session
answers version requests and sends pings. If the game connection drops,
Tentacli logs in again to obtain a fresh relay key.

- `autoselect.shard_name` and `autoselect.character_name` accept regular
  expressions. An empty pattern opens a choice prompt. Use the arrow keys
  and Enter in the TUI.
- Character creation is off by default. To create a human warrior on an empty
  account, set `common.create_character_if_empty = true` and `common.new_character_name`.
- `common.compression` controls Huffman decoding on the game connection.
  Add the `websocket` feature to stream packet events.

## Activity

Press `A` on the game connection to follow nearby mobiles, combat, item
requests, menus and trade. Select an event to highlight its bytes, then
press `→` to inspect the matching JSON field. Press `F` on a serial to
follow that object.

- `ENTER_WORLD` links to the local serial in `LOGIN_CONFIRM`. `MAP` shows
  the initial map and later changes.
- `APPEARED` and `LEFT_VIEW` track mobiles entering or leaving view. Expand
  `MOVEMENT` with `Enter`, then expand a mobile to see `MOVE`, `RUN` and
  `TURN`. Each serial has its own row, even when names match.
  A step that changes facing generates one event. Repeated
  positions and equipment refreshes without motion generate none. Name replies
  can fill in an earlier appearance in the viewer.
- `RELOCATED` marks a jump of more than one tile in a full mobile update.
  `SERVER_CHANGE` shows a changed destination from 0x76. A GM can bring a
  player to a new location without sending the cause or the GM's identity.
- `CAST_REQUEST` shows the standard spell name and ID when known.
  `SPELL_WORDS` uses speech marked as an incantation. Neither confirms the
  cast succeeded. The scroll command 0x12/0x2F carries an item serial.
- `CHAT` and `EMOTE` include speech, party and channel messages and gestures.
  System notices, name labels and channel management stay in the packet log.
  `ANIMATION` includes idle motions. An attack animation alone gives no
  information about damage.
- `SWING` links the attacker and defender. `DAMAGE` identifies the recipient
  and highlights the amount, two bytes in 0x0B or one in 0xBF/0x22.
- `VITALS` groups hit points, mana and stamina updates by serial.
  `HEALTH_BAR` shows each poison or yellow bar indicator sent by the server.
- An outgoing `DOUBLE_CLICK` shows `USE_REQUEST` for an item and `INTERACT`
  for a mobile. A mobile can be a player, creature or NPC. In
  [ServUO](https://github.com/ServUO/ServUO/blob/pub57/Server/Network/PacketHandlers.cs#L1605-L1639)
  the high bit requests the player's paperdoll, so Activity skips that click.
- Known food and potion graphics give `FOOD_REQUEST` and `POTION_REQUEST`.
  [Food](https://github.com/ServUO/ServUO/blob/pub57/Scripts/Items/Consumables/Food.cs#L187-L197)
  and [potions](https://github.com/ServUO/ServUO/blob/pub57/Scripts/Items/Consumables/BasePotion.cs#L214-L228)
  can share an animation. `EAT_SOUND` and `DRINK_SOUND` give the sound location.
  The sound packet carries no serial. A successful food message gives `EAT`.
- `CRAFT_MENU` identifies standard crafting windows. `CRAFT` and `CRAFT_FAIL`
  use explicit result IDs in localized messages or the
  [notice area](https://github.com/ServUO/ServUO/blob/pub57/Scripts/Services/Craft/Core/CraftGump.cs#L156-L159)
  of a crafting window. A button click alone remains a dialog reply.
- [Vendor windows](https://github.com/ServUO/ServUO/blob/pub57/Server/Network/Packets.cs#L352-L415)
  identify the merchant. The buy list can refer to the shop container.
  A purchase request has one event per item. Incoming 0x3B closes the shop.
  Generic gumps stay separate from world objects.

Names and types reflect what the inspector knew when it saw the packet.
An outgoing request records intent. The server may reject it.

## Reading the JSON view

The reader keeps the opcode and frame length in packet metadata. Only the
payload appears in the HEX pane. In `EXTENDED_COMMAND` (0xBF), the first
two payload bytes select a subcommand. For example, `00 18` selects
`MAP_PATCHES`. Its map entries follow the order used by
[ServUO](https://github.com/ServUO/ServUO/blob/d76bf4443cf76d081ddaf8f57c87ff33749256af/Server/Network/Packets.cs#L258).

IPv4 fields use dotted notation. The value in `PLAY_CHARACTER.client_ip`
comes from `game.my_ip`. Skipped padding still occupies its full wire width.
Boolean fields use JSON booleans. Counts, coordinates and reserved words
retain their integer values even if they happen to be zero or one.

The inspector displays bitmasks as one string, for example
`"flags": "0xC0: WAR_MODE | HIDDEN"`. Zero is `NONE` and unrecognized bits
remain visible in hexadecimal. [Client, shard and character list flags](https://github.com/ServUO/ServUO/blob/d76bf4443cf76d081ddaf8f57c87ff33749256af/Server/ExpansionInfo.cs#L32)
have different meanings. The movement direction and running state share
one byte. A movement packet with body 217 can show `body_name = "Dog"`
and `direction = "NORTH"`.
A separate `name` appears once the server identifies the character or creature.
A body alone cannot distinguish a player from an NPC or identify a pet.
The [incoming mobile packet](https://github.com/ServUO/ServUO/blob/d76bf4443cf76d081ddaf8f57c87ff33749256af/Server/Network/Packets.cs#L3962)
has no name field. Until a name arrives, `MOBILE_INCOMING` shows `name_status`.
For an existing character, the session links the selected slot name to
the local serial on `LOGIN_CONFIRM`.

The game session remembers names, models and graphics by serial. Movement,
combat, equipment, container and removal packets reuse this information.
Cached labels appear in JSON without a hex highlight. Selecting a decoded flag
or direction highlights the original field.

In container packets, `grid_index` selects a slot in the Enhanced Client
grid. The [standard ServUO container](https://github.com/ServUO/ServUO/blob/d76bf4443cf76d081ddaf8f57c87ff33749256af/Server/Items/Container.cs#L22)
numbers slots from 0 to 124, so index 1 is the second slot.
[ClassicUO](https://github.com/ClassicUO/ClassicUO/blob/main/src/ClassicUO.Client/Network/PacketHandlers.cs#L1560)
uses the item's `x` and `y` coordinates in the container. Clients before
6.0.1.7 omit the grid byte.

For speech and localized messages, `font` is a font ID. The inspector
shows the corresponding [ClassicUO font resource](https://github.com/ClassicUO/ClassicUO/blob/main/src/ClassicUO.Assets/FontsLoader.cs#L117)
in `font_name`. ASCII fonts share `fonts.mul`. Unicode font 0 uses
`unifont.mul`, and Unicode font 3 uses `unifont3.mul`. A client can
override the requested font or fall back to another one.

In `BUFF` (0xDF), `icon_name` labels the two bytes of `icon` even when
[removing an effect](https://github.com/ServUO/ServUO/blob/d76bf4443cf76d081ddaf8f57c87ff33749256af/Scripts/Misc/BuffIcons.cs#L486-L497)
omits the localized title. Each entry in `effects` has its own icon ID.
Labels follow [ClassicUO](https://github.com/ClassicUO/ClassicUO/blob/392ff0013d6e6c5eb1d05e82a4d4fd4ac9ba8568/src/ClassicUO.Client/Game/Data/BuffTable.cs#L9)
and [ModernUO](https://github.com/modernuo/ModernUO/blob/ad44b97a5866980a979b342c2ddaefdfcaf0e074/Projects/UOContent/Engines/BuffIcons/BuffIcon.cs#L3).
For example, 1119 is `Heat of Battle`. Unknown IDs stay numeric.

In `MOBILE_STATUS` type 6, `modifiers` contains 15 signed 16-bit values.
The first five are resistance caps. `defense_chance_increase` is the current
bonus and `max_defense_chance_increase` is its cap. When present, the next
14 fields appear under `modifiers.enhanced` in
[ServUO status order](https://github.com/ServUO/ServUO/blob/d76bf4443cf76d081ddaf8f57c87ff33749256af/Scripts/Misc/AOS.cs#L470).
Partial blocks and trailing words remain available in `extra_modifiers`.

In `MOBILE_ANIMATION`, the [animation kind](https://github.com/ServUO/ServUO/blob/d76bf4443cf76d081ddaf8f57c87ff33749256af/Server/Mobile.cs#L470)
determines how to interpret `action`. For example, an emote with action 0
is a bow. For kind 5 (`Fidget`), [ClassicUO](https://github.com/ClassicUO/ClassicUO/blob/main/src/ClassicUO.Client/Game/GameObjects/MobileAnimation.cs#L1838)
chooses the idle variant using the model and the final byte, `animation_mode`.
When the model is known, `variant_name` shows the selected group. For
example, a dog with mode 55 selects `Fidget2`.
In an effect, `source` and `target` are object serials. [Location effects](https://github.com/ServUO/ServUO/blob/d76bf4443cf76d081ddaf8f57c87ff33749256af/Server/Network/Packets.cs#L1896)
use zero for both and supply world coordinates.

### Timing

| Packet | JSON interpretation |
| --- | --- |
| `ANIMATION` (0x6E) | [ClassicUO's frame interval](https://github.com/ClassicUO/ClassicUO/blob/main/src/ClassicUO.Client/Game/GameObjects/Mobile.cs#L588) is `80 × (frame_delay_steps + 2)` ms. |
| Moving and fixed effects | [ClassicUO](https://github.com/ClassicUO/ClassicUO/blob/main/src/ClassicUO.Client/Game/Managers/EffectManager.cs#L70) uses 50 ms per tick. Zero sets no timeout. Lightning uses its own lifetime. |
| `BUFF` and `BANDAGE_TIMER` | `duration_seconds` follows ServUO's [buff](https://github.com/ServUO/ServUO/blob/d76bf4443cf76d081ddaf8f57c87ff33749256af/Scripts/Misc/BuffIcons.cs#L453) and [bandage](https://github.com/ServUO/ServUO/blob/d76bf4443cf76d081ddaf8f57c87ff33749256af/Scripts/Items/Resource/Bandage.cs#L699) timers. |
| `LOGIN_DELAY` | `minimum_seconds` and `maximum_seconds` give the wait range encoded in ten-second steps. |
| `TRIP_TIME` and `USER_TRIP_TIME` | `ticks_ms` is the sender's clock reading. Measuring round-trip time requires matching the request and response. |
| `TIME_SYNC_RESPONSE` | The three counters use milliseconds. The origin depends on the shard. `TIME_SYNC_REQUEST.client_time` stays raw because its clock is unspecified. |
| `NEW_ANIMATION` (editor) | Frame and start intervals stay in animation steps. Playback timing depends on the renderer. |

### Object properties

The JSON view names each layout marker separately. For example, ServUO
starts [OBJECT_PROPERTIES](https://github.com/ServUO/ServUO/blob/d76bf4443cf76d081ddaf8f57c87ff33749256af/Server/ObjectPropertyList.cs#L28)
with `property_list_marker` equal to 1. The client uses `properties_hash`
to detect changes. Each `localized_text_id` identifies a text template.
`arguments_bytes` counts UTF-16 bytes including tab separators.
The [zero ID that ends the list](https://github.com/ServUO/ServUO/blob/d76bf4443cf76d081ddaf8f57c87ff33749256af/Server/ObjectPropertyList.cs#L60-L65)
appears as `terminator` with its own four-byte HEX range.
Weight and [container contents](https://github.com/ServUO/ServUO/blob/d76bf4443cf76d081ddaf8f57c87ff33749256af/Server/Items/Container.cs#L2049)
use named numeric arguments. Other templates retain an ordered array of
strings, including empty positions. Each value has its own HEX range.

In `WORLD_ITEM_SA` (0xF3), the byte after the graphic is a
[graphic increment](https://github.com/ClassicUO/ClassicUO/blob/392ff0013d6e6c5eb1d05e82a4d4fd4ac9ba8568/src/ClassicUO.Client/Network/PacketHandlers.cs).
[ServUO](https://github.com/ServUO/ServUO/blob/d76bf4443cf76d081ddaf8f57c87ff33749256af/Server/Network/Packets.cs#L1324)
writes the quantity into two independent words, `amount` and `amount_copy`.
Each has its own HEX range. The final reserved word is two bytes.

`hue` selects a color palette. Zero preserves the original colors.
For [mobile rendering](https://github.com/ClassicUO/ClassicUO/blob/main/src/ClassicUO.Client/Game/GameObjects/Views/MobileView.cs#L745)
bit 0x8000 requests a partial tint. For example, 33770 (0x83EA) selects
palette 1002 with partial tinting. A [yellow health bar](https://github.com/ServUO/ServUO/blob/d76bf4443cf76d081ddaf8f57c87ff33749256af/Server/Network/Packets.cs#L3817)
can indicate a blessed mobile or an explicit highlight. Its value is
boolean. Poison uses a numeric severity, where zero means no poison.

`REMOVE_OBJECT` (0x1D) carries only a serial. Both `serial` and `serial_hex`
highlight its four bytes. The server asks the client to remove the object
from view. The packet gives no reason for the removal. A `Mobile` can be a
player, an NPC or a creature. The serial alone cannot distinguish them.

The JSON view adds a short `description`, the last known `name`, `object_type`
and `body_name` or `graphic_name` when available. Speech can identify a
speaker before any movement arrives. `last_position` gives the last observed
world coordinates. Moving an item into inventory clears its world position.
Repeated removals can reuse a cached description until the object reappears
or the entry expires. Changing maps or reconnecting clears the registry.
Earlier packets retain what was known at the time. A standalone
`protocol::decode` call has no history.

When the server supplies the local character position, `distance_tiles` uses
the larger of the two absolute coordinate differences on the current map.
The inspector omits distances after a movement acknowledgement without
coordinates and for inventory slots. Skill values retain their original
tenths alongside decimal values.

After login the client automatically requests missing mobile names (0x98)
and advertised tooltip revisions (0xD6 or the older 0xBF/0x10). Requests
are limited to one packet every 250 ms, with up to 16 objects per modern
tooltip request. The shard decides which names and properties are visible.
No local game files or configuration settings are required for these requests.

For item labels, body types, palette names and localized text, the live plugin
looks for `tiledata.mul`, `mobtypes.txt`, `hues.mul` and `Cliloc.enu` in
`~/UO/Ultima Online Classic`. Missing files fall back to built-in labels
and raw IDs. Shards can customize graphics, names and localization entries.

The plugin starts reading client files during login. It can send the game
login and process movement while the localization table loads. A packet with
localized text waits for the table so the first translation is available.

For compressed `Cliloc.enu`, the plugin saves one expanded copy under
`tentacli/uo/cliloc-enu.cache` in the system's user cache directory
(`~/.cache` by default on Linux). The file contains client strings and
checksums only. The plugin checks both files on startup and rebuilds stale
or damaged copies. Deleting the cache is safe. A read-only cache directory
does not prevent login.

`PLAY_SOUND` displays `playback_mode` as `QUIET_REPEAT` (0) or `PLAY_ONCE` (1).
The live plugin reads [sound names](https://github.com/ClassicUO/ClassicUO/blob/main/src/ClassicUO.Assets/SoundsLoader.cs#L47)
from `soundLegacyMUL.uop` or the `soundidx.mul` and `sound.mul` pair in the
same directory. It also checks aliases in `Sound.def`. If a filename is
available, `sound_name` shares the two bytes of the numeric `sound` ID.

## Scope

The default profile is 7.0.115.0. The framing table covers all 256 one-byte IDs.
The [registry](opcodes.rs) and [packet samples](../../../../tests/fixtures/uo_packets.txt)
cover 243 IDs, including legacy and editor packets. Samples cover 155 IDs from
the server and 127 from the client. A single ID can have two layouts. For
example, `0x22` acknowledges movement on receipt and requests resynchronization
when sent.

| Reference | Direction in Tentacli | Tested IDs |
| --- | --- | ---: |
| [ClassicUO handlers](https://github.com/ClassicUO/ClassicUO/blob/392ff0013d6e6c5eb1d05e82a4d4fd4ac9ba8568/src/ClassicUO.Client/Network/PacketHandlers.cs) | Incoming | 119 of 119 |
| [ServUO pub57 handlers](https://github.com/ServUO/ServUO/blob/d76bf4443cf76d081ddaf8f57c87ff33749256af/Server/Network/PacketHandlers.cs) and in-game scripts | Outgoing | 81 of 81 |

The two lists have 170 distinct IDs. The [coverage test](../../../../tests/uo_protocol.rs)
keeps the reference lists separate from the Rust registry. Remote administration
traffic uses a separate protocol and is outside this count.

[Subcommand samples](../../../../tests/fixtures/uo_commands.txt) cover 45 extended
commands (`0xBF`), 19 encoded commands (`0xD7`) and 18 Mahjong commands (`0xDA`).
They also exercise party and guild locations, text commands, chat and Orion
messages. The inspector retains unrecognized subcommand arguments as bytes.

### Limits

- The reference clients have no field layout for `8F CD CE D5 E4 E7 E8 E9 EA EB EE F9 FF`.
  Tentacli displays the numeric ID, packet size and raw body. The purpose of
  `0x32` is unknown. Its one payload byte is exposed as `unknown`.
- Some historical editor, resource and administration packets carry opaque
  payloads. Examples include `0x0F`, `0x18`, `0x41–44`, `0x50–52` and `0x9D`.
  The inspector keeps those blocks in the HEX view. Field names for historical
  packets can vary between shards.
- Framing depends on the configured version. Examples include grid indices,
  equipment hues, feature flag widths, packet lengths and both formats of the
  character list. A shard can override incoming lengths in
  [connection.toml](connection.toml). Use the total length for a fixed packet
  and zero for a packet carrying its own two-byte length. A new custom layout
  still needs a decoder for meaningful field names.
- The transport supports unencrypted Classic login and optional Huffman
  compression in the game. It masks account passwords, relay keys and private
  chat command arguments in the inspector. Use a dedicated test account.

## Using the packet API

With the `uo` feature, pass one uncompressed packet to `protocol::decode`,
including its opcode and length prefix if present. HEX offsets are relative
to `packet.content.body`, which excludes this header. Compressed gump text and
house tiles point to their compressed spans. The inspector bounds each zlib
block to 4 MiB.

```rust
use serde_json::json;
use tentacli::client::{Packet, PacketType};
use tentacli::plugins::games::uo::{config::Config, opcodes::Opcode, protocol};

fn inspect_and_build(config: &Config) -> anyhow::Result<Packet> {
    let incoming = protocol::decode(&[0x22, 7, 3], PacketType::Incoming, config)?;
    assert_eq!(incoming.metadata.packet_name, "MOVE_ACK");

    protocol::request(
        Opcode::EXTENDED_COMMAND,
        json!({"command": 0x13, "serial": 42}),
        config,
    )
}
```

Return the resulting packet in `HandlerOutput::Packets` on `uo-game` to send
the context menu request. `protocol::encode` returns the complete wire bytes
without sending anything. Authentication uses dedicated login builders so the
transport can supply secrets after trace data is prepared.

## Verification

Run `cargo test --no-default-features --features uo` for the offline suite.
It uses loopback sockets and dummy data. No UO game installation or shard
account is required.

- [Server frames](../../../../tests/fixtures/uo_servuo.txt) contain 136 packets
  from [ServUO serializers](https://github.com/ServUO/ServUO/blob/d76bf4443cf76d081ddaf8f57c87ff33749256af/Server/Network/Packets.cs) and scripts. Each row pairs the
  uncompressed packet with its [Huffman block](https://github.com/ServUO/ServUO/blob/d76bf4443cf76d081ddaf8f57c87ff33749256af/Server/Network/Compression.cs) and
  an expected JSON value. The [TCP test](../../../../tests/uo_session.rs) replays
  132 of these through the game connection. It tests login and disconnect
  transitions separately.
- [Client frames](../../../../tests/fixtures/uo_classicuo.txt) contain 130 samples
  from [ClassicUO writers](https://github.com/ClassicUO/ClassicUO/blob/392ff0013d6e6c5eb1d05e82a4d4fd4ac9ba8568/src/ClassicUO.Client/Network/OutgoingPackets.cs) with an in-memory
  transport. Tests check byte-for-byte reconstruction for ordinary requests
  and masking for private fields.
- Additional references include the [ClassicUO lengths](https://github.com/ClassicUO/ClassicUO/blob/392ff0013d6e6c5eb1d05e82a4d4fd4ac9ba8568/src/ClassicUO.Client/Network/PacketsTable.cs),
  [ModernUO client types](https://github.com/modernuo/ModernUO/blob/ad44b97a5866980a979b342c2ddaefdfcaf0e074/Projects/UOContent/Network/Packets/IncomingAccountPackets.cs),
  [ModernUO assistant messages](https://github.com/modernuo/ModernUO/blob/ad44b97a5866980a979b342c2ddaefdfcaf0e074/Projects/UOContent/Assistants/AssistantHandler.cs),
  [Orion messages](https://github.com/Hotride/OrionUO/blob/0377275cab9147725a6c74553191d6dd7df27935/OrionUO/Managers/PacketManager.cpp),
  the [POL packet guide](https://docs.polserver.com/packets/index.php?ShowAll=1&Sort=1)
  and the [Wolfpack protocol notes](https://www.hoogi.de/wolfpack/wiki/doku.php?id=uo_protocol).
