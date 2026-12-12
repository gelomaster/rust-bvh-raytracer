# Images

All renders are full resolution and come from these commands (timed on an
8-core Apple M1 Pro; `bash tools/mac_timings.sh` re-runs the timed ones), run from the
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
| `closeup_sti_front.png` | `renderer garage --spp 32 --eye -1.15,0.8,4.2 --target -1.3,0.5,2.2 --fov 30 --out images/closeup_sti_front.png` |
| `closeup_sti_wheel.png` | `renderer garage --spp 32 --eye -2.75,0.45,3.1 --target -2.3,0.35,1.3 --fov 30 --out images/closeup_sti_wheel.png` |
| `closeup_integra_front.png` | `renderer garage --spp 32 --eye 2.3,0.7,3.3 --target 1.7,0.55,1.9 --fov 30 --out images/closeup_integra_front.png` |
| `bench_ray_cost.png` | `renderer bench --threads 1 --runs 1 --tris 1000,10000,100000,1000000 --brute-max 0 --csv results/ray_cost.csv`, then `python3 tools/plot_bench.py results/ray_cost.csv images --charts cost` |
| `bench_tile_size.png` | `bash tools/mac_timings.sh` (runs `renderer bench --threads 1,8 --runs 7 --tile T --size 800x600 --tris 100000 --obj models/sti/full/all.obj --brute-max 0` for T = 4 ... 256 into `results/tile_sweep_mac.csv`), then `python3 tools/plot_tiles.py results/tile_sweep_mac.csv images/bench_tile_size.png --hardware "Apple M1 Pro (8 cores), macOS"` |
| `bvh_boxes.png` | `python3 tools/draw_bvh.py images/realism_after.png images/bvh_boxes.png` |
| `bench_*.png` | `python3 tools/plot_bench.py results/bench_results_mac.csv images --charts threads --hardware "Apple M1 Pro (8 cores), macOS"` and `python3 tools/plot_bench.py results/bench_brute_full_mac.csv images --charts time --time-threads 8 --hardware "Apple M1 Pro (8 cores), macOS"` |

`renderer` is `target/release/renderer` (or `cargo run --release --`).
