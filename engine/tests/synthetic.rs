use autocrop::{detect, Options};
use image::{DynamicImage, GrayImage, Luma};

fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374761393) ^ (y as u32).wrapping_mul(668265263);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) & 0xff) as f32 / 255.0
}

/// Frame of `fw` x `fh` centred at (cx, cy), tilted by `deg` (clockwise), on a
/// uniform holder. `invert` swaps holder/frame brightness polarity.
#[allow(clippy::too_many_arguments)]
fn scene(
    w: u32,
    h: u32,
    cx: f32,
    cy: f32,
    fw: f32,
    fh: f32,
    deg: f32,
    invert: bool,
) -> DynamicImage {
    let (s, c) = deg.to_radians().sin_cos();
    let mut img = GrayImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            // into the frame's own axes
            let u = c * dx + s * dy;
            let v = -s * dx + c * dy;
            let inside = u.abs() <= fw / 2.0 && v.abs() <= fh / 2.0;
            let content = 0.45
                + 0.25 * (x as f32 * 0.05).sin() * (y as f32 * 0.03).cos()
                + 0.15 * hash(x as i32, y as i32);
            let holder = 0.06 + 0.02 * hash(y as i32, x as i32);
            let val = if inside { content } else { holder };
            let val = if invert { 1.0 - val } else { val };
            img.put_pixel(x, y, Luma([(val.clamp(0.0, 1.0) * 255.0) as u8]));
        }
    }
    DynamicImage::ImageLuma8(img)
}

fn close(a: f32, b: f32, tol: f32, what: &str) {
    assert!(
        (a - b).abs() <= tol,
        "{what}: got {a}, want {b} (tol {tol})"
    );
}

#[test]
fn straight_frame() {
    let d = detect(
        &scene(800, 600, 400.0, 300.0, 600.0, 400.0, 0.0, false),
        &Options::default(),
    );
    close(d.cx, 0.5, 0.01, "cx");
    close(d.cy, 0.5, 0.01, "cy");
    close(d.w, 0.75, 0.02, "w");
    close(d.h, 400.0 / 600.0, 0.02, "h");
    assert!(d.angle.abs() < 0.3, "angle {}", d.angle);
    assert_eq!(d.found, [true; 4]);
    assert!(d.confidence > 0.5);
}

#[test]
fn tilted_off_centre_frame() {
    let d = detect(
        &scene(800, 600, 360.0, 310.0, 560.0, 380.0, 1.7, false),
        &Options::default(),
    );
    close(d.cx, 360.0 / 800.0, 0.012, "cx");
    close(d.cy, 310.0 / 600.0, 0.012, "cy");
    close(d.w, 560.0 / 800.0, 0.025, "w");
    close(d.h, 380.0 / 600.0, 0.025, "h");
    close(d.angle, 1.7, 0.3, "angle");
}

#[test]
fn negative_tilt_and_inverted_polarity() {
    let d = detect(
        &scene(800, 600, 420.0, 290.0, 540.0, 390.0, -2.4, true),
        &Options::default(),
    );
    close(d.cx, 420.0 / 800.0, 0.012, "cx");
    close(d.cy, 290.0 / 600.0, 0.012, "cy");
    close(d.angle, -2.4, 0.3, "angle");
}

#[test]
fn images_are_independent() {
    // The result for an image must not depend on what was processed before it.
    let a = scene(800, 600, 400.0, 300.0, 600.0, 400.0, 0.0, false);
    let b = scene(800, 600, 350.0, 280.0, 500.0, 420.0, 1.0, false);
    let alone = detect(&b, &Options::default());
    let _ = detect(&a, &Options::default());
    assert_eq!(alone, detect(&b, &Options::default()));
}

#[test]
fn missing_left_edge_without_aspect_falls_back_to_border() {
    // Frame runs off the left side of the image: no left edge exists.
    let d = detect(
        &scene(800, 600, 250.0, 300.0, 700.0, 400.0, 0.0, false),
        &Options::default(),
    );
    assert!(!d.found[0] && d.found[2]);
    assert!(d.confidence <= 0.3);
    close(d.cx - d.w / 2.0, 0.0, 0.01, "left edge at border");
}

#[test]
fn missing_left_edge_with_aspect_is_inferred() {
    let opts = Options {
        aspect: Some(1.5),
        ..Options::default()
    };
    let d = detect(
        &scene(800, 600, 250.0, 300.0, 700.0, 400.0, 0.0, false),
        &opts,
    );
    assert!(!d.found[0]);
    // width follows from height 400 * 1.5 = 600, anchored on the right edge at x = 600
    close(d.w * 800.0, 600.0, 15.0, "w");
    close((d.cx + d.w / 2.0) * 800.0, 600.0, 8.0, "right edge");
}

#[test]
fn margin_expands_and_trims() {
    let img = scene(800, 600, 400.0, 300.0, 600.0, 400.0, 0.0, false);
    let base = detect(&img, &Options::default());
    let grown = detect(
        &img,
        &Options {
            margin: 0.02,
            ..Options::default()
        },
    );
    let trimmed = detect(
        &img,
        &Options {
            margin: -0.02,
            ..Options::default()
        },
    );
    close(grown.w / base.w, 1.04, 0.005, "grown");
    close(trimmed.w / base.w, 0.96, 0.005, "trimmed");
}

/// A 35 mm strip: rim, two rows of dark holes (pitch 60 px) and a picture whose left edge
/// is invisible because it has the tone of the rim. The holes must place the frame.
fn strip_scene(rim: f32) -> DynamicImage {
    let (w, h) = (800u32, 800u32);
    let mut img = GrayImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let (xf, yf) = (x as f32, y as f32);
            let mut v = 0.93; // scanner background
            if (190.0..610.0).contains(&xf) {
                v = rim; // film rim
                         // holes
                for cx in [227.0f32, 574.0] {
                    let k = ((yf - 60.0) / 60.0).round();
                    if (0.0..=11.0).contains(&k) {
                        let cy = 60.0 + 60.0 * k;
                        if (xf - cx).abs() <= 15.0 && (yf - cy).abs() <= 18.0 {
                            v = 0.0;
                        }
                    }
                }
                // picture; its leftmost 20 px have the tone of the rim
                if (268.0..552.0).contains(&xf) && (150.0..603.0).contains(&yf) {
                    v = 0.45
                        + 0.25 * (xf * 0.05).sin() * (yf * 0.03).cos()
                        + 0.15 * hash(x as i32, y as i32);
                }
            }
            img.put_pixel(x, y, Luma([(v.clamp(0.0, 1.0) * 255.0) as u8]));
        }
    }
    DynamicImage::ImageLuma8(img)
}

#[test]
fn sprocket_holes_place_a_frame_with_an_invisible_edge() {
    let d = detect(&strip_scene(0.12), &Options::default());
    assert!(d.sprockets, "holes not found");
    let (l, r) = ((d.cx - d.w / 2.0) * 800.0, (d.cx + d.w / 2.0) * 800.0);
    close(l, 248.0, 12.0, "left from the holes");
    close(r, 552.0, 8.0, "right");
    // the length along the strip follows from the hole pitch (7.55 x 60 px)
    close(d.h * 800.0, 453.0, 12.0, "length along the strip");
}

#[test]
fn sprockets_can_be_switched_off() {
    let d = detect(
        &strip_scene(0.12),
        &Options {
            use_sprockets: false,
            ..Options::default()
        },
    );
    assert!(!d.sprockets);
}

#[test]
fn sprocket_holes_are_found_inside_a_very_dark_rim() {
    // The rim is almost as dark as the holes, so the holes touch it at a loose threshold.
    let d = detect(&strip_scene(0.03), &Options::default());
    assert!(d.sprockets, "holes not found in a dark rim");
}

#[test]
fn a_frame_is_never_a_sliver() {
    // Whatever is found, the frame of a 3:2 scan has a plausible size.
    for rim in [0.03, 0.12, 0.4] {
        let d = detect(&strip_scene(rim), &Options::default());
        assert!(
            d.w > 0.3 && d.h > 0.3,
            "implausibly small frame {} x {}",
            d.w,
            d.h
        );
    }
}
