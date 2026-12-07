"""Chart of multithreaded speedup vs tile size, from `renderer bench` runs
at several --tile values merged into one CSV.

    python3 tools/plot_tiles.py results/tile_sweep_cloud_4core.csv images/bench_tile_size.png --hardware "..."
"""
import argparse
import csv

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from plot_bench import COLORS, MARKERS, MUTED, TEXT, style


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("csv")
    ap.add_argument("out")
    ap.add_argument("--hardware", default="")
    args = ap.parse_args()
    rows = list(csv.DictReader(open(args.csv)))
    threads = max(int(r["threads"]) for r in rows)
    scenes = []
    for r in rows:
        if r["scene"] not in scenes:
            scenes.append(r["scene"])
    fig, ax = plt.subplots(figsize=(8, 5.2), dpi=200)
    style(ax)
    ax.set_xscale("log", base=2)
    ax.axhline(threads, color=MUTED, linewidth=1.5, linestyle="--", label=f"Ideal ({threads}x)")
    for i, scene in enumerate(scenes):
        pts = sorted((int(r["tile_size"]), float(r["speedup"])) for r in rows
                     if r["scene"] == scene and int(r["threads"]) == threads)
        tris = next(int(r["triangles"]) for r in rows if r["scene"] == scene)
        ax.plot(*zip(*pts), color=COLORS[i], linewidth=2, marker=MARKERS[i], markersize=8,
                label=f"{scene.replace('_', ' ')} ({tris:,} tris)")
    sizes = sorted({int(r["tile_size"]) for r in rows})
    ax.set_xticks(sizes)
    ax.set_xticklabels([str(s) for s in sizes])
    ax.set_ylim(0, threads + 0.5)
    ax.set_xlabel("Tile size (pixels per side)", color=TEXT, fontsize=12)
    ax.set_ylabel(f"Speedup on {threads} threads vs 1", color=TEXT, fontsize=12)
    ax.set_title("Tile size: big tiles leave threads idle", color=TEXT, fontsize=15, loc="left", fontweight="bold")
    ax.legend(frameon=False, fontsize=11, labelcolor=TEXT, loc="lower left")
    r = rows[0]
    note = f"{r['width']}x{r['height']}, 1 ray/pixel, median of runs, with the BVH."
    fig.text(0.01, 0.01, f"{note} {args.hardware}".strip(), color=MUTED, fontsize=7.5)
    fig.tight_layout(rect=(0, 0.04, 1, 1))
    fig.savefig(args.out)
    plt.close(fig)
    print("Wrote", args.out)


if __name__ == "__main__":
    main()
