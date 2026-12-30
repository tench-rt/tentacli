# Tentacli

Tentacli is a Rust framework for exploring game network protocols. It connects to one or more servers as a client, decodes packets and tracks changes in the game world. You can [record a session and replay it offline](src/plugins/utils/recording/README.md).

## Supported protocols

<table>
  <thead>
    <tr>
      <th width="400" align="left">Game</th>
      <th width="400" align="left">Version&nbsp;/&nbsp;protocol</th>
      <th width="400" align="left">Transport</th>
      <th width="400" align="left">Connection</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><a href="src/plugins/games/wow/wotlk/PROTOCOL.md"><strong>WoW&nbsp;WotLK</strong></a></td>
      <td>3.3.5a&nbsp;(12340)</td>
      <td>TCP</td>
      <td><a href="src/plugins/games/wow/wotlk/connection.toml">Login&nbsp;→&nbsp;realm</a></td>
    </tr>
    <tr>
      <td><a href="src/plugins/games/uo/PROTOCOL.md#connecting-to-a-shard"><strong>UO&nbsp;Classic</strong></a></td>
      <td>7.0.115.0</td>
      <td>TCP</td>
      <td><a href="src/plugins/games/uo/connection.toml">Unencrypted&nbsp;shard</a></td>
    </tr>
    <tr>
      <td><a href="src/plugins/games/openarena/PROTOCOL.md"><strong>OpenArena</strong></a></td>
      <td>71&nbsp;/&nbsp;68&nbsp;(legacy)</td>
      <td>UDP</td>
      <td><a href="src/plugins/games/openarena/connection.toml">Spectator</a></td>
    </tr>
    <tr>
      <td><a href="src/plugins/games/cs16/"><strong>CS&nbsp;1.6</strong></a></td>
      <td>GoldSrc&nbsp;48</td>
      <td>UDP</td>
      <td><a href="src/plugins/games/cs16/connection.toml">HLTV&nbsp;or&nbsp;idle&nbsp;player</a></td>
    </tr>
    <tr>
      <td><a href="src/plugins/games/barony/README.md"><strong>Barony</strong></a></td>
      <td>v5.0.2</td>
      <td>UDP</td>
      <td><a href="src/plugins/games/barony/connection.toml">Direct&nbsp;IP&nbsp;lobby</a></td>
    </tr>
    <tr>
      <td><a href="src/plugins/games/mindustry/"><strong>Mindustry</strong></a></td>
      <td>v8&nbsp;(160.9)</td>
      <td>TCP&nbsp;+&nbsp;UDP</td>
      <td><a href="src/plugins/games/mindustry/connection.toml">One&nbsp;player&nbsp;slot</a></td>
    </tr>
    <tr>
      <td><a href="src/plugins/games/necesse/"><strong>Necesse</strong></a></td>
      <td>1.4.1&nbsp;(27470417)</td>
      <td>UDP</td>
      <td><a href="src/plugins/games/necesse/connection.toml">One&nbsp;slot&nbsp;at&nbsp;spawn</a></td>
    </tr>
    <tr>
      <td><a href="src/plugins/games/terraria/"><strong>Terraria</strong></a></td>
      <td>PC&nbsp;1.4.6.2&nbsp;(329)</td>
      <td>TCP</td>
      <td><a href="src/plugins/games/terraria/connection.toml">One&nbsp;slot&nbsp;at&nbsp;spawn</a></td>
    </tr>
    <tr>
      <td><a href="src/plugins/games/tes3mp/"><strong>Morrowind</strong></a></td>
      <td>TES3MP&nbsp;0.8.1</td>
      <td>UDP</td>
      <td><a href="src/plugins/games/tes3mp/connection.toml">Passive observer in one player slot</a></td>
    </tr>
    <tr>
      <td><a href="src/plugins/games/windward/"><strong>Windward</strong></a></td>
      <td>1706170&nbsp;/&nbsp;TNet&nbsp;12</td>
      <td>TCP</td>
      <td><a href="src/plugins/games/windward/connection.toml">Spectator or player</a></td>
    </tr>
  </tbody>
</table>

![Tracking a skeleton’s health in Barony and tracing the last hit to its packet in JSON and HEX](https://raw.githubusercontent.com/tench-rt/tentacli/gh-pages/tentacli-barony.gif)

[Watch the full Barony walkthrough (3:33)](https://tench-rt.github.io/tentacli/)

The [terminal UI](src/plugins/ui/tui) is optional. You can build your own interface or embed Tentacli's [game plugins](src/plugins/games) in your application.

## Get involved

Found a packet Tentacli can’t decode? [Open an issue](https://github.com/tench-rt/tentacli/issues/new/choose) with the protocol, client version, and opcode. Pull requests for new decoders and plugins are welcome.

Have an idea for a plugin? [Join us on Discord](https://discord.gg/tgEdFD8V22) and read the server rules before posting.

## Support Tentacli

Tentacli is free and open source. A ⭐ on GitHub helps others find it.

If Tentacli saved you an evening of debugging, you can [buy me a coffee on Ko-fi](https://ko-fi.com/tenchrt). It helps me keep the packet decoders up to date. Thank you!

## License

[Apache License 2.0](LICENSE) · [Notice](NOTICE)
