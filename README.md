# CS 116A Final Project: Accelerated Ray Tracing

Angelo Abellan and Noah Park. Rust ray tracer with BVH acceleration and
tile-based multithreading.

## Running

Always use `--release`; debug builds are 10-50x slower.

```sh
cargo run --release                    # Earth scene, all cores (needs earth-map.jpg)
cargo run --release -- earth --threads 4 --tile 16
cargo run --release -- bench           # thread/triangle benchmark
cargo run --release -- garage          # hero image: both cars in the garage
cargo run --release -- explore         # fly the camera around the garage live
cargo run --release -- help
cargo test --release
```

## Multithreaded tile rendering (`src/render.rs`)

- `render` is the original single-threaded renderer, kept as the reference.
- `render_tiled(camera, scene, film, threads, tile_size)` splits the image into
  `tile_size x tile_size` tiles (`make_tiles`) and renders them in parallel on a
  rayon thread pool with exactly `threads` workers. rayon's work stealing hands
  out tiles dynamically, so tiles with heavy geometry don't leave threads idle.
- Each tile renders into its own pixel buffer, so threads never write to shared
  memory. Buffers are copied into the `Film` after all tiles finish. No locks.
- Both paths call `trace_pixel`, so the output is bit-identical. The test
  `tiled_render_matches_single_threaded` checks this for several thread counts and
  tile sizes, including 1px tiles and one tile larger than the image.
- `Shape` now requires `Send + Sync` so `&Scene` can be shared across threads.
  New shapes (BVH nodes, etc.) must not use `Rc`/`RefCell`.

## Benchmarking (`src/bench.rs`)

```sh
cargo run --release -- bench \
    --threads 1,2,4,8 --tris 1000,5000,10000 --size 400x300 --runs 3 --save
cargo run --release -- bench --obj models/sti.obj,models/integra.obj
```

For each scene it renders the single-threaded reference once, then times
`render_tiled` for each thread count (median of `--runs`), reports speedup
vs. 1 thread, and checks that every image matches the reference pixel for pixel.
Results go to `bench_results.csv` (`--csv` to change it). `--save` writes
`bench_<scene>.png`.

- `--tris` scenes are tessellated UV spheres (`src/mesh_gen.rs`) with the
  requested triangle count on a ground plane, with 2 lights and shadows.
- `--obj` loads OBJ files (e.g. the car models), auto-scaled to fit the same
  camera. The OBJ loader needs triangulated faces with vertex normals.
- Speedup past the number of physical cores flattens out, so note the CPU
  core count (printed at the top) when reporting 8-thread results.
- Without a BVH, every ray tests every triangle, so keep triangle counts small
  for brute-force runs. 10k triangles at 400x300 takes ~15 s per frame on 1 thread, and the default `bench` run takes about 3 minutes on a 4-core machine.

### Hooking in the BVH

`PolyMesh::hit` currently does a linear search over all triangles. A BVH
built over the mesh triangles plugs in there without touching the
renderer or benchmark code. To compare brute force against the BVH in the benchmark,
add an accel option to `BenchConfig` and run each scene both ways; the existing
`Film::diff_count` can do the BVH vs. brute-force image check.

## Garage hero scene (`src/garage.rs`)

```sh
cargo run --release -- garage                         # 1280x720, ~10k-triangle cars
cargo run --release -- garage --detail 50000 --size 1920x1080 --out hero.png
cargo run --release -- garage --detail full          # very slow without the BVH
```

A two-car garage built from planes (floor, walls, ceiling, door) and box
meshes (`mesh_gen::box_mesh`: workbench, pegboard, tool chest, shelving,
tires, parking blocks, light fixtures), lit by two overhead lights and a
front key light, all with hard shadows. The 2020 Subaru WRX STI is white and
the 2000 Acura Integra sedan is silver (`CARS` in `garage.rs` sets position,
angle and paint color).

Each car is split into one OBJ per material group so each gets its own Phong
material: `body` (paint), `metal` (rims, chrome, brake discs), `dark` (tires,
grilles, trim), `glass` (opaque tinted windows) and `lamp` (head/tail lights).

| `--detail` | STI triangles | Integra triangles |
|---|---|---|
| `10000` (default) | 9,997 | 9,997 |
| `50000` | 49,994 | 24,766 (full; no 50k version) |
| `full` | 138,446 | 24,766 |

`models/<car>/<detail>/all.obj` is the whole car as one mesh, for
`bench --obj` (for example `--obj models/sti/10000/all.obj,models/integra/full/all.obj`).

Render times on a 4-core cloud machine with brute force (no BVH), 10k cars:
384x216 in about 34 s, 1280x720 in about 6-7 minutes. A good before/after BVH comparison.

Pick a camera with the viewer below, then pass it to `garage`:

```sh
cargo run --release -- garage --eye 0.33,1.25,6.71 --target -2.36,0.97,5.40 --fov 40 \
    --detail 50000 --size 1920x1080 --out hero.png
```

### Interactive viewer (`src/viewer.rs`)

```sh
cargo run --release -- explore                       # 960x540 window, 10k cars
cargo run --release -- explore --size 1280x720 --detail 50000
```

| Key | Action |
|---|---|
| W A S D | move (hold Shift to go faster) |
| Q / E | down / up |
| mouse drag or arrow keys | look around |
| scroll wheel or Z / X | zoom (field of view) |
| R | reset to the hero camera |
| P | print the camera as a `garage` command and save it to `camera.txt` |
| Enter | save the current window as `explore_N.png` |
| Esc | quit |

While the camera moves, frames are traced at low resolution without
shadows and drawn with big pixels; the pixel size adapts so each frame takes
about 60 ms. When the camera stops for 0.15 s, a background thread sharpens
the image: first half resolution with shadows, then full resolution (the
same shading as `garage`). Moving again cancels the sharpening at the next
16 px tile. The window title shows which pass is running and its progress.
On a 4-core machine with the 10k cars, the half-res pass takes about 6 s and
full res about 20 s at 960x540.

To be usable without the BVH, the viewer wraps each mesh in a single
bounding-box test (`garage::BoundedMesh`), so rays that miss a car or prop skip
its triangles. It is one box per mesh, not a hierarchy. `garage` and `bench`
do not use it, so they stay brute force for the BVH comparison.

The window uses the `minifb` crate (default `viewer` feature). On a machine
without a display, build with `--no-default-features`.

### Converting the car models (`tools/convert_car.py`)

```sh
pip install trimesh fast-simplification numpy scipy
python tools/convert_car.py sti/scene.gltf models/sti --length 4.595 \
    --targets 10000,50000 --drop "Engine|Interior"
python tools/convert_car.py integra/scene.gltf models/integra --length 4.525 --targets 10000
```

The script reads the Sketchfab glTF download, sorts meshes into the material
groups by material name, scales the car to its real length in meters (STI
4.595 m, Integra sedan 4.525 m), puts the tires on y = 0 with the length on z,
welds vertices, decimates with quadric simplification for each `--targets`
count, and writes `v`/`vn`/`f v//vn` OBJ files with smooth normals split at
creases sharper than 35 degrees. Because the renderer has no transparency, the
windows are opaque, so the STI's hidden engine bay and interior (87,932 triangles of
the original 226,378) are dropped with `--drop`.

## Third-party assets

Car models (converted, decimated and recolored for this project):

- **Subaru WRX STI:** "2018 Subaru WRX STI"
  (https://sketchfab.com/3d-models/2018-subaru-wrx-sti-96a423cba0ff4a7f82aee9d885abb9af)
  by Ddiaz Design (https://sketchfab.com/ddiaz-design), licensed under
  CC-BY-NC-SA-4.0 (http://creativecommons.org/licenses/by-nc-sa/4.0/).
  The 2018-2021 WRX STI share the same body, so it stands in for the 2020 car.
  Our modified versions in `models/sti/` are shared under the same license.
- **Acura Integra sedan:** "Honda Integra (DB8) Type-R"
  (https://sketchfab.com/3d-models/honda-integra-db8-type-r-06f0eba84e9745e9aec41a985ccac915)
  by Myedsu (https://sketchfab.com/myedsu), licensed under CC-BY-4.0
  (http://creativecommons.org/licenses/by/4.0/). Same 1994-2001 sedan body
  as the 2000 Acura Integra, with the Japanese-market front end.
