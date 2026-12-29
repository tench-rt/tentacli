# WotLK demo

`./scripts/demo.sh` runs the TUI in a Linux pseudo-terminal and replays the synthetic [world.log](world.log) offline. The [Barony walkthrough](https://tench-rt.github.io/tentacli/) is published separately from `gh-pages`.

The script writes `tentacli.gif` and `screenshots/*.png` under `target/demo/` or `$CARGO_TARGET_DIR/demo/`. Use `--output DIR` to change the destination and `--speed 1.25` to speed up the GIF. Rendering uses DejaVu Sans and DejaVu Sans Mono.

Edit `walkthrough()` in [record.py](record.py) to change the sequence. For example, `shot(UP, 500, expect='"Health"', name="health")` waits for `"Health"`, holds the frame for 500 ms and exports `health.png`.

Keep the fixture synthetic. Frame checks can miss private data in real server logs.
