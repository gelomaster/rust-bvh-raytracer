"""Convert a downloaded car model (glTF/GLB) into OBJ files the ray tracer can
load, keeping every original material.

Each material of the model becomes its own OBJ (`v`, `vt`, `vn`,
`f v/vt/vn`) in OUT_DIR/<level>/parts/, and OUT_DIR/<level>/materials.txt
lists, for each part, the material's base color, metallic, roughness,
transparency and base-color texture, taken from the glTF file. Textures are
copied to OUT_DIR/textures/. The renderer turns these into its own materials,
so badges, grilles, lights, tires and the interior keep their look.

Materials whose name matches --paint are marked as car paint so the scene can
give them its own paint color (white STI, silver Integra). Everything else
keeps the colors from the file.

The model is rescaled to its real length in meters, centered on x/z, with the
tires resting on y = 0 and the car's length along +z.

Usage:
  python tools/convert_car.py MODEL.gltf OUT_DIR --length 4.60 [--targets 10000,50000]
                              [--drop REGEX] [--paint REGEX] [--flip]

"full" keeps the original triangles and normals. For each --targets count N,
OUT_DIR/N/ holds a decimated copy (quadric simplification per material; UVs
are taken from the nearest original vertex). OUT_DIR/<level>/all.obj is the
whole car as one untextured mesh, for the benchmarks.
"""
import argparse
import json
import os
import re
import shutil

import numpy as np
import trimesh

DEFAULT_PAINT = r"paint"


def safe_name(name):
    return re.sub(r"[^A-Za-z0-9_.-]+", "_", name).strip("_") or "material"


def gltf_extensions(path):
    """Material name -> extensions dict, read straight from the glTF JSON
    (trimesh does not keep KHR_materials_transmission)."""
    if not path.lower().endswith(".gltf"):
        return {}
    with open(path) as fh:
        data = json.load(fh)
    return {m.get("name", ""): m.get("extensions", {}) for m in data.get("materials", [])}


def material_info(mat, extensions, texture_dir, paint_rule):
    name = getattr(mat, "name", None) or "material"
    color = np.array(getattr(mat, "baseColorFactor", None) if getattr(mat, "baseColorFactor", None) is not None else [255, 255, 255, 255], dtype=float)
    if color.max() > 1.0:
        color = color / 255.0
    if len(color) == 3:
        color = np.append(color, 1.0)

    metallic = getattr(mat, "metallicFactor", None)
    roughness = getattr(mat, "roughnessFactor", None)
    ext = extensions.get(name, {})
    transmission = ext.get("KHR_materials_transmission", {}).get("transmissionFactor", 0.0)

    texture = "-"
    image = getattr(mat, "baseColorTexture", None)
    if image is not None:
        texture = safe_name(name) + ".png"
        image.save(os.path.join(texture_dir, texture))

    return {
        "name": safe_name(name),
        "color": color,
        "metallic": 1.0 if metallic is None else float(metallic),
        "roughness": 1.0 if roughness is None else float(roughness),
        "alpha_mode": getattr(mat, "alphaMode", None) or "OPAQUE",
        "transmission": float(transmission),
        "texture": texture,
        "paint": bool(paint_rule.search(name)),
    }


def collect(path, texture_dir, drop, paint_rule):
    """Returns {material name: (info, [meshes])} with node transforms applied."""
    scene = trimesh.load(path, force="scene", process=False)
    extensions = gltf_extensions(path)
    parts = {}
    for node in scene.graph.nodes_geometry:
        transform, geom_name = scene.graph[node]
        geom = scene.geometry[geom_name]
        if not isinstance(geom, trimesh.Trimesh) or len(geom.faces) == 0:
            continue
        mat = getattr(geom.visual, "material", None)
        mname = getattr(mat, "name", None) or geom_name
        if drop and drop.search(mname):
            continue

        uv = getattr(geom.visual, "uv", None)
        uv = np.zeros((len(geom.vertices), 2)) if uv is None else np.asarray(uv, dtype=float)
        normals = np.asarray(geom.vertex_normals, dtype=float)
        m = trimesh.Trimesh(vertices=geom.vertices.copy(), faces=geom.faces.copy(), vertex_normals=normals, process=False)
        m.metadata["uv"] = uv.copy()
        m.apply_transform(transform)

        if mname not in parts:
            parts[mname] = (material_info(mat, extensions, texture_dir, paint_rule), [])
        parts[mname][1].append(m)

    merged = {}
    for mname, (info, meshes) in parts.items():
        uv = np.vstack([m.metadata["uv"] for m in meshes])
        normals = np.vstack([m.vertex_normals for m in meshes])
        offsets = np.cumsum([0] + [len(m.vertices) for m in meshes[:-1]])
        vertices = np.vstack([m.vertices for m in meshes])
        faces = np.vstack([m.faces + o for m, o in zip(meshes, offsets)])
        merged[mname] = (info, vertices, normals, uv, faces)
        flag = " paint" if info["paint"] else ""
        print(f"  {len(faces):8d}  {mname}  tex={info['texture']}{flag}")
    return merged


def normalize(parts, length, flip):
    allv = np.vstack([p[1] for p in parts.values()])
    lo, hi = allv.min(0), allv.max(0)
    ext = hi - lo
    # glTF is Y-up. Put the longest horizontal axis on z.
    rot = np.eye(4)
    if ext[0] > ext[2]:
        rot = trimesh.transformations.rotation_matrix(np.pi / 2, [0, 1, 0])
    s = length / max(ext[0], ext[2])
    center = (lo + hi) / 2
    t = trimesh.transformations.translation_matrix([-center[0], -lo[1], -center[2]])
    M = trimesh.transformations.scale_matrix(s) @ rot @ t
    if flip:
        M = trimesh.transformations.rotation_matrix(np.pi, [0, 1, 0]) @ M
    R = M[:3, :3] / s
    out = {}
    for k, (info, v, n, uv, f) in parts.items():
        v = trimesh.transform_points(v, M)
        n = n @ R.T
        n /= np.maximum(np.linalg.norm(n, axis=1, keepdims=True), 1e-12)
        out[k] = (info, v, n, uv, f)
    return out


def decimate(v, n, uv, f, keep_ratio):
    """Quadric decimation of one material. UVs and normals come from the
    nearest original vertex, so textures stay on the right spots."""
    import fast_simplification
    from scipy.spatial import cKDTree

    if keep_ratio >= 0.999 or len(f) < 50:
        return v, n, uv, f
    m = trimesh.Trimesh(vertices=v, faces=f, process=False)
    m.merge_vertices(digits_vertex=5, merge_tex=True, merge_norm=True)
    m.update_faces(m.nondegenerate_faces())
    m.remove_unreferenced_vertices()
    dv, df = fast_simplification.simplify(m.vertices.astype(np.float32), m.faces.astype(np.int64), 1.0 - keep_ratio)
    if len(df) == 0:
        return v, n, uv, f
    d = trimesh.Trimesh(vertices=dv, faces=df, process=False)
    d = trimesh.graph.smooth_shade(d, angle=np.radians(35.0))
    _, nearest = cKDTree(v).query(d.vertices)
    return np.asarray(d.vertices), np.asarray(d.vertex_normals), uv[nearest], np.asarray(d.faces)


def write_obj(path, v, n, uv, f):
    with open(path, "w") as fh:
        fh.write(f"# {len(f)} triangles\n")
        for p in v:
            fh.write(f"v {p[0]:.5f} {p[1]:.5f} {p[2]:.5f}\n")
        for t in uv:
            fh.write(f"vt {t[0]:.5f} {t[1]:.5f}\n")
        for q in n:
            q = q if np.isfinite(q).all() and np.linalg.norm(q) > 0 else np.array([0, 1, 0])
            fh.write(f"vn {q[0]:.4f} {q[1]:.4f} {q[2]:.4f}\n")
        for a, b, c in f + 1:
            fh.write(f"f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}\n")


def write_plain_obj(path, meshes):
    """Whole car as one untextured mesh (for `renderer bench --obj`)."""
    total = sum(len(f) for _, _, f in meshes)
    with open(path, "w") as fh:
        fh.write(f"# {total} triangles\n")
        for v, _, _ in meshes:
            for p in v:
                fh.write(f"v {p[0]:.5f} {p[1]:.5f} {p[2]:.5f}\n")
        for _, n, _ in meshes:
            for q in n:
                q = q if np.isfinite(q).all() and np.linalg.norm(q) > 0 else np.array([0, 1, 0])
                fh.write(f"vn {q[0]:.4f} {q[1]:.4f} {q[2]:.4f}\n")
        o = 1
        for v, _, f in meshes:
            for a, b, c in f + o:
                fh.write(f"f {a}//{a} {b}//{b} {c}//{c}\n")
            o += len(v)
    return total


def part_ratios(parts, target, hidden):
    """Keep ratio for each part so the total is about `target` triangles.
    Parts matching `hidden` (the interior, only seen through the glass)
    are simplified 6x harder, so the body and lights keep their shape."""
    weights = {k: (1 / 6 if hidden and hidden.search(k) else 1.0) for k in parts}
    sizes = {k: len(p[4]) for k, p in parts.items()}

    def total(r):
        return sum(n if n < 50 else min(1.0, r * weights[k]) * n for k, n in sizes.items())

    lo, hi = 0.0, 6.0
    for _ in range(60):
        mid = (lo + hi) / 2
        lo, hi = (mid, hi) if total(mid) < target else (lo, mid)
    return {k: min(1.0, lo * weights[k]) for k in parts}


def export(parts, out_dir, ratios=None):
    part_dir = os.path.join(out_dir, "parts")
    shutil.rmtree(out_dir, ignore_errors=True)
    os.makedirs(part_dir)
    lines = [
        "# One line per part: tab-separated key=value fields, written by tools/convert_car.py.",
        "# color is the glTF baseColorFactor (linear RGBA); texture is in ../textures/.",
    ]
    plain, total = [], 0
    for key, (info, v, n, uv, f) in parts.items():
        keep_ratio = ratios[key] if ratios else 1.0
        v, n, uv, f = decimate(v, n, uv, f, keep_ratio)
        file = f"{info['name']}.obj"
        write_obj(os.path.join(part_dir, file), v, n, uv, f)
        plain.append((v, n, f))
        total += len(f)
        c = info["color"]
        lines.append("\t".join([
            f"file=parts/{file}",
            f"color={c[0]:.4f},{c[1]:.4f},{c[2]:.4f},{c[3]:.4f}",
            f"metallic={info['metallic']:.4f}",
            f"roughness={info['roughness']:.4f}",
            f"alpha={info['alpha_mode']}",
            f"transmission={info['transmission']:.4f}",
            f"texture={info['texture']}",
            f"paint={'yes' if info['paint'] else 'no'}",
        ]))
    with open(os.path.join(out_dir, "materials.txt"), "w") as fh:
        fh.write("\n".join(lines) + "\n")
    write_plain_obj(os.path.join(out_dir, "all.obj"), plain)
    print(f"  {out_dir}: {len(parts)} parts, {total} triangles")
    return total


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("model")
    ap.add_argument("out_dir")
    ap.add_argument("--length", type=float, required=True, help="real car length in meters")
    ap.add_argument("--targets", default="10000,50000")
    ap.add_argument("--drop", default="", help="regex of material names to leave out, e.g. the hidden engine")
    ap.add_argument("--paint", default=DEFAULT_PAINT, help="regex of material names that are body paint")
    ap.add_argument("--hidden", default="interior", help="regex of materials only seen through glass; simplified harder")
    ap.add_argument("--flip", action="store_true", help="turn the car 180 degrees")
    args = ap.parse_args()

    texture_dir = os.path.join(args.out_dir, "textures")
    shutil.rmtree(texture_dir, ignore_errors=True)
    os.makedirs(texture_dir)

    drop = re.compile(args.drop, re.I) if args.drop else None
    hidden = re.compile(args.hidden, re.I) if args.hidden else None
    parts = collect(args.model, texture_dir, drop, re.compile(args.paint, re.I))
    parts = normalize(parts, args.length, args.flip)
    total = sum(len(p[4]) for p in parts.values())
    print(f"total triangles: {total}")

    export(parts, os.path.join(args.out_dir, "full"))
    for n in [int(x) for x in args.targets.split(",") if x]:
        if n < total:
            export(parts, os.path.join(args.out_dir, str(n)), part_ratios(parts, n, hidden))


if __name__ == "__main__":
    main()
