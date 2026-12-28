# Barony

Observe a new four-player Direct-IP lobby in Barony v5.0.2. The observer uses one player slot.

Set `host` and `version` in [connection.toml](connection.toml) to match the host. Start the observer before the host starts the game.

```sh
cargo run --no-default-features --features barony,tui
```

Press `A` for Activity and `O` for objects. Search with `/` (try `vendor`, `breakable` or `trap`), pin with `Enter`, filter with `F` and save a session with `Ctrl+S`.

Game files are optional. The plugin checks the default Steam folder or `BARONY_DATA_DIR`. It reads local definitions, maps, generator entries in `log.txt` and matching multiplayer saves for follower names. `[map]` and `[inferred]` mark estimates. Host updates take priority.
