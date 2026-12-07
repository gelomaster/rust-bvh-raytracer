"""Convert a downloaded car model (glTF/GLB/OBJ/FBX-exported glTF) into OBJ files
the ray tracer can load (triangles only, `v`, `vn`, `f v//vn`).

The car is split into material groups so each can get its own Phong material:
  body  - painted panels (rendered in the car's paint color)
  metal - rims, chrome, brake discs
  dark  - tires, grilles, black plastic, interior
  glass - windows (opaque dark glass; the renderer has no refraction)
  lamp  - headlights / taillights

The model is rescaled to its real length in meters, centered on x/z, with the
tires resting on y = 0 and the car's length along +z.

Usage:
  python tools/convert_car.py MODEL.gltf OUT_DIR --length 4.60 [--targets 10000,50000]
                              [--drop REGEX] [--flip]

The renderer has no transparency, so windows are opaque and the interior and
engine bay can never be seen. --drop removes those materials so the triangle
budget goes to visible geometry.

Writes OUT_DIR/full/{body,metal,dark,glass,lamp,all}.obj and, for each target
triangle count N, OUT_DIR/N/{...}.obj (decimated with fast-simplification).
"""
import argparse
import os
import re

import numpy as np
import trimesh

# Material-name rules, checked in order. Anything unmatched is "dark"
# (tires, interior, grilles, black plastic, badges).
RULES = [
    ("dark", re.compile(r"tire|tyre|rubber", re.I)),
    ("lamp", re.compile(r"glass_?light|light|lamp|orange_glass|red_glass", re.I)),
    ("glass", re.compile(r"window|^glass$|windscreen|windshield", re.I)),
    ("body", re.compile(r"paint|coloured|colored|body", re.I)),
    ("metal", re.compile(r"rim|chrome|wheel_metal|brake|disc|exhaust|mirror|calliper|caliper", re.I)),
]
GROUPS = ("body", "dark", "glass", "lamp", "metal")


def classify(name, mat):
    mname = getattr(mat, "name", "") or name or ""
    for group, rule in RULES:
        if rule.search(mname):
            return group
    return "dark"


def collect(path, drop=None):
    scene = trimesh.load(path, force="scene", process=False)
    groups = {k: [] for k in GROUPS}
    report = {}
    for node in scene.graph.nodes_geometry:
        transform, geom_name = scene.graph[node]
        geom = scene.geometry[geom_name]
        if not isinstance(geom, trimesh.Trimesh) or len(geom.faces) == 0:
            continue
        mat = getattr(geom.visual, "material", None)
        if drop and drop.search(getattr(mat, "name", "") or ""):
            continue
        g = classify(f"{node} {geom_name}", mat)
        m = trimesh.Trimesh(vertices=geom.vertices.copy(), faces=geom.faces.copy(), process=False)
        m.apply_transform(transform)
        groups[g].append(m)
        key = (getattr(mat, "name", None) or geom_name)
        report.setdefault((g, key), 0)
        report[(g, key)] += len(m.faces)
    for (g, key), n in sorted(report.items()):
        print(f"  {g:5s} {n:8d}  {key}")
    return {k: trimesh.util.concatenate(v) if v else None for k, v in groups.items()}


def normalize(groups, length):
    allv = np.vstack([m.vertices for m in groups.values() if m is not None])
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
    for m in groups.values():
        if m is not None:
            m.apply_transform(M)


def weld(m):
    m = m.copy()
    m.merge_vertices(digits_vertex=5)
    m.update_faces(m.nondegenerate_faces())
    m.remove_unreferenced_vertices()
    return m


def decimate(m, keep_ratio):
    import fast_simplification
    if keep_ratio >= 0.999 or len(m.faces) < 50:
        return m
    v, f = fast_simplification.simplify(m.vertices.astype(np.float32), m.faces.astype(np.int64), 1.0 - keep_ratio)
    return trimesh.Trimesh(vertices=v, faces=f, process=False)


def write_obj(m, path, angle_deg=35.0):
    """Smooth vertex normals, split at creases sharper than angle_deg."""
    m = trimesh.graph.smooth_shade(m, angle=np.radians(angle_deg)) if len(m.faces) else m
    normals = m.vertex_normals
    with open(path, "w") as fh:
        fh.write(f"# {len(m.faces)} triangles\n")
        for v in m.vertices:
            fh.write(f"v {v[0]:.5f} {v[1]:.5f} {v[2]:.5f}\n")
        for n in normals:
            n = n if np.isfinite(n).all() and np.linalg.norm(n) > 0 else np.array([0, 1, 0])
            fh.write(f"vn {n[0]:.4f} {n[1]:.4f} {n[2]:.4f}\n")
        for a, b, c in m.faces + 1:
            fh.write(f"f {a}//{a} {b}//{b} {c}//{c}\n")
    return len(m.faces)


def export(groups, out_dir, keep_ratio=1.0):
    os.makedirs(out_dir, exist_ok=True)
    parts, counts = [], {}
    for name, m in groups.items():
        if m is None:
            continue
        d = decimate(m, keep_ratio)
        counts[name] = write_obj(d, os.path.join(out_dir, f"{name}.obj"))
        parts.append(d)
    counts["all"] = write_obj(trimesh.util.concatenate(parts), os.path.join(out_dir, "all.obj"))
    print(f"  {out_dir}: {counts}")
    return counts


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("model")
    ap.add_argument("out_dir")
    ap.add_argument("--length", type=float, required=True, help="real car length in meters")
    ap.add_argument("--targets", default="10000,50000")
    ap.add_argument("--drop", default="", help="regex of material names to leave out, e.g. hidden engine/interior parts")
    ap.add_argument("--flip", action="store_true", help="turn the car 180 degrees")
    args = ap.parse_args()

    groups = collect(args.model, re.compile(args.drop, re.I) if args.drop else None)
    normalize(groups, args.length)
    if args.flip:
        R = trimesh.transformations.rotation_matrix(np.pi, [0, 1, 0])
        for m in groups.values():
            if m is not None:
                m.apply_transform(R)
    groups = {k: weld(m) if m is not None else None for k, m in groups.items()}
    total = sum(len(m.faces) for m in groups.values() if m is not None)
    print(f"total triangles after weld: {total}")

    export(groups, os.path.join(args.out_dir, "full"))
    for n in [int(x) for x in args.targets.split(",") if x]:
        if n < total:
            export(groups, os.path.join(args.out_dir, str(n)), n / total)


if __name__ == "__main__":
    main()
