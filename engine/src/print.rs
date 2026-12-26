//! Detector for prints and other pictures scanned on a flatbed or film scanner: the scan is
//! already cropped to the picture, more or less, and what is left around it is the white of the
//! scanner lid (or of the paper). It has nothing to do with the film detector in `lib.rs`.
//!
//! How it works, per image:
//!  1. The tone of the white surround is measured in a thin ring along the image border.
//!  2. From every point of the border a ray runs inwards until the scan stops being white.
//!     These first departures trace the outline of the picture.
//!  3. The tilt is the angle at which the outline points line up best, over all sides together.
//!  4. Each side is the straight line with the most outline points on it and the fewest outside
//!     it. Rays that start in the picture mean that the picture reaches the image border there:
//!     such a side is the image border and there is nothing to remove.
//!  5. Optionally the print's own white paper border is taken off in the same way.
//!  6. The edges are moved past blur and scanner shadow, and the rectangle is fitted into the
//!     image, because Lightroom cannot crop outside it.

use image::{DynamicImage, GenericImageView};

/// Long edge of the analysis image.
const SIZE: u32 = 1400;
/// Largest tilt searched, in degrees. Prints are laid on the glass by hand.
const MAX_TILT: f32 = 10.0;
/// The surround counts as white when its darkest colour channel is at least this bright ...
const WHITE_MIN: f32 = 0.70;
/// ... and it has hardly any colour.
const WHITE_CHROMA: f32 = 0.12;
/// White narrower than this (in analysis pixels) needs a closer look.
const SLIVER: f32 = 4.0;

type Rgb = [f32; 3];

fn diff(a: &Rgb, b: &Rgb) -> f32 {
    (a[0] - b[0])
        .abs()
        .max((a[1] - b[1]).abs())
        .max((a[2] - b[2]).abs())
}

fn darkest(c: &Rgb) -> f32 {
    c[0].min(c[1]).min(c[2])
}

fn chroma(c: &Rgb) -> f32 {
    c[0].max(c[1]).max(c[2]) - darkest(c)
}

fn luma(c: &Rgb) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

fn median(v: &mut [f32]) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let m = v.len() / 2;
    *v.select_nth_unstable_by(m, |a, b| a.total_cmp(b)).1
}

fn median_rgb(v: &[Rgb]) -> Rgb {
    let mut out = [0.0; 3];
    for (k, o) in out.iter_mut().enumerate() {
        let mut c: Vec<f32> = v.iter().map(|p| p[k]).collect();
        *o = median(&mut c);
    }
    out
}

struct Img {
    w: usize,
    h: usize,
    d: Vec<Rgb>,
}

impl Img {
    fn at(&self, x: usize, y: usize) -> &Rgb {
        &self.d[y * self.w + x]
    }

    fn load(img: &DynamicImage) -> Img {
        let (w, h) = img.dimensions();
        let scale = SIZE as f32 / w.max(h) as f32;
        let small = if scale < 1.0 {
            img.thumbnail_exact(
                ((w as f32 * scale).round() as u32).max(8),
                ((h as f32 * scale).round() as u32).max(8),
            )
            .to_rgb8()
        } else {
            img.to_rgb8()
        };
        Img {
            w: small.width() as usize,
            h: small.height() as usize,
            d: small
                .pixels()
                .map(|p| p.0.map(|c| c as f32 / 255.0))
                .collect(),
        }
    }

    /// The image turned so that a picture tilted by `theta` stands straight (same canvas,
    /// rotation about the centre). The second value marks the pixels that exist.
    fn straighten(&self, theta: f32) -> (Img, Vec<bool>) {
        let (s, c) = theta.sin_cos();
        let (cx, cy) = (self.w as f32 / 2.0, self.h as f32 / 2.0);
        let mut d = vec![[0.0; 3]; self.w * self.h];
        let mut ok = vec![false; self.w * self.h];
        for y in 0..self.h {
            for x in 0..self.w {
                let (px, py) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                let sx = cx + c * px - s * py - 0.5;
                let sy = cy + s * px + c * py - 0.5;
                let i = y * self.w + x;
                ok[i] = sx >= -0.5
                    && sy >= -0.5
                    && sx <= self.w as f32 - 0.5
                    && sy <= self.h as f32 - 0.5;
                let sx = sx.clamp(0.0, (self.w - 1) as f32);
                let sy = sy.clamp(0.0, (self.h - 1) as f32);
                let (x0, y0) = (sx as usize, sy as usize);
                let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
                let (fx, fy) = (sx - x0 as f32, sy - y0 as f32);
                for (k, o) in d[i].iter_mut().enumerate() {
                    let top = self.at(x0, y0)[k] * (1.0 - fx) + self.at(x1, y0)[k] * fx;
                    let bot = self.at(x0, y1)[k] * (1.0 - fx) + self.at(x1, y1)[k] * fx;
                    *o = top * (1.0 - fy) + bot * fy;
                }
            }
        }
        (
            Img {
                w: self.w,
                h: self.h,
                d,
            },
            ok,
        )
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Left,
    Top,
    Right,
    Bottom,
}

const SIDES: [Side; 4] = [Side::Left, Side::Top, Side::Right, Side::Bottom];

impl Side {
    fn vertical(self) -> bool {
        matches!(self, Side::Left | Side::Right)
    }

    /// Pixel at depth `d` from this side of the image, `along` the side.
    fn px(self, im: &Img, along: usize, d: usize) -> (usize, usize) {
        match self {
            Side::Left => (d, along),
            Side::Right => (im.w - 1 - d, along),
            Side::Top => (along, d),
            Side::Bottom => (along, im.h - 1 - d),
        }
    }

    fn len(self, im: &Img) -> usize {
        if self.vertical() {
            im.h
        } else {
            im.w
        }
    }

    fn depth(self, im: &Img) -> usize {
        if self.vertical() {
            im.w
        } else {
            im.h
        }
    }
}

/// Tone and noise of the white surround.
struct White {
    tone: Rgb,
    /// Colour difference from which a pixel no longer counts as white.
    limit: f32,
    /// How much colour the white may have (paper yellows).
    chroma: f32,
}

/// The light tones that may be the white around the picture, most common first. Usually there is
/// one; a pale sky that reaches the image border adds another.
fn surrounds(im: &Img) -> Vec<White> {
    let ring = (im.w.max(im.h) / 150).max(3);
    let mut px: Vec<Rgb> = Vec::new();
    let mut total = 0usize;
    for y in 0..im.h {
        for x in 0..im.w {
            if x >= ring && y >= ring && x + ring < im.w && y + ring < im.h {
                continue;
            }
            total += 1;
            let c = im.at(x, y);
            if darkest(c) >= WHITE_MIN && chroma(c) <= WHITE_CHROMA {
                px.push(*c);
            }
        }
    }
    let need = (total / 120).max(20);
    let mut out: Vec<White> = Vec::new();
    while out.len() < 3 && px.len() >= need {
        let mut hist = [0usize; 64];
        for c in &px {
            hist[((luma(c) * 63.0) as usize).min(63)] += 1;
        }
        let sum = |i: usize| -> usize {
            hist[i.saturating_sub(1)..=(i + 1).min(63)]
                .iter()
                .sum::<usize>()
        };
        let best = (0..64usize).max_by_key(|&i| sum(i)).unwrap_or(63);
        if sum(best) < need {
            break;
        }
        let peak = best as f32 / 63.0;
        let near: Vec<Rgb> = px
            .iter()
            .filter(|c| (luma(c) - peak).abs() < 0.04)
            .cloned()
            .collect();
        let tone = median_rgb(&near);
        let mut dev: Vec<f32> = near.iter().map(|c| diff(c, &tone)).collect();
        let noise = median(&mut dev);
        px.retain(|c| (luma(c) - peak).abs() >= 0.05);
        out.push(White {
            tone,
            limit: (5.0 * noise).clamp(0.05, 0.09),
            chroma: 0.14,
        });
    }
    out
}

/// Where a ray stops being white.
#[derive(Clone, Copy, PartialEq)]
enum Hit {
    /// Depth of the first pixel that belongs to the picture (sub-pixel).
    At(f32),
    /// The ray starts in the picture: no white here.
    Border,
    /// Never leaves the white, or there is no image here.
    None,
}

/// Follows one ray inwards from depth `start`. Slow changes of the white (uneven light) are
/// followed; a change that stays for a few pixels ends the ray.
fn ray(
    im: &Img,
    ok: Option<&[bool]>,
    side: Side,
    along: usize,
    start: usize,
    white: &White,
) -> Hit {
    let depth = side.depth(im);
    let get = |d: usize| -> &Rgb {
        let (x, y) = side.px(im, along, d);
        im.at(x, y)
    };
    let exists = |d: usize| -> bool {
        ok.is_none_or(|m| {
            let (x, y) = side.px(im, along, d);
            m[y * im.w + x]
        })
    };
    let mut d0 = start;
    while d0 < depth && !exists(d0) {
        d0 += 1;
    }
    if d0 + 6 >= depth {
        return Hit::None;
    }
    // The outermost pixels can be off (resampling, a dark line at the edge of the glass): the
    // ray may start as soon as white shows up within the first few of them.
    let is_white = |c: &Rgb| {
        diff(c, &white.tone) <= 0.11 && darkest(c) >= WHITE_MIN - 0.08 && chroma(c) <= white.chroma
    };
    let Some(first) =
        (d0..d0 + 4).find(|&d| is_white(get(d)) && diff(get(d), get(d + 1)) < white.limit)
    else {
        return Hit::Border;
    };
    let mut tone = *get(first);
    let mut d = first + 1;
    while d + 4 < depth {
        let c = get(d);
        if diff(c, &tone) > white.limit {
            let stays = (1..=4)
                .filter(|&k| diff(get(d + k), &tone) > white.limit)
                .count();
            if stays >= 3 {
                // sub-pixel: where the change reaches half of its height
                let full = diff(get(d + 2), &tone).max(diff(c, &tone));
                let (a, b) = (diff(get(d - 1), &tone), diff(c, &tone));
                let half = (0.5 * full).clamp(a, b.max(a + 1e-4));
                let f = ((half - a) / (b - a).max(1e-4)).clamp(0.0, 1.0);
                return Hit::At(d as f32 - 0.5 + f);
            }
        } else {
            for (t, v) in tone.iter_mut().zip(c) {
                *t = 0.94 * *t + 0.06 * v;
            }
        }
        d += 1;
    }
    Hit::None
}

fn rays(im: &Img, ok: Option<&[bool]>, side: Side, start: usize, white: &White) -> Vec<Hit> {
    (0..side.len(im))
        .map(|a| ray(im, ok, side, a, start, white))
        .collect()
}

/// Outline points relative to the image centre, per side.
fn outline(im: &Img, hits: &[Vec<Hit>; 4]) -> [Vec<(f32, f32)>; 4] {
    let (cx, cy) = (im.w as f32 / 2.0, im.h as f32 / 2.0);
    let mut out: [Vec<(f32, f32)>; 4] = Default::default();
    for (i, side) in SIDES.iter().enumerate() {
        for (a, h) in hits[i].iter().enumerate() {
            if let Hit::At(d) = h {
                let a = a as f32 + 0.5;
                out[i].push(match side {
                    Side::Left => (*d - cx, a - cy),
                    Side::Right => (im.w as f32 - d - cx, a - cy),
                    Side::Top => (a - cx, *d - cy),
                    Side::Bottom => (a - cx, im.h as f32 - d - cy),
                });
            }
        }
    }
    out
}

/// Number of points on the best straight line across `side` at the tilt `theta`, and its place.
fn line_votes(pts: &[(f32, f32)], side: Side, theta: f32, bin: f32) -> (f32, f32) {
    if pts.is_empty() {
        return (0.0, 0.0);
    }
    let (s, c) = theta.sin_cos();
    let off = |p: &(f32, f32)| {
        if side.vertical() {
            c * p.0 + s * p.1
        } else {
            -s * p.0 + c * p.1
        }
    };
    let lo = pts.iter().map(off).fold(f32::MAX, f32::min);
    let hi = pts.iter().map(off).fold(f32::MIN, f32::max);
    let n = ((hi - lo) / bin) as usize + 3;
    let mut hist = vec![0u32; n + 1];
    for p in pts {
        hist[((off(p) - lo) / bin) as usize + 1] += 1;
    }
    let (k, v) = (1..n)
        .map(|k| (k, hist[k] + hist[k + 1]))
        .max_by_key(|&(k, v)| (v, std::cmp::Reverse(k)))
        .unwrap_or((1, 0));
    (v as f32, lo + k as f32 * bin)
}

/// The tilt at which the outline points line up best.
fn tilt(pts: &[Vec<(f32, f32)>; 4]) -> f32 {
    let score = |deg: f32, bin: f32| -> f32 {
        SIDES
            .iter()
            .enumerate()
            .map(|(i, s)| line_votes(&pts[i], *s, deg.to_radians(), bin).0.powi(2))
            .sum()
    };
    let mut best = (0.0f32, score(0.0, 1.5) * 1.02);
    let steps = (MAX_TILT / 0.1) as i32;
    for k in -steps..=steps {
        let a = k as f32 * 0.1;
        let v = score(a, 1.5);
        if v > best.1 {
            best = (a, v);
        }
    }
    // Refine with a straight-line fit through the points on the lines, all sides together.
    let mut deg = best.0;
    for tol in [2.5f32, 1.5, 1.2] {
        let th = deg.to_radians();
        let (s, c) = th.sin_cos();
        let (mut num, mut den) = (0.0f64, 0.0f64);
        for (i, side) in SIDES.iter().enumerate() {
            let (votes, pos) = line_votes(&pts[i], *side, th, 1.0);
            if votes < 25.0 {
                continue;
            }
            // (along, across) in the tilted system
            let on: Vec<(f32, f32)> = pts[i]
                .iter()
                .map(|p| {
                    let (u, v) = (c * p.0 + s * p.1, -s * p.0 + c * p.1);
                    if side.vertical() {
                        (v, u)
                    } else {
                        (u, v)
                    }
                })
                .filter(|q| (q.1 - pos - 1.0).abs() <= tol)
                .collect();
            if on.len() < 25 {
                continue;
            }
            let n = on.len() as f32;
            let (ma, mc) = (
                on.iter().map(|q| q.0).sum::<f32>() / n,
                on.iter().map(|q| q.1).sum::<f32>() / n,
            );
            let sac: f32 = on.iter().map(|q| (q.0 - ma) * (q.1 - mc)).sum();
            let saa: f32 = on.iter().map(|q| (q.0 - ma).powi(2)).sum();
            // slope of an upright side has the opposite sign of the tilt
            num += if side.vertical() { -sac } else { sac } as f64;
            den += saa as f64;
        }
        if den > 0.0 {
            deg += (num / den).atan().to_degrees().clamp(-0.4, 0.4) as f32;
        }
    }
    if deg.abs() < 0.03 {
        0.0
    } else {
        deg
    }
}

/// One side of the picture in the straightened image.
#[derive(Clone, Copy, Debug)]
struct Edge {
    /// Depth from the image side.
    depth: f32,
    /// Share of the side that supports it (0..1).
    support: f32,
    /// Share of the side where the picture continues outside the line.
    outside: f32,
    /// The picture reaches the image border: nothing to remove here.
    open: bool,
    /// Share of the side where white was seen to end on the line.
    seen: f32,
}

/// First existing pixel of every ray (the straightened image has empty corners).
fn first_px(im: &Img, ok: &[bool], side: Side) -> Vec<f32> {
    (0..side.len(im))
        .map(|a| {
            (0..side.depth(im))
                .find(|&d| {
                    let (x, y) = side.px(im, a, d);
                    ok[y * im.w + x]
                })
                .unwrap_or(side.depth(im)) as f32
        })
        .collect()
}

/// Finds the line of one side from its rays, looking at the rays `lo..hi` only.
fn fit_side(hits: &[Hit], first: &[f32], lo: usize, hi: usize) -> Edge {
    let hi = hi.min(hits.len()).max(lo + 1);
    let n = (hi - lo) as f32;
    let score = |line: f32| -> (f32, f32) {
        let (mut on, mut out) = (0.0, 0.0);
        for a in lo..hi {
            match hits[a] {
                Hit::At(d) => {
                    if (d - line).abs() <= 1.6 {
                        on += 1.0;
                    } else if d < line {
                        out += 1.0;
                    }
                }
                // The picture starts at the image border: right if the line is there or beyond.
                Hit::Border => {
                    if line <= first[a] + 2.5 {
                        on += 1.0;
                    } else {
                        out += 1.0;
                    }
                }
                Hit::None => {}
            }
        }
        (on / n, out / n)
    };
    let mut depths: Vec<f32> = hits[lo..hi]
        .iter()
        .filter_map(|h| match h {
            Hit::At(d) => Some(*d),
            _ => None,
        })
        .collect();
    depths.sort_by(|a, b| a.total_cmp(b));
    let mut cands: Vec<f32> = Vec::new();
    // every place where at least a few outline points lie on one line
    let need = (0.04 * n).max(6.0) as usize;
    let mut i = 0;
    while i < depths.len() {
        let j = depths.partition_point(|&d| d <= depths[i] + 2.0);
        if j - i >= need {
            cands.push(depths[(i + j) / 2]);
        }
        i += 1.max((j - i) / 6);
    }
    let border_first = first[lo..hi].iter().cloned().fold(f32::MAX, f32::min);
    cands.push(border_first);
    let mut best: Option<(f32, f32, f32, f32)> = None; // value, line, support, outside
    for &c in &cands {
        let (on, out) = score(c);
        let v = on - 1.2 * out;
        if best.is_none_or(|b| v > b.0 + 0.01 || (v > b.0 - 0.01 && c < b.1 && on > 0.5 * b.2)) {
            best = Some((v, c, on, out));
        }
    }
    let (_, line, on, out) = best.unwrap_or((0.0, 0.0, 0.0, 0.0));
    let touching = (lo..hi).filter(|&a| hits[a] == Hit::Border).count() as f32 / n;
    if on < 0.12 {
        // No line. Go by where the picture content starts, leaving out stray specks.
        let k = (depths.len() as f32 * 0.03) as usize;
        if touching > 0.12 {
            // The picture reaches the border; the white next to it is part of the picture.
            return Edge {
                depth: border_first,
                support: touching.max(0.6),
                outside: 0.0,
                open: true,
                seen: 0.0,
            };
        }
        let line = if touching > 0.03 {
            border_first
        } else {
            depths.get(k).copied().unwrap_or(border_first)
        };
        return Edge {
            depth: line,
            support: 0.0,
            outside: 0.0,
            open: false,
            seen: 0.0,
        };
    }
    // place the line on the median of its own points
    let mut own: Vec<f32> = depths
        .iter()
        .cloned()
        .filter(|d| (d - line).abs() <= 1.6)
        .collect();
    let open = line <= border_first + 0.01 || own.len() < 6;
    Edge {
        depth: if open { line } else { median(&mut own) },
        support: on,
        outside: out,
        open,
        seen: own.len() as f32 / n,
    }
}

/// Rectangle (l, t, r, b) in the straightened image.
type Rect = (f32, f32, f32, f32);

fn rect_of(im: &Img, e: &[Edge; 4]) -> Rect {
    (
        e[0].depth,
        e[1].depth,
        im.w as f32 - e[2].depth,
        im.h as f32 - e[3].depth,
    )
}

fn fit_all(im: &Img, ok: &[bool], hits: &[Vec<Hit>; 4], start: Rect) -> [Edge; 4] {
    let first: Vec<Vec<f32>> = SIDES.iter().map(|s| first_px(im, ok, *s)).collect();
    let mut rect = start;
    let mut edges = [Edge {
        depth: 0.0,
        support: 0.0,
        outside: 0.0,
        open: false,
        seen: 0.0,
    }; 4];
    // The span of a side is given by its neighbours, so go round a few times.
    for _ in 0..3 {
        for (i, side) in SIDES.iter().enumerate() {
            let (lo, hi) = if side.vertical() {
                (rect.1, rect.3)
            } else {
                (rect.0, rect.2)
            };
            let pad = 0.015 * (hi - lo) + 2.0;
            let lo = (lo + pad).max(0.0) as usize;
            let hi = ((hi - pad).max(lo as f32 + 8.0) as usize).min(side.len(im));
            edges[i] = fit_side(&hits[i], &first[i], lo.min(hi.saturating_sub(8)), hi);
        }
        rect = rect_of(im, &edges);
        if rect.2 - rect.0 < 16.0 || rect.3 - rect.1 < 16.0 {
            break;
        }
    }
    edges
}

/// Colours along a side at depth `d` (from the image side), over the middle of the rectangle.
fn band(im: &Img, ok: &[bool], side: Side, rect: Rect, d: f32) -> Vec<Rgb> {
    let d = d.max(0.0) as usize;
    if d >= side.depth(im) {
        return Vec::new();
    }
    let (lo, hi) = if side.vertical() {
        (rect.1, rect.3)
    } else {
        (rect.0, rect.2)
    };
    let pad = 0.04 * (hi - lo) + 2.0;
    let lo = (lo + pad).max(0.0) as usize;
    let hi = ((hi - pad).max(0.0) as usize).min(side.len(im));
    (lo..hi)
        .filter_map(|a| {
            let (x, y) = side.px(im, a, d);
            ok[y * im.w + x].then(|| *im.at(x, y))
        })
        .collect()
}

/// Median colour of a band and how much it varies along the side.
fn uniformity(v: &[Rgb]) -> (Rgb, f32) {
    let m = median_rgb(v);
    let mut dev: Vec<f32> = v.iter().map(|c| diff(c, &m)).collect();
    (m, median(&mut dev))
}

/// The print's own white paper border, if it has one: a light, even band inside the edges just
/// found that ends at a straight line. The same tone must show on at least three sides, inside
/// or directly outside the edges found so far.
fn paper_border(
    im: &Img,
    ok: &[bool],
    edges: &[Edge; 4],
    rect: Rect,
    lid: &White,
) -> Option<([Edge; 4], Rgb)> {
    let short = (rect.2 - rect.0).min(rect.3 - rect.1);
    // light, even bands at a few depths (the first ones may lie in the scanner's shadow)
    let mut bands: Vec<Vec<(f32, Rgb)>> = Vec::new();
    for (i, side) in SIDES.iter().enumerate() {
        let mut v = Vec::new();
        for step in [3.0f32, 5.0, 7.0, 9.0, 12.0, 15.0, 18.0] {
            let px = band(im, ok, *side, rect, edges[i].depth + step);
            if px.len() < 20 {
                continue;
            }
            let (m, dev) = uniformity(&px);
            if darkest(&m) >= 0.62 && chroma(&m) <= 0.26 && dev <= 0.035 {
                v.push((step, m));
            }
        }
        bands.push(v);
    }
    let start_for = |tone: &Rgb, tol: f32| -> [Option<f32>; 4] {
        std::array::from_fn(|i| {
            bands[i]
                .iter()
                .find(|(_, m)| diff(m, tone) <= tol)
                .map(|b| b.0)
        })
    };
    // On some sides the search may have gone through the paper straight to the picture (paper and
    // lid are often nearly the same tone). There the paper lies outside the edge.
    let outside: Vec<Vec<Rgb>> = SIDES
        .iter()
        .enumerate()
        .map(|(i, side)| {
            [4.0f32, 6.0, 8.0]
                .iter()
                .filter(|back| !edges[i].open && edges[i].depth > **back + 1.0)
                .map(|back| band(im, ok, *side, rect, edges[i].depth - back))
                .filter(|px| px.len() >= 20)
                .map(|px| uniformity(&px))
                .filter(|(_, dev)| *dev <= 0.035)
                .map(|(m, _)| m)
                .collect()
        })
        .collect();
    let count = |tone: &Rgb, s: &[Option<f32>; 4]| -> usize {
        (0..4)
            .filter(|&i| s[i].is_some() || outside[i].iter().any(|m| diff(m, tone) <= 0.035))
            .count()
    };
    let mut choice: Option<(Rgb, [Option<f32>; 4])> = None;
    let mut most = (2usize, 0.0f32);
    for (_, tone) in bands.iter().flatten() {
        let s = start_for(tone, 0.045);
        let key = (count(tone, &s), darkest(tone));
        if key.0 > most.0 || (key.0 == most.0 && choice.is_some() && key.1 > most.1) {
            most = key;
            choice = Some((*tone, s));
        }
    }
    let (tone, starts) = choice?;
    // all sides carry the band, or only some of them (the others are at the picture already)
    let single = starts.iter().flatten().count() < 3;
    let white = White {
        tone,
        limit: lid.limit.max(0.06),
        chroma: 0.30,
    };
    let mut hits: [Vec<Hit>; 4] = Default::default();
    for (i, side) in SIDES.iter().enumerate() {
        if let Some(step) = starts[i] {
            let from = (edges[i].depth + step).max(0.0) as usize;
            hits[i] = rays(im, Some(ok), *side, from, &white);
        }
    }
    let mut inner = *edges;
    let mut r = rect;
    for _ in 0..3 {
        for (i, side) in SIDES.iter().enumerate() {
            let Some(step) = starts[i] else { continue };
            let (lo, hi) = if side.vertical() {
                (r.1, r.3)
            } else {
                (r.0, r.2)
            };
            let pad = 0.03 * (hi - lo) + 2.0;
            let lo = (lo + pad).max(0.0) as usize;
            let hi = ((hi - pad).max(lo as f32 + 8.0) as usize).min(side.len(im));
            let first = vec![edges[i].depth + step; side.len(im)];
            inner[i] = fit_side(&hits[i], &first, lo.min(hi.saturating_sub(8)), hi);
        }
        r = rect_of(im, &inner);
        if r.2 - r.0 < 16.0 || r.3 - r.1 < 16.0 {
            return None;
        }
    }
    if std::env::var("AUTOCROP_DEBUG").is_ok() {
        eprintln!("paper {tone:?} starts {starts:?} single {single}\n  inner {inner:?}");
    }
    // The band must end in a clear line, and a border is a border: not half the print.
    let widest = if single { 0.12 } else { 0.28 } * short;
    let width = |i: usize| inner[i].depth - edges[i].depth;
    let clear: [bool; 4] = std::array::from_fn(|i| {
        starts[i].is_some()
            && inner[i].support >= 0.4
            && !inner[i].open
            && width(i) >= 3.0
            && width(i) <= widest
    });
    let widths: Vec<f32> = (0..4).filter(|&i| clear[i]).map(width).collect();
    if widths.is_empty() || (!single && widths.len() < 3) {
        return None;
    }
    let typical = median(&mut widths.clone());
    if !single && widths.iter().any(|w| *w > 5.0 * typical + 6.0) {
        return None;
    }
    let mut out = inner;
    for i in 0..4 {
        if clear[i] {
            continue;
        }
        out[i] = edges[i];
        if !single && starts[i].is_some() {
            // Here the border runs into pale picture content. Borders are even: take the width
            // of the other sides (and have the photo checked).
            out[i].depth += typical;
            out[i].support = 0.05;
        }
    }
    Some((out, tone))
}

/// Moves an edge inwards past the blur, the scanner's shadow line and what is left of the
/// white: at most 1.5 % of the picture.
fn settle(im: &Img, ok: &[bool], side: Side, edge: &Edge, rect: Rect, white: &[Rgb]) -> f32 {
    let size = if side.vertical() {
        rect.2 - rect.0
    } else {
        rect.3 - rect.1
    };
    let limit = (0.015 * size).clamp(3.0, 18.0) as usize;
    let bands: Vec<Vec<Rgb>> = (0..limit + 5)
        .map(|k| band(im, ok, side, rect, edge.depth + k as f32))
        .collect();
    if bands.iter().any(|b| b.len() < 20) {
        return edge.depth;
    }
    let mut from = 0usize;
    // 1. white left in the outermost pixels (print edges are never perfectly straight)
    let left: Vec<f32> = bands
        .iter()
        .map(|b| {
            b.iter()
                .filter(|c| white.iter().any(|w| diff(c, w) < 0.06))
                .count() as f32
                / b.len() as f32
        })
        .collect();
    let settled = left[limit..].iter().sum::<f32>() / left[limit..].len() as f32;
    if let Some(k) = (0..limit).find(|&k| left[k] <= settled + 0.04) {
        from = k;
    }
    // 2. shadow: grey and far more even along the side than the picture behind it
    let tones: Vec<(Rgb, f32)> = bands.iter().map(|b| uniformity(b)).collect();
    let mut deeper: Vec<f32> = tones[limit..].iter().map(|t| t.1).collect();
    let texture = median(&mut deeper);
    let shadow = |k: usize| {
        let (m, dev) = &tones[k];
        *dev < 0.02 && *dev < 0.35 * texture && chroma(m) <= 0.10
    };
    if let Some(k) = (from..limit).find(|&k| !shadow(k)) {
        if k > from {
            from = k + 1;
        }
    }
    // 3. a last full-length step: the shadow or the paper edge ends and the picture starts
    let stepped = |k: usize| -> f32 {
        let (a, b) = (&bands[k], &bands[k + 2]);
        let n = a.len().min(b.len());
        // Same direction along most of the side, or it is picture content.
        let up = (0..n).filter(|&i| luma(&b[i]) - luma(&a[i]) > 0.05).count();
        let down = (0..n).filter(|&i| luma(&a[i]) - luma(&b[i]) > 0.05).count();
        up.max(down) as f32 / n as f32
    };
    let mut to = from;
    let mut quiet = 0;
    for k in from..limit {
        if stepped(k) >= 0.6 {
            to = k + 2;
            quiet = 0;
        } else {
            quiet += 1;
            if quiet > 4 {
                break;
            }
        }
    }
    edge.depth + to as f32
}

/// The white fades into the picture here instead of ending at an edge. The edge of a print is
/// sharp; a pale sky that dissolves into the white is not, and the line found is only where the
/// sky gets dark enough.
fn fades(im: &Img, ok: &[bool], side: Side, depth: f32, rect: Rect) -> bool {
    let at = |d: f32| -> Vec<Rgb> { band(im, ok, side, rect, depth + d) };
    let (out, near, far) = (at(-4.0), at(5.0), at(26.0));
    let n = out.len().min(near.len()).min(far.len());
    if n < 20 {
        return false;
    }
    let step = |b: &[Rgb]| {
        let mut v: Vec<f32> = (0..n).map(|i| diff(&b[i], &out[i])).collect();
        median(&mut v)
    };
    let (step_near, step_far) = (step(&near), step(&far));
    step_near < 0.16 && step_near < 0.55 * step_far
}

/// Largest shrink-only change of `rect` so that, turned back by `theta`, it lies in the image.
fn fit_inside(rect: Rect, theta: f32, w: f32, h: f32) -> Rect {
    let (s, c) = theta.sin_cos();
    // relative to the centre
    let (mut l, mut t, mut r, mut b) = (
        rect.0 - w / 2.0,
        rect.1 - h / 2.0,
        rect.2 - w / 2.0,
        rect.3 - h / 2.0,
    );
    for _ in 0..12 {
        // image x of a corner is c*u - s*v, image y is s*u + c*v
        for v in [t, b] {
            l = l.max((-w / 2.0 + s * v) / c);
            r = r.min((w / 2.0 + s * v) / c);
        }
        for u in [l, r] {
            t = t.max((-h / 2.0 - s * u) / c);
            b = b.min((h / 2.0 - s * u) / c);
        }
    }
    (l + w / 2.0, t + h / 2.0, r + w / 2.0, b + h / 2.0)
}

/// Result of the print detector, normalised to the image like `Detection`.
#[derive(Clone, Debug)]
pub struct Print {
    pub cx: f32,
    pub cy: f32,
    pub w: f32,
    pub h: f32,
    pub angle: f32,
    pub confidence: f32,
    /// Which of left/top/right/bottom had white to remove.
    pub found: [bool; 4],
    /// No white edge at all: the scan is already cropped to the picture.
    pub clean: bool,
    pub img_w: u32,
    pub img_h: u32,
}

/// Tilt and sides of the picture for one assumed white.
struct Found {
    angle: f32,
    /// The straightened image and which of its pixels exist.
    st: Img,
    ok: Vec<bool>,
    edges: [Edge; 4],
}

impl Found {
    /// A side that is a real line between white and picture. In simulated scans the clearest
    /// side of a real white edge has 85 % or more of its length on one line; lines that are only
    /// picture content (a horizon under a pale sky) stay below 35 %.
    fn real(&self, i: usize) -> bool {
        let e = &self.edges[i];
        if e.open || e.support < 0.6 || e.outside >= 0.2 {
            return false;
        }
        e.depth >= SLIVER || self.thin_white(i) || self.wedges()
    }

    /// A slightly tilted picture in a tightly cropped scan leaves thin white wedges. Two sides
    /// that both show one, at the same tilt, are no accident.
    fn wedges(&self) -> bool {
        let count = SIDES
            .iter()
            .zip(&self.edges)
            .filter(|(s, e)| {
                let run = self.angle.to_radians().abs() * s.len(&self.st) as f32;
                !e.open && e.support >= 0.8 && e.seen >= 0.35 && run >= 2.0
            })
            .count();
        count >= 2
    }

    /// White only a few pixels wide: believed when it is perfectly even.
    fn thin_white(&self, i: usize) -> bool {
        let rect = rect_of(&self.st, &self.edges);
        [0.0f32, 1.0].iter().all(|d| {
            let v = band(&self.st, &self.ok, SIDES[i], rect, *d);
            v.len() >= 20 && uniformity(&v).1 <= 0.012
        })
    }

    /// Total length of clear edges, for comparing assumptions about the white. A line in the
    /// first few pixels is no evidence: every ray that starts on a wrong white ends there.
    fn quality(&self) -> f32 {
        SIDES
            .iter()
            .zip(&self.edges)
            .filter(|(_, e)| !e.open && e.support >= 0.3 && e.outside < 0.2)
            .map(|(s, e)| {
                let v = (e.support - e.outside) * s.len(&self.st) as f32;
                if e.depth >= SLIVER {
                    v
                } else if self.angle.abs() > 0.05 {
                    0.3 * e.seen * v
                } else {
                    0.0
                }
            })
            .sum()
    }
}

fn find(im: &Img, white: &White) -> Found {
    let at = |angle: f32| -> Found {
        let (st, ok) = im.straighten(angle.to_radians());
        let hits: [Vec<Hit>; 4] = SIDES.map(|s| rays(&st, Some(&ok), s, 0, white));
        let edges = fit_all(&st, &ok, &hits, (0.0, 0.0, im.w as f32, im.h as f32));
        Found {
            angle,
            st,
            ok,
            edges,
        }
    };
    let hits: [Vec<Hit>; 4] = SIDES.map(|s| rays(im, None, s, 0, white));
    let f = at(tilt(&outline(im, &hits)));
    // A tilt is only believed when it comes from at least one clear edge. Without one, what
    // looked like an outline is picture content (a pale sky, say): do not turn the picture.
    let outlined = f
        .edges
        .iter()
        .filter(|e| !e.open && e.support >= 0.25)
        .count();
    if f.angle == 0.0 || (0..4).any(|i| f.real(i)) || outlined >= 3 {
        f
    } else {
        at(0.0)
    }
}

/// Finds the picture in a scan with white around it.
pub fn detect(img: &DynamicImage, margin: f32, remove_paper_border: bool) -> Print {
    let im = Img::load(img);
    let (w, h) = (im.w as f32, im.h as f32);
    let whole = Print {
        cx: 0.5,
        cy: 0.5,
        w: 1.0,
        h: 1.0,
        angle: 0.0,
        confidence: 1.0,
        found: [false; 4],
        clean: true,
        img_w: im.w as u32,
        img_h: im.h as u32,
    };
    // Try every candidate for the white and keep the one that gives the clearest edges.
    let mut best: Option<(f32, White, Found)> = None;
    for white in surrounds(&im) {
        let f = find(&im, &white);
        let v = f.quality();
        if std::env::var("AUTOCROP_DEBUG").is_ok() {
            eprintln!(
                "candidate {:?} limit {:.3} angle {:.2} quality {v:.0} {:?}",
                white.tone,
                white.limit,
                f.angle,
                f.edges
                    .map(|e| (e.depth, e.support, e.outside, e.open, e.seen))
            );
        }
        if best.as_ref().is_none_or(|b| v > b.0 * 1.05) {
            best = Some((v, white, f));
        }
    }
    let Some((_, white, found)) = best else {
        return whole;
    };
    let real: [bool; 4] = std::array::from_fn(|i| found.real(i));
    let evidence = real.iter().any(|r| *r);
    let Found {
        angle,
        st,
        ok,
        mut edges,
    } = found;
    if !evidence && edges.iter().filter(|e| e.open).count() >= 2 {
        // No side with a real white edge: pale picture content, nothing to remove.
        return whole;
    }
    for (e, real) in edges.iter_mut().zip(real) {
        if !real && e.depth < SLIVER {
            e.open = true;
            e.support = e.support.max(0.6);
        }
    }
    let theta = angle.to_radians();
    let outer = rect_of(&st, &edges);

    // No white along any side: nothing to do.
    let has_white = |e: &Edge| !e.open && e.depth >= 1.5;
    if edges.iter().all(|e| e.open) && angle.abs() < 0.03 {
        return whole;
    }
    if outer.2 - outer.0 < 0.08 * w || outer.3 - outer.1 < 0.08 * h {
        return Print {
            confidence: 0.0,
            clean: false,
            ..whole
        };
    }

    let mut final_edges = edges;
    let mut whites = vec![white.tone];
    let mut has_paper = false;
    if remove_paper_border {
        if let Some((inner, tone)) = paper_border(&st, &ok, &edges, outer, &white) {
            whites.push(tone);
            final_edges = inner;
            has_paper = true;
        }
    }

    let rect0 = rect_of(&st, &final_edges);
    let mut settled = final_edges;
    for (i, side) in SIDES.iter().enumerate() {
        if !final_edges[i].open {
            settled[i].depth = settle(&st, &ok, *side, &final_edges[i], rect0, &whites);
        }
    }
    let mut rect = rect_of(&st, &settled);

    // Trim (negative margin) only where white was removed; an open side has no white to hide.
    let (rw, rh) = (rect.2 - rect.0, rect.3 - rect.1);
    let add = |i: usize, size: f32| {
        if settled[i].open {
            0.0
        } else {
            margin * size
        }
    };
    rect = (
        rect.0 - add(0, rw),
        rect.1 - add(1, rh),
        rect.2 + add(2, rw),
        rect.3 + add(3, rh),
    );
    rect = fit_inside(rect, theta, w, h);

    // Confidence: the worst side decides.
    let conf_side = |e: &Edge| -> f32 {
        let s = if e.support <= 0.0 {
            0.38
        } else if e.support < 0.25 {
            0.40 + 0.3 * e.support / 0.25
        } else {
            (0.70 + 0.4 * (e.support - 0.25)).min(1.0)
        };
        s - (1.6 * (e.outside - 0.03).max(0.0)).min(0.6)
    };
    let mut confidence = final_edges
        .iter()
        .chain(edges.iter())
        .map(conf_side)
        .fold(1.0f32, f32::min)
        .max(0.0);
    let soft = SIDES
        .iter()
        .enumerate()
        .any(|(i, side)| !edges[i].open && fades(&st, &ok, *side, edges[i].depth, outer));
    if !evidence || soft {
        confidence = confidence.min(0.45);
    }
    if edges.iter().filter(|e| e.support <= 0.0).count() >= 2 {
        confidence = confidence.min(0.3);
    }
    let (fw, fh) = (rect.2 - rect.0, rect.3 - rect.1);
    if fw < 0.08 * w || fh < 0.08 * h {
        confidence = 0.0;
    }

    let (sn, cs) = theta.sin_cos();
    let (dx, dy) = (
        (rect.0 + rect.2) / 2.0 - w / 2.0,
        (rect.1 + rect.3) / 2.0 - h / 2.0,
    );
    let found = std::array::from_fn(|i| has_white(&edges[i]) || has_paper);
    if std::env::var("AUTOCROP_DEBUG").is_ok() {
        eprintln!(
            "print white {:?} limit {:.3} angle {angle:.3} paper {has_paper} soft {soft}",
            white.tone, white.limit
        );
        for (i, n) in ["left", "top", "right", "bottom"].iter().enumerate() {
            eprintln!(
                "  {n:6} outer {:?}\n         final {:?} settled {:.1}",
                edges[i], final_edges[i], settled[i].depth
            );
        }
    }
    Print {
        cx: (w / 2.0 + cs * dx - sn * dy) / w,
        cy: (h / 2.0 + sn * dx + cs * dy) / h,
        w: fw.max(4.0) / w,
        h: fh.max(4.0) / h,
        angle,
        confidence,
        found,
        clean: false,
        img_w: im.w as u32,
        img_h: im.h as u32,
    }
}
