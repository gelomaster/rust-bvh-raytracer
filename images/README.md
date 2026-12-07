# Images

All renders are full resolution and come from these commands, run from the
repository root with `cargo build --release` first.

| File | Command |
|---|---|
| `hero.png` | `renderer garage --size 1920x1080 --spp 64 --eye 3.4,1.5,4.4 --target -0.4,0.5,-0.4 --fov 42 --out images/hero.png` |
| `after_bvh.png` | `renderer garage --fast --detail 10000 --out images/after_bvh.png` |
| `before_brute_force.png` | `renderer garage --fast --detail 10000 --no-bvh --out images/before_brute_force.png` |
| `realism_before.png` | `renderer garage --fast --out images/realism_before.png` |
| `realism_after.png` | `renderer garage --out images/realism_after.png` |
| `bug_fixed.png` | `renderer garage --detail 10000 --spp 16 --eye -0.9,1.0,4.2 --target -1.6,0.5,0 --fov 38 --out images/bug_fixed.png` |
| `bug_torn_sti.png` | Same camera, with the STI converted the old way: `python tools/convert_car.py sti/scene.gltf <dir>/models/sti --length 4.595 --targets 10000 --drop Engine --hidden ""`, then the command above run from `<dir>` |
| `heatmap_bvh.png` | `renderer heatmap --out images/heatmap_bvh.png` |
| `heatmap_brute_force.png` | `renderer heatmap --no-bvh --out images/heatmap_brute_force.png` |
| `heatmap_*_labeled.png`, `heatmap_scale.png` | The heatmaps with their numbers written on, and the color scale, for the poster |
| `bvh_boxes.png` | `python3 tools/draw_bvh.py images/realism_after.png images/bvh_boxes.png` |
| `bench_*.png` | `python3 tools/plot_bench.py results/bench_results_mac.csv images --hardware "Apple M1 Pro (8 cores), macOS"` |

`renderer` is `target/release/renderer` (or `cargo run --release --`).
