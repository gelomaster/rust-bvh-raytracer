"""Make the benchmark charts from `renderer bench` output.

Usage:
  python tools/plot_bench.py bench_results.csv images/ [--hardware "Apple M2, 8 cores"]

Writes:
  images/bench_bvh_vs_brute.png   render time vs triangle count, 1 thread,
                                  BVH vs brute force (log-log)
  images/bench_thread_speedup.png speedup vs thread count for each scene,
                                  with the ideal linear speedup
  images/bench_ray_cost.png       box and triangle tests per camera ray vs
                                  triangle count (needs the bvh_tests_per_ray
                                  column; counts, so any machine gives the same)
Pick charts with --charts time,threads,cost (default: all).
Needs matplotlib (pip install matplotlib).
"""
import argparse
import csv
import os

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402

# Categorical colors in a fixed order (validated for color-vision deficiency).
COLORS = ["#257de0", "#f47230", "#00b894", "#f2a600", "#ee7fac", "#008a17"]
MARKERS = ["o", "s", "D", "^", "v", "P"]
TEXT = "#222222"
MUTED = "#6b6b6b"
GRID = "#e6e6e6"


def load(path):
    with open(path) as fh:
        rows = list(csv.DictReader(fh))
    for r in rows:
        r["triangles"] = int(r["triangles"])
        r["threads"] = int(r["threads"])
        r["median_seconds"] = float(r["median_seconds"])
        r["brute"] = float(r["brute_force_seconds"]) if r.get("brute_force_seconds") else None
    return rows


def style(ax):
    for side in ("top", "right"):
        ax.spines[side].set_visible(False)
    for side in ("left", "bottom"):
        ax.spines[side].set_color(MUTED)
    ax.tick_params(colors=TEXT, labelsize=11)
    ax.grid(True, color=GRID, linewidth=1)
    ax.set_axisbelow(True)


def conditions(rows, hardware):
    r = rows[0]
    text = f"{r['width']}x{r['height']}, 1 ray/pixel, 2 point lights with shadows, {r['tile_size']}px tiles, median of runs"
    return f"{text}. {hardware}" if hardware else text


def bvh_vs_brute(rows, out, hardware, threads=1):
    # Same sphere scene at growing triangle counts, so only the count changes.
    one = sorted((r for r in rows if r["threads"] == threads and r["scene"].startswith("sphere")), key=lambda r: r["triangles"])
    fig, ax = plt.subplots(figsize=(8, 5.2), dpi=200)
    style(ax)

    bvh = [(r["triangles"], r["median_seconds"]) for r in one]
    brute = [(r["triangles"], r["brute"]) for r in one if r["brute"] is not None]
    ax.plot(*zip(*bvh), color=COLORS[0], linewidth=2, marker=MARKERS[0], markersize=8, label="BVH")
    if brute:
        ax.plot(*zip(*brute), color=COLORS[1], linewidth=2, marker=MARKERS[1], markersize=8, label="Brute force")
    ax.set_xscale("log")
    ax.set_yscale("log")
    from matplotlib.ticker import FuncFormatter
    ax.xaxis.set_major_formatter(FuncFormatter(lambda v, _: f"{int(v):,}"))
    ax.yaxis.set_major_formatter(FuncFormatter(lambda v, _: f"{v:g} s"))
    ax.yaxis.set_minor_formatter(FuncFormatter(lambda v, _: ""))
    ax.set_xlabel("Triangles in the sphere mesh", color=TEXT, fontsize=12)
    ax.set_ylabel(f"Render time, {threads} thread{'s' if threads > 1 else ''} (seconds)", color=TEXT, fontsize=12)
    ax.set_title("BVH vs brute force", color=TEXT, fontsize=15, loc="left", fontweight="bold")

    # Direct labels at the last point of each line.
    x, y = bvh[-1]
    ax.annotate("BVH", (x, y), xytext=(8, 0), textcoords="offset points", color=TEXT, fontsize=11, va="center")
    if brute:
        x, y = brute[-1]
        ax.annotate("Brute force", (x, y), xytext=(8, 0), textcoords="offset points", color=TEXT, fontsize=11, va="center")
        # Speedup at the largest scene that has both.
        both = [r for r in one if r["brute"] is not None]
        if both:
            r = both[-1]
            ax.annotate(
                f"{r['brute'] / r['median_seconds']:,.0f}x faster\nat {r['triangles']:,} triangles",
                (r["triangles"], (r["brute"] * r["median_seconds"]) ** 0.5),
                xytext=(10, 0), textcoords="offset points", ha="left", va="center", color=TEXT, fontsize=11,
            )
    ax.legend(frameon=False, fontsize=11, labelcolor=TEXT, loc="upper left")
    note = conditions(rows, hardware)
    if len(brute) < len(bvh):
        note += ".\nBrute force is only timed on the smaller scenes."
    fig.text(0.01, 0.01, note, color=MUTED, fontsize=7.5)
    fig.tight_layout(rect=(0, 0.07, 1, 1))
    fig.savefig(out)
    plt.close(fig)


def thread_speedup(rows, out, hardware):
    scenes = []
    for r in rows:
        if r["scene"] not in scenes:
            scenes.append(r["scene"])
    threads = sorted({r["threads"] for r in rows})

    fig, ax = plt.subplots(figsize=(8, 5.2), dpi=200)
    style(ax)
    ax.plot(threads, threads, color=MUTED, linewidth=1.5, linestyle="--", label="Ideal (linear)")
    for i, scene in enumerate(scenes[: len(COLORS)]):
        pts = sorted((r["threads"], float(r["speedup"])) for r in rows if r["scene"] == scene)
        tris = next(r["triangles"] for r in rows if r["scene"] == scene)
        label = f"{scene.replace('_', ' ')} ({tris:,} tris)"
        ax.plot(*zip(*pts), color=COLORS[i], linewidth=2, marker=MARKERS[i], markersize=8, label=label)
    ax.set_xticks(threads)
    ax.set_xlabel("Threads", color=TEXT, fontsize=12)
    ax.set_ylabel("Speedup vs 1 thread", color=TEXT, fontsize=12)
    ax.set_title("Tile-based multithreading speedup (with BVH)", color=TEXT, fontsize=15, loc="left", fontweight="bold")
    ax.legend(frameon=False, fontsize=10, labelcolor=TEXT, loc="upper left")
    fig.text(0.01, 0.01, conditions(rows, hardware), color=MUTED, fontsize=7.5)
    fig.tight_layout(rect=(0, 0.04, 1, 1))
    fig.savefig(out)
    plt.close(fig)


def ray_cost(rows, out):
    one = sorted((r for r in rows if r["threads"] == rows[0]["threads"] and r["scene"].startswith("sphere")),
                 key=lambda r: r["triangles"])
    n = [r["triangles"] for r in one]
    tris = [float(r["bvh_tests_per_ray"]) for r in one]
    boxes = [float(r["bvh_boxes_per_ray"]) for r in one]
    fig, ax = plt.subplots(figsize=(8, 5.2), dpi=200)
    style(ax)
    ax.set_xscale("log")
    ax.set_yscale("log")
    series = [
        (n, "Brute force: triangle tests", COLORS[1], "s"),
        (boxes, "BVH: box tests", COLORS[0], "o"),
        (tris, "BVH: triangle tests", COLORS[2], "D"),
    ]
    for ys, label, color, marker in series:
        ax.plot(n, ys, color=color, linewidth=2, marker=marker, markersize=8, label=label)
        ax.annotate(f"{ys[-1]:,.0f}" if ys[-1] >= 100 else f"{ys[-1]:.1f}", (n[-1], ys[-1]),
                    xytext=(8, 0), textcoords="offset points", va="center", color=TEXT, fontsize=10)
    ax.set_xticks(n)
    ax.set_xticklabels([f"{x:,}" for x in n])
    ax.set_xlabel("Triangles in the sphere mesh", color=TEXT, fontsize=12)
    ax.set_ylabel("Tests per camera ray (average)", color=TEXT, fontsize=12)
    ax.set_title("Work per ray: brute force vs BVH", color=TEXT, fontsize=15, loc="left", fontweight="bold")
    ax.legend(frameon=False, fontsize=11, labelcolor=TEXT, loc="upper left")
    r = one[0]
    fig.text(0.01, 0.01, f"{r['width']}x{r['height']} camera rays, averaged over every pixel "
             "(BVH rays that miss the mesh test 0 triangles). Counts, not timings, so any machine gives the same chart.",
             color=MUTED, fontsize=7.5)
    fig.tight_layout(rect=(0, 0.04, 1, 1))
    fig.savefig(out)
    plt.close(fig)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("csv")
    ap.add_argument("out_dir")
    ap.add_argument("--hardware", default="", help="CPU and core count, printed under the charts")
    ap.add_argument("--time-threads", type=int, default=1, help="thread count for the BVH vs brute-force chart")
    ap.add_argument("--charts", default="time,threads,cost", help="which charts: time,threads,cost")
    args = ap.parse_args()
    rows = load(args.csv)
    charts = args.charts.split(",")
    os.makedirs(args.out_dir, exist_ok=True)
    if "time" in charts:
        bvh_vs_brute(rows, os.path.join(args.out_dir, "bench_bvh_vs_brute.png"), args.hardware, args.time_threads)
    if "threads" in charts:
        thread_speedup(rows, os.path.join(args.out_dir, "bench_thread_speedup.png"), args.hardware)
    if "cost" in charts and rows[0].get("bvh_tests_per_ray"):
        ray_cost(rows, os.path.join(args.out_dir, "bench_ray_cost.png"))
    print("Wrote charts to", args.out_dir)


if __name__ == "__main__":
    main()
