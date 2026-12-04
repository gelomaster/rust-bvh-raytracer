# CS 116A Final Project: Accelerated Ray Tracing

Angelo Abellan and Noah Park. Rust ray tracer with BVH acceleration and
tile-based multithreading.

## Running

Always use `--release`; debug builds are 10-50x slower.

```sh
cargo run --release                    # Earth scene, all cores (needs earth-map.jpg)
cargo run --release -- earth --threads 4 --tile 16
cargo run --release -- bench           # thread/triangle benchmark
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

## Third-party assets

- Car models: TODO, cite the source, author and license for each model.
