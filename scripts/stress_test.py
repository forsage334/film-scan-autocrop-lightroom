#!/usr/bin/env python3
"""Stress test of the frame detection on synthetic variants of what surrounds the picture.

Real pictures (samples/good, with their accepted frames from samples/expected.json) are cut out
and placed into synthetic surroundings that imitate different camera-scanning setups: strip on a
light table, black mask round a window, slide mount, 120 film, half-frame, raw (negative) tones,
uneven backlight, tilt, loose or tight framing ... The true frame is known, so the result of the
engine can be scored (intersection over union of the two rectangles).

    python3 scripts/stress_test.py [--n 10] [--only name,name] [--keep DIR]

Needs numpy, Pillow (pip install numpy pillow). Developer tool, not part of the plug-in.
"""
import argparse, glob, json, math, os, random, subprocess, sys, tempfile
import numpy as np
from PIL import Image, ImageDraw, ImageFilter

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CW, CH = 2000, 1333            # canvas, strip along x
LW, LH = 2800, 2000            # working layer, larger so that rotation never shows an edge


# ---------------------------------------------------------------- real picture content
def load_contents():
    exp = json.load(open(os.path.join(ROOT, "samples", "expected.json")))
    out = []
    for f in sorted(glob.glob(os.path.join(ROOT, "samples", "good", "*.jpg"))):
        e = exp.get("good/" + os.path.basename(f))
        if not e or not e.get("ok"):
            continue
        im = Image.open(f).convert("L")
        W, H = im.size
        th = e["angle"]
        rot = im.rotate(th, resample=Image.BICUBIC)
        s, c = math.sin(math.radians(th)), math.cos(math.radians(th))
        dx, dy = e["cx"] * W - W / 2, e["cy"] * H - H / 2
        px, py = W / 2 + c * dx + s * dy, H / 2 - s * dx + c * dy
        w, h = e["w"] * W * 0.97, e["h"] * H * 0.97     # trim the last bit of rim
        crop = rot.crop((round(px - w / 2), round(py - h / 2), round(px + w / 2), round(py + h / 2)))
        if crop.height > crop.width:
            crop = crop.transpose(Image.ROTATE_90)
        a = np.asarray(crop, dtype=np.float32) / 255.0
        ring = np.concatenate([a[:12].ravel(), a[-12:].ravel(), a[:, :12].ravel(), a[:, -12:].ravel()])
        out.append({"name": os.path.basename(f)[-12:-4], "img": crop, "edge": float(ring.mean())})
    if not out:
        sys.exit("no scans in samples/good with an entry in samples/expected.json")
    return out


def fit_content(content, w_px, h_px, rng, invert=False):
    """The picture resized/cropped to w x h pixels, as float 0..1."""
    im = content["img"]
    ar = w_px / h_px
    cw, ch = im.size
    if cw / ch > ar:
        nw = int(ch * ar); x0 = (cw - nw) // 2; im = im.crop((x0, 0, x0 + nw, ch))
    else:
        nh = int(cw / ar); y0 = (ch - nh) // 2; im = im.crop((0, y0, cw, y0 + nh))
    im = im.resize((int(round(w_px)), int(round(h_px))), Image.BICUBIC)
    a = np.asarray(im, dtype=np.float32) / 255.0
    if invert:                         # raw negative: dense where the scene is bright, compressed range
        a = 0.08 + 0.55 * (1.0 - a)
    return a


# ---------------------------------------------------------------- drawing helpers
def paste(layer, arr, cx, cy, soft=0.0):
    h, w = arr.shape
    x0, y0 = int(round(cx - w / 2)), int(round(cy - h / 2))
    xs0, ys0 = max(x0, 0), max(y0, 0)
    xs1, ys1 = min(x0 + w, layer.shape[1]), min(y0 + h, layer.shape[0])
    if xs1 <= xs0 or ys1 <= ys0:
        return
    patch = arr[ys0 - y0:ys1 - y0, xs0 - x0:xs1 - x0]
    layer[ys0:ys1, xs0:xs1] = patch


def rrect(layer, cx, cy, w, h, r, value):
    """Rounded rectangle filled with `value`."""
    im = Image.fromarray(np.zeros(layer.shape, dtype=np.uint8))
    ImageDraw.Draw(im).rounded_rectangle([cx - w / 2, cy - h / 2, cx + w / 2, cy + h / 2], radius=r, fill=255)
    m = np.asarray(im) > 127
    layer[m] = value


def background(kind, rng):
    base = {"white": 0.97, "grad": 1.0, "black": 0.015, "gray": 0.55}[kind]
    L = np.full((LH, LW), base, dtype=np.float32)
    if kind == "grad":                     # light panel that fades towards the corners
        yy, xx = np.mgrid[0:LH, 0:LW]
        d = np.hypot((xx - LW / 2) / (LW / 2), (yy - LH / 2) / (LH / 2)) / math.sqrt(2)
        L = 1.0 - 0.38 * d ** 1.6
    return L


# ---------------------------------------------------------------- scene builders
def build(v, content, other, rng):
    """Returns (canvas float array CHxCW, truth dict) for variant dict v."""
    fmt = v.get("format", "35")
    along_mm, across_mm, strip_mm = FORMATS[fmt]
    has_holes = fmt in ("35", "half", "xpan")

    fill = rng.uniform(*v.get("fill", (0.66, 0.76)))
    if "fill" not in v and across_mm > along_mm * 0.9:   # keep tall frames inside the canvas
        fill = min(fill, 0.62 * CH / CW * along_mm / across_mm * 1.0 + 0.0)
        fill = max(fill, 0.3)
    k = fill * CW / along_mm                          # pixels per mm
    cxL, cyL = LW / 2, LH / 2
    pol = v.get("polarity", "pos")
    raw = pol == "raw"

    L = background(v.get("bg", "white"), rng)
    if v.get("bg_noise", 0.004):
        L += rng.normal(0, v.get("bg_noise", 0.004), L.shape).astype(np.float32)

    rim = v.get("rim", 0.08)
    if raw:
        rim = v.get("rim_raw", 0.62)
    layout = v.get("layout", "strip")
    pic_w, pic_h = along_mm * k, across_mm * k
    soft = v.get("soft", 0.0)
    pic = fit_content(content, pic_w, pic_h, rng, invert=raw)
    if v.get("edge_fade"):                              # picture edge dims into the rim (vignetting)
        f = int(v["edge_fade"] * pic_h)
        for i in range(f):
            g = i / f
            pic[i] *= 0.6 + 0.4 * g; pic[-1 - i] *= 0.6 + 0.4 * g
            pic[:, i] *= 0.6 + 0.4 * g; pic[:, -1 - i] *= 0.6 + 0.4 * g

    truth = (cxL, cyL, pic_w, pic_h)
    if layout in ("strip", "window"):
        gx = np.linspace(0, 1, LW, dtype=np.float32)[None, :]
        rim_img = np.full((LH, LW), rim, dtype=np.float32) + v.get("rim_grad", 0.0) * (gx - 0.5)
        rim_img += rng.normal(0, v.get("rim_noise", 0.004), rim_img.shape).astype(np.float32)
        y0, y1 = int(cyL - strip_mm * k / 2), int(cyL + strip_mm * k / 2)
        L[y0:y1] = rim_img[y0:y1]
        if v.get("rim_marks"):                          # edge print: ticks and numbers along the rim
            for x in range(0, LW, int(6.5 * k)):
                L[y0 + int(0.8 * k):y0 + int(2.3 * k), x:x + int(0.5 * k)] = rim * 0.3 + 0.55
                L[y1 - int(2.3 * k):y1 - int(0.8 * k), x + int(2 * k):x + int(2.5 * k)] = rim * 0.3 + 0.55
        if v.get("holes", True) and has_holes:
            pitch = 4.75 * k
            phase = rng.uniform(0, pitch)
            tone = {"dark": 0.0, "bright": 1.0, "bg": L[5, 5]}[v.get("hole_tone", "dark" if not raw else "bright")]
            if v.get("flare"):                          # light from the holes veils the rim round them
                yy_, xx_ = np.mgrid[0:LH, 0:LW]
                glow = np.zeros((LH, LW), np.float32)
                x = phase - pitch * 3
                while x < LW + pitch:
                    for row in (-1, 1):
                        glow += np.exp(-(((xx_ - x) / (2.2 * k)) ** 2 + ((yy_ - (cyL + row * 13.7 * k)) / (2.2 * k)) ** 2)) * v["flare"]
                    x += pitch
                band = np.zeros((LH, LW), np.float32); band[y0:y1] = 1.0
                L += glow * band
            for row in (-1, 1):
                yy = cyL + row * 13.7 * k
                x = phase - pitch * 3
                while x < LW + pitch:
                    rrect(L, x, yy, 2.0 * k, 2.0 * k, 0.4 * k, tone)
                    x += pitch
        # neighbouring pictures, separated by a bar of rim
        if v.get("neighbours", True) and layout == "strip":
            gap = v.get("gap_mm", 2.0)
            for sgn in (-1, 1):
                nb = fit_content(other, pic_w, pic_h, rng, invert=raw)
                paste(L, nb, cxL + sgn * (along_mm + gap) * k, cyL)
        paste(L, pic, cxL, cyL)
        if v.get("frame_line"):                         # unexposed line round the picture
            t = max(2, int(v["frame_line"] * k))
            x0, x1 = int(cxL - pic_w / 2), int(cxL + pic_w / 2); y0f, y1f = int(cyL - pic_h / 2), int(cyL + pic_h / 2)
            ring = np.zeros(L.shape, bool)
            ring[y0f - t:y1f + t, x0 - t:x1 + t] = True
            ring[y0f:y1f, x0:x1] = False
            L[ring] = rim * 0.4
        if layout == "window":                          # black mask with an opening round the frame
            m = v.get("margin_mm", 2.0)
            mask = np.full(L.shape, True)
            mx0, mx1 = int(cxL - pic_w / 2 - m * k), int(cxL + pic_w / 2 + m * k)
            my0, my1 = int(cyL - pic_h / 2 - m * k), int(cyL + pic_h / 2 + m * k)
            mask[my0:my1, mx0:mx1] = False
            L[mask] = v.get("mask_tone", 0.012)
    elif layout == "mount":                             # slide in a mount, window slightly inside the picture
        mount_tone = v.get("mount", 0.9)
        L[:] = np.where(True, L, L)
        mw, mh = 50.0 * k, 50.0 * k
        rrect(L, cxL, cyL, mw, mh, 2.0 * k, mount_tone)
        win = pic[int(0.02 * pic_h):int(pic_h * 0.98), int(0.02 * pic_w):int(pic_w * 0.98)]
        paste(L, win, cxL, cyL)
        truth = (cxL, cyL, win.shape[1], win.shape[0])
    elif layout == "bleed":
        # picture fills (or overfills) the canvas; only a little rim round it
        L[:] = rim
        paste(L, pic, cxL, cyL)
    L = np.clip(L, 0, 1)
    T = np.zeros((LH, LW), np.uint8)
    T[int(truth[1] - truth[3] / 2):int(truth[1] + truth[3] / 2), int(truth[0] - truth[2] / 2):int(truth[0] + truth[2] / 2)] = 255
    Tm = Image.fromarray(T)

    # tilt and perspective
    tilt = rng.uniform(*v.get("tilt", (-2.5, 2.5)))
    im = Image.fromarray((L * 255).astype(np.uint8))
    if v.get("keystone"):
        ks = rng.uniform(*v["keystone"]) * rng.choice([-1, 1])
        a = ks / 2
        w_, h_ = im.size
        # shrink one side: trapezoid
        quad = (0, a * h_, 0, h_ * (1 - a), w_, h_, w_, 0)
        im = im.transform(im.size, Image.QUAD, quad, resample=Image.BICUBIC)
        Tm = Tm.transform(Tm.size, Image.QUAD, quad, resample=Image.NEAREST)
    im = im.rotate(-tilt, resample=Image.BICUBIC, center=(cxL, cyL), fillcolor=int(L[0, 0] * 255))
    Tm = Tm.rotate(-tilt, resample=Image.NEAREST, center=(cxL, cyL), fillcolor=0)
    dx = rng.uniform(*v.get("dx", (-0.05, 0.05))) * CW
    dy = rng.uniform(*v.get("dy", (-0.04, 0.04))) * CH
    left, top = int(round(cxL - CW / 2 - dx)), int(round(cyL - CH / 2 - dy))
    canvas = np.asarray(im.crop((left, top, left + CW, top + CH)), dtype=np.float32) / 255.0
    Tm = Tm.crop((left, top, left + CW, top + CH))

    # light and camera
    if v.get("hotspot"):
        yy, xx = np.mgrid[0:CH, 0:CW]
        hx, hy = rng.uniform(0.15, 0.85) * CW, rng.uniform(0.15, 0.85) * CH
        canvas = canvas + v["hotspot"] * np.exp(-(((xx - hx) / 260) ** 2 + ((yy - hy) / 260) ** 2))
    if v.get("vignette"):
        yy, xx = np.mgrid[0:CH, 0:CW]
        d = np.hypot((xx - CW / 2) / (CW / 2), (yy - CH / 2) / (CH / 2)) / math.sqrt(2)
        canvas = canvas * (1 - v["vignette"] * d ** 2)
    canvas = np.clip(canvas, 0, 1)
    if v.get("tone"):                                   # exposure and tone curve of the capture
        gamma, lo, hi, gain = v["tone"]
        canvas = np.clip(lo + (hi - lo) * np.clip(canvas * gain, 0, 1) ** gamma, 0, 1)
    img = Image.fromarray((canvas * 255).astype(np.uint8))
    if v.get("blur"):
        img = img.filter(ImageFilter.GaussianBlur(v["blur"]))
    arr = np.asarray(img, dtype=np.float32) + rng.normal(0, v.get("noise", 2.5), (CH, CW))
    img = Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8))

    if v.get("orient") == "portrait":
        img = img.transpose(Image.ROTATE_90)
        Tm = Tm.transpose(Image.ROTATE_90)
    return img, Tm, tilt


# ---------------------------------------------------------------- scoring
def poly(cx, cy, w, h, deg):
    s, c = math.sin(math.radians(deg)), math.cos(math.radians(deg))
    return [(cx + c * x - s * y, cy + s * x + c * y) for x, y in ((-w / 2, -h / 2), (w / 2, -h / 2), (w / 2, h / 2), (-w / 2, h / 2))]


def poly_mask(p, size, scale=0.25):
    im = Image.new("L", (int(size[0] * scale), int(size[1] * scale)), 0)
    ImageDraw.Draw(im).polygon([(x * scale, y * scale) for x, y in p], fill=255)
    return np.asarray(im) > 127


def iou(a, b):
    return float((a & b).sum() / max(1, (a | b).sum()))


# ---------------------------------------------------------------- variants
def V(**k):
    return k


# format: (frame along the strip, frame across the strip, film width) in mm
FORMATS = {
    "35": (36.0, 24.0, 35.0),
    "half": (18.0, 24.0, 35.0),          # portrait frame in a landscape strip
    "xpan": (65.0, 24.0, 35.0),
    "6x6": (56.0, 56.0, 61.5),
    "6x45": (41.5, 56.0, 61.5),          # as the film lies: portrait frame in a landscape strip
    "6x45L": (56.0, 41.5, 61.5),         # camera turned: landscape 4:3 frame
    "6x7": (69.0, 56.0, 61.5),
    "6x9": (84.0, 56.0, 61.5),
}


STD = dict(layout="strip", bg="white", rim=0.08, holes=True, hole_tone="dark")
VARIANTS = {
    # --- 35 mm, the plug-in's default (Automatic: sprocket holes + 3:2) ---
    "01 strip dark rim (like the test scans)": V(**STD),
    "02 strip, portrait canvas": V(**STD, orient="portrait"),
    "03 strip, brighter film base rim (0.35)": V(**{**STD, "rim": 0.35}),
    "04 strip, mid grey rim (0.6)": V(**{**STD, "rim": 0.6}),
    "05 strip, no neighbours visible": V(**STD, neighbours=False),
    "06 strip, holes bright (backlit)": V(**{**STD, "hole_tone": "bright"}),
    "07 strip, edge print on rim": V(**STD, rim_marks=True),
    "08 strip, rim gradient (uneven backlight)": V(**STD, rim_grad=0.25),
    "09 strip, grey light panel with vignette": V(**{**STD, "bg": "grad"}, vignette=0.2),
    "10 strip, hot spot on the rim": V(**STD, hotspot=0.35),
    "11 strip, dark frame line round picture": V(**STD, frame_line=0.6),
    "12 strip, soft out-of-focus edges": V(**STD, blur=4.0, soft=1),
    "13 strip, picture edge fades (vignetting)": V(**STD, edge_fade=0.04),
    "14 strip, no holes visible (covered)": V(**{**STD, "holes": False}),
    "15 strip on black background": V(**{**STD, "bg": "black"}),
    "16 raw negative tones (rim bright, picture inverted)": V(**{**STD, "polarity": "raw", "hole_tone": "bright"}),
    "17 raw negative, grey light panel": V(**{**STD, "polarity": "raw", "bg": "grad", "hole_tone": "bright"}, vignette=0.15),
    "18 dark-edge pictures only on dark rim": V(**{**STD, "rim": 0.02}, only="dark"),
    "19 bright-edge pictures on bright rim (0.8)": V(**{**STD, "rim": 0.8}, only="bright"),
    # --- masks and carriers ---
    "20 black mask, window 2 mm larger": V(layout="window", margin_mm=2.0, holes=False),
    "21 black mask, window 0.5 mm larger": V(layout="window", margin_mm=0.5, holes=False),
    "22 black mask, tight window, dark-edge picture": V(layout="window", margin_mm=0.0, holes=False, only="dark"),
    "23 black mask window, holes visible in opening": V(layout="window", margin_mm=6.5, holes=True, hole_tone="dark"),
    # --- framing and geometry ---
    "24 loose framing: frame fills 97 % of the width": V(**STD, fill=(0.95, 0.99)),
    "25 frame cut off by the image edge (104 %)": V(**STD, fill=(1.02, 1.06)),
    "26 small in the image (45 %)": V(**STD, fill=(0.42, 0.48)),
    "27 strong tilt 4-5 degrees": V(**STD, tilt=(4.0, 5.0)),
    "28 tilt 6-7 degrees (above the search range)": V(**STD, tilt=(6.0, 7.0)),
    "29 keystone 2 % (camera not parallel)": V(**STD, keystone=(0.015, 0.025)),
    "30 off centre by 20 %": V(**STD, dx=(0.15, 0.2), dy=(0.0, 0.05)),
    # --- other film ---
    "31 slide in white mount": V(layout="mount", mount=0.9, holes=False),
    "32 slide in dark plastic mount": V(layout="mount", mount=0.12, holes=False),
    "33 half-frame (Automatic)": V(**{**STD, "format": "half"}),
    "34 medium format 6x6, aspect 1:1 set": V(layout="strip", format="6x6", holes=False, rim=0.06, rim_marks=True, aspect=1.0, sprockets=False),
    "35 medium format 6x4.5 turned (landscape), aspect 4:3": V(layout="strip", format="6x45L", holes=False, rim=0.06, aspect=56 / 41.5, sprockets=False),
    "36 medium format 6x7, aspect 7:6 set": V(layout="strip", format="6x7", holes=False, rim=0.06, aspect=69 / 56, sprockets=False),
    "37 35 mm, aspect fixed 3:2 (holes off)": V(**STD, aspect=1.5, sprockets=False),
    "38 half-frame, aspect 4:3 set (portrait frame, landscape strip)": V(**{**STD, "format": "half"}, aspect=4 / 3, sprockets=False),
    "39 6x4.5 as the film lies (portrait frame), aspect 4:3": V(layout="strip", format="6x45", holes=False, rim=0.06, aspect=56 / 41.5, sprockets=False),
    "40 XPan 65x24, aspect 2.71 set": V(**{**STD, "format": "xpan"}, aspect=65 / 24, sprockets=False, fill=(0.8, 0.88)),
    "41 holes with flare/halo (Valoi sprocket mask)": V(**STD, flare=0.35),
    "42 picture fills the whole image, no border at all": V(layout="bleed", fill=(1.12, 1.2), full=True),
    "44 darker exposure (gamma 1.8)": V(**STD, tone=(1.8, 0.0, 1.0, 1.0)),
    "45 brighter exposure (gamma 0.55)": V(**STD, tone=(0.55, 0.0, 1.0, 1.0)),
    "46 low contrast, blacks lifted to 0.08, whites 0.85": V(**STD, tone=(1.0, 0.08, 0.85, 1.0)),
    "47 high contrast, highlights clipped (gain 1.6)": V(**STD, tone=(1.0, 0.0, 1.0, 1.6)),
    "48 slightly lifted blacks (0.04), like a flat profile": V(**STD, tone=(1.0, 0.04, 1.0, 1.0)),
    "43 6x9 medium format, aspect 3:2 set": V(layout="strip", format="6x9", holes=False, rim=0.06, aspect=1.5, sprockets=False, fill=(0.8, 0.88)),
}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--n", type=int, default=10, help="images per variant")
    ap.add_argument("--only", default="", help="comma separated variant number prefixes, e.g. 01,16")
    ap.add_argument("--keep", default="", help="folder for the generated images and overlays of failures")
    ap.add_argument("--seed", type=int, default=7)
    ap.add_argument("--min-conf", type=float, default=0.15, help="lowest confidence at which the plug-in still applies a crop")
    args = ap.parse_args()
    contents = load_contents()
    dark = [c for c in contents if c["edge"] < 0.2] or contents
    bright = [c for c in contents if c["edge"] > 0.55] or contents
    engine = None
    for p in (os.path.join(ROOT, "engine/target/release/autocrop"), os.path.join(ROOT, "AutoCrop.lrplugin/bin/mac/autocrop")):
        if os.path.exists(p):
            engine = p; break
    if not engine:
        sys.exit("engine not built")
    pick = [s for s in args.only.split(",") if s]
    keep = args.keep
    if keep:
        os.makedirs(keep, exist_ok=True)

    rows = []
    for name, v in VARIANTS.items():
        if pick and not any(name.startswith(p) for p in pick):
            continue
        rng = np.random.default_rng(args.seed + int(name[:2]))
        prng = random.Random(args.seed + int(name[:2]))
        with tempfile.TemporaryDirectory() as tmp:
            items, truths = [], {}
            for i in range(args.n):
                pool = dark if v.get("only") == "dark" else bright if v.get("only") == "bright" else contents
                c, o = prng.choice(pool), prng.choice(contents)
                img, tmask, tilt = build(v, c, o, rng)
                p = os.path.join(tmp, f"{i:02d}.jpg")
                img.save(p, quality=90)
                items.append({"id": f"{i:02d}", "path": p})
                truths[f"{i:02d}"] = (tmask, img.size, c["name"], tilt)
            opts = {"margin": 0.0, "aspect": v.get("aspect", 1.5), "use_sprockets": v.get("sprockets", True)}
            json.dump({"options": opts, "images": items}, open(os.path.join(tmp, "m.json"), "w"))
            subprocess.run([engine, "detect", "--manifest", os.path.join(tmp, "m.json"), "--out", os.path.join(tmp, "r.json")], check=True)
            res = {r["id"]: r for r in json.load(open(os.path.join(tmp, "r.json")))["results"]}
            sc = []
            for i, it in enumerate(items):
                tmask, size, cname, tilt = truths[it["id"]]
                r = res[it["id"]]
                W, H = size
                tm = np.asarray(tmask.resize((int(W * 0.25), int(H * 0.25)), Image.NEAREST)) > 127
                if not r["ok"] or r["confidence"] < args.min_conf:
                    # the plug-in leaves the photo alone: the full frame stays
                    full = np.ones_like(tm)
                    sc.append((iou(tm, full), r.get("confidence", 0.0), 0.0, True))
                    continue
                b = poly_mask(poly(r["cx"] * W, r["cy"] * H, r["w"] * W, r["h"] * H, r["angle"]), size)
                u = iou(tm, b)
                sc.append((u, r["confidence"], abs(r["angle"] - tilt), False))
                if keep and u < 0.93:
                    im = Image.open(it["path"]).convert("RGB")
                    d = ImageDraw.Draw(im)
                    e = poly(r["cx"] * W, r["cy"] * H, r["w"] * W, r["h"] * H, r["angle"]); d.line(e + [e[0]], fill=(255, 0, 0), width=5)
                    ov = np.asarray(tmask)
                    edge = np.asarray(tmask.filter(ImageFilter.FIND_EDGES)) > 100
                    a_ = np.asarray(im).copy(); a_[edge] = (0, 200, 255)
                    Image.fromarray(a_).resize((W // 2, H // 2)).save(os.path.join(keep, f"{name[:2]}_{cname}_{it['id']}_iou{u:.2f}_c{r['confidence']:.2f}.jpg"))
            rows.append((name, sc))

    print(f"{'variant':<64}{'n':>3} {'good':>5} {'ok':>4} {'bad':>4} {'skip':>5} {'med IoU':>8} {'silent':>7}")
    tot = {"n": 0, "good": 0, "ok": 0, "bad": 0, "silent": 0, "skip": 0}
    allsc = []
    for name, sc in rows:
        ious = np.array([x[0] for x in sc]); conf = np.array([x[1] for x in sc]); skipped = np.array([x[3] for x in sc])
        full = ious >= 0.97
        good = int((full & ~skipped).sum()); ok = int(((ious >= 0.93) & (ious < 0.97) & ~skipped).sum())
        bad = int(((ious < 0.93) & ~skipped).sum()); skip = int(skipped.sum())
        silent = int(((ious < 0.93) & ~skipped & (conf >= 0.5)).sum())
        print(f"{name:<64}{len(sc):>3} {good:>5} {ok:>4} {bad:>4} {skip:>5} {np.median(ious):>8.3f} {silent:>7}")
        tot["n"] += len(sc); tot["good"] += good; tot["ok"] += ok; tot["bad"] += bad; tot["silent"] += silent; tot["skip"] += skip
        allsc += [x for x in sc if not x[3]]
    print("-" * 100)
    print(f"all: {tot['n']} images: good {tot['good']}, ok {tot['ok']}, bad {tot['bad']}, skipped {tot['skip']}; "
          f"bad AND confidence >= 0.5 (not tagged): {tot['silent']}")
    print("good: IoU >= 0.97 | ok: 0.93-0.97 | bad: < 0.93 (a crop was applied) | skip: no crop applied (confidence below the minimum)")
    print()
    print("What would a higher minimum confidence for applying a crop do? (crops applied at 0.15 and up)")
    print(f"{'min conf':<10}{'applied':>8}{'good':>6}{'ok':>5}{'bad':>5}{'skipped':>9}{'good lost':>10}{'bad avoided':>12}")
    base_bad = sum(x[0] < 0.93 for x in allsc)
    for thr in (0.15, 0.25, 0.35, 0.40, 0.45, 0.50):
        ap = [x for x in allsc if x[1] >= thr]; sk = [x for x in allsc if x[1] < thr]
        print(f"{thr:<10.2f}{len(ap):>8}{sum(x[0] >= 0.97 for x in ap):>6}{sum(0.93 <= x[0] < 0.97 for x in ap):>5}{sum(x[0] < 0.93 for x in ap):>5}"
              f"{len(sk):>9}{sum(x[0] >= 0.93 for x in sk):>10}{base_bad - sum(x[0] < 0.93 for x in ap):>12}")
    print()
    print("How well does confidence separate good from bad crops (applied crops only)?")
    print(f"{'confidence':<14}{'n':>5}{'good %':>8}{'ok %':>7}{'bad %':>7}")
    for lo, hi in ((0, 0.2), (0.2, 0.35), (0.35, 0.5), (0.5, 0.7), (0.7, 1.01)):
        sel = [x for x in allsc if lo <= x[1] < hi]
        if sel:
            n = len(sel)
            print(f"{lo:.2f}-{min(hi, 1.0):.2f}    {n:>5}{100 * sum(x[0] >= 0.97 for x in sel) / n:>8.0f}{100 * sum(0.93 <= x[0] < 0.97 for x in sel) / n:>7.0f}{100 * sum(x[0] < 0.93 for x in sel) / n:>7.0f}")


if __name__ == "__main__":
    main()
