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
    assert!(d.angle.abs() < 0.05);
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
