//! Detector for prints and other pictures scanned on a flatbed or film scanner: the scan is
//! already cropped to the picture, more or less, and what is left around it is the white of the
//! scanner lid (or of the paper). It has nothing to do with the film detector in `lib.rs`.
//!
//! How it works, per image, in a copy of 1400 pixels up to step 6:
//!  1. The tone of the white surround is measured in a thin ring along the image border.
//!  2. From every point of the border a ray runs inwards until the scan stops being white.
//!     These first departures trace the outline of the picture.
//!  3. The tilt is the angle at which the outline points line up best, over all sides together.
//!  4. Each side is the straight line with the most outline points on it and the fewest outside
//!     it. Rays that start in the picture mean that the picture reaches the image border there:
//!     such a side is the image border and there is nothing to remove. A side may lean against the
//!     others: old prints were often trimmed by hand.
//!  5. Sides that these steps cannot explain get a second look: the white next to a dark print can be
//!     much darker than elsewhere in the scan, so a line along which the colours change counts too.
//!  6. Optionally the print's own white paper border is taken off in the same way.
//!  7. All sides are measured again in the scan itself, past blur and scanner shadow, and the largest
//!     straight crop is laid inside them (`edges.rs`). It is fitted into the image, because Lightroom
//!     cannot crop outside it.
//!  8. The finished crop is checked for white that is left.

use crate::edges::{self, Scan};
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
/// If the colour goes on changing like this behind an edge (see `edges.rs`), it is no edge but a
/// pale sky that dissolves into the white. In simulated scans 99 % of the edges of prints stay
/// below 0.3, dissolving skies are at 0.5 to 1.1.
const DISSOLVES: f32 = 0.5;
/// Sides that differ by more than this many degrees: such a photo always gets a look. A straight
/// crop costs a good part of the picture there, and it can be better to keep the uneven sides.
const UNEVEN: f32 = 1.0;
/// Share of the scan at each side in which the white is expected to end.
const FAR: f32 = 0.12;
/// How far a side may lean against the others, as a slope (3 degrees). Old prints were often
/// trimmed by hand.
const LEAN: f32 = 0.052;

pub(crate) type Rgb = [f32; 3];

pub(crate) fn diff(a: &Rgb, b: &Rgb) -> f32 {
    (a[0] - b[0])
        .abs()
        .max((a[1] - b[1]).abs())
        .max((a[2] - b[2]).abs())
}

fn darkest(c: &Rgb) -> f32 {
    c[0].min(c[1]).min(c[2])
}

pub(crate) fn chroma(c: &Rgb) -> f32 {
    c[0].max(c[1]).max(c[2]) - darkest(c)
}

fn luma(c: &Rgb) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}

pub(crate) fn median(v: &mut [f32]) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let m = v.len() / 2;
    *v.select_nth_unstable_by(m, |a, b| a.total_cmp(b)).1
}

/// Value that the share `q` of the numbers does not exceed.
pub(crate) fn quantile(v: &mut [f32], q: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let k = ((v.len() - 1) as f32 * q).round() as usize;
    *v.select_nth_unstable_by(k, |a, b| a.total_cmp(b)).1
}

pub(crate) fn median_rgb(v: &[Rgb]) -> Rgb {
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
pub(crate) enum Side {
    Left,
    Top,
    Right,
    Bottom,
}

const NAMES: [&str; 4] = ["left", "top", "right", "bottom"];
pub(crate) const SIDES: [Side; 4] = [Side::Left, Side::Top, Side::Right, Side::Bottom];

impl Side {
    pub(crate) fn vertical(self) -> bool {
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

fn rays(
    im: &Img,
    ok: Option<&[bool]>,
    side: Side,
    start: impl Fn(usize) -> f32,
    white: &White,
) -> Vec<Hit> {
    (0..side.len(im))
        .map(|a| ray(im, ok, side, a, start(a).max(0.0) as usize, white))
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
    if deg.abs() < edges::LEVEL {
        0.0
    } else {
        deg
    }
}

/// One side of the picture in the straightened image.
#[derive(Clone, Copy, Debug)]
struct Edge {
    /// Depth from the image side, at the middle of the image.
    depth: f32,
    /// Change of the depth along the side: it leans against the tilt the sides have in common.
    slope: f32,
    /// Share of the side that supports it (0..1).
    support: f32,
    /// Share of the side where the picture continues outside the line.
    outside: f32,
    /// The picture reaches the image border: nothing to remove here.
    open: bool,
    /// Share of the side where white was seen to end on the line.
    seen: f32,
}

impl Edge {
    const NONE: Edge = Edge {
        depth: 0.0,
        slope: 0.0,
        support: 0.0,
        outside: 0.0,
        open: false,
        seen: 0.0,
    };

    /// The same line a few pixels deeper.
    fn deeper(&self, d: f32) -> Edge {
        Edge {
            depth: self.depth + d,
            ..*self
        }
    }

    /// Depth at the ray `a` of `n`.
    fn at(&self, a: usize, n: usize) -> f32 {
        self.depth + self.slope * (a as f32 + 0.5 - n as f32 / 2.0)
    }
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

/// Finds the line of one side from its rays, looking at the rays `lo..hi` only. If no level line
/// explains the side, it may lean.
fn fit_side(hits: &[Hit], first: &[f32], lo: usize, hi: usize, far: f32) -> Edge {
    let level = fit_level(hits, first, lo, hi);
    if level.support - 1.2 * level.outside >= 0.7 {
        return level;
    }
    match fit_leaning(hits, first, lo, hi, far) {
        Some(e)
            if e.support >= 0.6
                && e.support - 1.2 * e.outside >= level.support - 1.2 * level.outside + 0.15 =>
        {
            e
        }
        _ => level,
    }
}

/// The line with the most outline points on it, at any slope up to `LEAN`. Both ends have to lie
/// within `far` of the image side: a straight line deeper in the picture is a horizon or a wall.
fn fit_leaning(hits: &[Hit], first: &[f32], lo: usize, hi: usize, far: f32) -> Option<Edge> {
    let n = hits.len();
    let hi = hi.min(n).max(lo + 1);
    let x = |a: usize| a as f32 + 0.5 - n as f32 / 2.0;
    let pts: Vec<(f32, f32)> = (lo..hi)
        .filter_map(|a| match hits[a] {
            Hit::At(d) => Some((x(a), d)),
            _ => None,
        })
        .collect();
    let all = (hi - lo) as f32;
    if (pts.len() as f32) < 0.5 * all {
        return None;
    }
    // so fine that a line from end to end stays within its tolerance
    let grid = 2.0 / all;
    let steps = (LEAN / grid) as i32;
    let mut best = (0usize, 0.0f32, 0.0f32); // points, slope, depth
    let mut off: Vec<f32> = Vec::with_capacity(pts.len());
    for k in -steps..=steps {
        let slope = k as f32 * grid;
        off.clear();
        off.extend(pts.iter().map(|p| p.1 - slope * p.0));
        off.sort_unstable_by(|a, b| a.total_cmp(b));
        let mut j = 0;
        for i in 0..off.len() {
            while j < off.len() && off[j] <= off[i] + 3.2 {
                j += 1;
            }
            if j - i > best.0 {
                best = (j - i, slope, off[i] + 1.6);
            }
        }
    }
    let (_, mut slope, mut depth) = best;
    for _ in 0..3 {
        let on: Vec<&(f32, f32)> = pts
            .iter()
            .filter(|p| (p.1 - slope * p.0 - depth).abs() <= 1.8)
            .collect();
        if on.len() < 25 {
            return None;
        }
        let m = on.len() as f32;
        let (ma, md) = (
            on.iter().map(|p| p.0).sum::<f32>() / m,
            on.iter().map(|p| p.1).sum::<f32>() / m,
        );
        let sad: f32 = on.iter().map(|p| (p.0 - ma) * (p.1 - md)).sum();
        let saa: f32 = on.iter().map(|p| (p.0 - ma).powi(2)).sum();
        slope = sad / saa.max(1.0);
        depth = md - slope * ma;
    }
    let line = |a: usize| depth + slope * x(a);
    let deepest = line(lo).max(line(hi - 1));
    if slope.abs() > LEAN || deepest > far {
        return None;
    }
    let (mut on, mut out) = (0.0, 0.0);
    for a in lo..hi {
        match hits[a] {
            Hit::At(d) if (d - line(a)).abs() <= 1.6 => on += 1.0,
            Hit::At(d) if d < line(a) => out += 1.0,
            Hit::Border if line(a) > first[a] + 2.5 => out += 1.0,
            _ => {}
        }
    }
    Some(Edge {
        depth,
        slope,
        support: on / all,
        outside: out / all,
        open: false,
        seen: on / all,
    })
}

/// The best line at the tilt the sides have in common.
fn fit_level(hits: &[Hit], first: &[f32], lo: usize, hi: usize) -> Edge {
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
                slope: 0.0,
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
            slope: 0.0,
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
        slope: 0.0,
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
    let mut edges = [Edge::NONE; 4];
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
            let far = FAR * side.depth(im) as f32;
            edges[i] = fit_side(&hits[i], &first[i], lo.min(hi.saturating_sub(8)), hi, far);
        }
        rect = rect_of(im, &edges);
        if rect.2 - rect.0 < 16.0 || rect.3 - rect.1 < 16.0 {
            break;
        }
    }
    edges
}

/// Colours along a line, over the middle of the rectangle.
fn band(im: &Img, ok: &[bool], side: Side, rect: Rect, line: Edge) -> Vec<Rgb> {
    if line.depth.max(0.0) as usize >= side.depth(im) {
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
            let d = line.at(a, side.len(im)).max(0.0) as usize;
            if d >= side.depth(im) {
                return None;
            }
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
            let px = band(im, ok, *side, rect, edges[i].deeper(step));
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
                .map(|back| band(im, ok, *side, rect, edges[i].deeper(-back)))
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
            let from = edges[i].deeper(step);
            hits[i] = rays(im, Some(ok), *side, |a| from.at(a, side.len(im)), &white);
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
            let from = edges[i].deeper(step);
            let first: Vec<f32> = (0..side.len(im))
                .map(|a| from.at(a, side.len(im)))
                .collect();
            let far = 0.35 * side.depth(im) as f32;
            inner[i] = fit_side(&hits[i], &first, lo.min(hi.saturating_sub(8)), hi, far);
        }
        r = rect_of(im, &inner);
        if r.2 - r.0 < 16.0 || r.3 - r.1 < 16.0 {
            return None;
        }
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

/// A line on which the colour changes in the same way along most of a side.
#[derive(Clone, Copy, Debug)]
struct Common {
    /// At the middle of the image.
    depth: f32,
    slope: f32,
    /// Share of the side where it changes.
    share: f32,
    /// Typical size of the change.
    step: f32,
}

/// Bright and nearly without colour, like the lid, whatever its exact tone.
pub(crate) fn whitish(c: &Rgb) -> bool {
    darkest(c) >= WHITE_MIN - 0.08 && chroma(c) <= WHITE_CHROMA
}

/// Looks for the edge of the picture without knowing how bright the white is on this side. The
/// white next to a print can be a good deal darker on one side than on the others (narrow gap,
/// dark picture, shadow of the lid), and a pale sky can be nearly as light as the white. What
/// gives the edge away in both cases: from the white inwards it is the first place where the
/// colour changes in the same way along most of the side. The side may lean; that is only looked
/// into when no level line is clear.
fn common_line(im: &Img, ok: &[bool], side: Side, rect: Rect) -> Option<Common> {
    let mut best = common_line_at(im, ok, side, rect, 0.0, 1);
    if best.is_some_and(|b| b.step >= 0.15) {
        return best;
    }
    // the change is sharpest where the line runs along the edge
    let mut wanted = best.map_or(0.0, |b| 1.4 * b.step);
    let mut slope = None;
    for k in 1..=15 {
        for lean in [-1.0f32, 1.0].map(|s| s * k as f32 * LEAN / 15.0) {
            if let Some(c) = common_line_at(im, ok, side, rect, lean, 4) {
                if c.step > wanted {
                    wanted = c.step;
                    slope = Some(lean);
                }
            }
        }
    }
    if let Some(line) = slope.and_then(|l| common_line_at(im, ok, side, rect, l, 1)) {
        best = Some(line);
    }
    best
}

/// The same for one slope, looking at every `every`th ray.
fn common_line_at(
    im: &Img,
    ok: &[bool],
    side: Side,
    rect: Rect,
    slope: f32,
    every: usize,
) -> Option<Common> {
    let (lo, hi) = if side.vertical() {
        (rect.1, rect.3)
    } else {
        (rect.0, rect.2)
    };
    let pad = 0.03 * (hi - lo) + 2.0;
    let lo = (lo + pad).max(0.0) as usize;
    let hi = ((hi - pad).max(0.0) as usize).min(side.len(im));
    if hi < lo + 60 {
        return None;
    }
    let far = (FAR * side.depth(im) as f32) as usize;
    // colours averaged over a few pixels along the side, against noise and dust
    let line = Edge {
        slope,
        ..Edge::NONE
    };
    let row = |d: usize| -> Vec<Option<Rgb>> {
        let raw: Vec<Option<Rgb>> = (lo..hi)
            .step_by(every)
            .map(|a| {
                let d = line.at(a, side.len(im)) + d as f32;
                if d < 0.0 || d as usize >= side.depth(im) {
                    return None;
                }
                let (x, y) = side.px(im, a, d as usize);
                ok[y * im.w + x].then(|| *im.at(x, y))
            })
            .collect();
        (0..raw.len())
            .map(|i| {
                let near = &raw[i.saturating_sub(3)..(i + 4).min(raw.len())];
                let mut sum = [0.0; 3];
                for c in near {
                    for (a, b) in sum.iter_mut().zip((*c)?) {
                        *a += b;
                    }
                }
                Some(sum.map(|v| v / near.len() as f32))
            })
            .collect()
    };
    let rows: Vec<Vec<Option<Rgb>>> = (0..(far + 8).min(side.depth(im))).map(row).collect();
    let n = (hi - lo).div_ceil(every) as f32;
    // Is it still the white at this depth? Whitish and smooth along the side.
    let white = |d: usize| -> bool {
        let r = &rows[d];
        let mut there = 0.0;
        let mut good = 0.0;
        for (i, c) in r.iter().enumerate() {
            let Some(c) = c else { continue };
            there += 1.0;
            let next = r.get(i + 14 / every).copied().flatten().unwrap_or(*c);
            if whitish(c) && diff(c, &next) <= 0.03 {
                good += 1.0;
            }
        }
        there >= 0.6 * n && good >= 0.8 * there
    };
    let mut best: Option<Common> = None;
    for d in 3..rows.len().saturating_sub(7) {
        let steps: Vec<Rgb> = (0..rows[d].len())
            .filter_map(|i| {
                let (a, b, c) = (rows[d - 2][i]?, rows[d + 2][i]?, rows[d + 7][i]?);
                // It must stay different: a thin line in the white is dirt or part of the scanner.
                if diff(&a, &c) < 0.010 {
                    return Some([0.0; 3]);
                }
                Some(std::array::from_fn(|k| b[k] - a[k]))
            })
            .collect();
        if (steps.len() as f32) < 0.6 * n {
            continue; // empty corner of the straightened scan
        }
        if !white(d - 2) {
            break;
        }
        let typical = median_rgb(&steps);
        let size = typical.iter().map(|v| v * v).sum::<f32>().sqrt();
        let step = typical.iter().fold(0.0f32, |a, v| a.max(v.abs()));
        if step < 0.012 {
            continue;
        }
        let same = steps
            .iter()
            .filter(|s| s.iter().zip(typical).map(|(a, b)| a * b).sum::<f32>() / size >= 0.010)
            .count() as f32
            / steps.len() as f32;
        if same >= 0.75 && best.is_none_or(|b| step > b.step) {
            best = Some(Common {
                depth: d as f32 + 0.5,
                slope,
                share: same,
                step,
            });
        }
    }
    best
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
        .map(|k| band(im, ok, side, rect, edge.deeper(k as f32)))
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
fn fades(im: &Img, ok: &[bool], side: Side, edge: &Edge, rect: Rect) -> bool {
    let at = |d: f32| -> Vec<Rgb> { band(im, ok, side, rect, edge.deeper(d)) };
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

fn exact_course(p: &Option<edges::Placed>) -> Option<String> {
    let p = p.as_ref()?;
    let c: Vec<String> = p
        .side
        .course
        .iter()
        .map(|c| c.map_or("?".to_string(), |c| format!("{c:.0}")))
        .collect();
    Some(c.join(" "))
}

/// Depths at which the report shows the colours of a side, in units: across an edge, and into the
/// scan where no edge was found, because there may be white that was taken for picture.
const ACROSS: [f32; 11] = [
    -20.0, -12.0, -7.0, -4.0, -2.0, -1.0, 0.0, 1.0, 2.0, 5.0, 10.0,
];
const INWARDS: [f32; 12] = [
    1.0, 2.0, 4.0, 7.0, 12.0, 20.0, 30.0, 45.0, 65.0, 90.0, 120.0, 160.0,
];

fn rgb(c: &Rgb) -> String {
    c.map(|v| format!("{:.0}", v * 255.0)).join("/")
}

/// A row of colours along the depths, for the report.
fn colour_row(
    scan: &Scan,
    theta: f32,
    lines: &edges::Lines,
    i: usize,
    unit: f32,
    edge: bool,
) -> String {
    let depths: &[f32] = if edge { &ACROSS } else { &INWARDS };
    let depths: Vec<f32> = depths.iter().map(|d| d * unit).collect();
    edges::colours(scan, theta, lines, i, &depths)
        .iter()
        .map(|c| c.as_ref().map_or("-".to_string(), rgb))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Report on a scan in which there was nothing to remove: the colours at its borders.
fn borders(img: &DynamicImage, im: &Img) -> String {
    let scan = Scan::new(img);
    let unit = scan.w.max(scan.h) / im.w.max(im.h) as f32;
    let lines = [-scan.w / 2.0, -scan.h / 2.0, scan.w / 2.0, scan.h / 2.0];
    let rows: Vec<String> = NAMES
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let row = colour_row(&scan, 0.0, &lines, i, unit, false);
            format!("  {name:6} from the border inwards {row}")
        })
        .collect();
    rows.join("\n")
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
    /// Sides found by `common_line`.
    common: [Option<Common>; 4],
}

impl Found {
    /// Second look at the sides without a clear line, or with one far inside the scan (a picture
    /// that is pale all over lets the rays run through to the first dark thing).
    fn look_again(&mut self) {
        let (w, h) = (self.st.w as f32, self.st.h as f32);
        for _ in 0..2 {
            for (i, side) in SIDES.iter().enumerate() {
                let e = &self.edges[i];
                let near = e.depth <= FAR * side.depth(&self.st) as f32;
                if self.common[i].is_none() && self.real(i) && e.outside < 0.1 && near {
                    continue;
                }
                let mut rect = rect_of(&self.st, &self.edges);
                if rect.2 - rect.0 < 0.3 * w || rect.3 - rect.1 < 0.3 * h {
                    rect = (0.0, 0.0, w, h);
                }
                let Some(line) = common_line(&self.st, &self.ok, *side, rect) else {
                    continue;
                };
                self.common[i] = Some(line);
                self.edges[i] = Edge {
                    depth: line.depth,
                    slope: line.slope,
                    support: line.share,
                    outside: 0.0,
                    open: false,
                    seen: line.share,
                };
            }
        }
    }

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
            let v = band(&self.st, &self.ok, SIDES[i], rect, Edge::NONE.deeper(*d));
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
        let hits: [Vec<Hit>; 4] = SIDES.map(|s| rays(&st, Some(&ok), s, |_| 0.0, white));
        let edges = fit_all(&st, &ok, &hits, (0.0, 0.0, im.w as f32, im.h as f32));
        Found {
            angle,
            st,
            ok,
            edges,
            common: [None; 4],
        }
    };
    let hits: [Vec<Hit>; 4] = SIDES.map(|s| rays(im, None, s, |_| 0.0, white));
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

/// Finds the picture in a scan with white around it. `report` receives what was measured, as text.
pub fn detect(
    img: &DynamicImage,
    margin: f32,
    remove_paper_border: bool,
    mut report: Option<&mut String>,
) -> Print {
    let im = Img::load(img);
    // For scans that keep their full size: why, and the colours at the borders.
    let mut nothing = |why: &str| {
        if let Some(r) = report.as_deref_mut() {
            r.push_str(&format!("{why}\n{}\n", borders(img, &im)));
        }
    };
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
        if best.as_ref().is_none_or(|b| v > b.0 * 1.05) {
            best = Some((v, white, f));
        }
    }
    let Some((_, white, mut found)) = best else {
        nothing("no white found at the border: nothing to remove");
        return whole;
    };
    found.look_again();
    let real: [bool; 4] = std::array::from_fn(|i| found.real(i) || found.common[i].is_some());
    let evidence = real.iter().any(|r| *r);
    let Found {
        angle,
        st,
        ok,
        mut edges,
        common,
    } = found;
    if !evidence && edges.iter().filter(|e| e.open).count() >= 2 {
        // No side with a real white edge: pale picture content, nothing to remove.
        nothing("no side ends in white: nothing to remove");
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
    if edges.iter().all(|e| e.open) && angle.abs() < edges::LEVEL {
        nothing("no side has white: nothing to remove");
        return whole;
    }
    if outer.2 - outer.0 < 0.08 * w || outer.3 - outer.1 < 0.08 * h {
        nothing("the sides do not enclose a picture");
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
    // The small copy has done its part. From here on in pixels of the scan, from its centre.
    let scan = Scan::new(img);
    let (kx, ky) = (scan.w / w, scan.h / h);
    let unit = (kx + ky) / 2.0;
    let has_edge: [bool; 4] = std::array::from_fn(|i| !final_edges[i].open);
    let rough = [
        (rect0.0 - w / 2.0) * kx,
        (rect0.1 - h / 2.0) * ky,
        (rect0.2 - w / 2.0) * kx,
        (rect0.3 - h / 2.0) * ky,
    ];
    let exact = edges::place(
        &scan,
        theta,
        std::array::from_fn(|i| edges::Line::leaning(i, theta, rough[i], final_edges[i].slope)),
        has_edge,
        unit,
    );
    let theta = exact.theta;
    let mut l = exact.lines;
    for i in 0..4 {
        // outwards is negative for left and top
        let out = if i < 2 { -1.0 } else { 1.0 };
        if !has_edge[i] {
            // nothing to remove here: as far as the scan goes
            l[i] = out * if i % 2 == 0 { scan.w } else { scan.h } / 2.0;
        } else if exact.sides[i].is_none() {
            // white and picture are too much alike for a measurement
            l[i] -= out * (settled[i].depth - final_edges[i].depth) * unit;
        }
    }

    // Trim (negative margin) only where white was removed; an open side has no white to hide.
    let (rw, rh) = (l[2] - l[0], l[3] - l[1]);
    for i in 0..4 {
        if has_edge[i] {
            let out = if i < 2 { -1.0 } else { 1.0 };
            l[i] += out * margin * if i % 2 == 0 { rw } else { rh };
        }
    }
    let rect = fit_inside(
        (
            l[0] + scan.w / 2.0,
            l[1] + scan.h / 2.0,
            l[2] + scan.w / 2.0,
            l[3] + scan.h / 2.0,
        ),
        theta,
        scan.w,
        scan.h,
    );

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
    let mut confidence = 1.0f32;
    // Why the photo needs a look, for the report.
    let mut doubts: Vec<String> = Vec::new();
    for (i, name) in NAMES.iter().enumerate() {
        let c = conf_side(&final_edges[i]).min(conf_side(&edges[i]));
        if c < 0.5 {
            doubts.push(format!("{name}: only part of the side lies on the line"));
        }
        confidence = confidence.min(c.max(0.0));
    }
    if !evidence {
        doubts.push("no side with a clear edge".into());
        confidence = confidence.min(0.45);
    }
    for (i, name) in NAMES.iter().enumerate() {
        let soft = !edges[i].open
            && match &exact.sides[i] {
                Some(p) => p.goes_on > DISSOLVES,
                None => fades(&st, &ok, SIDES[i], &edges[i], outer),
            };
        if soft {
            doubts.push(format!("{name}: the white dissolves into the picture"));
            confidence = confidence.min(0.45);
        }
    }
    // How far the sides are from a rectangle: the largest difference between two of them.
    let tilts: Vec<f32> = exact
        .sides
        .iter()
        .flatten()
        .map(|p| p.tilt.to_degrees())
        .collect();
    let uneven = tilts.iter().fold(f32::MIN, |a, b| a.max(*b))
        - tilts.iter().fold(f32::MAX, |a, b| a.min(*b));
    if uneven > UNEVEN {
        doubts.push(format!(
            "the sides are uneven, they differ by {uneven:.1} degrees"
        ));
        confidence = confidence.min(0.45);
    }
    // The last word has the finished crop: is there still white in it?
    let finished = [
        rect.0 - scan.w / 2.0,
        rect.1 - scan.h / 2.0,
        rect.2 - scan.w / 2.0,
        rect.3 - scan.h / 2.0,
    ];
    let left: [f32; 4] = std::array::from_fn(|i| {
        edges::white_left(
            &scan,
            theta,
            &finished,
            i,
            exact.sides[i].as_ref(),
            has_edge[i],
            unit,
        )
    });
    for (i, name) in NAMES.iter().enumerate() {
        if left[i] > if has_edge[i] { 0.08 } else { 0.6 } {
            doubts.push(format!("{name}: the crop still looks white here"));
            confidence = confidence.min(0.45);
        }
    }
    if edges.iter().filter(|e| e.support <= 0.0).count() >= 2 {
        confidence = confidence.min(0.3);
    }
    let (fw, fh) = (rect.2 - rect.0, rect.3 - rect.1);
    if fw < 0.08 * scan.w || fh < 0.08 * scan.h {
        doubts.push("hardly anything would be left of the picture".into());
        confidence = 0.0;
    }

    let (sn, cs) = theta.sin_cos();
    let (dx, dy) = (
        (rect.0 + rect.2) / 2.0 - scan.w / 2.0,
        (rect.1 + rect.3) / 2.0 - scan.h / 2.0,
    );
    let found = std::array::from_fn(|i| has_white(&edges[i]) || has_paper);
    if report.is_some() {
        let mut say = |text: String| {
            if let Some(r) = report.as_deref_mut() {
                r.push_str(&text);
                r.push('\n');
            }
        };
        say(format!(
            "main white {}, tilt {:.3}, one unit is {unit:.2} px{}",
            rgb(&white.tone),
            theta.to_degrees(),
            if has_paper {
                ", paper border removed"
            } else {
                ""
            },
        ));
        for d in &doubts {
            say(format!("  CHECK {d}"));
        }
        for (i, name) in NAMES.iter().enumerate() {
            let e = &edges[i];
            let from_border = if i % 2 == 0 { scan.w } else { scan.h } / 2.0 - finished[i].abs();
            let how = match &common[i] {
                _ if e.open => "open".to_string(),
                Some(c) => format!("common line, step {:.0}", c.step * 255.0),
                None => "rays".to_string(),
            };
            let measured = match &exact.sides[i] {
                Some(p) => {
                    let mut c: Vec<f32> = p.side.course.iter().flatten().copied().collect();
                    let known = c.len();
                    let middle = median(&mut c);
                    let most = c.iter().fold(f32::MIN, |a, v| a.max(*v));
                    format!(
                        "edge {:.1} px wide, behind it {:.2}, tilt {:.2}, bends {:.1} px, {known} pieces, gives up {:.0} px",
                        p.width,
                        p.goes_on,
                        p.tilt.to_degrees(),
                        most - middle,
                        p.given,
                    )
                }
                None if has_edge[i] => "NOT MEASURED".to_string(),
                None => String::new(),
            };
            say(format!(
                "  {name:6} {how}, on {:.0} %, beyond {:.0} %, cut {from_border:.0} px; {measured}; white left {:.0} %",
                e.support * 100.0,
                e.outside * 100.0,
                left[i] * 100.0
            ));
            let row = colour_row(&scan, theta, &finished, i, unit, has_edge[i]);
            say(format!("         colours {row}"));
            if let Some(p) = &exact_course(&exact.sides[i]) {
                say(format!("         course {p}"));
            }
        }
    }
    Print {
        cx: 0.5 + (cs * dx - sn * dy) / scan.w,
        cy: 0.5 + (sn * dx + cs * dy) / scan.h,
        w: fw.max(4.0) / scan.w,
        h: fh.max(4.0) / scan.h,
        angle: theta.to_degrees(),
        confidence,
        found,
        clean: false,
        img_w: im.w as u32,
        img_h: im.h as u32,
    }
}
