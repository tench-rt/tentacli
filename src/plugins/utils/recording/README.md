# Record and replay a session

In a live TUI, press **Ctrl+S** and **Enter** to save a `.ten` file. Type a path to replace the suggested name. The session keeps running. Existing files are never overwritten.

For WoW WotLK, record directly to a file and replay it offline with these commands.

```sh
cargo run -- --record session.ten
cargo run --features replay -- --replay session.ten
```

For OpenArena, use the same game feature on both runs. Replace `oa` with `uo` for Ultima Online.

```sh
cargo run --no-default-features --features oa,tui -- --record arena.ten
cargo run --no-default-features --features oa,tui,replay -- --replay arena.ten --fast
```

- `--replay` preserves millisecond intervals by default. Use `--fast` to skip delays. Enable all games present in the file.
- Replay feeds incoming packets through their processors and displays recorded replies. It opens no game connections. Local game assets can enrich names and descriptions.
- A WoW replay build also reads `World.log`. Activity can show recorded client requests such as `CMSG_USE_ITEM` alongside server events. Replay decodes these requests without sending them. With no CLI path, [replay.toml](../replay/replay.toml) selects the file and speed. Legacy log filters apply only to text files.
- For a headless client, enable `recording` explicitly. The `tui` feature already includes it.

## What gets saved

Each game's `connection.toml` has a `[recording]` section. `start_at` includes the named packet on each connection. `exclude` skips exact packet names. Keep the initial state and updates needed by later packets, especially OpenArena delta snapshots.

| Plugin | Default start |
| --- | --- |
| [WoW](../../games/wow/wotlk/connection.toml) | `SMSG_LOGIN_VERIFY_WORLD` |
| [UO](../../games/uo/connection.toml) | `LOGIN_CONFIRM` |
| [OpenArena](../../games/openarena/connection.toml) | `SVC_GAMESTATE` |

Login connections and known authentication packets are excluded even with custom settings. **Treat session files as private.** They can contain chat, player names and server data. TUI filters and object exclusions only affect the display.

If the live terminal falls behind, `UI updates missed` counts skipped notifications. These can be packet batches or internal state changes. The recorder uses a separate queue. Save the session with `Ctrl+S` and replay it to inspect packets that the live view missed.

## Navigate by time

Press `T` in Log Viewer or Activity during a live session or replay. Use the local time displayed in the log. You can enter a minute (`12:03`), a second (`12:03:15`) or a timestamp with milliseconds (`12:03:15.250`). For sessions spanning multiple days, prefix the time with a date, for example `2026-01-02 00:01:15`.

- Enter **From** and press `Enter` to jump to the first visible packet or event at or after that time. The selection stays in place as new packets arrive. Use `End` to follow the latest entry again.
- Press `Tab` to add **To** before pressing `Enter` to filter both views. The end includes the entire unit you typed. For example, `12:03:15` includes entries through `12:03:15.999`.
- Press `Esc` inside the dialog to cancel. In the log, `Esc` clears the time range and retains the selected packet and any object filter.

Time navigation uses the retained history. It does not change playback speed or the contents of the recording.

## Long sessions

[recording.toml](recording.toml) controls storage. Defaults are 128 MiB of memory budget and 512 MiB per disk store. The TUI keeps recent pages in memory and loads older packets, including JSON and HEX, on demand. Object filters search the retained pages. The memory budget covers history and capture buffers. Decoding, live world state and other process allocations take additional space.

| Mode | Recording | Older TUI pages |
| --- | --- | --- |
| `temporary` (default) | Starts in RAM, spills to a private temporary file, removed on exit | Temporary files |
| `persistent` or `--record` | Writes directly to a new file | Temporary files |
| `memory` | Stays in RAM until explicitly saved | Expire when memory fills |

The recording stops visibly at its limit and keeps completed blocks. The separate TUI cache expires the oldest pages when full and shows an expired count. A saved copy uses additional disk space. Interrupted recordings can be replayed up to the last complete block.

The [TEN format](../session/ten/FORMAT.md) stores indexed blocks. Game plugins opt in through [`NetworkPlugin::session_profile()`](../../../client/plugin.rs). The network label identifies the stream. Login plugins leave the default `None`.
