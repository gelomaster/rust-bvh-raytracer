# CS 116A Final Project: Accelerated Ray Tracing of a Two-Car Scene

Angelo Abellan and Noah Park. Project F from the handout: a BVH and tile-based
multithreading for our Rust ray tracer, measured on scenes from 1k to 1M
triangles, with a hero image of a 2020 Subaru WRX STI and a 2000 Acura
Integra in a garage.

**Video:** [youtu.be/-gQyArHCw0k](https://youtu.be/-gQyArHCw0k) · **Poster:** [`poster/poster.pdf`](poster/poster.pdf) (source: [`poster/poster.pptx`](poster/poster.pptx))

![Hero image](images/hero.png)

_Hero image: 1920x1080, 64 rays per pixel, 219,276 car triangles, 8.1 min on an 8-core Apple M1 Pro._

## Who built what

| | Angelo Abellan | Noah Park |
|---|---|---|
| Core | Tile-based multithreaded renderer, benchmark harness and charts | AABBs, ray-box (slab) test, BVH build and traversal, BVH integration into `PolyMesh` |
| Validation | Tiled == single-threaded test for every thread count and tile size | BVH == brute-force tests and the per-scene pixel check in `bench` |
| Scene | Car model conversion, materials and textures, garage scene, lighting, distributed ray tracing for the hero image, interactive viewer | |
| Shared | Final scene and camera, comparison images, poster, README, video | Final scene and camera, comparison images, poster, README, video |

## Lectures this builds on

- **Bounding volume hierarchies:** AABBs, the slab test, median-split BVH (`aabb.rs`, `bvh.rs`).
- **Meshes and mesh rendering:** OBJ loading, Möller-Trumbore triangles, smooth vertex normals (`obj_reader.rs`, `triangle.rs`, `polymesh.rs`).
- **Texture mapping:** per-vertex UVs, bilinear sRGB texture lookup, alpha cut-outs (`texture.rs`, `polymesh.rs`).
- **Sampling and distributed ray tracing:** jittered antialiasing, area-light soft shadows, glossy reflections, ambient occlusion (`render.rs`).
- **Refraction and Fresnel:** Schlick reflectance on paint, metal, floor and thin glass (`render.rs`).
- Multithreading (rayon tiles) for speed (`render.rs`).

## Where the technique lives

| What | File and function |
|---|---|
| Ray vs box (slab test) | `src/aabb.rs` `Aabb::hit` |
| BVH build (median split) and traversal | `src/bvh.rs` `Bvh::build`, `Node::build`, `Node::trace` |
| BVH inside meshes, brute-force switch | `src/polymesh.rs` `PolyMesh::new`, `hit`, `without_bvh` |
| Tile-parallel renderer | `src/render.rs` `make_tiles`, `render_tiled`, `trace_pixel` |
| Benchmarks and BVH vs brute-force check | `src/bench.rs` `run` |
| Distributed ray tracing (AA, soft shadows, Fresnel, glass) | `src/render.rs` `trace_pixel`, `radiance_with`, `direct_light`, `fresnel` |
| Hero scene, materials, lights | `src/garage.rs` |
| Charts | `tools/plot_bench.py` |

## Build and run (from a clean clone)

Needs Rust (stable, edition 2024). Always use `--release`; debug builds are 10-50x slower.

```sh
git clone https://github.com/gelomaster/rust-bvh-raytracer
cd rust-bvh-raytracer
cargo test --release                      # unit tests, incl. BVH == brute force
cargo run --release -- garage --out garage.png # garage scene, ~1 min at 1280x720 (hero command below)
cargo run --release -- bench              # thread / triangle benchmark
cargo run --release -- explore            # fly the camera around the garage live
cargo run --release -- help               # every command and flag
```

The `explore` window uses the `minifb` crate (default `viewer` feature); on a
machine without a display, build with `--no-default-features`.

## Results

Measured with `renderer bench` (command in [Benchmarking](#benchmarking-srcbenchrs-angelo)).
Conditions: 800x600, 1 ray per pixel, 2 point lights with shadow rays, a
ground plane, 32 px tiles, median of 5 runs, on an Apple M1 Pro laptop (8 cores:
6 performance + 2 efficiency) running macOS, plugged in, with other apps closed.
Raw data: [`results/bench_results_mac.csv`](results/bench_results_mac.csv),
log: [`results/bench_log_mac.txt`](results/bench_log_mac.txt).

| Scene | Triangles | BVH build | Brute force, 1 thread | BVH, 1 thread | BVH speedup | BVH, 2 threads | BVH, 4 threads | BVH, 8 threads | Thread speedup (8) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Sphere | 960 | 0.0002 s | 5.22 s | 0.207 s | 25x | 0.104 s | 0.055 s | 0.036 s | 5.8x |
| Sphere | 10,200 | 0.002 s | 51.61 s | 0.320 s | 161x | 0.164 s | 0.087 s | 0.061 s | 5.2x |
| Sphere | 100,488 | 0.022 s | ~508 s (est.) | 0.439 s | ~1,160x (est.) | 0.222 s | 0.115 s | 0.070 s | 6.3x |
| Sphere | 1,002,000 | 0.243 s | ~85 min (est.) | 0.596 s | ~8,500x (est.) | 0.309 s | 0.159 s | 0.112 s | 5.3x |
| Integra (full) | 24,766 | 0.004 s | ~125 s (est.) | 0.169 s | ~740x (est.) | 0.096 s | 0.048 s | 0.038 s | 4.4x |
| STI (full) | 194,510 | 0.044 s | ~16 min (est.) | 0.278 s | ~3,500x (est.) | 0.142 s | 0.076 s | 0.053 s | 5.2x |

Rows marked est. were not timed brute force on 1 thread: they scale the
measured 10,200-triangle time linearly (51.61 s / 10,200 triangles = 5.06 ms
per triangle at 800x600), since brute force tests every triangle for every
ray. The two measured rows confirm the linear growth (10.6x the triangles,
9.9x the time).

**Brute force measured all the way to 1M triangles, on 8 threads.** Timing
1M triangles brute force on 1 thread would take about 85 min, so we ran the
full sphere series on 8 threads instead, 1 run each (same Mac, 800x600;
[`results/bench_brute_full_mac.csv`](results/bench_brute_full_mac.csv),
log: [`results/bench_brute_full_mac.txt`](results/bench_brute_full_mac.txt)).
This is the data in the BVH vs brute force chart below.

| Triangles | Brute force, 8 threads | BVH, 8 threads | BVH speedup | Differing pixels |
|---:|---:|---:|---:|---:|
| 960 | 0.886 s | 0.037 s | 24x | 0 |
| 10,200 | 9.46 s | 0.063 s | 150x | 0 |
| 100,488 | 99.9 s | 0.077 s | 1,303x | 0 |
| 1,002,000 | 957.7 s (16 min) | 0.129 s | 7,443x | 0 |

Brute force grows almost exactly 10x per 10x triangles (9.46 s, 99.9 s,
957.7 s), while the BVH only goes from 0.037 s to 0.129 s over a 1,000x
larger mesh.

- **BVH vs brute force:** every scene gives 0 differing pixels. Brute force
  grows linearly with the triangle count (10x the triangles, 10x the time),
  while the BVH time barely moves from 1k to 1M triangles (0.21 s to 0.60 s),
  because each ray only visits about log2(n) boxes.
- **Why: work per ray.** The renderer counts the box and triangle tests each
  camera ray makes (`Shape::ray_cost`, printed by `bench`). From 960 to
  1,002,000 triangles, a BVH ray goes from 13 to 31 box tests (one more level
  per doubling, about log2(n)) and stays at 4-6 triangle tests, while brute
  force tests all n triangles. These are counts, so they are the same on any
  machine ([`results/ray_cost.csv`](results/ray_cost.csv)).
- **Building the tree is cheap:** 0.24 s for 1M triangles, less than one
  render of the same mesh (0.60 s), so the BVH pays for itself on the first
  frame. The cars take 0.004 s and 0.044 s.
- **Threads:** 2 threads give 1.8-2.0x and 4 threads 3.5-3.8x, close to ideal.
  8 threads give 4.4-6.3x rather than 8x because 2 of the M1 Pro's 8 cores are
  slower efficiency cores and the threads share memory bandwidth. Every
  thread count produces the same image as the single-threaded reference.
- In the 1-thread table, brute force above 20,000 triangles is estimated
  (see above); the 8-thread table measures it all the way to 1M, and every
  scene is checked BVH == brute force.

![BVH vs brute force](images/bench_bvh_vs_brute.png)
![Work per ray](images/bench_ray_cost.png)
![Thread speedup](images/bench_thread_speedup.png)

**Tile size.** We swept the tile size from 4 to 256 px on 8 threads
([`results/tile_sweep_mac.csv`](results/tile_sweep_mac.csv), M1 Pro,
800x600, median of 7 runs). Up to 64 px the speedup stays between about 4.6x
and 6.2x (the differences are mostly run-to-run noise). Past that it falls off:
at 256 px an 800x600 image has only 12 tiles, so when a thread finishes its
last tile the others are still busy with theirs and cores sit idle (1.2x on
the STI, 2.3x on the sphere). Small tiles keep every core busy; we use 32 px
as the default.

![Tile size](images/bench_tile_size.png)

On the hero scene, the BVH takes the garage with 10k-triangle cars
(`garage --fast --detail 10000`, 1280x720, 1 ray per pixel, 8 threads) from
82.3 s with brute force to 1.57 s with the BVH (52x), with identical pixels.
This scene gains less than the 1M sphere because its cars only have 23,328
triangles (23,736 with the garage props); the speedup grows with the triangle
count.

For the full hero image (1920x1080, 64 rays per pixel, 219,276 car triangles) the
BVH render took 8.1 min (488.6 s). We did not run it brute force. Brute-force
time grows in step with the triangle count (10x the triangles took 10x the
time above), and the full-detail scene has 9.3x the triangles of the 10k
scene (219,684 vs 23,736, counting the 408 prop triangles), so the
1-ray garage would take about 761 s brute force on 8 threads, while the BVH renders it in
1.52 s (no slower than the 10k cars). That is about 500x, so the hero image
would take roughly **3 days** brute force on the same laptop (an estimate, not
a measurement). On 1 thread, as the original renderer ran, brute force is
about 5.8x slower than on 8 (51.6 s vs 8.95 s at 10,200 triangles in
`results/bench_results_mac.csv`), so one 1-ray 1280x720 frame of the
full-detail garage would take about 74 min (761 s x 5.8, also an estimate).

## Images

All images are full resolution in `images/`, rendered by the commands in
`images/README.md`.

| | |
|---|---|
| ![Start of project](images/before_brute_force.png) | ![End of project](images/realism_after.png) |
| **Start of project:** brute force, 1 ray per pixel, hard shadows, low-poly 10k cars (23,328 triangles): 82.3 s | **End of project:** BVH and distributed ray tracing, full-detail cars (219,276 triangles), 16 rays per pixel, soft shadows, reflections, glass: 53.8 s. Same camera, 1280x720, 8-core M1 Pro |

| | | |
|---|---|---|
| ![STI front](images/closeup_sti_front.png) | ![STI wheel](images/closeup_sti_wheel.png) | ![Integra front](images/closeup_integra_front.png) |
| STI grille and badges | STI wheel and front bumper | Integra headlights and plate |

Close-ups of the full-detail cars, 1280x720 at 32 rays per pixel. Every
original material and texture is kept; only the body paint is recolored.

![BVH boxes](images/bvh_boxes.png)

**The BVH over the STI** at depth 1 (2 boxes) and depth 7 (128 boxes), drawn
by `tools/draw_bvh.py`. A ray that misses a box skips every triangle inside it.

**BVH only, same settings:** the BVH changes speed, not pixels.

| | |
|---|---|
| ![Before](images/before_brute_force.png) | ![After](images/after_bvh.png) |
| **Before:** brute force, 82.3 s (1280x720, 1 ray per pixel, 23,328 car triangles, 8 threads) | **After:** BVH, 1.57 s (52x faster), same camera, identical pixels |

| | |
|---|---|
| ![Realism before](images/realism_before.png) | ![Realism after](images/realism_after.png) |
| **Hero scene, base renderer:** 1 ray per pixel, hard point-light shadows, no reflections (`garage --fast`) | **Hero scene, distributed ray tracing:** 16 jittered rays per pixel, area-light soft shadows, Fresnel reflections, see-through glass, textures (`garage`) |
| ![Bug](images/bug_torn_sti.png) | ![Fix](images/bug_fixed.png) |
| **Bug:** the 10k-triangle STI was simplified 5% evenly across every part, so the 55k-triangle interior used up the budget and the body tore apart | **Fix:** `tools/convert_car.py` simplifies the hidden interior 6x harder (`part_ratios`), so the body keeps its shape at the same triangle count |

## Implementation details

### Multithreaded tile rendering (`src/render.rs`, Angelo)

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
- `Shape` requires `Send + Sync` so `&Scene` can be shared across threads.

### Benchmarking (`src/bench.rs`, Angelo)

```sh
cargo run --release -- bench \
    --threads 1,2,4,8 --tris 1000,10000,100000,1000000 \
    --obj models/integra/full/all.obj,models/sti/full/all.obj \
    --size 800x600 --runs 5 --csv results/bench_results.csv
pip install matplotlib
python tools/plot_bench.py results/bench_results.csv images --hardware "<your CPU, cores>"
```

For each scene it times the BVH build, renders the single-threaded reference
once, then times `render_tiled` for each thread count (median of `--runs`),
reports speedup vs. 1 thread, and checks that every image matches the
reference pixel for pixel. Each scene is also rendered brute force (no BVH)
and compared with the BVH image; the run fails if any pixel differs. Brute
force is timed only up to `--brute-max` triangles (default 20,000), because
at 1M triangles it would take hours; larger scenes still get the BVH vs brute
force image check at 64x48. Results go to the CSV (`--csv`), `--save` writes
`bench_<scene>.png`, and `tools/plot_bench.py` draws the two charts.

- `--tris` scenes are tessellated UV spheres (`src/mesh_gen.rs`) with the
  requested triangle count on a ground plane, with 2 lights and shadows.
- `--obj` loads OBJ files (e.g. the car models), auto-scaled to fit the same
  camera. The OBJ loader needs triangulated faces with vertex normals.
- Speedup past the number of physical cores flattens out, so note the CPU
  core count (printed at the top) when reporting 8-thread results.

### BVH (`src/aabb.rs`, `src/bvh.rs`, `src/polymesh.rs`, Noah)

- `Aabb::hit` is the slab test (Kay and Kajiya): intersect the ray with the
  three pairs of axis-aligned planes and keep the overlap of the three
  `[t_near, t_far]` intervals.
- `Bvh::build` makes one tree per mesh, in the mesh's local space. Each node
  stores the box around its triangles. A node with more than 4 triangles is
  split at the median triangle along the axis where the triangle centroids
  spread the most (`select_nth_unstable_by`, so O(n) per level).
- `Bvh::hit` walks the tree and skips any node whose box the ray misses or
  enters beyond the closest hit found so far. Boxes are padded by a few ULPs so
  rays along shared edges are not lost, and exact ties keep the lowest
  triangle index, like the brute-force loop, so both give the same pixels.
- `PolyMesh::new` builds the tree; `PolyMesh::without_bvh()` turns it off for
  the brute-force comparison (`bench` and `garage --no-bvh`).
- Tests: `bvh_matches_brute_force_on_a_transformed_mesh` (polymesh.rs) and the
  tree tests in bvh.rs; `bench` checks every scene pixel for pixel.

### Hard cases

- **Back faces.** The car meshes are open, single-sided surfaces, so rays hit
  the back of panels. `HitRecord::new` (`src/shape.rs`) flips the normal to
  face the ray, so shading, shadow rays and reflections work from both sides.
- **Degenerate triangles.** In `Triangle::hit` (`src/triangle.rs`,
  Möller-Trumbore) a triangle with zero area, or one the ray runs parallel
  to, has a determinant near zero (`a.abs() < 0.000001`) and is skipped instead of
  dividing by zero. In the BVH such a triangle has a flat box, and the box
  padding keeps it from being missed.
- **The epsilon fix (shadow acne).** Shadow, reflection and ambient-occlusion
  rays start 0.001 off the surface along the normal (`Scene::is_shadowed`,
  `Scene::light_transmittance`,
  `render::radiance_with`), and `Triangle::hit` ignores hits closer than
  t = 0.001, so a surface never shadows or reflects itself. Rays through glass
  start 0.001 on the far side instead.
- **Floating point in the BVH.** Boxes are padded by a few ULPs (`Node::build` in `src/bvh.rs`)
  and ties keep the lowest triangle index, so BVH and brute force agree pixel
  for pixel (0 differing pixels in every `bench` scene).
- **Total internal reflection** does not come up: glass is modeled as thin
  (rays pass straight through without bending), with Schlick's Fresnel term
  choosing between reflection and transmission.

### Garage hero scene (`src/garage.rs`, Angelo)

```sh
cargo run --release -- garage                         # 1280x720, full-detail cars
cargo run --release -- garage --size 1920x1080 --spp 64 --eye 3.4,1.5,4.4 --target -0.4,0.5,-0.4 --fov 42 --out images/hero.png
cargo run --release -- garage --fast --detail 10000 --no-bvh   # brute force (slow)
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

The hero render (`garage::hero_settings`) turns on distributed ray tracing
features (Cook, Porter and Carpenter) that the benchmarks leave off
(`scene::RenderSettings`, defaults = original renderer):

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
| `50000` | 50,004 | 24,766 (full; no 50k version) |
| `full` (default) | 194,510 | 24,766 |

`models/<car>/<detail>/all.obj` is the whole car as one untextured mesh, for
`bench --obj` (for example `--obj models/sti/10000/all.obj,models/integra/full/all.obj`).

With the BVH, `garage --detail full` at 1280x720 takes about 54 s on an
8-core M1 Pro at 16 rays per pixel (`--spp 4` is about 4x faster for
previews, `--fast` about a second).

Pick a camera with the viewer below, then pass it to `garage`:

```sh
cargo run --release -- garage --eye 0.33,1.25,6.71 --target -2.36,0.97,5.40 --fov 40 \
    --size 1920x1080 --out hero.png
```

### Interactive viewer (`src/viewer.rs`, Angelo)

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

The viewer also wraps each mesh's BVH in one world-space bounding box
(`garage::BoundedMesh`), so rays that miss a car or prop skip it without
transforming into its local space.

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

## References

1. T. L. Kay and J. T. Kajiya. "Ray Tracing Complex Scenes." *SIGGRAPH '86*
   (Computer Graphics 20(4)), 1986. https://doi.org/10.1145/15886.15916
   Used for: the slab test in `Aabb::hit` and the idea of testing a bounding
   volume before the triangles inside it.
2. J. Goldsmith and J. Salmon. "Automatic Creation of Object Hierarchies for
   Ray Tracing." *IEEE Computer Graphics and Applications* 7(5), 1987.
   https://doi.org/10.1109/MCG.1987.276983
   Used for: building the hierarchy automatically from the mesh triangles
   (one tree per mesh, boxes around child boxes).
3. I. Wald, S. Boulos and P. Shirley. "Ray Tracing Deformable Scenes Using
   Dynamic Bounding Volume Hierarchies." *ACM Transactions on Graphics* 26(1),
   2007. https://doi.org/10.1145/1189762.1206075
   Used for: the per-mesh BVH over triangles with a recursive build and
   box-first traversal; their surface area heuristic build is the stretch
   goal we did not implement (we split at the median).
4. M. Pharr, W. Jakob and G. Humphreys. *Physically Based Rendering: From
   Theory to Implementation*, 4th ed., MIT Press, 2023, chapter 7.
   https://pbr-book.org/4ed/Primitives_and_Intersection_Acceleration
   Used for: BVH node layout, leaf size, and padding boxes for floating-point
   robustness.
5. R. L. Cook, T. Porter and L. Carpenter. "Distributed Ray Tracing."
   *SIGGRAPH '84* (Computer Graphics 18(3)), 1984.
   https://doi.org/10.1145/964965.808590
   Used for: jittered antialiasing, area-light soft shadows and blurred
   reflections in the hero image.
6. C. Schlick. "An Inexpensive BRDF Model for Physically-based Rendering."
   *Computer Graphics Forum* 13(3), 1994.
   https://doi.org/10.1111/1467-8659.1330233
   Used for: the Fresnel term in `render::fresnel`.
7. M. Garland and P. S. Heckbert. "Surface Simplification Using Quadric Error
   Metrics." *SIGGRAPH '97*, 1997. https://doi.org/10.1145/258734.258849
   Used for: the decimated 10k/50k car meshes (via the `fast-simplification`
   package in `tools/convert_car.py`).
8. T. Möller and B. Trumbore. "Fast, Minimum Storage Ray-Triangle
   Intersection." *Journal of Graphics Tools* 2(1), 1997.
   https://doi.org/10.1080/10867651.1997.10487468
   Used for: `Triangle::hit`, including the near-zero determinant test that
   skips degenerate triangles and rays parallel to a triangle.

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
