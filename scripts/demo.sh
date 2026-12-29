#!/bin/sh
# Record the README walkthrough in an isolated replay build.
set -eu
cd "$(dirname "$0")/.."
target="${CARGO_TARGET_DIR:-target}"
build="$target/demo"
export PYTHONPATH="$build/python${PYTHONPATH:+:$PYTHONPATH}"
if ! python3 -c 'import pyte; from PIL import Image, ImageDraw, ImageFont' 2>/dev/null; then
    python3 -m pip install --target "$build/python" 'pyte==0.8.2' 'Pillow>=9.2'
fi
cargo build --quiet --target-dir "$target" --profile demo --config 'profile.demo.inherits="dev"' \
    --config profile.demo.debug=0 --config profile.demo.incremental=false \
    --no-default-features --features wow-wotlk,tui,replay
exec python3 -B scripts/demo/record.py "$build" "$@"
