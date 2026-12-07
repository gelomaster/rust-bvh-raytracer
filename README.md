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
cargo run --release -- garage                         # 1280x720, full-detail cars
cargo run --release -- garage --detail 50000 --size 1920x1080 --out hero.png
cargo run --release -- garage --detail 10000         # simplified cars (for brute-force comparisons)
```

A two-car garage built from planes (floor, walls, ceiling, door) and box
meshes (`mesh_gen::box_mesh`: workbench, pegboard, tool chest, shelving,
tires, parking blocks, light fixtures). The 2020 Subaru WRX STI is white and
the 2000 Acura Integra sedan is silver (`CARS` in `garage.rs` sets position,
angle and paint color).

Each car keeps its original materials: one OBJ per glTF material in
`models/<car>/<detail>/parts/`, listed in `materials.txt` with the base
color, metallic, roughness, transparency and base-color texture from the
model file (`garage::part_material` turns those into the ray tracer's
materials). Only the body paint is recolored. Textures (badges, grilles,
headlights, license plates, interior, rims, tires) are in
`models/<car>/textures/` and are mapped with the OBJ `vt` coordinates;
transparent texels in badges and grille mesh cut holes in the surface.

The hero render (`garage::hero_settings`) turns on features the Earth scene
and the benchmarks leave off (`scene::RenderSettings`, defaults = original renderer):

- **Antialiasing:** 16 jittered rays per pixel (`--spp`, rounded down to a square).
- **Soft shadows:** the lights are rectangles (`PointLight::area`): a long one
  under each ceiling tube and a big key light by the door; each shadow ray goes
  to a random point on the light.
- **Glossy paint and metal:** Fresnel (Schlick) reflection rays on top of the
  Phong shading. Clear-coat paint reflects about 5% straight on and much more at
  grazing angles; metals tint their reflection with their color. The floor has
  a blurry epoxy reflection.
- **See-through glass:** thin glass passes light straight through (tinted) and
  reflects the rest. Shadow rays pass through glass too.
- **Ambient occlusion** darkens creases and the floor under the cars, and the
  ceiling fixtures glow so the paint reflects them.
- **Tone mapping:** a filmic curve plus sRGB gamma instead of a plain clamp.

Random numbers are seeded per pixel, so the tiled multithreaded render still
matches the single-threaded one exactly (tested in `render.rs`).
`garage --fast` renders the old look (1 ray per pixel, hard shadows).

| `--detail` | STI triangles | Integra triangles |
|---|---|---|
| `10000` | 13,093 | 10,235 |
| `50000` | 50,060 | 24,766 (full; no 50k version) |
| `full` (default) | 194,510 | 24,766 |

`models/<car>/<detail>/all.obj` is the whole car as one untextured mesh, for
`bench --obj` (for example `--obj models/sti/10000/all.obj,models/integra/full/all.obj`).

With the BVH, `garage --detail full` at 1280x720 takes about 2 minutes on a
4-core cloud machine at 16 rays per pixel (`--spp 4` is about 4x faster for
previews, `--fast` about a second).

Pick a camera with the viewer below, then pass it to `garage`:

```sh
cargo run --release -- garage --eye 0.33,1.25,6.71 --target -2.36,0.97,5.40 --fov 40 \
    --detail 50000 --size 1920x1080 --out hero.png
```

### Interactive viewer (`src/viewer.rs`)

```sh
cargo run --release -- explore                       # 960x540 window, full-detail cars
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
about 60 ms. Moving frames already use the hero materials, see-through glass
and one bounce of reflections. When the camera stops for 0.15 s, a background
thread sharpens the image: first a half-resolution preview with soft shadows
and reflections, then full resolution, adding one jittered ray per pixel per
pass and showing the running average. After 16 passes it has the same quality
as `garage`. Moving again cancels the sharpening at the next 16 px tile. The
window title shows which pass is running and how many rays per pixel are done.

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
    --targets 10000,50000 --drop "Engine"
python tools/convert_car.py integra/scene.gltf models/integra --length 4.525 --targets 10000
```

The script reads the Sketchfab glTF download and writes one OBJ per original
material (`v`/`vt`/`vn`, `f v/vt/vn`) plus `materials.txt` and the base-color
textures. It scales the car to its real length in meters (STI 4.595 m,
Integra sedan 4.525 m) and puts the tires on y = 0 with the length on z.
`full` keeps the original triangles and normals; each `--targets` count is
decimated per material with quadric simplification, taking UVs from the
nearest original vertex. Parts matching `--hidden` (default `interior`, only
seen through the glass) are simplified 6x harder so the body keeps its shape.
With the BVH the full cars render about as fast as the simplified ones, so
`full` is the default. Materials matching `--paint` (default `paint`) are
the body paint that the scene recolors. Only the STI's engine (hidden under
the closed hood) is dropped; the interior stays because the windows are
see-through now.

## Third-party assets

Car models (converted and decimated for this project; only the body paint is recolored):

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
