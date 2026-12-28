//! Scans of prints: a picture with nothing but white around it.
use autocrop::{detect, Detection, Mode, Options};
use image::{DynamicImage, Rgb, RgbImage};

fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374761393) ^ (y as u32).wrapping_mul(668265263);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) & 0xff) as f32 / 255.0
}

/// `fw` x `fh` picture centred at (cx, cy) and tilted by `deg` on a white lid, optionally with a
/// cream paper border of `paper` pixels around it.
#[allow(clippy::too_many_arguments)]
fn scan(w: u32, h: u32, cx: f32, cy: f32, fw: f32, fh: f32, deg: f32, paper: f32) -> DynamicImage {
    let (s, c) = deg.to_radians().sin_cos();
    let mut img = RgbImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let (u, v) = (c * dx + s * dy, -s * dx + c * dy);
            let (ox, oy) = (u.abs() - fw / 2.0, v.abs() - fh / 2.0);
            let n = hash(x as i32, y as i32);
            let px = if ox <= 0.0 && oy <= 0.0 {
                let t = 0.42
                    + 0.28 * (u * 0.021).sin() * (v * 0.017).cos()
                    + 0.12 * (u * 0.11).sin()
                    + 0.10 * n;
                [t, t * 0.92, t * 0.8]
            } else if ox <= paper && oy <= paper {
                [0.90 + 0.01 * n, 0.87 + 0.01 * n, 0.79 + 0.01 * n]
            } else {
                [0.96 + 0.01 * n; 3]
            };
            img.put_pixel(
                x,
                y,
                Rgb(px.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)),
            );
        }
    }
    DynamicImage::ImageRgb8(img)
}

fn print_mode() -> Options {
    Options {
        mode: Mode::Print,
        ..Options::default()
    }
}

/// Left, top, right, bottom in pixels of a hardly tilted result.
fn sides(d: &Detection, w: f32, h: f32) -> [f32; 4] {
    [
        (d.cx - d.w / 2.0) * w,
        (d.cy - d.h / 2.0) * h,
        (d.cx + d.w / 2.0) * w,
        (d.cy + d.h / 2.0) * h,
    ]
}

/// The result may cut a few pixels into the picture but must not leave white.
fn inside(got: [f32; 4], want: [f32; 4], most: f32) {
    for i in 0..4 {
        let cut = if i < 2 {
            got[i] - want[i]
        } else {
            want[i] - got[i]
        };
        assert!(
            (-1.0..=most).contains(&cut),
            "side {i}: got {got:?}, want {want:?}"
        );
    }
}

#[test]
fn straight_print() {
    let d = detect(
        &scan(1200, 900, 610.0, 440.0, 1000.0, 700.0, 0.0, 0.0),
        &print_mode(),
    );
    assert_eq!(d.kind, Mode::Print);
    assert!(!d.clean && d.confidence > 0.8, "{d:?}");
    // exactly none: with the smallest tilt Lightroom has to resample the whole picture
    assert_eq!(d.angle, 0.0);
    inside(sides(&d, 1200.0, 900.0), [110.0, 90.0, 1110.0, 790.0], 12.0);
}

#[test]
fn any_shape_and_tilt() {
    for (fw, fh, deg) in [
        (700.0, 700.0, 3.0),
        (400.0, 760.0, -6.5),
        (980.0, 420.0, 1.2),
    ] {
        let d = detect(
            &scan(1300, 1000, 640.0, 510.0, fw, fh, deg, 0.0),
            &print_mode(),
        );
        assert!((d.angle - deg).abs() < 0.1, "tilt {} for {deg}", d.angle);
        assert!((d.w * 1300.0 - fw).abs() < 20.0 && (d.h * 1000.0 - fh).abs() < 20.0);
        assert!(d.confidence > 0.8);
    }
}

#[test]
fn white_on_one_side_only() {
    // The scan is cropped into the picture on three sides; white shows on the right.
    let d = detect(
        &scan(1200, 900, 540.0, 450.0, 1200.0, 1000.0, 0.0, 0.0),
        &print_mode(),
    );
    assert_eq!(d.found, [false, false, true, false]);
    let s = sides(&d, 1200.0, 900.0);
    assert!(s[0] < 0.5 && s[1] < 0.5 && s[3] > 899.5, "{s:?}");
    assert!((1125.0..=1141.0).contains(&s[2]), "{s:?}");
}

#[test]
fn thin_wedges_of_a_tilted_print() {
    // Cropped to the bounding box of a print that lay 1 degree off.
    let d = detect(
        &scan(1200, 900, 600.0, 450.0, 1184.5, 879.2, 1.0, 0.0),
        &print_mode(),
    );
    assert!(!d.clean);
    assert!((d.angle - 1.0).abs() < 0.1, "{}", d.angle);
}

#[test]
fn no_white_means_no_crop() {
    let d = detect(
        &scan(1200, 900, 600.0, 450.0, 1400.0, 1100.0, 0.0, 0.0),
        &print_mode(),
    );
    assert!(d.clean);
    assert_eq!((d.w, d.h, d.angle), (1.0, 1.0, 0.0));
}

#[test]
fn paper_border_is_removed_or_kept() {
    let img = scan(1200, 900, 600.0, 450.0, 900.0, 620.0, 0.0, 40.0);
    let removed = detect(&img, &print_mode());
    inside(
        sides(&removed, 1200.0, 900.0),
        [150.0, 140.0, 1050.0, 760.0],
        12.0,
    );
    let kept = detect(
        &img,
        &Options {
            paper_border: false,
            ..print_mode()
        },
    );
    inside(
        sides(&kept, 1200.0, 900.0),
        [110.0, 100.0, 1090.0, 800.0],
        12.0,
    );
}

#[test]
fn film_is_the_default_and_stays_film() {
    let d = detect(
        &scan(1200, 900, 610.0, 440.0, 1000.0, 700.0, 0.0, 0.0),
        &Options::default(),
    );
    assert_eq!(d.kind, Mode::Film);
}

/// What real scans of prints have and `scan` does not: white that is darker on one side, a soft
/// shadow, blur, and edges that are not quite straight. The picture reaches 100 pixels from the
/// left, 90 from the top, 80 from the right and 70 from the bottom; its edges are wavy by `wave`.
fn real_scan(w: u32, h: u32, white: [f32; 4], wave: f32, sky: bool) -> DynamicImage {
    framed_scan(w, h, white, wave, sky, 0.0, 0.0)
}

/// The same with a frame printed on the picture along all edges: `frame` pixels wide, in one tone.
fn framed_scan(
    w: u32,
    h: u32,
    white: [f32; 4],
    wave: f32,
    sky: bool,
    frame: f32,
    tone: f32,
) -> DynamicImage {
    let (wf, hf) = (w as f32, h as f32);
    let mut img = RgbImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let bend = |t: f32| wave * (t * 0.0031).sin();
            // distance inside each edge: left, top, right, bottom
            let d = [
                px - 100.0 - bend(py),
                py - 90.0 - bend(px + 500.0),
                wf - 80.0 - px - bend(py + 900.0),
                hf - 70.0 - py - bend(px + 1300.0),
            ];
            let near = (0..4).min_by(|&a, &b| d[a].total_cmp(&d[b])).unwrap();
            let inside = d[near];
            let n = 0.006 * hash(x as i32, y as i32);
            let t = if inside < frame {
                [tone, tone, tone * 0.98]
            } else if sky && py < 0.45 * hf {
                // pale sky, as light as the shadow in the white
                [0.86, 0.80, 0.72]
            } else {
                let t = 0.40 + 0.25 * (px * 0.013).sin() * (py * 0.011).cos();
                [t, t * 0.92, t * 0.8]
            };
            let shade = 1.0 - 0.10 * (inside.min(0.0) / 14.0).exp();
            let lid = white[near] * shade;
            let mix = 0.5 + 0.5 * (inside / 3.5).clamp(-3.0, 3.0).tanh();
            let c: [f32; 3] = std::array::from_fn(|k| t[k] * mix + lid * (1.0 - mix) + n);
            img.put_pixel(
                x,
                y,
                Rgb(c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)),
            );
        }
    }
    DynamicImage::ImageRgb8(img)
}

/// Samples 617 and 632: the white along one side is clearly darker than elsewhere in the scan.
/// Such a side used to be taken for picture that reaches the border.
#[test]
fn darker_white_on_one_side() {
    for side in 0..4 {
        let mut white = [0.95; 4];
        white[side] = 0.80;
        let img = real_scan(2400, 1700, white, 0.0, false);
        let d = detect(&img, &print_mode());
        assert_eq!(d.found, [true; 4], "side {side} is darker");
        assert!(d.confidence > 0.7, "side {side}: {}", d.confidence);
        inside(
            sides(&d, 2400.0, 1700.0),
            [100.0, 90.0, 2320.0, 1630.0],
            22.0,
        );
    }
}

/// Samples 598, 602 and 614: blurred, wavy edges with a soft shadow next to a pale sky. Nothing
/// of the edge may be left, and the photo needs no tag.
#[test]
fn no_sliver_at_a_soft_wavy_edge() {
    let img = real_scan(4200, 2900, [0.93, 0.92, 0.94, 0.95], 4.0, true);
    let d = detect(&img, &print_mode());
    assert!(d.confidence > 0.7, "{}", d.confidence);
    let got = sides(&d, 4200.0, 2900.0);
    // from the innermost point of each edge to where blur and shadow are over and not much more
    let want = [104.0, 94.0, 4116.0, 2826.0];
    for i in 0..4 {
        let cut = if i < 2 {
            got[i] - want[i]
        } else {
            want[i] - got[i]
        };
        assert!(
            (1.0..=14.0).contains(&cut),
            "side {i}: {cut} px, got {got:?}"
        );
    }
}

/// A printed frame, or a door frame at the edge of the photo, runs along the side as evenly as the
/// shadow of the print does. It belongs to the picture and must not be cut off as a shadow.
#[test]
fn printed_frame_is_not_a_shadow() {
    for (frame, tone, most) in [
        (45.0, 0.12, 16.0),
        (45.0, 0.45, 16.0),
        // light enough for a paper border, which is to be kept here
        (60.0, 0.76, 16.0),
        // a line hardly wider than the blur may go, but no more than that
        (10.0, 0.10, 30.0),
    ] {
        let img = framed_scan(
            4200,
            2900,
            [0.93, 0.92, 0.94, 0.95],
            2.0,
            false,
            frame,
            tone,
        );
        let d = detect(
            &img,
            &Options {
                paper_border: false,
                ..print_mode()
            },
        );
        assert!(d.confidence > 0.7, "{frame} {tone}: {}", d.confidence);
        let got = sides(&d, 4200.0, 2900.0);
        let want = [102.0, 92.0, 4118.0, 2828.0];
        for i in 0..4 {
            let cut = if i < 2 {
                got[i] - want[i]
            } else {
                want[i] - got[i]
            };
            assert!(
                (1.0..=most).contains(&cut),
                "frame {frame} {tone}, side {i}: {cut} px, got {got:?}"
            );
        }
    }
}

/// White that cannot be cut off with a straight line: the photo has to get the tag.
#[test]
fn white_that_stays_is_reported() {
    let mut img = real_scan(2400, 1700, [0.95; 4], 0.0, false).to_rgb8();
    // the upper third of the left edge lies 60 pixels further in
    for y in 0..600 {
        for x in 0..160 {
            img.put_pixel(x, y, Rgb([242, 242, 242]));
        }
    }
    let mut report = String::new();
    let d = autocrop::detect_with_report(
        &DynamicImage::ImageRgb8(img),
        &print_mode(),
        Some(&mut report),
    );
    assert!(d.confidence < 0.5, "{}\n{report}", d.confidence);
    assert!(report.contains("CHECK left"), "{report}");
}
