# Barony v5.0.2

Join a new four-slot Direct IP lobby before the host starts the game. Tentacli occupies one slot. In [connection.toml](connection.toml), set `host` to the lobby address and match `version` exactly, including the leading `v`.

```sh
cargo run --no-default-features --features barony,tui
```

## Where object names come from

Tentacli looks for game files in the default Steam library. For a custom install, set `BARONY_DATA_DIR` to the Barony folder. Local maps and generator entries in `log.txt` help identify rooms and objects. Matching multiplayer saves can supply follower names.

- `[map]` marks objects identified from the local map.
- `[inferred]` marks deductions from related events, such as a pressure plate triggering a trap.

Host updates take precedence. [Recording and replay](../../utils/recording/README.md) work without local game files.
