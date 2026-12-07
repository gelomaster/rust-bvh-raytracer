"""Builds poster/poster.pptx from the instructor's template (poster/template.pptx).

Usage (from the repository root, after the images exist):
  pip install python-pptx
  python poster/build_poster.py
Then export poster/poster.pptx to PDF (PowerPoint: File > Export, or
LibreOffice: soffice --headless --convert-to pdf poster/poster.pptx).
"""
import copy
import csv
from PIL import ImageFont
import os

from pptx import Presentation
from pptx.dml.color import RGBColor
from pptx.util import Inches, Pt

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
IMG = os.environ.get("POSTER_IMG", os.path.join(ROOT, "images"))
NAVY = RGBColor(0x00, 0x34, 0x66)
INK = RGBColor(0x1A, 0x1A, 0x1A)
MUTED = RGBColor(0x55, 0x55, 0x55)
FONT = "Arial"

# The template's four white panels (from its slide layout), in inches.
COLS = [0.76, 12.59, 24.36, 36.17]
COL_W = 10.9
BOTTOM = 35.1
PAD = 0.45
TOP = 6.18
BOTTOM = 35.1
# Header shapes of the template that we keep: title, department, names, logo.
KEEP = {153, 168, 169, 170}


def set_text(shape, text):
    """Replace the text of a template shape, keeping its first run's style."""
    tf = shape.text_frame
    first = tf.paragraphs[0]
    run = first.runs[0]
    for p in tf.paragraphs[1:]:
        p._p.getparent().remove(p._p)
    for r in first.runs[1:]:
        r._r.getparent().remove(r._r)
    run.text = text


_FONTS = {}


def _measure_font(size, bold):
    """Liberation Sans has the same widths as Arial, so it measures the wrap PowerPoint will do."""
    key = (size, bold)
    if key not in _FONTS:
        names = ["LiberationSans-Bold.ttf", "Arial Bold.ttf"] if bold else ["LiberationSans-Regular.ttf", "Arial.ttf"]
        for name in names:
            try:
                _FONTS[key] = ImageFont.truetype(name, size * 10)
                break
            except OSError:
                for folder in ["/usr/share/fonts/truetype/liberation", "/Library/Fonts",
                               "/System/Library/Fonts/Supplemental", "C:/Windows/Fonts"]:
                    try:
                        _FONTS[key] = ImageFont.truetype(os.path.join(folder, name), size * 10)
                        break
                    except OSError:
                        pass
                if key in _FONTS:
                    break
        else:
            raise SystemExit("poster: need Arial or Liberation Sans to measure text")
    return _FONTS[key]


def _line_count(text, size, width_in):
    """Greedy word wrap at `size` pt in a box `width_in` inches wide (measured at 10x for precision)."""
    limit = width_in * 72 * 10
    font = _measure_font(size, False)
    total = 0
    for line in text.split("\n"):
        words, current, n = line.split(" "), "", 1
        for w in words:
            trial = (current + " " + w) if current else w
            if font.getlength(trial) <= limit:
                current = trial
            else:
                n += 1
                current = w
        total += n
    return total


def text_height(paragraphs, size, width_in):
    lines = 0
    for para in paragraphs:
        body = para if isinstance(para, str) else para[0] + para[1]
        lines += _line_count(body, size, width_in * 0.94)
    space = size * 0.45 * (len(paragraphs) - 1)
    return (lines * size * 1.2 + space) / 72 + 0.1


class Column:
    def __init__(self, slide, index):
        self.slide = slide
        self.x = COLS[index]
        self.y = TOP
        self.sections = []  # (first shape index, ...) per header

    def header(self, text):
        self.sections.append(len(self.slide.shapes._spTree))
        box = self.slide.shapes.add_textbox(Inches(self.x), Inches(self.y), Inches(COL_W), Inches(0.62))
        box.fill.solid()
        box.fill.fore_color.rgb = NAVY
        tf = box.text_frame
        tf.word_wrap = True
        p = tf.paragraphs[0]
        p.alignment = 2  # center
        r = p.add_run()
        r.text = text
        r.font.size = Pt(30)
        r.font.bold = True
        r.font.name = FONT
        r.font.color.rgb = RGBColor(0xF8, 0xF8, 0xF8)
        self.y += 0.62 + 0.3

    def text(self, paragraphs, size=28, height=None, gap=0.3):
        """paragraphs: list of strings or (bold_lead, rest) tuples or ("•", text)."""
        h = height or text_height(paragraphs, size, COL_W - 2 * PAD)
        box = self.slide.shapes.add_textbox(Inches(self.x + PAD), Inches(self.y), Inches(COL_W - 2 * PAD), Inches(h))
        tf = box.text_frame
        tf.word_wrap = True
        tf.margin_left = tf.margin_right = tf.margin_top = tf.margin_bottom = 0
        for i, para in enumerate(paragraphs):
            p = tf.paragraphs[0] if i == 0 else tf.add_paragraph()
            p.space_after = Pt(size * 0.45)
            p.line_spacing = Pt(size * 1.2)
            if isinstance(para, tuple):
                lead, rest = para
                r = p.add_run()
                r.text = lead
                r.font.bold = True
                self._font(r, size)
                r = p.add_run()
                r.text = rest
                self._font(r, size)
            else:
                r = p.add_run()
                r.text = para
                self._font(r, size)
        self.y += h + gap

    def stats(self, items):
        """Big-number callouts: (number, label) rows, number on the left in navy."""
        num_w = 3.6
        label_w = COL_W - 2 * PAD - num_w - 0.2
        for number, label in items:
            h = max(1.0, text_height([label], 24, label_w))
            box = self.slide.shapes.add_textbox(Inches(self.x + PAD), Inches(self.y), Inches(num_w), Inches(h))
            tf = box.text_frame
            tf.margin_left = tf.margin_right = tf.margin_top = tf.margin_bottom = 0
            tf.paragraphs[0].alignment = 1  # left
            r = tf.paragraphs[0].add_run()
            r.text = number
            r.font.bold = True
            self._font(r, 54, NAVY)
            box = self.slide.shapes.add_textbox(Inches(self.x + PAD + num_w + 0.2), Inches(self.y + 0.08),
                                                Inches(label_w), Inches(h))
            tf = box.text_frame
            tf.word_wrap = True
            tf.margin_left = tf.margin_right = tf.margin_top = tf.margin_bottom = 0
            r = tf.paragraphs[0].add_run()
            r.text = label
            self._font(r, 24)
            self.y += h + 0.3
        self.y += 0.1

    def end(self):
        """Spread the space left at the bottom of the panel evenly between the sections."""
        extra = BOTTOM - 0.3 - self.y
        print(f"column ends at {self.y:.2f} in, {extra:.2f} in to spread")
        if extra < 0:
            raise SystemExit("column overflows its panel")
        tree = self.slide.shapes._spTree
        n = len(self.sections)
        bounds = self.sections + [len(tree)]
        for k in range(1, n):
            shift = Inches(extra * k / n)
            for el in list(tree)[bounds[k]:bounds[k + 1]]:
                off = el.find(".//{http://schemas.openxmlformats.org/drawingml/2006/main}off")
                off.set("y", str(int(off.get("y")) + shift))

    def _font(self, run, size, color=INK):
        run.font.size = Pt(size)
        run.font.name = FONT
        run.font.color.rgb = color

    def image(self, path, caption=None, width=None, x_offset=0.0, advance=True):
        width = width or COL_W - 2 * PAD
        pic = self.slide.shapes.add_picture(path, Inches(self.x + PAD + x_offset), Inches(self.y), width=Inches(width))
        h = pic.height / 914400
        if caption:
            box = self.slide.shapes.add_textbox(Inches(self.x + PAD + x_offset), Inches(self.y + h + 0.08), Inches(width), Inches(0.5))
            tf = box.text_frame
            tf.word_wrap = True
            tf.margin_left = tf.margin_right = tf.margin_top = tf.margin_bottom = 0
            r = tf.paragraphs[0].add_run()
            r.text = caption
            self._font(r, 20, MUTED)
            h += 0.08 + 0.36 * (1 + len(caption) * 20 / 24 / (width * 9.5))
        if advance:
            self.y += h + 0.35
        return h

    def pair(self, left, right, left_caption, right_caption):
        w = (COL_W - 2 * PAD - 0.3) / 2
        h1 = self.image(left, left_caption, width=w, advance=False)
        h2 = self.image(right, right_caption, width=w, x_offset=w + 0.3, advance=False)
        self.y += max(h1, h2) + 0.35


def bench_numbers():
    rows = list(csv.DictReader(open(os.path.join(ROOT, "results", "bench_results_mac.csv"))))
    get = lambda scene, t: next(r for r in rows if r["scene"] == scene and int(r["threads"]) == t)
    return get


def main():
    prs = Presentation(os.path.join(ROOT, "poster", "template.pptx"))
    slide = prs.slides[0]
    for shape in list(slide.shapes):
        if shape.shape_id not in KEEP:
            shape._element.getparent().remove(shape._element)
        elif shape.shape_id == 153:
            tf = shape.text_frame
            title, instructor = tf.paragraphs[0], tf.paragraphs[-1]
            title.runs[0].text = "Accelerated Ray Tracing of a Two-Car Scene with BVHs and Multithreading"
            for r in title.runs[1:]:
                r._r.getparent().remove(r._r)
            for p in tf.paragraphs[1:-1]:
                p._p.getparent().remove(p._p)
        elif shape.shape_id == 169:
            set_text(shape, "Angelo Abellan and Noah Park")

    get = bench_numbers()
    s10k1 = get("sphere_10000", 1)
    m1 = get("sphere_1000000", 1)
    sti1, sti8 = get("sti_full", 1), get("sti_full", 8)
    brute = float(s10k1["brute_force_seconds"])
    bvh = float(s10k1["median_seconds"])

    # ---- Column 1: introduction and the BVH --------------------------------
    c = Column(slide, 0)
    c.header("Introduction")
    c.text([
        "Our ray tracer tested every triangle for every ray. That is fine for a sphere, "
        "but our two cars have 219,000 triangles, and a 1280x720 frame took minutes.",
        "We added a bounding volume hierarchy (BVH) so each ray only tests the few "
        "triangles near it, and split the image into tiles rendered on several threads.",
        ("Goal: ", "render the hero scene fast, prove the image is unchanged, and measure "
         "the speedup at 1k to 1M triangles and 1, 2, 4 and 8 threads."),
    ])
    c.header("Method: BVH (Noah)")
    c.text([
        ("Ray vs box (slab test). ", "For each axis, the ray o + t·d enters and leaves the "
         "slab at t = (min − o)/d and t = (max − o)/d. The box is hit when the latest "
         "entry is before the earliest exit:"),
        "    t_near = max over axes of min(t0, t1)\n    t_far = min over axes of max(t0, t1)\n    hit if t_far ≥ max(t_near, 0) and t_near < t_closest",
        ("Build. ", "Each mesh gets its own tree. A node with more than 4 triangles is split "
         "at the median triangle along the axis where the centroids spread most, so the "
         "tree is balanced and about log2(n) levels deep."),
        ("Traversal. ", "Skip any box the ray misses or enters past the closest hit so far. "
         "Cost per ray drops from O(n) to about O(log n)."),
        ("Correctness. ", "Boxes are padded a few ULPs and ties keep the lowest triangle "
         "index, so the BVH image matches brute force pixel for pixel."),
    ])
    c.header("Who built what")
    c.text([
        ("Noah: ", "AABBs, slab test, BVH build and traversal, BVH vs brute-force tests."),
        ("Angelo: ", "tile-based multithreading, benchmarks and charts, car models, garage "
         "scene, distributed ray tracing, interactive viewer."),
        ("Both: ", "final scene and camera, images, poster, video."),
    ])
    c.header("Lectures used")
    c.text([
        ("Bounding volumes: ", "AABBs, slab test, BVH."),
        ("Meshes: ", "OBJ loading, ray-triangle test, smooth normals."),
        ("Texture mapping: ", "UVs, bilinear sRGB lookup."),
        ("Distributed ray tracing: ", "antialiasing, soft shadows, glossy reflection."),
        ("Refraction and Fresnel: ", "Schlick reflectance, thin glass."),
    ])

    # ---- Column 2: multithreading and the before/after ------------------------
    c.end()
    c = Column(slide, 1)
    c.header("Method: Multithreading (Angelo)")
    c.text([
        ("Tiles. ", "The image is cut into 32x32 pixel tiles. A rayon thread pool with exactly "
         "N threads hands tiles out by work stealing, so a tile full of car does not leave "
         "other threads idle."),
        ("No shared writes. ", "Each tile renders into its own buffer; buffers are copied "
         "into the image after all tiles finish. No locks."),
        ("Same image. ", "Random samples are seeded per pixel, so 1, 2, 4 or 8 threads and "
         "any tile size give exactly the single-threaded image (tested)."),
    ])
    c.header("Before and After: BVH")
    c.image(os.path.join(IMG, "before_brute_force.png"), "Before: brute force, 423.6 s (1280x720, 1 ray/pixel, 23,736 triangles, 4-core cloud VM).")
    c.image(os.path.join(IMG, "after_bvh.png"), "After: BVH, 2.57 s, 165x faster. Same camera, 0 differing pixels.")
    c.header("Distributed ray tracing")
    c.pair(os.path.join(IMG, "realism_before.png"), os.path.join(IMG, "realism_after.png"),
           "Base: 1 ray/pixel, point lights", "16 jittered rays, area lights, Fresnel, glass")

    # ---- Column 3: results ----------------------------------------------------
    c.end()
    c = Column(slide, 2)
    c.header("Analysis and Results")
    c.text([
        ("Conditions: ", "800x600, 1 ray/pixel, 2 point lights with shadows, 32 px tiles, "
         "median of 5 runs, Apple M1 Pro laptop (8 cores: 6 performance, 2 efficiency)."),
    ], size=25)
    c.image(os.path.join(IMG, "bench_bvh_vs_brute.png"))
    c.text([
        (f"{brute / bvh:.0f}x faster ", f"at 10,200 triangles on 1 thread: {brute:.1f} s brute force vs "
         f"{bvh:.2f} s with the BVH."),
        ("Scales with log n: ", f"1,002,000 triangles render in {float(m1['median_seconds']):.2f} s; "
         "brute force would take hours (it grows linearly: 10x triangles, 10x time)."),
        ("Identical: ", "0 differing pixels BVH vs brute force on every scene."),
    ])
    c.image(os.path.join(IMG, "bench_thread_speedup.png"))
    c.text([
        ("Threads: ", f"2 threads 1.8-2.0x, 4 threads 3.5-3.8x, 8 threads 4.4-6.3x (STI: "
         f"{float(sti1['median_seconds']):.2f} s to {float(sti8['median_seconds']):.3f} s). 8 threads fall short of 8x "
         "because 2 of the 8 cores are slower efficiency cores. Every thread count gives the identical image."),
    ])
    c.header("Summary")
    c.text([
        "A median-split BVH made our renderer hundreds of times faster with no change to "
        "the image, and tiles on 8 threads add another 4-6x. Together they make the "
        "hero image, with 16 rays per pixel and 219k triangles, practical.",
    ])

    # ---- Column 4: hero, bug, references ----------------------------------
    c.end()
    c = Column(slide, 3)
    c.header("Hero Image")
    c.image(os.path.join(IMG, "hero.png"), "2020 Subaru WRX STI and 2000 Acura Integra. 1920x1080, 64 rays/pixel, 219,276 triangles, 19.8 min on a 4-core cloud VM.")
    c.header("What the BVH Buys Us")
    c.stats([
        ("19.8 min", "hero image with the BVH (measured)"),
        ("~2 weeks", "same image without it (estimated: brute force grows with triangle count, ~1,000x here)"),
        ("165x", "garage with 10k cars: 423.6 s brute force vs 2.57 s BVH, identical pixels (measured)"),
        (f"{brute / bvh:.0f}x", f"10,200-triangle sphere: {brute:.1f} s vs {bvh:.2f} s on 1 thread (measured)"),
    ])
    c.header("Key References")
    c.text([
        "[1] Kay and Kajiya, \"Ray Tracing Complex Scenes,\" SIGGRAPH 1986. Slab test.",
        "[2] Goldsmith and Salmon, \"Automatic Creation of Object Hierarchies for Ray Tracing,\" IEEE CG&A 7(5), 1987. Building the hierarchy.",
        "[3] Wald, Boulos and Shirley, \"Ray Tracing Deformable Scenes Using Dynamic BVHs,\" ACM TOG 26(1), 2007. Per-mesh BVH.",
        "[4] Pharr, Jakob and Humphreys, Physically Based Rendering, 4th ed., ch. 7, 2023. Node layout, robust boxes.",
        "[5] Cook, Porter and Carpenter, \"Distributed Ray Tracing,\" SIGGRAPH 1984. Hero image sampling.",
    ], size=22, gap=0.25)
    c.header("Future Work")
    c.text([
        "Split nodes by surface area (SAH) instead of the median, and build one BVH over all meshes "
        "so rays skip whole cars.",
        "Path-traced global illumination for light bouncing off the walls.",
    ])
    c.header("Acknowledgements")
    c.text(["Thanks to Professor Kevin Smith. Car models: Ddiaz Design (CC BY-NC-SA 4.0) and Myedsu (CC BY 4.0) on Sketchfab."], size=22)

    c.end()
    out = os.path.join(ROOT, "poster", "poster.pptx")
    prs.save(out)
    print("Wrote", out)


if __name__ == "__main__":
    main()
