//! The exact place of the edges of a print, measured in the scan itself.
//!
//! `print.rs` finds the picture in a small copy of the scan. One pixel of that copy is three to
//! four pixels of an 800 dpi scan, so what is left at the edge can be a visible sliver. Here every
//! side is measured again at full resolution:
//!  1. The side is cut into short pieces. In each piece the place where the colour is half way
//!     between the white and the picture is looked up. Together the pieces show the course of the
//!     edge: edges of prints are bowed and wavy, and an end can bend away.
//!  2. The line is turned until it lies along the edge. Every side has its own tilt: prints that
//!     were trimmed by hand are not rectangles.
//!  3. All pieces laid on top of each other show how wide the edge is: blur, the soft shadow of the
//!     paper, its cut edge. The edge is over where the picture looks like it does a little deeper.
//!  4. The crop is the largest rectangle that keeps nearly all pieces of all sides past their edge,
//!     at the tilt that gives up the least of the picture.

use crate::print::{chroma, diff, median, median_rgb, quantile, whitish, Rgb, Side, SIDES};
use image::{DynamicImage, ImageBuffer, RgbImage};

/// Pieces per side, and places measured in each of them.
const PIECES: usize = 32;
const PLACES: usize = 12;
/// Share of the pieces that must be past their edge.
const CLEAN: f32 = 0.95;
/// Colour differences below this are not visible as an edge.
const VISIBLE: f32 = 0.012;
/// Differences along a side are judged by this quantile: where the shadow happens to have the
/// tone of the picture there is no difference, and that must not hide the other places.
const UPPER: f32 = 0.75;
/// Of the variation at several depths this quantile is taken as the usual one.
const LOWER: f32 = 0.25;
/// A band next to the white can be the shadow of the print as long as it has at least this share of
/// the brightness of the white. What is darker is picture: a printed frame, a door frame, a plain
/// background. In the real scans seen so far shadows keep 85 % and more.
const SHADOW: f32 = 0.60;
/// On the way from the white (0) to the picture (1) the outermost pixels of the crop have to be
/// this far.
const ARRIVED: f32 = 0.75;
/// A band that keeps its tone over this many units is not a shadow either.
const FLAT: usize = 5;

enum Pixels<'a> {
    Rgb8(&'a RgbImage),
    Rgb16(&'a ImageBuffer<image::Rgb<u16>, Vec<u16>>),
    Copy(RgbImage),
}

/// Tilts below this many degrees are taken for none. Nobody sees them, the sides of a print are not
/// parallel to such a degree, and Lightroom would have to resample the whole picture.
pub const LEVEL: f32 = 0.03;

/// The scan at full resolution.
pub struct Scan<'a> {
    px: Pixels<'a>,
    pub w: f32,
    pub h: f32,
}

impl<'a> Scan<'a> {
    pub fn new(img: &'a DynamicImage) -> Scan<'a> {
        let px = match img {
            DynamicImage::ImageRgb8(b) => Pixels::Rgb8(b),
            DynamicImage::ImageRgb16(b) => Pixels::Rgb16(b),
            other => Pixels::Copy(other.to_rgb8()),
        };
        Scan {
            px,
            w: img.width() as f32,
            h: img.height() as f32,
        }
    }

    fn pixel(&self, x: u32, y: u32) -> Rgb {
        match &self.px {
            Pixels::Rgb8(b) => b.get_pixel(x, y).0.map(|v| v as f32 / 255.0),
            Pixels::Rgb16(b) => b.get_pixel(x, y).0.map(|v| v as f32 / 65535.0),
            Pixels::Copy(b) => b.get_pixel(x, y).0.map(|v| v as f32 / 255.0),
        }
    }

    /// Colour at a place between the pixels, nothing outside the scan.
    fn at(&self, x: f32, y: f32) -> Option<Rgb> {
        let (x, y) = (x - 0.5, y - 0.5);
        if x < 0.0 || y < 0.0 || x > self.w - 1.0 || y > self.h - 1.0 {
            return None;
        }
        let (x0, y0) = (x as u32, y as u32);
        let (x1, y1) = (
            (x0 + 1).min(self.w as u32 - 1),
            (y0 + 1).min(self.h as u32 - 1),
        );
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let (a, b) = (self.pixel(x0, y0), self.pixel(x1, y0));
        let (c, d) = (self.pixel(x0, y1), self.pixel(x1, y1));
        Some(std::array::from_fn(|k| {
            (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy
        }))
    }
}

/// The four sides as distances from the centre of the scan, in its pixels, in a system of
/// coordinates that is turned with the picture: left and right as x, top and bottom as y.
pub type Lines = [f32; 4];

/// Point at depth `d` inside the line of a side.
fn point(side: Side, line: f32, along: f32, d: f32) -> (f32, f32) {
    match side {
        Side::Left => (line + d, along),
        Side::Right => (line - d, along),
        Side::Top => (along, line + d),
        Side::Bottom => (along, line - d),
    }
}

/// A side by itself: its own tilt, and its distance from the centre of the scan in a system of
/// coordinates that is turned by this tilt. The sides of a print need not be parallel.
#[derive(Clone, Copy, Debug)]
pub struct Line {
    pub theta: f32,
    pub at: f32,
}

impl Line {
    /// Side `i` of a picture with the tilt `theta`, that gets deeper by `slope` along the side.
    pub fn leaning(i: usize, theta: f32, at: f32, slope: f32) -> Line {
        Line { theta, at }.turned(SIDES[i], 0.0, 0.0, turn(i, slope))
    }

    /// Place on the scan, from its centre.
    fn place(&self, side: Side, along: f32, depth: f32) -> (f32, f32) {
        let (u, v) = point(side, self.at, along, depth);
        let (s, c) = self.theta.sin_cos();
        (c * u - s * v, s * u + c * v)
    }

    /// The line through the place `along`, `depth` of this one, turned by `more`.
    fn turned(&self, side: Side, along: f32, depth: f32, more: f32) -> Line {
        let theta = self.theta + more;
        Line {
            theta,
            at: seen(side, theta, self.place(side, along, depth)).1,
        }
    }
}

/// A place on the scan as (along, across) in the system of a side turned by `theta`.
fn seen(side: Side, theta: f32, p: (f32, f32)) -> (f32, f32) {
    let (s, c) = theta.sin_cos();
    let (u, v) = (c * p.0 + s * p.1, -s * p.0 + c * p.1);
    if side.vertical() {
        (v, u)
    } else {
        (u, v)
    }
}

/// Turn of a side that gets deeper by `slope` along its way (downwards, or to the right).
fn turn(i: usize, slope: f32) -> f32 {
    if i == 0 || i == 3 {
        -slope.atan()
    } else {
        slope.atan()
    }
}

/// Where the sides of the picture meet: a left or right side with a top or bottom one.
fn corner(upright: &Line, level: &Line) -> (f32, f32) {
    let (s1, c1) = upright.theta.sin_cos();
    let (s2, c2) = level.theta.sin_cos();
    let det = c1 * c2 + s1 * s2;
    (
        (upright.at * c2 - s1 * level.at) / det,
        (c1 * level.at + s2 * upright.at) / det,
    )
}

/// A side from corner to corner, in its own system.
fn ends(i: usize, l: &[Line; 4]) -> (f32, f32) {
    let (a, b) = if SIDES[i].vertical() {
        (corner(&l[i], &l[1]), corner(&l[i], &l[3]))
    } else {
        (corner(&l[0], &l[i]), corner(&l[2], &l[i]))
    };
    let along = |p| seen(SIDES[i], l[i].theta, p).0;
    (along(a), along(b))
}

/// Without the corners.
fn inner((a, b): (f32, f32)) -> (f32, f32) {
    let cut = 0.012 * (b - a);
    (a + cut, b - cut)
}

/// Part of a side that is measured: without the corners.
fn span(side: Side, l: &Lines) -> (f32, f32) {
    inner(if side.vertical() {
        (l[1], l[3])
    } else {
        (l[0], l[2])
    })
}

/// Colours across one side: `n` places along it, `m` depths.
struct Strip {
    n: usize,
    m: usize,
    from: f32,
    step: f32,
    px: Vec<Option<Rgb>>,
}

impl Strip {
    #[allow(clippy::too_many_arguments)]
    fn take(
        scan: &Scan,
        theta: f32,
        side: Side,
        line: f32,
        range: (f32, f32),
        from: f32,
        to: f32,
        step: f32,
    ) -> Strip {
        let (s, c) = theta.sin_cos();
        let n = PIECES * PLACES;
        let m = ((to - from) / step).ceil().max(1.0) as usize + 1;
        let gap = (range.1 - range.0) / n as f32;
        let mut px = Vec::with_capacity(n * m);
        for j in 0..n {
            let along = range.0 + (j as f32 + 0.5) * gap;
            for k in 0..m {
                let d = from + k as f32 * step;
                let mut sum = [0.0; 3];
                let mut found = 0.0;
                for q in [-0.33f32, 0.0, 0.33] {
                    let (u, v) = point(side, line, along + q * gap, d);
                    let at = scan.at(scan.w / 2.0 + c * u - s * v, scan.h / 2.0 + s * u + c * v);
                    if let Some(p) = at {
                        for (a, b) in sum.iter_mut().zip(p) {
                            *a += b;
                        }
                        found += 1.0;
                    }
                }
                px.push((found > 0.0).then(|| sum.map(|v| v / found)));
            }
        }
        Strip {
            n,
            m,
            from,
            step,
            px,
        }
    }

    /// Colour at place `j` and depth `d`.
    fn at(&self, j: usize, d: f32) -> Option<Rgb> {
        let k = (d - self.from) / self.step;
        if k < -0.5 || k > self.m as f32 - 0.5 {
            return None;
        }
        self.px[j * self.m + (k.round().max(0.0) as usize).min(self.m - 1)]
    }

    /// Average colour at place `j` between two depths.
    fn mean(&self, j: usize, a: f32, b: f32) -> Option<Rgb> {
        let (mut sum, mut n) = ([0.0; 3], 0.0);
        let mut d = a;
        while d <= b {
            if let Some(p) = self.at(j, d) {
                for (x, y) in sum.iter_mut().zip(p) {
                    *x += y;
                }
                n += 1.0;
            }
            d += self.step;
        }
        (n > 0.0).then(|| sum.map(|v| v / n))
    }
}

/// How one side runs.
#[derive(Clone, Debug)]
pub struct Side1 {
    /// Middle of each piece along the side.
    pub along: Vec<f32>,
    /// Depth of the half-way place in each piece, relative to the line that was asked for.
    /// `None` where white and picture are too much alike.
    pub course: Vec<Option<f32>>,
}

impl Side1 {
    fn known(&self) -> Vec<(f32, f32)> {
        self.along
            .iter()
            .zip(&self.course)
            .filter_map(|(a, c)| c.map(|c| (*a, c)))
            .collect()
    }

    /// The course without single pieces that stand out: marks on the edge, picture content.
    fn calm(&self) -> Vec<f32> {
        let k: Vec<f32> = self.known().iter().map(|p| p.1).collect();
        (0..k.len())
            .map(|i| {
                let (a, b) = (i.saturating_sub(1), (i + 1).min(k.len() - 1));
                let mut v = [k[a], k[i], k[b]];
                v.sort_by(|x, y| x.total_cmp(y));
                v[1]
            })
            .collect()
    }
}

/// Step 1: the half-way place in one piece, looked for around the depth `near`. `inner` is how much
/// deeper it is surely the picture.
fn half_way(s: &Strip, p: usize, near: f32, unit: f32, inner: f32) -> Option<f32> {
    let from = near - 7.0 * unit;
    let steps = ((7.0 * unit + inner) / s.step) as usize;
    // white just outside, picture inside
    let ends: Vec<(usize, Rgb, Rgb)> = (p * PLACES..((p + 1) * PLACES).min(s.n))
        .filter_map(|j| {
            let white = s
                .mean(j, near - 5.0 * unit, near - 3.0 * unit)
                .or_else(|| s.mean(j, near - 3.0 * unit, near - 1.2 * unit))?;
            let inside = s.mean(j, near + inner, near + inner + 2.0 * unit)?;
            (diff(&white, &inside) >= 0.04).then_some((j, white, inside))
        })
        .collect();
    if ends.len() < PLACES / 3 {
        return None;
    }
    // how far the colour has gone from white (0) to picture (1), typical for the piece
    let gone: Vec<Option<f32>> = (0..=steps)
        .map(|k| {
            let d = from + k as f32 * s.step;
            let mut v: Vec<f32> = ends
                .iter()
                .filter_map(|(j, w, i)| {
                    let c = s.at(*j, d)?;
                    let (mut num, mut den) = (0.0, 0.0);
                    for q in 0..3 {
                        num += (c[q] - w[q]) * (i[q] - w[q]);
                        den += (i[q] - w[q]).powi(2);
                    }
                    Some(num / den.max(1e-6))
                })
                .collect();
            (v.len() >= ends.len().div_ceil(2)).then(|| median(&mut v))
        })
        .collect();
    let ahead = (1.2 * unit / s.step).ceil() as usize;
    let mut before = 0.0f32;
    for k in 0..gone.len() {
        let Some(g) = gone[k] else { continue };
        let stays = (1..=ahead)
            .filter_map(|q| gone.get(k + q).copied().flatten())
            .all(|v| v >= 0.4);
        if g >= 0.5 && stays {
            let f = if k > 0 && g > before {
                ((0.5 - before) / (g - before)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            return Some(from + (k as f32 - 1.0 + f) * s.step);
        }
        before = g;
    }
    None
}

/// The half-way place in every piece, for a line that already lies near the edge.
fn course(s: &Strip, range: (f32, f32), unit: f32, inner: f32) -> Side1 {
    let gap = (range.1 - range.0) / PIECES as f32;
    Side1 {
        along: (0..PIECES)
            .map(|p| range.0 + (p as f32 + 0.5) * gap)
            .collect(),
        course: (0..PIECES)
            .map(|p| half_way(s, p, 0.0, unit, inner))
            .collect(),
    }
}

/// Follows the edge from the pieces that are known to their neighbours: where it bends away from
/// the line, it is out of sight for `course`.
fn follow(s: &Strip, side: &mut Side1, unit: f32) {
    for _ in 0..PIECES / 2 {
        let c = side.course.clone();
        let mut more = false;
        for p in 0..PIECES {
            if c[p].is_some() {
                continue;
            }
            let from = |a: Option<usize>, b: Option<usize>| -> Option<f32> {
                let last = c.get(a?).copied().flatten()?;
                let bend = b
                    .and_then(|b| c.get(b).copied().flatten())
                    .map_or(0.0, |b| (last - b).clamp(-2.0 * unit, 2.0 * unit));
                Some(last + bend)
            };
            let near =
                from(p.checked_sub(1), p.checked_sub(2)).or_else(|| from(Some(p + 1), Some(p + 2)));
            let Some(near) = near else { continue };
            if let Some(d) = half_way(s, p, near, unit, 6.0 * unit) {
                if (d - near).abs() <= 2.5 * unit {
                    side.course[p] = Some(d);
                    more = true;
                }
            }
        }
        if !more {
            break;
        }
    }
}

/// Places with a known course as (place, course), for laying them on top of each other. Only the
/// half where white and picture differ most: next to pale parts of the picture the end of the
/// edge cannot be seen, and they must not hide what shows next to the others.
fn aligned(s: &Strip, side: &Side1, unit: f32) -> Option<Vec<(usize, f32)>> {
    let calm = side.calm();
    let mut next = calm.iter();
    let mut all: Vec<(f32, usize, f32)> = Vec::new();
    for (p, c) in side.course.iter().enumerate() {
        if c.is_some() {
            let c = *next.next()?;
            all.extend((p * PLACES..((p + 1) * PLACES).min(s.n)).filter_map(|j| {
                let white = s
                    .mean(j, c - 5.0 * unit, c - 3.0 * unit)
                    .or_else(|| s.mean(j, c - 3.0 * unit, c - 1.2 * unit))?;
                let inside = s.mean(j, c + 5.0 * unit, c + 7.0 * unit)?;
                Some((diff(&white, &inside), j, c))
            }));
        }
    }
    if all.len() < 4 * PLACES {
        return None;
    }
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    Some(
        all[..(all.len() / 2).max(4 * PLACES)]
            .iter()
            .map(|a| (a.1, a.2))
            .collect(),
    )
}

/// How much the colour goes on changing behind the edge, compared with the change at the edge.
/// Behind the edge of a print it stays as it is (0), however soft the shadow in front of it. A
/// pale sky that dissolves into the white goes on changing at the same rate (1). An abrupt change
/// is a line in the picture and does not count.
fn goes_on(s: &Strip, places: &[(usize, f32)], width: f32, unit: f32) -> f32 {
    let change = |a: f32, b: f32| -> f32 {
        let v: Vec<Rgb> = places
            .iter()
            .filter_map(|(j, c)| {
                let (x, y) = (
                    s.mean(*j, c + a - 0.4 * unit, c + a + 0.4 * unit)?,
                    s.mean(*j, c + b - 0.4 * unit, c + b + 0.4 * unit)?,
                );
                Some(std::array::from_fn(|k| y[k] - x[k]))
            })
            .collect();
        median_rgb(&v).iter().fold(0.0f32, |m, d| m.max(d.abs()))
    };
    // from a little behind the edge, seven units to both sides
    let from = width + unit;
    let behind = change(from, from + 7.0 * unit);
    let abrupt = (0..6)
        .map(|k| from + k as f32 * unit)
        .map(|d| change(d, d + 2.0 * unit))
        .fold(0.0, f32::max);
    let gradual = if abrupt >= 0.6 * behind {
        (behind - abrupt).max(0.0)
    } else {
        behind
    };
    gradual / change(from - 7.0 * unit, from).max(0.004)
}

/// Step 3: how far behind the half-way place the edge is over. `None` if that does not happen
/// within `limit`.
fn width(s: &Strip, shift: &[(usize, f32)], unit: f32, limit: f32) -> Option<f32> {
    let half = 0.7 * unit;
    // typical difference to the picture at depth r
    let differ = |r: f32, d: f32, inside: &[Option<Rgb>]| -> f32 {
        let mut v: Vec<f32> = shift
            .iter()
            .zip(inside)
            .filter_map(|((j, c), i)| Some(diff(&s.at(*j, c + r + d)?, i.as_ref()?)))
            .collect();
        quantile(&mut v, UPPER)
    };
    // typical change of colour over a short way inwards from depth d
    let short = 1.5 * unit;
    let rate = |d: f32| -> f32 {
        let mut v: Vec<f32> = shift
            .iter()
            .filter_map(|(j, c)| Some(diff(&s.at(*j, c + d)?, &s.at(*j, c + d + short)?)))
            .collect();
        quantile(&mut v, UPPER)
    };
    let even = |d: f32| -> (Rgb, f32) {
        let v: Vec<Rgb> = shift.iter().filter_map(|(j, c)| s.at(*j, c + d)).collect();
        let m = median_rgb(&v);
        let mut dev: Vec<f32> = v.iter().map(|c| diff(c, &m)).collect();
        (m, median(&mut dev))
    };
    // a clear step in the same direction along most of the side
    let steps = |d: f32| -> bool {
        let v: Vec<Rgb> = shift
            .iter()
            .filter_map(|(j, c)| {
                let a = s.mean(*j, c + d - 1.8 * unit, c + d - 0.8 * unit)?;
                let b = s.mean(*j, c + d + 0.8 * unit, c + d + 1.8 * unit)?;
                Some(std::array::from_fn(|k| b[k] - a[k]))
            })
            .collect();
        let m = median_rgb(&v);
        let square: f32 = m.iter().map(|x| x * x).sum();
        let same = v
            .iter()
            .filter(|c| c.iter().zip(m).map(|(a, b)| a * b).sum::<f32>() >= 0.5 * square)
            .count();
        m.iter().any(|x| x.abs() >= 0.04) && same as f32 >= 0.7 * v.len() as f32
    };
    let deep = even(limit + 3.0 * unit).1;
    let brightness = |c: &Rgb| c.iter().sum::<f32>();
    let light = SHADOW * brightness(&even(-4.0 * unit).0);
    // no scan is perfectly sharp
    let least = 1.2 * unit;
    let mut suspect = None;
    let mut r = 3.0 * unit;
    while r <= limit + 3.0 * unit {
        // Colours at r and at some places further in, so that a line in the picture between two of
        // them does not pass for its usual variation.
        let insides: Vec<(f32, Vec<Option<Rgb>>)> = (0..9)
            .map(|k| r + k as f32 * unit)
            .map(|r| {
                let v = shift
                    .iter()
                    .map(|(j, c)| s.mean(*j, c + r - half, c + r + half))
                    .collect();
                (r, v)
            })
            .collect();
        // Outwards from r, as long as a condition holds all the way.
        let outwards = |holds: &dyn Fn(f32) -> bool| -> f32 {
            let mut end = r;
            while end - s.step >= 0.0 && holds(end - s.step) {
                end -= s.step;
            }
            end
        };
        // The colours are no further off than they are inwards from r ...
        let near = outwards(&|d| {
            let mut v: Vec<f32> = insides.iter().map(|(q, i)| differ(*q, r - d, i)).collect();
            let usual = quantile(&mut v, LOWER);
            differ(r, d - r, &insides[0].1) <= usual + VISIBLE.max(0.22 * usual)
        });
        // ... or change no faster than there: a picture that gets lighter or darker inwards.
        let mut rates: Vec<f32> = (0..5).map(|k| rate(r + k as f32 * unit)).collect();
        let usual = median(&mut rates);
        let slow = outwards(&|d| rate(d) <= usual + VISIBLE.max(0.35 * usual));
        let end = near.min(slow);
        if r - end >= 2.5 * unit {
            // Settled. A wide shadow is settled too, but it is light, grey and even along the side,
            // and the picture behind it is less even or starts with one more step.
            let (tone, dev) = even(end + 1.2 * unit);
            let grey = chroma(&tone) <= 0.10 && brightness(&tone) >= light;
            // A shadow gets darker towards the print. What stays exactly the same is printed.
            let flat =
                (1..=FLAT).all(|k| diff(&even(end + (1.2 + k as f32) * unit).0, &tone) <= 0.008);
            let mut next = None;
            if dev < 0.02 && grey && !flat {
                // far enough from the edge not to see the edge itself
                let mut d = end + 2.6 * unit;
                while d <= limit + unit && next.is_none() {
                    if steps(d) {
                        next = Some(d + 3.0 * unit);
                        // in case the picture behind the step does not settle
                        suspect = Some(d + 2.0 * unit);
                    }
                    d += 0.5 * unit;
                }
                if next.is_none() && dev < 0.35 * deep {
                    next = Some(r + unit);
                    suspect = Some(end.max(least));
                }
            }
            match next {
                None => return Some(end.max(least)),
                Some(d) => r = d.max(r + unit),
            }
            continue;
        }
        r += unit;
    }
    // Without a step what looked like a shadow was an even part of the picture.
    suspect
}

/// Level line through the course: (depth at the middle, slope), without outliers.
fn level(points: &[(f32, f32)], unit: f32) -> Option<(f32, f32, f32)> {
    if points.len() < PIECES * 2 / 5 {
        return None;
    }
    let mut slopes: Vec<f32> = Vec::new();
    for (i, a) in points.iter().enumerate() {
        for b in &points[i + 1..] {
            slopes.push((b.1 - a.1) / (b.0 - a.0));
        }
    }
    let first = median(&mut slopes);
    let mut rest: Vec<f32> = points.iter().map(|p| p.1 - first * p.0).collect();
    let base = median(&mut rest);
    let on: Vec<&(f32, f32)> = points
        .iter()
        .filter(|p| (p.1 - first * p.0 - base).abs() <= 2.0 * unit)
        .collect();
    let n = on.len() as f32;
    if on.len() < PIECES / 3 {
        return None;
    }
    let (ma, mc) = (
        on.iter().map(|p| p.0).sum::<f32>() / n,
        on.iter().map(|p| p.1).sum::<f32>() / n,
    );
    let sac: f32 = on.iter().map(|p| (p.0 - ma) * (p.1 - mc)).sum();
    let saa: f32 = on.iter().map(|p| (p.0 - ma).powi(2)).sum();
    Some((mc - sac / saa.max(1.0) * ma, sac / saa.max(1.0), saa))
}

/// Result for one side.
#[derive(Clone, Debug)]
pub struct Placed {
    /// How the edge runs, relative to the line of the crop.
    pub side: Side1,
    /// From the half-way place to where the edge is over.
    pub width: f32,
    /// Change of colour behind the edge compared with the change at the edge.
    pub goes_on: f32,
    /// The tilt of this side by itself, from end to end.
    pub tilt: f32,
    /// Picture that is given up at the worst place, because the crop is straight and the side is
    /// not, or is not parallel to it.
    pub given: f32,
}

pub struct Exact {
    pub theta: f32,
    pub lines: Lines,
    pub sides: [Option<Placed>; 4],
}

/// Share of a side where white is left inside the finished crop. A side without an edge ends at the
/// border of the scan: there it is the share that looks like the white of a scanner lid.
pub fn white_left(
    scan: &Scan,
    theta: f32,
    lines: &Lines,
    i: usize,
    placed: Option<&Placed>,
    edge: bool,
    unit: f32,
) -> f32 {
    let side = SIDES[i];
    let range = span(side, lines);
    let out = if edge { 16.0 * unit } else { 0.0 };
    let deep = if edge { 8.0 * unit } else { 3.0 * unit };
    let step = (unit / 3.6).max(1.0);
    let s = Strip::take(scan, theta, side, lines[i], range, -out, deep, step);
    if !edge {
        let inside: Vec<Option<Rgb>> = (0..s.n)
            .map(|j| s.mean(j, 0.8 * unit, 2.5 * unit))
            .collect();
        let white = (0..s.n).filter(|&j| {
            // picture content is rarely as even as the lid
            inside[j].is_some_and(|c| {
                let near = inside[(j + 5).min(s.n - 1)].unwrap_or(c);
                whitish(&c) && chroma(&c) <= 0.07 && diff(&c, &near) <= 0.02
            })
        });
        return white.count() as f32 / s.n as f32;
    }
    let gap = (range.1 - range.0) / PIECES as f32;
    let over: Vec<Option<f32>> = placed.map_or(vec![None; PIECES], |p| {
        let mut calm = p.side.calm().into_iter();
        let known: Vec<(f32, Option<f32>)> = p
            .side
            .along
            .iter()
            .zip(&p.side.course)
            .map(|(a, c)| (*a, c.and_then(|_| calm.next()).map(|c| c + p.width)))
            .collect();
        (0..PIECES)
            .map(|k| {
                let at = range.0 + (k as f32 + 0.5) * gap;
                known
                    .iter()
                    .min_by(|a, b| (a.0 - at).abs().total_cmp(&(b.0 - at).abs()))
                    .and_then(|a| a.1)
            })
            .collect()
    });
    let white = (0..PIECES)
        .filter(|&k| {
            // Where the edge was measured and is over at the line, all is well.
            if over[k].is_some_and(|d| d <= 0.6 * unit) {
                return false;
            }
            // Elsewhere the colours have to tell. Is the outermost part of the crop still on the
            // way from the white to the picture ...
            let places = k * PLACES..((k + 1) * PLACES).min(s.n);
            let mut way: Vec<f32> = places
                .clone()
                .filter_map(|j| {
                    let c = s.mean(j, 0.0, 0.8 * unit)?;
                    let white = s.mean(j, -6.0 * unit, -4.0 * unit)?;
                    let picture = s.mean(j, 5.0 * unit, 7.0 * unit)?;
                    if !whitish(&white) || diff(&white, &picture) < 0.08 {
                        return None;
                    }
                    let (mut num, mut den) = (0.0, 0.0);
                    for q in 0..3 {
                        num += (c[q] - white[q]) * (picture[q] - white[q]);
                        den += (picture[q] - white[q]).powi(2);
                    }
                    Some(num / den)
                })
                .collect();
            if way.len() >= PLACES / 2 {
                // less has to be missing where the measurement says that the edge is not over
                let there = if over[k].is_some() { 0.9 } else { ARRIVED };
                return median(&mut way) < there;
            }
            // ... or does it look like the white further out, away from the shadow of the print?
            // Pale picture is nearly as light, but rarely exactly like the lid.
            let alike = places
                .filter(|&j| {
                    let lid = (0..12)
                        .filter_map(|k| {
                            s.mean(j, k as f32 * unit - out, (k + 3) as f32 * unit - out)
                        })
                        .next();
                    s.mean(j, 0.0, 0.8 * unit)
                        .zip(lid)
                        .is_some_and(|(c, w)| whitish(&c) && diff(&c, &w) < 0.015)
                })
                .count();
            alike * 2 > PLACES
        })
        .count();
    white as f32 / PIECES as f32
}

/// Typical colours along a side at some depths inside the line, for the report.
pub fn colours(
    scan: &Scan,
    theta: f32,
    lines: &Lines,
    i: usize,
    depths: &[f32],
) -> Vec<Option<Rgb>> {
    let range = span(SIDES[i], lines);
    depths
        .iter()
        .map(|d| {
            let s = Strip::take(scan, theta, SIDES[i], lines[i], range, *d, *d, 1.0);
            let v: Vec<Rgb> = (0..s.n).filter_map(|j| s.at(j, *d)).collect();
            (v.len() * 2 > s.n).then(|| median_rgb(&v))
        })
        .collect()
}

/// One side as measured along its own line.
struct Measured {
    line: Line,
    tilt: f32,
    side: Side1,
    width: f32,
    goes_on: f32,
    /// Places of the edge from corner to corner that the crop has to stay inside of.
    fence: Vec<(f32, f32)>,
}

/// Measures one side: how it runs, how wide its edge is and where the crop has to stay.
fn measure(scan: &Scan, i: usize, lines: &[Line; 4], unit: f32, step: f32) -> Option<Measured> {
    let (side, line) = (SIDES[i], lines[i]);
    let (from, to) = ends(i, lines);
    let range = inner((from, to));
    let across = {
        let o = if side.vertical() { 1 } else { 0 };
        let (a, b) = ends(o, lines);
        b - a
    };
    let limit = (0.015 * across).clamp(3.0 * unit, 18.0 * unit);
    let deep = 2.0 * (limit + 3.0 * unit) + 8.0 * unit;
    let s = Strip::take(
        scan,
        line.theta,
        side,
        line.at,
        range,
        -7.5 * unit,
        deep,
        step,
    );
    let mut c = course(&s, range, unit, 6.0 * unit);
    follow(&s, &mut c, unit);
    let calm = c.calm();
    if calm.len() < PIECES * 2 / 5 {
        return None;
    }
    let places = aligned(&s, &c, unit)?;
    let width = width(&s, &places, unit, limit)?;
    let goes_on = goes_on(&s, &places, width, unit);
    // nearly all pieces have to be past their edge, and one that is far off does not count
    let typical = median(&mut calm.clone());
    let mut sorted = calm.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let k = ((CLEAN * calm.len() as f32).ceil() as usize).clamp(1, calm.len()) - 1;
    // ... unless the edge leads there step by step
    let mut most = typical + limit.min(4.0 * unit);
    while let Some(d) = (0..calm.len())
        .filter(|&i| calm[i] > most)
        .filter(|&i| {
            let near = |j: Option<&f32>| j.is_some_and(|c| *c <= most && calm[i] - c <= 2.0 * unit);
            near(i.checked_sub(1).and_then(|j| calm.get(j))) || near(calm.get(i + 1))
        })
        .map(|i| calm[i])
        .reduce(f32::min)
    {
        most = d;
    }
    let most = most.min(sorted[k]);
    let along: Vec<f32> = c.known().iter().map(|p| p.0).collect();
    let known: Vec<(f32, f32)> = along
        .iter()
        .zip(&calm)
        .map(|(a, d)| (*a, d.min(most)))
        .collect();
    // the tilt of the side as a whole, bends included
    let all = calm.len() as f32;
    let (ma, md) = (
        along.iter().sum::<f32>() / all,
        calm.iter().sum::<f32>() / all,
    );
    let sad: f32 = along
        .iter()
        .zip(&calm)
        .map(|(a, d)| (a - ma) * (d - md))
        .sum();
    let saa: f32 = along.iter().map(|a| (a - ma).powi(2)).sum();
    let tilt = line.theta + turn(i, sad / saa.max(1.0));
    // From corner to corner. Where the edge gets deeper towards a corner it goes on like that
    // beyond the last piece.
    let beyond = |last: (f32, f32), before: (f32, f32), along: f32| {
        let trend = (last.1 - before.1) / (last.0 - before.0) * (along - last.0);
        last.1 + trend.clamp(0.0, 1.5 * unit)
    };
    let n = known.len();
    let mut fence = vec![line.place(side, from, beyond(known[0], known[2], from) + width)];
    fence.extend(known.iter().map(|(a, d)| line.place(side, *a, d + width)));
    fence.push(line.place(side, to, beyond(known[n - 1], known[n - 3], to) + width));
    Some(Measured {
        line,
        tilt,
        side: c,
        width,
        goes_on,
        fence,
    })
}

/// Depth coordinate that grows inwards, for a side of a crop turned by `theta`.
fn inwards(i: usize, across: f32) -> f32 {
    if i < 2 {
        across
    } else {
        -across
    }
}

/// How far in the line of a crop has to lie so that no point of the fence is inside it, and the
/// area of the picture that is given up for it. The side of the crop runs from `lo` to `hi`.
fn behind(i: usize, fence: &[(f32, f32)], theta: f32, lo: f32, hi: f32) -> (f32, f32) {
    let p: Vec<(f32, f32)> = fence
        .iter()
        .map(|p| seen(SIDES[i], theta, *p))
        .map(|(a, q)| (a, inwards(i, q)))
        .collect();
    let mut parts: Vec<(f32, f32, f32)> = Vec::with_capacity(p.len());
    for w in p.windows(2) {
        let ((a0, q0), (a1, q1)) = (w[0], w[1]);
        let (x0, x1) = (a0.max(lo), a1.min(hi));
        if x1 <= x0 {
            continue;
        }
        let at = |x: f32| q0 + (q1 - q0) * (x - a0) / (a1 - a0).max(1e-3);
        parts.push((x1 - x0, at(x0), at(x1)));
    }
    if parts.is_empty() {
        let q = p.iter().fold(f32::MIN, |m, p| m.max(p.1));
        return (q, 0.0);
    }
    let line = parts.iter().fold(f32::MIN, |m, p| m.max(p.1).max(p.2));
    let area = parts
        .iter()
        .map(|(n, a, b)| n * (line - (a + b) / 2.0))
        .sum();
    (line, area)
}

/// The largest crop with the tilt `theta` that stays inside all fences, and the area given up.
/// Sides without a fence stay where they are.
fn inside(theta: f32, fences: &[Option<&[(f32, f32)]>; 4], rest: &Lines) -> (Lines, f32) {
    let mut lines = *rest;
    let mut area = 0.0;
    for round in 0..4 {
        let old = lines;
        area = 0.0;
        for i in 0..4 {
            let Some(fence) = fences[i] else { continue };
            let (lo, hi) = if round == 0 {
                (f32::MIN, f32::MAX)
            } else if SIDES[i].vertical() {
                (old[1], old[3])
            } else {
                (old[0], old[2])
            };
            let (q, a) = behind(i, fence, theta, lo, hi);
            lines[i] = inwards(i, q);
            area += a;
        }
    }
    (lines, area)
}

/// Measures all sides again that have an edge. `unit` is one pixel of the small copy in pixels of
/// the scan, `lines` the sides as found in the copy, `theta` the tilt they have in common.
pub fn place(scan: &Scan, theta: f32, lines: [Line; 4], edge: [bool; 4], unit: f32) -> Exact {
    let step = (unit / 3.6).max(1.0);
    let mut own = lines;
    let mut weight = [0.0f32; 4];
    // 1. Every side by itself: follow its edge until the line lies along it.
    for round in 0..5 {
        let before = own;
        let mut moved = 0.0f32;
        for (i, side) in SIDES.iter().enumerate() {
            if !edge[i] {
                continue;
            }
            let range = inner(ends(i, &before));
            let l = before[i];
            let s = Strip::take(
                scan,
                l.theta,
                *side,
                l.at,
                range,
                -7.5 * unit,
                11.0 * unit,
                step,
            );
            let c = course(&s, range, unit, if round == 0 { 8.0 } else { 6.0 } * unit);
            let Some((base, slope, w)) = level(&c.known(), unit) else {
                continue;
            };
            weight[i] = w;
            let mid = (range.0 + range.1) / 2.0;
            let depth = (base + slope * mid).clamp(-6.0 * unit, 6.0 * unit);
            let more = turn(i, slope).clamp(-0.02, 0.02);
            own[i] = l.turned(*side, mid, depth, more);
            moved = moved.max(depth.abs()).max(more.abs() * (range.1 - range.0));
        }
        if moved < 0.5 {
            break;
        }
    }
    // 2. The tilt they have in common, for sides that could not be followed.
    let mut sum = (0.0, 0.0);
    for i in 0..4 {
        sum.0 += own[i].theta * weight[i];
        sum.1 += weight[i];
    }
    let common = if sum.1 > 0.0 { sum.0 / sum.1 } else { theta };
    for (i, side) in SIDES.iter().enumerate() {
        if weight[i] == 0.0 {
            let (a, b) = ends(i, &own);
            own[i] = own[i].turned(*side, (a + b) / 2.0, 0.0, common - own[i].theta);
        }
    }
    // 3. Where the crop has to stay.
    let measured: [Option<Measured>; 4] = std::array::from_fn(|i| {
        edge[i]
            .then(|| measure(scan, i, &own, unit, step))
            .flatten()
    });
    let fences: [Option<&[(f32, f32)]>; 4] =
        std::array::from_fn(|i| measured[i].as_ref().map(|m| m.fence.as_slice()));
    let at = |theta: f32| -> Lines {
        std::array::from_fn(|i| {
            let (a, b) = ends(i, &own);
            own[i]
                .turned(SIDES[i], (a + b) / 2.0, 0.0, theta - own[i].theta)
                .at
        })
    };
    // 4. The tilt that costs the least of the picture. If several cost the same: the middle one.
    let tilts: Vec<f32> = measured.iter().flatten().map(|m| m.line.theta).collect();
    let mut theta = common;
    if !tilts.is_empty() {
        let first = tilts.iter().fold(f32::MAX, |a, b| a.min(*b));
        let last = tilts.iter().fold(f32::MIN, |a, b| a.max(*b));
        let grid = 0.01f32.to_radians();
        let n = ((last - first) / grid).ceil().min(2000.0) as usize;
        let rest = at(common);
        let size = (rest[2] - rest[0]) * (rest[3] - rest[1]);
        let mut best = f32::MAX;
        for k in 0..=n {
            let t = (first + k as f32 * grid).min(last);
            let cost = inside(t, &fences, &at(t)).1 / size + 0.12 * (t - common).abs();
            if cost < best {
                best = cost;
                theta = t;
            }
        }
    }
    if theta.abs() < LEVEL.to_radians() {
        theta = 0.0;
    }
    let (lines, _) = inside(theta, &fences, &at(theta));

    // 5. The courses as seen from the finished crop.
    let sides = std::array::from_fn(|i| {
        let m = measured[i].as_ref()?;
        let see = |p: (f32, f32)| {
            let (a, q) = seen(SIDES[i], theta, p);
            (a, inwards(i, q) - inwards(i, lines[i]))
        };
        let mut side = Side1 {
            along: Vec::new(),
            course: Vec::new(),
        };
        for (a, c) in m.side.along.iter().zip(&m.side.course) {
            let (along, depth) = see(m.line.place(SIDES[i], *a, c.unwrap_or(0.0)));
            side.along.push(along);
            side.course.push(c.map(|_| depth));
        }
        let given = m.fence.iter().map(|p| -see(*p).1).fold(0.0f32, f32::max);
        Some(Placed {
            side,
            width: m.width,
            goes_on: m.goes_on,
            tilt: m.tilt,
            given,
        })
    });
    Exact {
        theta,
        lines,
        sides,
    }
}
