# Record the Tentacli demo

Run `./scripts/demo.sh` from the repository root on Linux. Use `--speed 1.25` for a faster GIF or `--output path` for a different output directory.

The script writes `target/demo/tentacli.gif` and eight PNGs under `target/demo/screenshots/`. It needs Rust, Python 3.9+, pip and the DejaVu Sans and Sans Mono fonts. Missing Python packages are installed under `target/demo/python/`.

The real TUI runs in a virtual terminal with a temporary config. Replay feeds it synthetic WotLK packets from `world.log` over loopback. Keep this fixture synthetic. The frame checks can catch common address and login fields, but cannot sanitize arbitrary server logs.

To show a new feature, add steps in `walkthrough()` in `record.py`. Each `shot` sends keys, optionally waits for visible text, and holds the frame for the specified milliseconds. Give it a name to export a PNG.
