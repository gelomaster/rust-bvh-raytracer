#!/usr/bin/env bash
# Re-times every render in the README/poster on this machine and re-renders the images.
set -euo pipefail
LOG=results/mac_timings_log.txt
R=target/release/renderer
cargo build --release
{ echo "== machine"; sysctl -n machdep.cpu.brand_string; sysctl -n hw.ncpu; date; } | tee "$LOG"
run() { echo "" | tee -a "$LOG"; echo "== $*" | tee -a "$LOG"; "$R" "$@" 2>&1 | tee -a "$LOG"; }
run garage --fast --detail 10000 --no-bvh --out images/before_brute_force.png
run garage --fast --detail 10000 --out images/after_bvh.png
run garage --fast --out images/realism_before.png
run garage --out images/realism_after.png
run garage --size 1920x1080 --spp 64 --eye 3.4,1.5,4.4 --target -0.4,0.5,-0.4 --fov 42 --out images/hero.png
TMP=$(mktemp -d)
for T in 4 8 16 32 64 128 256; do
  run bench --threads 1,8 --runs 7 --tile "$T" --size 800x600 --tris 100000 --obj models/sti/full/all.obj --brute-max 0 --csv "$TMP/tile_$T.csv"
done
head -n 1 "$TMP/tile_4.csv" > results/tile_sweep_mac.csv
for T in 4 8 16 32 64 128 256; do tail -n +2 "$TMP/tile_$T.csv" >> results/tile_sweep_mac.csv; done
echo "== done $(date)" | tee -a "$LOG"
