"""Draws the BVH boxes of the STI over the final garage render (default camera), for the poster.

Builds the tree the same way as src/bvh.rs (median split along the axis where
the triangle centroids spread most, leaves of 4) over the whole STI, places
the car where src/garage.rs puts it, and projects the box edges with the
garage's default camera. In the renderer each material part has its own
tree; one tree over the whole car is drawn here because it reads better.

    python3 tools/draw_bvh.py images/realism_after.png images/bvh_boxes.png
"""
import math
import sys

import numpy as np
from PIL import Image, ImageDraw

OBJ = "models/sti/full/all.obj"
POSITION = np.array([-1.55, 0.0, 0.0])   # garage.rs CARS[0]
YAW = math.radians(9.0)
EYE = np.array([1.3, 1.25, 6.5])         # garage.rs DEFAULT_EYE / TARGET / FOV
TARGET = np.array([-0.15, 0.6, -0.2])
FOV = 40.0
LEVELS = [1, 7]                       # tree depths to draw, one panel each
COLORS = ["#f47230", "#00b894"]


def load(path):
    verts, faces = [], []
    for line in open(path):
        if line.startswith("v "):
            verts.append([float(x) for x in line.split()[1:4]])
        elif line.startswith("f "):
            faces.append([int(p.split("/")[0]) - 1 for p in line.split()[1:4]])
    v = np.array(verts)
    c, s = math.cos(YAW), math.sin(YAW)
    rot = np.array([[c, 0, s], [0, 1, 0], [-s, 0, c]])
    return v @ rot.T + POSITION, np.array(faces)


def boxes_at(tri_min, tri_max, centroids, idx, depth, want, out):
    if depth == want or len(idx) <= 4:
        out.append((tri_min[idx].min(0), tri_max[idx].max(0)))
        return
    spread = centroids[idx].max(0) - centroids[idx].min(0)
    axis = int(np.argmax(spread))
    order = idx[np.argsort(centroids[idx, axis], kind="stable")]
    mid = len(order) // 2
    boxes_at(tri_min, tri_max, centroids, order[:mid], depth + 1, want, out)
    boxes_at(tri_min, tri_max, centroids, order[mid:], depth + 1, want, out)


def project(points, width, height):
    w = (EYE - TARGET) / np.linalg.norm(EYE - TARGET)
    u = np.cross([0, 1, 0], w)
    u /= np.linalg.norm(u)
    v = np.cross(w, u)
    half_h = math.tan(math.radians(FOV) / 2)
    half_w = width / height * half_h
    d = points - EYE
    z = -(d @ w)
    x = (d @ u) / z / half_w
    y = (d @ v) / z / half_h
    return np.stack([(x + 1) / 2 * width, (1 - (y + 1) / 2) * height], axis=1)


def main(hero, out):
    verts, faces = load(OBJ)
    tri = verts[faces]
    tri_min, tri_max, centroids = tri.min(1), tri.max(1), tri.mean(1)
    base = Image.open(hero).convert("RGB")
    width, height = base.size
    panels = []
    for level, color in zip(LEVELS, COLORS):
        boxes = []
        boxes_at(tri_min, tri_max, centroids, np.arange(len(faces)), 0, level, boxes)
        img = base.copy()
        draw = ImageDraw.Draw(img)
        for lo, hi in boxes:
            corners = np.array([[x, y, z] for x in (lo[0], hi[0]) for y in (lo[1], hi[1]) for z in (lo[2], hi[2])])
            p = project(corners, width, height)
            for a in range(8):
                for b in range(a + 1, 8):
                    if bin(a ^ b).count("1") == 1:
                        draw.line([tuple(p[a]), tuple(p[b])], fill=color, width={1: 5, 4: 3}.get(level, 2))
        # Crop to the STI.
        allp = project(verts[::50], width, height)
        x0, y0 = allp.min(0) - width * 0.06
        x1, y1 = allp.max(0) + width * 0.03
        panels.append((img.crop((int(x0), int(y0), int(x1), int(y1))), len(boxes)))
    pw, ph = panels[0][0].size
    sheet = Image.new("RGB", (pw, ph * len(panels) + 20 * (len(panels) - 1)), "white")
    for i, (p, n) in enumerate(panels):
        sheet.paste(p.resize((pw, ph)), (0, i * (ph + 20)))
        print(f"depth {LEVELS[i]}: {n} boxes")
    sheet.save(out)
    print("Wrote", out)


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
