# Record and replay a session

In the live TUI, `Ctrl+S` then `Enter` saves a `.ten` snapshot. Recording continues. To write directly to a new file, use `--record` with an optional path. Neither method overwrites existing files.

```sh
cargo run --no-default-features --features cs16,tui -- --record match.ten
cargo run --no-default-features --features cs16,tui,replay -- --replay match.ten --fast
```

For headless recording, replace `tui` with `recording`. For replay, enable every game in the file. Replay decodes incoming packets offline and displays outgoing packets without sending them.

## When recording starts

On each connection, the first matching incoming packet opens a new stream and becomes its first packet.

| Game | Cargo feature | Default start |
| --- | --- | --- |
| [WoW WotLK](../../games/wow/wotlk/connection.toml) | `wow-wotlk` | `SMSG_LOGIN_VERIFY_WORLD` |
| [UO Classic](../../games/uo/connection.toml) | `uo` | `LOGIN_CONFIRM` |
| [OpenArena](../../games/openarena/connection.toml) | `oa` | `SVC_GAMESTATE` |
| [CS 1.6](../../games/cs16/connection.toml) | `cs16` | `SVC_SERVERINFO` |
| [Barony](../../games/barony/connection.toml) | `barony` | First incoming packet |
| [Mindustry](../../games/mindustry/connection.toml) | `mindustry` | `STREAM_BEGIN` |
| [Terraria](../../games/terraria/connection.toml) | `terraria` | `PLAYER_INFO` |
| [Necesse](../../games/necesse/connection.toml) | `necesse` | First incoming packet |
| [Morrowind](../../games/tes3mp/connection.toml) | `tes3mp` | First incoming packet |
| [Windward](../../games/windward/connection.toml) | `windward` | `RESPONSE_ID` |

In the game's `connection.toml`, use `[recording]` to override the defaults. Add the section for Barony, Necesse or TES3MP if needed.

- `start_at` sets the first packet to save. CS 1.6 and OpenArena save the whole packet containing the start command.
- `exclude` skips exact packet names. You cannot exclude the start packet. Skipping a base snapshot can make later updates impossible to decode.

TUI filters only affect the display. WoW and UO skip login connections, but recordings can still contain chat, player names and server data.

## Timing

`--replay FILE` bypasses [replay.toml](../replay/replay.toml) and preserves packet timing. `--fast` skips delays while keeping timestamps.

Without a CLI path, replay reads `session_path` (alias `world_log_path`) and `realtime` from the config. `--fast` and `--realtime` override the timing. Only WoW `World.log` uses `opcodes` and `dedup`.

In Packets or Activity, `T` searches retained history without moving the replay clock.

- **From** jumps to the first visible entry at or after a local time. Use `End` to follow new entries again.
- Add **To** with `Tab` to filter both views. An end time of `12:03:15` includes entries through `12:03:15.999`. For multi-day sessions, include the date (`2026-01-02 00:01:15`).
- In the log, `Esc` clears the time range and keeps the object filter.

With both bounds set, press `O` to see the objects referenced by packets or events in the interval. The **TIME** label shows the active bounds. Object Viewer keeps the last known name, type and position even if an object left view. An ID with no retained state appears as **Unknown**.

Press `Enter` on an object to inspect its last known fields at the end of the range. Object Observer shows events and field changes within the interval, including changes to objects pinned after replay finished. It can use an earlier value to explain the first change. Press `O` to return to the log, then `Esc` to resume the current view. Live pins continue receiving updates while you browse history.

## Storage

In [recording.toml](recording.toml), `memory_mib` defaults to 128. The recorder uses a quarter of that budget before spilling to disk or stopping in memory mode. `disk_mib` defaults to 512 each for the recording and the TUI cache.

| Mode | Recording | Older TUI pages |
| --- | --- | --- |
| `temporary` (default) | Spills from RAM to a temporary file removed on exit | Temporary files |
| `persistent` or `--record` | Writes directly to a new file | Temporary files |
| `memory` | Stays in RAM until explicitly saved | Expire when RAM fills |

When full, the recorder stops and the TUI cache drops its oldest pages. An interrupted [TEN file](../session/ten/FORMAT.md) remains readable through the last complete block.

`UI updates missed` counts skipped display notifications. The recorder has its own queue. Save a snapshot to inspect packets the live view missed.
