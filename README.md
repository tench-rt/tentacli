# Tentacli

Tentacli is a Rust framework for exploring game network protocols. It connects directly to one or more servers as a client, decodes the packets it exchanges with them and tracks changes in the game world.

## Supported protocols

| Game | Version or protocol | Transport | Cargo feature | How Tentacli joins |
| --- | --- | --- | --- | --- |
| [**WoW WotLK**](src/plugins/games/wow/wotlk/PROTOCOL.md) | 3.3.5a · build 12340 | TCP | [`wow-wotlk`](src/plugins/games/wow/wotlk/connection.toml) | Login server, then realm |
| [**Ultima Online Classic**](src/plugins/games/uo/PROTOCOL.md#connecting-to-a-shard) | 7.0.115.0 | TCP | [`uo`](src/plugins/games/uo/connection.toml) | Unencrypted shard connection |
| [**OpenArena**](src/plugins/games/openarena/PROTOCOL.md) | 71 · 68 (legacy) | UDP | [`oa`](src/plugins/games/openarena/connection.toml) | Spectator |
| [**Barony**](src/plugins/games/barony/README.md) | v5.0.2 | UDP | [`barony`](src/plugins/games/barony/connection.toml) | One Direct-IP lobby slot |
| [**Mindustry**](src/plugins/games/mindustry/) | v8 · build 160.9 | TCP + UDP | [`mindustry`](src/plugins/games/mindustry/connection.toml) | One player slot, no controls |
| [**Terraria**](src/plugins/games/terraria/) | PC 1.4.6.2 · `Terraria329` | TCP | [`terraria`](src/plugins/games/terraria/connection.toml) | One player slot at spawn |

![Filtering packets by GUID and tracking an NPC in Tentacli's Object Viewer and Object Observer](https://github.com/user-attachments/assets/75445232-e7ce-4ebf-b109-a9a29fc2fffe)

The [terminal UI](src/plugins/ui/tui) shown above is optional. You can build your own UI as a plugin or embed Tentacli in your application without a UI.

## How Tentacli works

Tentacli began as a console client for World of Warcraft. Today, [game plugins](src/plugins/games) share the same [connection management](src/client/reconnect.rs) and [session recording and replay](src/plugins/utils/recording/README.md) tools.

- **Network plugins** manage TCP or UDP connections and split incoming data into packets.
- **Processor plugins** decode packets, track game state and identify events.
- **Core plugins** coordinate the connections and route events between plugins.

## Get involved

Found a packet Tentacli can’t decode? [Open an issue](https://github.com/tench-rt/tentacli/issues/new/choose) with the protocol, client version, and opcode. Pull requests for new decoders and plugins are welcome.

Have an idea for a plugin? [Join us on Discord](https://discord.gg/tgEdFD8V22) and read the server rules before posting.

## Support Tentacli

Tentacli is free and open source. A ⭐ on GitHub helps others find it.

If Tentacli saved you an evening of debugging, you can [buy me a coffee on Ko-fi](https://ko-fi.com/tenchrt). It helps me keep the packet decoders up to date. Thank you!

## License

[Apache License 2.0](LICENSE) · [Notice](NOTICE)
