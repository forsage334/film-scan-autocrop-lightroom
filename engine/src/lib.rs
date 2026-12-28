//! Deterministic film-frame detector, and a separate detector for prints (`print.rs`). Every
//! image is analysed on its own; nothing is shared between images.
//!
//! Coordinate convention: pixel coordinates with y pointing down, `angle` in
//! degrees, positive = frame rotated clockwise as displayed. All output
//! geometry is normalised (x by image width, y by image height).

use image::{imageops::FilterType, DynamicImage, GenericImageView};
use serde::{Deserialize, Serialize};

mod edges;
mod print;

/// What kind of scan to expect.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Film photographed with a camera: picture inside a film rim.
    #[default]
    Film,
    /// Flatbed or film-scanner scan: picture with nothing but white around it.
    Print,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct Options {
    pub mode: Mode,
    /// Prints: also cut off the print's own white paper border.
    pub paper_border: bool,
    /// Target aspect ratio (long side / short side, >= 1). Orientation is chosen automatically.
    pub aspect: Option<f32>,
    /// Fraction of frame size added on every side (negative trims inwards).
    pub margin: f32,
    /// Largest tilt searched, in degrees.
    pub max_angle: f32,
    /// Long edge of the analysis image in pixels.
    pub analysis_size: u32,
    /// Use the sprocket holes of 35 mm film (size and position of the frame) where visible.
    pub use_sprockets: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            mode: Mode::Film,
            paper_border: true,
            aspect: None,
            margin: 0.0,
            max_angle: 5.0,
            analysis_size: 1000,
            use_sprockets: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Detection {
    /// How the image was analysed: `Film` or `Print`.
    pub kind: Mode,
    /// Prints: there is no white edge to remove, the scan is already cropped to the picture.
    pub clean: bool,
    /// Frame centre, normalised.
    pub cx: f32,
    pub cy: f32,
    /// Frame size, normalised to image width / height.
    pub w: f32,
    pub h: f32,
    /// Tilt in degrees (positive = clockwise).
    pub angle: f32,
    /// 0..1; below ~0.5 deserves a manual look.
    pub confidence: f32,
    /// Which of left/top/right/bottom were really detected (not inferred).
    pub found: [bool; 4],
    /// True when sprocket holes were found and used to place or check the frame.
    pub sprockets: bool,
    /// Analysis image size in pixels.
    pub img_w: u32,
    pub img_h: u32,
}

struct Gray {
    w: usize,
    h: usize,
    d: Vec<f32>,
}

impl Gray {
    fn at(&self, x: usize, y: usize) -> f32 {
        self.d[y * self.w + x]
    }
}

fn to_gray(img: &DynamicImage, max_side: u32) -> Gray {
    let (w, h) = img.dimensions();
    let scale = (max_side as f32 / w.max(h) as f32).min(1.0);
    let small = if scale < 1.0 {
        img.resize(
            ((w as f32 * scale).round() as u32).max(8),
            ((h as f32 * scale).round() as u32).max(8),
            FilterType::Triangle,
        )
    } else {
        img.clone()
    };
    let l = small.to_luma8();
    let (w, h) = (l.width() as usize, l.height() as usize);
    Gray {
        w,
        h,
        d: l.pixels().map(|p| p.0[0] as f32 / 255.0).collect(),
    }
}

/// Resamples `g` so that a frame tilted by `theta` (radians, y-down, positive
/// clockwise) becomes axis aligned. Same canvas, rotation about the centre.
fn straighten(g: &Gray, theta: f32) -> Gray {
    let (s, c) = theta.sin_cos();
    let (cx, cy) = (g.w as f32 / 2.0, g.h as f32 / 2.0);
    let mut d = vec![0.0; g.w * g.h];
    for y in 0..g.h {
        for x in 0..g.w {
            let (px, py) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let sx = (cx + c * px - s * py - 0.5).clamp(0.0, (g.w - 1) as f32);
            let sy = (cy + s * px + c * py - 0.5).clamp(0.0, (g.h - 1) as f32);
            let (x0, y0) = (sx.floor() as usize, sy.floor() as usize);
            let (x1, y1) = ((x0 + 1).min(g.w - 1), (y0 + 1).min(g.h - 1));
            let (fx, fy) = (sx - x0 as f32, sy - y0 as f32);
            let top = g.at(x0, y0) * (1.0 - fx) + g.at(x1, y0) * fx;
            let bot = g.at(x0, y1) * (1.0 - fx) + g.at(x1, y1) * fx;
            d[y * g.w + x] = top * (1.0 - fy) + bot * fy;
        }
    }
    Gray { w: g.w, h: g.h, d }
}

/// Mean |horizontal gradient| per column over rows [y0, y1).
fn col_profile(g: &Gray, y0: usize, y1: usize) -> Vec<f32> {
    let n = (y1 - y0).max(1) as f32;
    (0..g.w)
        .map(|x| {
            if x == 0 || x + 1 >= g.w {
                return 0.0;
            }
            (y0..y1)
                .map(|y| (g.at(x + 1, y) - g.at(x - 1, y)).abs())
                .sum::<f32>()
                / n
        })
        .collect()
}

/// Mean |vertical gradient| per row over columns [x0, x1).
fn row_profile(g: &Gray, x0: usize, x1: usize) -> Vec<f32> {
    let n = (x1 - x0).max(1) as f32;
    (0..g.h)
        .map(|y| {
            if y == 0 || y + 1 >= g.h {
                return 0.0;
            }
            (x0..x1)
                .map(|x| (g.at(x, y + 1) - g.at(x, y - 1)).abs())
                .sum::<f32>()
                / n
        })
        .collect()
}

fn median(v: &[f32]) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    s[s.len() / 2]
}

/// A full-length straight step found along one axis.
#[derive(Clone, Copy, Debug)]
struct Peak {
    pos: f32,
    /// Robust step height (0..1): most of the line shows at least this step.
    step: f32,
    /// +1 if brightness increases towards higher coordinates, -1 otherwise.
    dir: f32,
    /// Tone and non-uniformity of the thin band on the low / high side.
    tone_lo: f32,
    mad_lo: f32,
    tone_hi: f32,
    mad_hi: f32,
}

fn quantile(sorted: &[f32], q: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    sorted[((sorted.len() - 1) as f32 * q).round() as usize]
}

/// Robust step across line `p` (a row if `rows`), measured along [lo, hi):
/// returns (height, direction). Non-zero only if most of the line steps the same way.
fn line_step(
    s: &Gray,
    rows: bool,
    p: usize,
    lo: usize,
    hi: usize,
    buf: &mut Vec<f32>,
) -> (f32, f32) {
    buf.clear();
    if rows {
        buf.extend((lo..hi).map(|a| s.at(a, p + 2) - s.at(a, p - 2)));
    } else {
        buf.extend((lo..hi).map(|a| s.at(p + 2, a) - s.at(p - 2, a)));
    }
    buf.sort_by(|a, b| a.total_cmp(b));
    let (q_lo, q_hi) = (quantile(buf, 0.42), quantile(buf, 0.58));
    if q_lo > 0.0 {
        (q_lo, 1.0)
    } else if q_hi < 0.0 {
        (-q_hi, -1.0)
    } else {
        (0.0, 0.0)
    }
}

/// Finds step candidates across one axis. With `rows == true` the candidates are
/// horizontal lines (positions are y), measured along x in [lo, hi).
fn axis_peaks(s: &Gray, rows: bool, lo: usize, hi: usize) -> Vec<Peak> {
    let n = if rows { s.h } else { s.w };
    let get = |along: usize, across: usize| {
        if rows {
            s.at(along, across)
        } else {
            s.at(across, along)
        }
    };
    let mut step = vec![0.0f32; n];
    let mut dir = vec![0.0f32; n];
    let mut buf = Vec::with_capacity(hi - lo);
    for p in 2..n.saturating_sub(2) {
        (step[p], dir[p]) = line_step(s, rows, p, lo, hi, &mut buf);
    }
    let radius = ((n as f32 * 0.008) as usize).max(3);
    let band = |p: usize, side: i32| -> (f32, f32) {
        let mut v: Vec<f32> = (lo..hi)
            .map(|a| {
                let r1 = (p as i32 + side * 3).clamp(0, n as i32 - 1) as usize;
                let r2 = (p as i32 + side * 4).clamp(0, n as i32 - 1) as usize;
                (get(a, r1) + get(a, r2)) / 2.0
            })
            .collect();
        let m = median(&v);
        for x in v.iter_mut() {
            *x = (*x - m).abs();
        }
        (m, median(&v))
    };
    let mut out = Vec::new();
    for p in 2..n.saturating_sub(2) {
        if step[p] < 0.012 {
            continue;
        }
        let a = p.saturating_sub(radius);
        let b = (p + radius).min(n - 1);
        if (a..=b).any(|j| step[j] > step[p]) || (a..p).any(|j| step[j] == step[p]) {
            continue;
        }
        let (l, c, r) = (step[p - 1], step[p], step[p + 1]);
        let den = l - 2.0 * c + r;
        let off = if den.abs() > 1e-9 {
            (0.5 * (l - r) / den).clamp(-0.5, 0.5)
        } else {
            0.0
        };
        let (tone_lo, mad_lo) = band(p, -1);
        let (tone_hi, mad_hi) = band(p, 1);
        out.push(Peak {
            pos: p as f32 + 0.5 + off,
            step: c,
            dir: dir[p],
            tone_lo,
            mad_lo,
            tone_hi,
            mad_hi,
        });
    }
    // Texture edges: film base is smooth, picture content is not. This finds frame
    // edges where the picture happens to have the same tone as the base.
    let mut tex = vec![0.0f32; n];
    let mut tex_mad = vec![(0.0f32, 0.0f32); n];
    let bw = 5usize;
    for p in (bw + 1)..n.saturating_sub(bw + 1) {
        let mad_of = |range: std::ops::Range<usize>| -> f32 {
            let mut v: Vec<f32> = (lo..hi)
                .map(|a| range.clone().map(|r| get(a, r)).sum::<f32>() / bw as f32)
                .collect();
            let m = median(&v);
            for x in v.iter_mut() {
                *x = (*x - m).abs();
            }
            median(&v)
        };
        let (ml, mh) = (mad_of(p - bw..p), mad_of(p + 1..p + 1 + bw));
        tex_mad[p] = (ml, mh);
        if ml.min(mh) < 0.02 && ml.max(mh) > 0.045 {
            tex[p] = (ml - mh).abs();
        }
    }
    for p in (bw + 1)..n.saturating_sub(bw + 1) {
        if tex[p] <= 0.03 {
            continue;
        }
        let a = p.saturating_sub(radius);
        let b = (p + radius).min(n - 1);
        if (a..=b).any(|j| tex[j] > tex[p]) || (a..p).any(|j| tex[j] == tex[p]) {
            continue;
        }
        if out.iter().any(|o: &Peak| (o.pos - p as f32).abs() <= 4.0) {
            continue;
        }
        // The smooth side must stay smooth for a good distance (real film base does).
        let (ml, mh) = tex_mad[p];
        let (base_lo, base_hi) = if ml < mh {
            (p.saturating_sub(24), p)
        } else {
            (p + 1, (p + 25).min(n))
        };
        if base_hi < base_lo + 20 {
            continue;
        }
        let half = (base_hi - base_lo) / 2;
        let drift = {
            let mut v: Vec<f32> = (lo..hi)
                .map(|a| {
                    let m1 =
                        (base_lo..base_lo + half).map(|r| get(a, r)).sum::<f32>() / half as f32;
                    let m2 = (base_lo + half..base_hi).map(|r| get(a, r)).sum::<f32>()
                        / (base_hi - base_lo - half) as f32;
                    (m1 - m2).abs()
                })
                .collect();
            median(&v.split_off(0))
        };
        if drift > 0.015 {
            continue;
        }
        let (tone_lo, mad_lo) = band(p, -1);
        let (tone_hi, mad_hi) = band(p, 1);
        let diff = tone_hi - tone_lo;
        let d = if diff.abs() > 0.015 {
            diff.signum()
        } else {
            0.0
        };
        out.push(Peak {
            pos: p as f32 + 0.5,
            step: 0.03,
            dir: d,
            tone_lo,
            mad_lo,
            tone_hi,
            mad_hi,
        });
    }
    out.sort_by(|a, b| b.step.total_cmp(&a.step));
    out.truncate(18);
    out
}

/// A peak used as one side of the frame: `sign` is sign(inside - outside),
/// `tone`/`mad` describe the band just outside.
#[derive(Clone, Copy, Debug)]
struct Side {
    pos: f32,
    step: f32,
    sign: f32,
    tone: f32,
    mad: f32,
    /// Roughness of the band on the picture side of the edge.
    mad_in: f32,
}

impl Side {
    /// Weak steps are fine when the outside is a very smooth film rim: a dark picture edge
    /// next to a dark rim has little contrast, but nothing else is that smooth.
    fn strong_enough(&self) -> bool {
        self.step >= 0.02 || (self.step >= 0.012 && self.mad <= 0.015)
    }

    /// A weak step only counts as an edge when the outside is clearly smoother than the
    /// inside (film rim next to picture); an edge inside picture content is not.
    fn clear_edge(&self) -> bool {
        self.step >= 0.03 || self.mad <= 0.015 || self.mad_in >= 2.5 * self.mad
    }
}

fn as_low(p: &Peak) -> Side {
    Side {
        pos: p.pos,
        step: p.step,
        sign: p.dir,
        tone: p.tone_lo,
        mad: p.mad_lo,
        mad_in: p.mad_hi,
    }
}

fn as_high(p: &Peak) -> Side {
    Side {
        pos: p.pos,
        step: p.step,
        sign: -p.dir,
        tone: p.tone_hi,
        mad: p.mad_hi,
        mad_in: p.mad_lo,
    }
}

#[derive(Clone, Copy, Debug)]
struct Combo {
    l: Option<Side>,
    t: Option<Side>,
    r: Option<Side>,
    b: Option<Side>,
}

impl Combo {
    fn sides(&self) -> [Option<Side>; 4] {
        [self.l, self.t, self.r, self.b]
    }
    fn count(&self) -> usize {
        self.sides().iter().flatten().count()
    }
    /// Rectangle (l, t, r, b). Missing sides are inferred from the aspect ratio
    /// when possible (the frame is assumed to have the photo's orientation),
    /// otherwise they fall back to the image border.
    fn extent(&self, w: f32, h: f32, aspect: Option<f32>) -> (f32, f32, f32, f32) {
        let mut xl = self.l.map(|s| s.pos);
        let mut xr = self.r.map(|s| s.pos);
        let mut yt = self.t.map(|s| s.pos);
        let mut yb = self.b.map(|s| s.pos);
        if let Some(a) = aspect {
            let ratio = if w >= h { a.max(1.0) } else { 1.0 / a.max(1.0) };
            let x_full = xl.is_some() && xr.is_some();
            let y_full = yt.is_some() && yb.is_some();
            if !(x_full && y_full) {
                let (sx, sy) = if x_full {
                    let sx = xr.unwrap() - xl.unwrap();
                    (sx, sx / ratio)
                } else if y_full {
                    let sy = yb.unwrap() - yt.unwrap();
                    (sy * ratio, sy)
                } else if w / h > ratio {
                    (h * ratio, h)
                } else {
                    (w, w / ratio)
                };
                (xl, xr) = fill_axis(xl, xr, sx, w);
                (yt, yb) = fill_axis(yt, yb, sy, h);
            }
        }
        (
            xl.unwrap_or(0.0),
            yt.unwrap_or(0.0),
            xr.unwrap_or(w),
            yb.unwrap_or(h),
        )
    }
    fn tone_spread(&self) -> f32 {
        let tones: Vec<f32> = self.sides().iter().flatten().map(|s| s.tone).collect();
        let lo = tones.iter().cloned().fold(f32::MAX, f32::min);
        let hi = tones.iter().cloned().fold(f32::MIN, f32::max);
        if tones.is_empty() {
            0.0
        } else {
            hi - lo
        }
    }
    /// Tones of the bands outside the sides agree: either they differ little, or all
    /// are dark (a film rim, where small absolute differences do not matter).
    fn tones_consistent(&self, limit: f32) -> bool {
        let tones: Vec<f32> = self.sides().iter().flatten().map(|s| s.tone).collect();
        if tones.is_empty() {
            return true;
        }
        let hi = tones.iter().cloned().fold(f32::MIN, f32::max);
        self.tone_spread() < limit || hi < 0.2
    }
    fn signs_agree(&self) -> bool {
        let signs: Vec<f32> = self
            .sides()
            .iter()
            .flatten()
            .map(|s| s.sign)
            .filter(|s| *s != 0.0)
            .collect();
        signs.iter().all(|s| *s == signs[0])
    }
    /// Relative deviation from the target aspect (either orientation), if measurable.
    fn aspect_error(&self, aspect: Option<f32>) -> Option<f32> {
        let a = aspect?.max(1.0);
        let (l, t, r, b) = (self.l?, self.t?, self.r?, self.b?);
        let ratio = (r.pos - l.pos) / (b.pos - t.pos);
        Some((ratio / a).ln().abs().min((ratio * a).ln().abs()))
    }
    fn complete(&self) -> bool {
        self.sides().iter().all(|s| s.is_some())
    }
    /// Score used to compare frames found at different tilt angles.
    fn quality(&self, aspect: Option<f32>) -> f32 {
        self.score(aspect) + if self.valid(aspect) { 3.0 } else { 0.0 }
    }
    fn score(&self, aspect: Option<f32>) -> f32 {
        let mut q = 0.0;
        for s in self.sides() {
            match s {
                Some(s) => {
                    q += 0.5 * (s.step / 0.04).min(1.0) + 0.5 * (s.step / 0.15).min(1.0)
                        - 6.0 * s.mad
                }
                None => q -= 2.5,
            }
        }
        q -= 5.0 * self.tone_spread();
        if !self.signs_agree() {
            q -= 2.0;
        }
        if let Some(e) = self.aspect_error(aspect) {
            q -= (15.0 * e).min(3.0);
        }
        q
    }
    /// A trustworthy frame: clean edges all bordered by the same uniform tone.
    /// Four edges, or three when the aspect ratio can supply the fourth.
    fn valid(&self, aspect: Option<f32>) -> bool {
        (self.complete() || (aspect.is_some() && self.count() == 3))
            && self.signs_agree()
            && self.tones_consistent(0.1)
            && self
                .sides()
                .iter()
                .flatten()
                .all(|s| s.strong_enough() && s.mad < 0.06 && s.clear_edge())
            && self.aspect_error(aspect).is_none_or(|e| e < 0.08)
    }
}

fn merge(mut a: Vec<Peak>, b: Vec<Peak>) -> Vec<Peak> {
    for p in b {
        if !a.iter().any(|q| (q.pos - p.pos).abs() <= 3.0) {
            a.push(p);
        }
    }
    a.sort_by(|x, y| y.step.total_cmp(&x.step));
    a.truncate(22);
    a
}

struct Cands {
    cols: Vec<Peak>,
    rows: Vec<Peak>,
}

fn candidates(s: &Gray, range: Option<(f32, f32, f32, f32)>) -> Cands {
    let (x0, y0, x1, y1) = match range {
        Some((l, t, r, b)) => {
            let (mx, my) = ((r - l) * 0.04, (b - t) * 0.04);
            (
                ((l + mx).max(0.0) as usize).min(s.w - 2),
                ((t + my).max(0.0) as usize).min(s.h - 2),
                ((r - mx).min(s.w as f32) as usize).max(1),
                ((b - my).min(s.h as f32) as usize).max(1),
            )
        }
        None => (0, 0, s.w, s.h),
    };
    let (x0, x1) = if x1 > x0 + 8 { (x0, x1) } else { (0, s.w) };
    let (y0, y1) = if y1 > y0 + 8 { (y0, y1) } else { (0, s.h) };
    // Also measure over the central part of each line: corners of the film strip
    // (sprocket holes, neighbouring frame) otherwise hide the edges of the frame.
    let (cy0, cy1) = (y0 + (y1 - y0) / 5, y1 - (y1 - y0) / 5);
    let (cx0, cx1) = (x0 + (x1 - x0) / 5, x1 - (x1 - x0) / 5);
    Cands {
        cols: merge(axis_peaks(s, false, y0, y1), axis_peaks(s, false, cy0, cy1)),
        rows: merge(axis_peaks(s, true, x0, x1), axis_peaks(s, true, cx0, cx1)),
    }
}

/// Best-scoring combination, optionally restricted to valid frames nested inside `within`.
fn pick(
    c: &Cands,
    w: f32,
    h: f32,
    aspect: Option<f32>,
    within: Option<&Combo>,
    min_size: (f32, f32),
    allow_incomplete: bool,
) -> Option<Combo> {
    let opt = |v: &[Peak], f: fn(&Peak) -> Side| -> Vec<Option<Side>> {
        let mut o: Vec<Option<Side>> = v.iter().map(|p| Some(f(p))).collect();
        o.push(None);
        o
    };
    let (ls, rs) = (opt(&c.cols, as_low), opt(&c.cols, as_high));
    let (ts, bs) = (opt(&c.rows, as_low), opt(&c.rows, as_high));
    let outer = within.map(|o| {
        (o.extent(w, h, aspect), {
            let (l, t, r, b) = o.extent(w, h, aspect);
            (r - l) * (b - t)
        })
    });
    let mut best: Option<(f32, Combo)> = None;
    for l in &ls {
        for r in &rs {
            if let (Some(l), Some(r)) = (l, r) {
                if r.pos - l.pos < 0.45 * w {
                    continue;
                }
            }
            for t in &ts {
                for b in &bs {
                    if let (Some(t), Some(b)) = (t, b) {
                        if b.pos - t.pos < 0.45 * h {
                            continue;
                        }
                    }
                    let combo = Combo {
                        l: *l,
                        t: *t,
                        r: *r,
                        b: *b,
                    };
                    if !combo.complete() {
                        // a side inferred from the aspect ratio must still fall inside the image
                        let (il, it, ir, ib) = combo.extent(w, h, aspect);
                        if il < -0.03 * w || ir > 1.03 * w || it < -0.03 * h || ib > 1.03 * h {
                            continue;
                        }
                    }
                    if let Some(((ol, ot, or, ob), area)) = outer {
                        if !combo.valid(aspect) || (!allow_incomplete && !combo.complete()) {
                            continue;
                        }
                        let (cl, ct, cr, cb) = combo.extent(w, h, aspect);
                        let (wd, hd) = (or - ol, ob - ot);
                        if cr - cl < min_size.0 || cb - ct < min_size.1 {
                            continue;
                        }
                        // Sides that move inwards must be clear edges, not picture content.
                        let strong = |side: Option<Side>, moved: bool| {
                            !moved || side.is_none_or(|x| x.strong_enough())
                        };
                        if !strong(combo.l, cl > ol + 1.5)
                            || !strong(combo.r, cr < or - 1.5)
                            || !strong(combo.t, ct > ot + 1.5)
                            || !strong(combo.b, cb < ob - 1.5)
                        {
                            continue;
                        }
                        if combo.complete() && aspect.is_some() {
                            let tol = 1.5;
                            if cl < ol - tol || ct < ot - tol || cr > or + tol || cb > ob + tol {
                                continue;
                            }
                        } else {
                            // With an inferred side: every detected side must stay inside
                            // the outer rectangle and at least one must move inwards.
                            let (gx, gy) = (0.01 * wd, 0.01 * hd);
                            let tol = 1.5;
                            if (combo.l.is_some() && cl < ol - tol)
                                || (combo.r.is_some() && cr > or + tol)
                                || (combo.t.is_some() && ct < ot - tol)
                                || (combo.b.is_some() && cb > ob + tol)
                                || cl < ol - tol
                                || ct < ot - tol
                                || cr > or + tol
                                || cb > ob + tol
                            {
                                continue;
                            }
                            let moved = (combo.l.is_some() && cl > ol + gx)
                                || (combo.r.is_some() && cr < or - gx)
                                || (combo.t.is_some() && ct > ot + gy)
                                || (combo.b.is_some() && cb < ob - gy);
                            if !moved {
                                continue;
                            }
                        }
                        if (cr - cl) * (cb - ct) > 0.93 * area {
                            continue;
                        }
                    }
                    let (bl, bt, br, bb) = combo.extent(w, h, aspect);
                    let q = combo.score(aspect) + -0.5 * ((br - bl) * (bb - bt) / (w * h));
                    if best.is_none_or(|(bq, _)| q > bq) {
                        best = Some((q, combo));
                    }
                }
            }
        }
    }
    best.map(|(_, c)| c)
}

/// Finds the picture frame: the innermost rectangle whose four sides are clean
/// edges bordered by the same uniform tone (the film base).
fn find_frame(s: &Gray, opts: &Options) -> Combo {
    let (w, h) = (s.w as f32, s.h as f32);
    let none = Combo {
        l: None,
        t: None,
        r: None,
        b: None,
    };
    let mut cur = pick(
        &candidates(s, None),
        w,
        h,
        opts.aspect,
        None,
        (0.0, 0.0),
        true,
    )
    .unwrap_or(none);
    let (l0, t0, r0, b0) = cur.extent(w, h, opts.aspect);
    let min_size = (0.72 * (r0 - l0), 0.72 * (b0 - t0));
    let dbg = std::env::var("AUTOCROP_DEBUG").is_ok();
    for iter in 0..4 {
        // A picture frame fills at most about 80 % of a scan; anything larger is still the
        // film strip. A frame that is already smaller than that is not searched any further
        // (searching on would only find edges inside the picture).
        let (cl, ct, cr, cb) = cur.extent(w, h, opts.aspect);
        if cur.valid(opts.aspect) && (cr - cl) < 0.8 * w && (cb - ct) < 0.8 * h {
            break;
        }
        let c = candidates(s, Some(cur.extent(w, h, opts.aspect)));
        if dbg {
            eprintln!("cur {:?}", cur.extent(w, h, opts.aspect));
            for p in &c.cols {
                eprintln!(
                    "  col {:6.1} step {:.3} dir {:+} lo {:.2}/{:.3} hi {:.2}/{:.3}",
                    p.pos, p.step, p.dir, p.tone_lo, p.mad_lo, p.tone_hi, p.mad_hi
                );
            }
            for p in &c.rows {
                eprintln!(
                    "  row {:6.1} step {:.3} dir {:+} lo {:.2}/{:.3} hi {:.2}/{:.3}",
                    p.pos, p.step, p.dir, p.tone_lo, p.mad_lo, p.tone_hi, p.mad_hi
                );
            }
        }
        match pick(
            &c,
            w,
            h,
            opts.aspect,
            Some(&cur),
            min_size,
            iter == 0 || !cur.complete(),
        ) {
            Some(inner) => cur = inner,
            None => break,
        }
    }
    // Replace inferred sides by a real edge when one lies close to where the
    // aspect ratio predicts it.
    if opts.aspect.is_some() && !cur.complete() && cur.count() >= 2 {
        let c = candidates(s, Some(cur.extent(w, h, opts.aspect)));
        let (el, et, er, eb) = cur.extent(w, h, opts.aspect);
        let near = |cur: Combo,
                    v: &[Peak],
                    f: fn(&Peak) -> Side,
                    target: f32,
                    tol: f32,
                    slot: usize|
         -> Option<Side> {
            let mut best: Option<Side> = None;
            for p in v {
                let side = f(p);
                if (side.pos - target).abs() > tol {
                    continue;
                }
                let mut trial = cur;
                match slot {
                    0 => trial.l = Some(side),
                    1 => trial.t = Some(side),
                    2 => trial.r = Some(side),
                    _ => trial.b = Some(side),
                }
                let ok = trial.signs_agree()
                    && trial.tones_consistent(0.1)
                    && side.strong_enough()
                    && side.mad < 0.06
                    && side.clear_edge();
                if ok && best.is_none_or(|b| side.step > b.step) {
                    best = Some(side);
                }
            }
            best
        };
        let (tx, ty) = (0.03 * (er - el), 0.03 * (eb - et));
        if cur.l.is_none() {
            cur.l = near(cur, &c.cols, as_low, el, tx, 0);
        }
        if cur.r.is_none() {
            cur.r = near(cur, &c.cols, as_high, er, tx, 2);
        }
        if cur.t.is_none() {
            cur.t = near(cur, &c.rows, as_low, et, ty, 1);
        }
        if cur.b.is_none() {
            cur.b = near(cur, &c.rows, as_high, eb, ty, 3);
        }
    }
    if dbg {
        eprintln!("final {:?}", cur.extent(w, h, opts.aspect));
    }
    cur
}

/// Edge sharpness of an axis-aligned candidate: energy of the profile above its
/// noise floor. Subtracting the floor matters because resampling at a non-zero
/// angle smooths texture, which would otherwise bias the search towards 0 degrees.
fn sharpness(s: &Gray) -> f32 {
    let excess = |p: Vec<f32>| {
        let m = median(&p);
        p.iter().map(|v| (v - m).max(0.0).powi(2)).sum::<f32>()
    };
    excess(col_profile(s, 0, s.h)) + excess(row_profile(s, 0, s.w))
}

fn best_angle(g: &Gray, max_deg: f32) -> f32 {
    let eval = |deg: f32| sharpness(&straighten(g, deg.to_radians()));
    let mut best = (0.0f32, eval(0.0));
    let mut a = -max_deg;
    while a <= max_deg + 1e-4 {
        let s = eval(a);
        if s > best.1 * 1.0005 {
            best = (a, s);
        }
        a += 0.5;
    }
    let centre = best.0;
    let mut a = centre - 0.4;
    while a <= centre + 0.4 + 1e-4 {
        let s = eval(a);
        if s > best.1 {
            best = (a, s);
        }
        a += 0.1;
    }
    best.0
}

pub fn detect(img: &DynamicImage, opts: &Options) -> Detection {
    detect_with_report(img, opts, None)
}

/// Like `detect`, and writes what was measured on a print into `report`.
pub fn detect_with_report(
    img: &DynamicImage,
    opts: &Options,
    report: Option<&mut String>,
) -> Detection {
    if opts.mode == Mode::Film {
        return detect_gray(&to_gray(img, opts.analysis_size), opts);
    }
    let p = print::detect(img, opts.margin, opts.paper_border, report);
    Detection {
        kind: Mode::Print,
        clean: p.clean,
        cx: p.cx,
        cy: p.cy,
        w: p.w,
        h: p.h,
        angle: p.angle,
        confidence: p.confidence,
        found: p.found,
        sprockets: false,
        img_w: p.img_w,
        img_h: p.img_h,
    }
}

/// Sum of the robust step heights of the four sides near their expected
/// positions; highest when the frame edges are exactly axis aligned.
fn alignment(s: &Gray, rect: (f32, f32, f32, f32), found: [bool; 4]) -> f32 {
    let (l, t, r, b) = rect;
    let (mx, my) = ((r - l) * 0.06, (b - t) * 0.06);
    let (x0, x1) = (
        ((l + mx).max(0.0)) as usize,
        ((r - mx).min(s.w as f32)) as usize,
    );
    let (y0, y1) = (
        ((t + my).max(0.0)) as usize,
        ((b - my).min(s.h as f32)) as usize,
    );
    if x1 <= x0 + 8 || y1 <= y0 + 8 {
        return 0.0;
    }
    let mut buf = Vec::new();
    let mut best_near = |rows: bool, pos: f32, lo: usize, hi: usize| -> f32 {
        let n = if rows { s.h } else { s.w } as i32;
        let c = pos as i32;
        ((c - 12).max(2)..(c + 12).min(n - 2))
            .map(|p| line_step(s, rows, p as usize, lo, hi, &mut buf).0)
            .fold(0.0, f32::max)
    };
    let mut total = 0.0;
    if found[0] {
        total += best_near(false, l, y0, y1);
    }
    if found[2] {
        total += best_near(false, r, y0, y1);
    }
    if found[1] {
        total += best_near(true, t, x0, x1);
    }
    if found[3] {
        total += best_near(true, b, x0, x1);
    }
    total
}

fn detect_gray(g: &Gray, opts: &Options) -> Detection {
    let (w, h) = (g.w as f32, g.h as f32);
    let mut angle = best_angle(g, opts.max_angle);
    let s = straighten(g, angle.to_radians());
    let mut combo = find_frame(&s, opts);

    // The first estimate follows the strongest lines (often the film strip's
    // edges); refine it on the frame's own edges.
    let found0 = [
        combo.l.is_some(),
        combo.t.is_some(),
        combo.r.is_some(),
        combo.b.is_some(),
    ];
    if found0.iter().filter(|f| **f).count() >= 2 {
        let rect = combo.extent(w, h, opts.aspect);
        let mut best = (angle, alignment(&s, rect, found0));
        for k in -10..=10 {
            let a = angle + k as f32 * 0.1;
            if k == 0 || a.abs() > opts.max_angle + 1.0 {
                continue;
            }
            let score = alignment(&straighten(g, a.to_radians()), rect, found0);
            if score > best.1 * 1.01 {
                best = (a, score);
            }
        }
        if (best.0 - angle).abs() > 0.05 {
            let s2 = straighten(g, best.0.to_radians());
            let combo2 = find_frame(&s2, opts);
            // Keep the refined tilt only if it yields an at least as convincing frame.
            if combo2.valid(opts.aspect)
                || combo2.quality(opts.aspect) >= combo.quality(opts.aspect)
            {
                angle = best.0;
                combo = combo2;
            }
        }
    }

    let found = [
        combo.l.is_some(),
        combo.t.is_some(),
        combo.r.is_some(),
        combo.b.is_some(),
    ];
    let mut conf = if combo.complete() && combo.valid(opts.aspect) {
        let weakest = combo
            .sides()
            .iter()
            .flatten()
            .map(|e| e.step)
            .fold(1.0f32, f32::min);
        0.5 + 0.5 * (weakest / 0.08).min(1.0)
    } else if combo.complete() {
        0.4
    } else {
        0.3
    };
    if found.iter().all(|f| !f) {
        conf = 0.0;
    }

    let (mut xl, mut yt, mut xr, mut yb) = combo.extent(w, h, opts.aspect);

    // Sprocket holes: 35 mm film has two rows of holes at a fixed pitch. They fix the size of
    // the frame and its place across the strip; along the strip the frame is searched for with
    // the known length. This overrules edges that disagree with the holes.
    let mut strip_used = false;
    if opts.use_sprockets {
        let sf = straighten(g, angle.to_radians());
        if let Some(st) = find_strip(&sf) {
            let placed = place_with_strip(&sf, &st, (xl, yt, xr, yb), found);
            if std::env::var("AUTOCROP_DEBUG").is_ok() {
                eprintln!(
                    "strip vertical={} pitch={:.1} centre={:.1} frame before {:?} after {:?} along_found={} strength={:.2} agrees={}",
                    st.vertical,
                    st.pitch,
                    st.centre,
                    (xl, yt, xr, yb),
                    placed.ext,
                    placed.along_found,
                    placed.along_strength,
                    placed.agrees
                );
            }
            (xl, yt, xr, yb) = placed.ext;
            strip_used = true;
            if !placed.agrees {
                conf = match placed.along_found {
                    2 => 0.6 + 0.4 * placed.along_strength,
                    1 => 0.45,
                    _ => 0.2,
                };
            }
        }
    }

    // A frame far smaller than a 35 mm frame cannot be right: say so instead of cropping to it.
    if (xr - xl) < 0.3 * w || (yb - yt) < 0.3 * h {
        conf = 0.0;
    }

    let fw = ((xr - xl) * (1.0 + 2.0 * opts.margin)).max(4.0);
    let fh = ((yb - yt) * (1.0 + 2.0 * opts.margin)).max(4.0);
    let (cxs, cys) = ((xl + xr) / 2.0, (yt + yb) / 2.0);

    // Back to original image coordinates: p = c + R(theta) (p' - c).
    let (sn, cs) = angle.to_radians().sin_cos();
    let (dx, dy) = (cxs - w / 2.0, cys - h / 2.0);
    let ox = w / 2.0 + cs * dx - sn * dy;
    let oy = h / 2.0 + sn * dx + cs * dy;

    Detection {
        kind: Mode::Film,
        clean: false,
        cx: ox / w,
        cy: oy / h,
        w: fw / w,
        h: fh / h,
        angle,
        confidence: conf,
        found,
        sprockets: strip_used,
        img_w: g.w as u32,
        img_h: g.h as u32,
    }
}

// ---------------------------------------------------------------------------------------
// Sprocket holes
// ---------------------------------------------------------------------------------------

/// Proportions of a 35 mm still frame, in units of the sprocket-hole pitch (4.75 mm).
/// Measured on real scans: the frame is 5.12 pitches across the strip (+-0.04) and 7.6 along
/// it; the centre of the film lies 2.89 pitches from the middle of a row of holes.
const ACROSS: f32 = 5.12;
const ALONG: f32 = 7.6;
const RAIL_TO_CENTRE: f32 = 2.89;

struct Strip {
    /// True when the rows of holes are vertical lines (the film strip runs top to bottom).
    vertical: bool,
    pitch: f32,
    /// Position of the centre of the film across the strip.
    centre: f32,
}

struct Blob {
    pol: u8,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

/// Bounding boxes (x0, y0, x1, y1, area) of the connected regions of a mask.
fn components(mask: &[bool], w: usize, h: usize) -> Vec<(usize, usize, usize, usize, usize)> {
    let mut seen = vec![false; w * h];
    let mut out = Vec::new();
    let mut stack = Vec::new();
    for start in 0..w * h {
        if !mask[start] || seen[start] {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        let (mut x0, mut y0, mut x1, mut y1, mut area) = (w, h, 0usize, 0usize, 0usize);
        while let Some(i) = stack.pop() {
            let (x, y) = (i % w, i / w);
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
            area += 1;
            let mut push = |j: usize| {
                if mask[j] && !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            };
            if x > 0 {
                push(i - 1);
            }
            if x + 1 < w {
                push(i + 1);
            }
            if y > 0 {
                push(i - w);
            }
            if y + 1 < h {
                push(i + w);
            }
        }
        out.push((x0, y0, x1 + 1, y1 + 1, area));
    }
    out
}

/// Rounded rectangles of about the size of a sprocket hole that are either almost black
/// or almost white.
fn hole_blobs(s: &Gray) -> Vec<Blob> {
    let big = s.w.max(s.h) as f32;
    let mut out = Vec::new();
    for pol in 0..3u8 {
        let mask: Vec<bool> =
            s.d.iter()
                .map(|&v| match pol {
                    0 => v <= 0.02,
                    1 => v <= 0.05,
                    _ => v >= 0.82,
                })
                .collect();
        for (x0, y0, x1, y1, area) in components(&mask, s.w, s.h) {
            let (bw, bh) = ((x1 - x0) as f32, (y1 - y0) as f32);
            if bw.min(bh) < 0.025 * big || bw.max(bh) > 0.12 * big {
                continue;
            }
            if (area as f32) < 0.8 * bw * bh || !(0.6..=1.7).contains(&(bw / bh)) {
                continue;
            }
            out.push(Blob {
                pol,
                x: x0 as f32 + bw / 2.0,
                y: y0 as f32 + bh / 2.0,
                w: bw,
                h: bh,
            });
        }
    }
    out
}

/// Finds rows of equally spaced holes. Returns the strip geometry if a row of at least
/// four holes is there.
fn find_strip(s: &Gray) -> Option<Strip> {
    let big = s.w.max(s.h) as f32;
    let blobs = hole_blobs(s);
    // (holes, vertical, across position, pitch)
    let mut best: Option<(usize, bool, Vec<f32>, f32)> = None;
    for vertical in [true, false] {
        for pol in 0..3u8 {
            let mut v: Vec<(f32, f32, f32, f32)> = blobs
                .iter()
                .filter(|b| b.pol == pol)
                .map(|b| {
                    if vertical {
                        (b.x, b.y, b.w, b.h)
                    } else {
                        (b.y, b.x, b.w, b.h)
                    }
                })
                .collect();
            v.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut groups: Vec<Vec<(f32, f32, f32, f32)>> = Vec::new();
            for c in v {
                let size = c.2.max(c.3);
                match groups.iter_mut().find(|g| {
                    let f = g[0];
                    (f.0 - c.0).abs() < 0.15 * size + 6.0 && (f.2 - c.2).abs() < 0.35 * c.2 + 3.0
                }) {
                    Some(g) => g.push(c),
                    None => groups.push(vec![c]),
                }
            }
            let mut rails: Vec<(f32, f32, usize)> = Vec::new(); // (across, pitch, holes)
            for g in &groups {
                if g.len() < 4 {
                    continue;
                }
                let mut along: Vec<f32> = g.iter().map(|c| c.1).collect();
                along.sort_by(|a, b| a.total_cmp(b));
                let gaps: Vec<f32> = along.windows(2).map(|p| p[1] - p[0]).collect();
                let m = median(&gaps);
                if m < 0.05 * big || m > 0.16 * big {
                    continue;
                }
                // allow missing holes: gaps are multiples of the pitch
                let fit = gaps
                    .iter()
                    .filter(|&&d| {
                        let k = (d / m).round().max(1.0);
                        (d / k - m).abs() < 0.15 * m
                    })
                    .count();
                if (fit as f32) < 0.7 * gaps.len() as f32 {
                    continue;
                }
                let across = g.iter().map(|c| c.0).sum::<f32>() / g.len() as f32;
                rails.push((across, m, g.len()));
            }
            let total: usize = rails.iter().map(|r| r.2).sum();
            if total >= 4 && best.as_ref().is_none_or(|b| total > b.0) {
                let pitch = rails.iter().map(|r| r.1).sum::<f32>() / rails.len() as f32;
                best = Some((total, vertical, rails.iter().map(|r| r.0).collect(), pitch));
            }
        }
    }
    let (_, vertical, mut pos, pitch) = best?;
    pos.sort_by(|a, b| a.total_cmp(b));
    let (across_dim, along_dim) = if vertical {
        (s.w as f32, s.h as f32)
    } else {
        (s.h as f32, s.w as f32)
    };
    if ACROSS * pitch > 1.05 * across_dim || ALONG * pitch > 1.05 * along_dim {
        return None;
    }
    let first = pos[0];
    let last = pos[pos.len() - 1];
    let centre = if pos.len() >= 2 && ((last - first) / pitch - 2.0 * RAIL_TO_CENTRE).abs() < 0.5 {
        (first + last) / 2.0
    } else if first < across_dim / 2.0 {
        first + RAIL_TO_CENTRE * pitch
    } else {
        last - RAIL_TO_CENTRE * pitch
    };
    Some(Strip {
        vertical,
        pitch,
        centre,
    })
}

/// A frame placed with the help of the sprocket holes.
struct Placed {
    /// Frame (l, t, r, b) in the straightened image.
    ext: (f32, f32, f32, f32),
    /// How many of the two edges along the strip were really seen (0, 1 or 2).
    along_found: u8,
    /// Clarity of the weaker of those edges (0..1).
    along_strength: f32,
    /// The frame found without the holes agrees with the one the holes give.
    agrees: bool,
}

/// Position of the frame along the strip: the pair of edges one frame length apart that
/// looks most like a frame edge on both ends, or a single clear edge with the other end
/// at that distance. Returns (low, high, edges seen, clarity).
fn along_search(
    s: &Gray,
    st: &Strip,
    a_lo: f32,
    a_hi: f32,
    own: (Option<f32>, Option<f32>),
) -> Option<(f32, f32, u8, f32)> {
    let (w, h) = (s.w as f32, s.h as f32);
    let dim = if st.vertical { h } else { w };
    let len = ALONG * st.pitch;
    let rect = if st.vertical {
        (a_lo, 0.0, a_hi, h)
    } else {
        (0.0, a_lo, w, a_hi)
    };
    let c = candidates(s, Some(rect));
    let peaks = if st.vertical { &c.rows } else { &c.cols };
    let lows: Vec<Side> = peaks.iter().map(as_low).collect();
    let highs: Vec<Side> = peaks.iter().map(as_high).collect();
    let inside = |lo: f32, hi: f32| lo >= -0.03 * dim && hi <= 1.03 * dim;
    // an edge that the frame search found by itself counts for more
    let bonus = |pos: f32, o: Option<f32>| match o {
        Some(v) if (pos - v).abs() <= 0.1 * st.pitch => 1.5,
        _ => 0.0,
    };
    let side_q =
        |x: &Side| (x.step / 0.04).min(1.0) - 6.0 * x.mad - if x.clear_edge() { 0.0 } else { 1.0 };

    let mut best: Option<(f32, f32, f32, u8, f32)> = None; // quality, low, high, edges, clarity
    let mut offer = |q: f32, lo: f32, hi: f32, n: u8, clarity: f32| {
        if best.is_none_or(|b| q > b.0) {
            best = Some((q, lo, hi, n, clarity));
        }
    };
    for lo in &lows {
        for hi in &highs {
            let d = hi.pos - lo.pos;
            if (d - len).abs() > 0.05 * len || !inside(lo.pos, hi.pos) {
                continue;
            }
            // both ends must be real edges, not texture inside the picture
            if !(lo.strong_enough() && lo.clear_edge() && hi.strong_enough() && hi.clear_edge()) {
                continue;
            }
            let mut q = side_q(lo) + side_q(hi) - 8.0 * (d - len).abs() / len
                + bonus(lo.pos, own.0)
                + bonus(hi.pos, own.1);
            if lo.sign != hi.sign {
                q -= 2.0;
            }
            q -= 4.0 * (lo.tone - hi.tone).abs();
            offer(q, lo.pos, hi.pos, 2, (lo.step.min(hi.step) / 0.04).min(1.0));
        }
    }
    for lo in lows.iter().filter(|x| x.strong_enough() && x.clear_edge()) {
        if inside(lo.pos, lo.pos + len) {
            offer(
                side_q(lo) - 1.5 + bonus(lo.pos, own.0),
                lo.pos,
                lo.pos + len,
                1,
                (lo.step / 0.04).min(1.0),
            );
        }
    }
    for hi in highs.iter().filter(|x| x.strong_enough() && x.clear_edge()) {
        if inside(hi.pos - len, hi.pos) {
            offer(
                side_q(hi) - 1.5 + bonus(hi.pos, own.1),
                hi.pos - len,
                hi.pos,
                1,
                (hi.step / 0.04).min(1.0),
            );
        }
    }
    best.map(|b| (b.1, b.2, b.3, b.4))
}

/// Places the frame (l, t, r, b) using the holes: across the strip the holes fix it (edges
/// the engine found there are kept when they agree, as they are more exact), along the strip
/// it is searched for with the known frame length.
fn place_with_strip(s: &Gray, st: &Strip, ext: (f32, f32, f32, f32), found: [bool; 4]) -> Placed {
    let (l, t, r, b) = ext;
    let p = st.pitch;
    let (a_lo, a_hi, f_lo, f_hi) = if st.vertical {
        (l, r, found[0], found[2])
    } else {
        (t, b, found[1], found[3])
    };
    let exp_lo = st.centre - ACROSS * p / 2.0;
    let exp_hi = st.centre + ACROSS * p / 2.0;
    let tol = 0.12 * p;
    let lo_ok = f_lo && (a_lo - exp_lo).abs() <= tol;
    let hi_ok = f_hi && (a_hi - exp_hi).abs() <= tol;
    let n_lo = if lo_ok { a_lo } else { exp_lo };
    let n_hi = if hi_ok { a_hi } else { exp_hi };

    let dim = if st.vertical { s.h as f32 } else { s.w as f32 };
    let len = ALONG * p;
    let own = if st.vertical {
        (found[1].then_some(t), found[3].then_some(b))
    } else {
        (found[0].then_some(l), found[2].then_some(r))
    };
    let (m_lo, m_hi, along_found, along_strength) = match along_search(s, st, n_lo, n_hi, own) {
        Some((lo, hi, n, clarity)) => (lo, hi, n, clarity),
        None => ((dim - len) / 2.0, (dim + len) / 2.0, 0, 0.0),
    };

    let placed = if st.vertical {
        (n_lo, m_lo, n_hi, m_hi)
    } else {
        (m_lo, n_lo, m_hi, n_hi)
    };
    let close = |x: f32, y: f32| (x - y).abs() <= 0.1 * p;
    let agrees = found.iter().all(|f| *f)
        && close(l, placed.0)
        && close(t, placed.1)
        && close(r, placed.2)
        && close(b, placed.3);

    // All four edges were really seen, across matches the holes and the length along the strip
    // is that of a frame: the engine's own edges are more exact than the holes, keep them.
    let (e_lo, e_hi) = if st.vertical { (t, b) } else { (l, r) };
    let own_len_ok = ((e_hi - e_lo) - len).abs() <= 0.06 * len;
    let own_inside = e_lo >= -0.03 * dim && e_hi <= 1.03 * dim;
    if found.iter().all(|f| *f) && lo_ok && hi_ok && own_len_ok && own_inside {
        return Placed {
            ext,
            along_found: 2,
            along_strength: 1.0,
            agrees: true,
        };
    }
    Placed {
        ext: placed,
        along_found,
        along_strength,
        agrees,
    }
}

/// Gives an axis a known size, anchoring on a found edge or centring in the image.
fn fill_axis(lo: Option<f32>, hi: Option<f32>, size: f32, n: f32) -> (Option<f32>, Option<f32>) {
    match (lo, hi) {
        (Some(a), Some(b)) => (Some(a), Some(b)),
        (Some(a), None) => (Some(a), Some(a + size)),
        (None, Some(b)) => (Some(b - size), Some(b)),
        (None, None) => (Some((n - size) / 2.0), Some((n + size) / 2.0)),
    }
}

/// Draws the detection onto the analysis image for visual debugging.
pub fn overlay(img: &DynamicImage, opts: &Options, d: &Detection) -> image::RgbImage {
    let g = to_gray(img, opts.analysis_size);
    let mut out = image::RgbImage::new(g.w as u32, g.h as u32);
    for y in 0..g.h {
        for x in 0..g.w {
            let v = (g.at(x, y) * 255.0) as u8;
            out.put_pixel(x as u32, y as u32, image::Rgb([v, v, v]));
        }
    }
    let (w, h) = (g.w as f32, g.h as f32);
    let (cx, cy) = (d.cx * w, d.cy * h);
    let (hw, hh) = (d.w * w / 2.0, d.h * h / 2.0);
    let (s, c) = d.angle.to_radians().sin_cos();
    let pt = |ux: f32, uy: f32| (cx + c * ux - s * uy, cy + s * ux + c * uy);
    let corners = [pt(-hw, -hh), pt(hw, -hh), pt(hw, hh), pt(-hw, hh)];
    let col = if d.confidence >= 0.5 {
        image::Rgb([0, 255, 0])
    } else {
        image::Rgb([255, 80, 0])
    };
    for i in 0..4 {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        let steps = ((b.0 - a.0).hypot(b.1 - a.1)).ceil() as usize + 1;
        for k in 0..=steps {
            let t = k as f32 / steps as f32;
            let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            for off in 0..2 {
                let (xi, yi) = (x as i32 + off, y as i32);
                if xi >= 0 && yi >= 0 && (xi as u32) < out.width() && (yi as u32) < out.height() {
                    out.put_pixel(xi as u32, yi as u32, col);
                }
            }
        }
    }
    out
}
