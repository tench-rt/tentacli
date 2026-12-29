# Tentacli

Tentacli is a plugin-based framework for exploring network protocols. It connects directly to one or more servers as a client and shows its own traffic. Inspect decoded fields alongside the packet bytes that produced them.

## Supported protocols

| Game | Version or protocol | Transport | Cargo feature | How Tentacli joins |
| --- | --- | --- | --- | --- |
| [**WoW WotLK**](src/plugins/games/wow/wotlk/PROTOCOL.md) | 3.3.5a · build 12340 | TCP | [`wow-wotlk`](src/plugins/games/wow/wotlk/connection.toml) | Login server, then realm |
| [**Ultima Online Classic**](src/plugins/games/uo/PROTOCOL.md#connecting-to-a-shard) | 7.0.115.0 | TCP | [`uo`](src/plugins/games/uo/connection.toml) | Unencrypted shard connection |
| [**OpenArena**](src/plugins/games/openarena/PROTOCOL.md) | 71 · 68 (legacy) | UDP | [`oa`](src/plugins/games/openarena/connection.toml) | Spectator |
| [**Barony**](src/plugins/games/barony/README.md) | v5.0.2 | UDP | [`barony`](src/plugins/games/barony/connection.toml) | One Direct-IP lobby slot |
| [**Mindustry**](src/plugins/games/mindustry/) | v8 · build 160.9 | TCP + UDP | [`mindustry`](src/plugins/games/mindustry/connection.toml) | One player slot, no controls |
| [**Terraria**](src/plugins/games/terraria/) | PC 1.4.6.2 · `Terraria329` | TCP | [`terraria`](src/plugins/games/terraria/connection.toml) | One player slot at spawn |

Each feature links to its `connection.toml`. Set `host = "address:port"` under `[connection]`.

**Terraria** uses a vanilla server and a separate player name. Set `journey = true` for Journey worlds.

```sh
cargo run --no-default-features --features terraria,tui -- --record session.ten
cargo run --no-default-features --features terraria,tui,replay -- --replay session.ten
```

**Mindustry** requires a hosted map. Run `cargo run --no-default-features --features mindustry,tui` and keep `files/mindustry.id` private. Add `replay` for offline playback.

## Inspecting a session

![Filtering packets by GUID and tracking an NPC in Tentacli's Object Viewer and Object Observer](https://github.com/user-attachments/assets/75445232-e7ce-4ebf-b109-a9a29fc2fffe)

Press `F1` or `?` for keyboard shortcuts. In text fields, use `F1` so you can still type `?`. Click a tab or use `↑` and `↓` to switch groups. A matching border highlights the selected panel while the rest of the interface dims. Global shows app-wide shortcuts without changing the background. Use `Page Up` and `Page Down` to see more commands, then press `Esc` to return.

Press `A` to switch between packets and **Activity**. Follow combat, chat, emotes, crafting, item use and nearby players in [WoW](src/plugins/games/wow/wotlk/PROTOCOL.md#activity) and [UO](src/plugins/games/uo/PROTOCOL.md#activity), [watch an OpenArena match](src/plugins/games/openarena/PROTOCOL.md#watching-a-match) or [track Barony entities and level changes](src/plugins/games/barony/README.md). Known spell names appear beside their IDs and in the details pane. Press `→` to inspect the source packet and `Esc` to return. Events with a decoded field highlight its bytes in HEX.

Activity groups consecutive updates such as movement by action. Another visible action, including chat, ends the group. Press `Enter` on `▸ MOVEMENT ×84` to see the objects involved. Select one with `↑↓` and press `Enter` again to see its individual moves. Press `←` to go back up the group or `F` on an object to filter both views. The event count includes folded rows.

The middle pane shows the selected event first, followed by the remaining decoded fields. Use `Shift+PgUp/PgDn` to page through details and `PgUp/PgDn` to scroll HEX independently. When filtering or excluding objects, press `→` to inspect the full original packet.

Press `T` in Log Viewer or Activity, enter a local time such as `12:03:15`, then press `Enter` to select the first visible packet or event at or after that time. To [filter by time](src/plugins/utils/recording/README.md#navigate-by-time), use `Tab` to add an end time. Press `Esc` in the log to clear the range.

Press `O` to browse objects and `/` to search by name or ID. The first match is selected as you type. Use `↑` and `↓` to choose another match. Press `Enter` to pin and inspect it, `Tab` to keep the filtered list or `Esc` to clear the search.

In the object list, use `Space` to pin an object and `Tab` to follow its changes. Use `X` to exclude an object, `Shift+X` for its type and `E` to restore exclusions. On a GUID, serial or entity ID, `F` filters both views and `Esc` clears the filter.

In Object Observer, `H` switches between events and property history. Press `G` to expand or fold changes from one update. Use `Enter` to switch between state and history. Select a field with `↑↓` and press `/` to see only changes to that property. Press `Esc` to clear the field filter.

Long field names and values wrap. A wrapped field name also appears above the tables when selected. If a value is taller than the pane, `↑↓` and `PgUp`/`PgDn` scroll through it before moving to another row.

Press `Ctrl+S` to [save a session and replay it offline](src/plugins/utils/recording/README.md) with the original packet timing.

On top of Tentacli, you can build automated clients that share a common context.  
The context (`anymap2`) is shared across all plugins and connections, used to store protocol state and processing logic, and is available for both read and write access at runtime (`Arc<RwLock<CtxMap>>`).

Tentacli can be used, for example:
- as a protocol visualization tool
- as a testbed for servers using controlled clients
- as a foundation for specialized protocol clients

The architecture does not lock you into a fixed set of use cases — what you build is defined by the plugins you write and the packet processing logic you attach.

## History

Tentacli began as a console-based World of Warcraft client, built to study protocol behavior from the client side.

As development progressed, recurring patterns became clear:

- connection management
- packet framing and parsing
- protocol semantics
- event propagation
- UI and automation

These patterns were extracted into a generic, protocol-agnostic runtime.  
The result is a framework capable of hosting multiple independent TCP/UDP connections, each extended through modular, reusable plugins.

---

## How Tentacli Is Structured

The core coordinates three types of plugins and automatically reconnects after temporary network failures. Each network plugin can customize its [retry policy](src/client/reconnect.rs).

Built-in plugins live in [games](src/plugins/games), [ui](src/plugins/ui) and [utils](src/plugins/utils). Existing Rust imports still work. You can point `TENTACLI_CONFIG_DIR` at `src/plugins` or keep using a profile with paths such as `wow/wotlk/connection.toml`. A file directly under the selected profile takes precedence over a grouped copy.

---

### Network plugin

Used to establish a connection to a server and define how the protocol is handled.

Responsible for:
- establishing the connection to the server
- selecting the transport (TCP / UDP)
- reading the raw byte stream from the socket
- extracting packets from the incoming buffer
- serializing packets for transmission

Internally, it spawns two asynchronous tasks:
- `read_task` — reads data from the socket, accumulates a buffer, and extracts packets
- `write_task` — receives packets from the core and sends them to the server

Each network plugin operates under its own label (`ServerLabel`).  
Labels must be unique. `Client::run` returns an error at startup if two network plugins share a label.

---

### Processor plugin

Extends a specific network plugin.

It does not participate in the connection itself. Instead, it provides:
- parsers for specific packet types
- groups of protocol logic handlers
- generators for outgoing packets and requests
- logic for reading from and modifying the shared context

Processor plugins attach to a network plugin by matching its `ServerLabel` and are inserted into the shared packet processing pipeline.

Implement `ProcessorPlugin::activity_source` to show events in Activity. Use `Activity::participant` to add IDs and types from the packet. For a fixed list of types, set `object_types` to `Cow::Borrowed(&["Player"])`. Set `path` to the field in JSON and `offsets_info`, or leave it empty for an opaque packet. Use `Activity::group_by` for frequent updates, passing the action, the affected participant's ID, its display name and an optional position. Leave independent events ungrouped. Keep technical traffic such as ping and time sync in Packets. Use `Activity::awaiting_name` and `PacketActivity::identified` to attach a later name reply to an appearance on the same connection.

---

### Core plugin

Acts as the system coordinator.

A core plugin:
- receives signals from all processor plugins
- can send control signals and responses back to network plugins
- can implement higher-level logic for routing and handling those signals

It does not work with raw bytes or protocol data directly, but operates on events and processing results (`HandlerOutput`, `Echo`, `Request`).

---

## Doctor mode

Tentacli provides a built-in diagnostic mode to inspect the current build and runtime environment:

```bash
cargo run --no-default-features --features <your features> -- doctor

# or

./tentacli doctor
```

It reports:
- Enabled build features
- Registered plugins (network / processor / core)
- Wiring between processors and network plugins
- Configuration resolution context (env, OS config dir, working directory)
- This is useful for debugging misconfigured builds, missing plugins, or unexpected config resolution.

## Get involved

Found a packet Tentacli can’t decode? [Open an issue](https://github.com/tench-rt/tentacli/issues/new/choose) with the protocol, client version, and opcode. Pull requests for new decoders and plugins are welcome.

Have an idea for a plugin? [Join us on Discord](https://discord.gg/tgEdFD8V22) and read the server rules before posting.

## Support Tentacli

Tentacli is free and open source. A ⭐ on GitHub helps others find it.

If Tentacli saved you an evening of debugging, you can [buy me a coffee on Ko-fi](https://ko-fi.com/tenchrt). It helps me keep the packet decoders up to date. Thank you!

## License

[Apache License 2.0](LICENSE) · [Notice](NOTICE)
