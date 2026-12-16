//! Eyes: one window's picture, scaled down for a model, with the refs from
//! the last read drawn on it (set-of-marks), so a vision model can match what
//! it sees to refs without giving coordinates.

use std::io::Cursor;

use base64::Engine;
use image::{DynamicImage, Rgba, RgbaImage, imageops::FilterType};
use imageproc::drawing::{draw_filled_rect_mut, draw_hollow_rect_mut};
use imageproc::rect::Rect;

use super::outline::Entry;

/// The long edge of a screenshot sent to a model, in pixels.
pub const MAX_EDGE: u32 = 1280;
/// A screenshot is sent as JPEG at this quality: a fifth of a PNG's size,
/// and models read it just as well.
const QUALITY: u8 = 85;
/// Marks are drawn on elements no smaller than this, in screen points.
const MIN_MARK: f64 = 8.0;
/// At most this many marks, so a busy window stays readable.
const MAX_MARKS: usize = 80;

/// One window's picture as the desktop took it.
#[derive(Debug, Clone)]
pub struct Shot {
    /// PNG or JPEG bytes, at the screen's pixel density.
    pub bytes: Vec<u8>,
    /// The window's frame on screen, in points: x, y, width, height.
    pub frame: (f64, f64, f64, f64),
}

/// A screenshot ready for the model and the trace.
#[derive(Debug, Clone)]
pub struct Picture {
    /// Base64 JPEG.
    pub base64: String,
    pub width: u32,
    pub height: u32,
    /// How many refs were drawn.
    pub marks: usize,
}

/// Scales the shot so its long edge is at most `max_edge`, draws `marks`
/// (refs with frames on screen) and encodes it.
pub fn prepare(shot: &Shot, max_edge: u32, marks: &[Entry]) -> Result<Picture, String> {
    let img = image::load_from_memory(&shot.bytes)
        .map_err(|e| format!("couldn't read the screenshot: {e}"))?;
    let img = shrink(img, max_edge);
    let mut rgba = img.to_rgba8();
    let drawn = draw_marks(&mut rgba, shot.frame, marks);
    let mut out = Vec::new();
    DynamicImage::ImageRgba8(rgba.clone())
        .to_rgb8()
        .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
            &mut Cursor::new(&mut out),
            QUALITY,
        ))
        .map_err(|e| format!("couldn't encode the screenshot: {e}"))?;
    Ok(Picture {
        base64: base64::engine::general_purpose::STANDARD.encode(&out),
        width: rgba.width(),
        height: rgba.height(),
        marks: drawn,
    })
}

fn shrink(img: DynamicImage, max_edge: u32) -> DynamicImage {
    let long = img.width().max(img.height());
    if long <= max_edge || max_edge == 0 {
        return img;
    }
    let scale = max_edge as f64 / long as f64;
    let w = ((img.width() as f64 * scale).round() as u32).max(1);
    let h = ((img.height() as f64 * scale).round() as u32).max(1);
    img.resize_exact(w, h, FilterType::Triangle)
}

/// Where a point on screen lands in the picture.
pub fn to_pixels(frame: (f64, f64, f64, f64), size: (u32, u32), at: (f64, f64)) -> (f64, f64) {
    let (fx, fy, fw, fh) = frame;
    let sx = size.0 as f64 / fw.max(1.0);
    let sy = size.1 as f64 / fh.max(1.0);
    ((at.0 - fx) * sx, (at.1 - fy) * sy)
}

const MARK: Rgba<u8> = Rgba([230, 40, 120, 255]);
const LABEL_TEXT: Rgba<u8> = Rgba([255, 255, 255, 255]);

/// Draws a box around each ref's element and its tag ("e12") at the top
/// left corner. Returns how many were drawn.
fn draw_marks(img: &mut RgbaImage, frame: (f64, f64, f64, f64), marks: &[Entry]) -> usize {
    let size = (img.width(), img.height());
    let (fx, fy, fw, fh) = frame;
    let mut drawn = 0;
    for e in marks {
        if drawn >= MAX_MARKS {
            break;
        }
        let Some((x, y, w, h)) = e.frame else {
            continue;
        };
        if w < MIN_MARK || h < MIN_MARK {
            continue;
        }
        // Only what lies inside the window.
        if x + w <= fx || y + h <= fy || x >= fx + fw || y >= fy + fh {
            continue;
        }
        let (px, py) = to_pixels(frame, size, (x, y));
        let (qx, qy) = to_pixels(frame, size, (x + w, y + h));
        let (px, py) = (px.max(0.0) as i32, py.max(0.0) as i32);
        let bw = ((qx as i32).min(size.0 as i32) - px).max(2) as u32;
        let bh = ((qy as i32).min(size.1 as i32) - py).max(2) as u32;
        draw_hollow_rect_mut(img, Rect::at(px, py).of_size(bw, bh), MARK);
        label(img, px, py, &e.tag());
        drawn += 1;
    }
    drawn
}

/// Pixel scale of the label font.
const SCALE: u32 = 2;

/// Writes `text` (e and digits) in white on a filled tag at x, y.
fn label(img: &mut RgbaImage, x: i32, y: i32, text: &str) {
    let glyph_w = 3 * SCALE;
    let w = text.len() as u32 * (glyph_w + SCALE) + SCALE;
    let h = 5 * SCALE + 2 * SCALE;
    let x = x.clamp(0, (img.width() as i32 - w as i32).max(0));
    let y = y.clamp(0, (img.height() as i32 - h as i32).max(0));
    draw_filled_rect_mut(img, Rect::at(x, y).of_size(w, h), MARK);
    let mut cx = x + SCALE as i32;
    for c in text.chars() {
        if let Some(rows) = glyph(c) {
            for (r, bits) in rows.iter().enumerate() {
                for col in 0..3 {
                    if bits & (0b100 >> col) != 0 {
                        let px = cx + (col * SCALE) as i32;
                        let py = y + SCALE as i32 + (r as u32 * SCALE) as i32;
                        draw_filled_rect_mut(
                            img,
                            Rect::at(px, py).of_size(SCALE, SCALE),
                            LABEL_TEXT,
                        );
                    }
                }
            }
        }
        cx += (glyph_w + SCALE) as i32;
    }
}

/// A 3×5 font: enough for refs.
fn glyph(c: char) -> Option<[u8; 5]> {
    Some(match c {
        'e' => [0b000, 0b111, 0b111, 0b100, 0b111],
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b010, 0b010, 0b010],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        _ => return None,
    })
}

/// Draws a target ring at `at` (pixels) on a base64 JPEG, for the trace.
pub fn mark_point(b64: &str, at: (f64, f64)) -> Result<String, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| e.to_string())?;
    let mut img = image::load_from_memory(&bytes)
        .map_err(|e| e.to_string())?
        .to_rgba8();
    let (x, y) = (at.0.round() as i32, at.1.round() as i32);
    for r in [14, 15, 16] {
        imageproc::drawing::draw_hollow_circle_mut(&mut img, (x, y), r, MARK);
    }
    draw_filled_rect_mut(&mut img, Rect::at(x - 2, y - 2).of_size(5, 5), MARK);
    let mut out = Vec::new();
    DynamicImage::ImageRgba8(img)
        .to_rgb8()
        .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
            &mut Cursor::new(&mut out),
            QUALITY,
        ))
        .map_err(|e| e.to_string())?;
    Ok(base64::engine::general_purpose::STANDARD.encode(&out))
}

#[cfg(test)]
/// A plain picture of a window for tests and the fake desktop: grey, with a
/// white box for each element that has a frame.
pub fn sketch(
    frame: (f64, f64, f64, f64),
    boxes: &[(f64, f64, f64, f64)],
    density: f64,
) -> Vec<u8> {
    let (_, _, fw, fh) = frame;
    let size = ((fw * density) as u32, (fh * density) as u32);
    let mut img = RgbaImage::from_pixel(size.0.max(1), size.1.max(1), Rgba([200, 200, 205, 255]));
    for &(x, y, w, h) in boxes {
        let (px, py) = to_pixels(frame, size, (x, y));
        let (qx, qy) = to_pixels(frame, size, (x + w, y + h));
        if qx > px && qy > py {
            draw_filled_rect_mut(
                &mut img,
                Rect::at(px as i32, py as i32).of_size((qx - px) as u32, (qy - py) as u32),
                Rgba([250, 250, 250, 255]),
            );
        }
    }
    let mut out = Vec::new();
    DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
        .expect("png");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: u32, frame: (f64, f64, f64, f64)) -> Entry {
        Entry {
            id,
            path: vec![0, id as usize],
            role: "AXButton".into(),
            name: format!("b{id}"),
            line: String::new(),
            pressable: true,
            frame: Some(frame),
        }
    }

    #[test]
    fn shrinks_retina_shots_and_draws_marks_inside_the_window() {
        let frame = (100.0, 100.0, 1000.0, 500.0);
        let bytes = sketch(frame, &[(120.0, 120.0, 60.0, 30.0)], 2.0);
        let marks = [
            entry(3, (120.0, 120.0, 60.0, 30.0)),
            // Outside the window, and too small: both skipped.
            entry(4, (5000.0, 120.0, 60.0, 30.0)),
            entry(5, (130.0, 130.0, 4.0, 4.0)),
        ];
        let pic = prepare(&Shot { bytes, frame }, MAX_EDGE, &marks).unwrap();
        assert_eq!((pic.width, pic.height), (1280, 640));
        assert_eq!(pic.marks, 1);
        let jpeg = base64::engine::general_purpose::STANDARD
            .decode(&pic.base64)
            .unwrap();
        assert_eq!(crate::vision::sniff_mime(&jpeg), Some("image/jpeg"));
        let img = image::load_from_memory(&jpeg).unwrap().to_rgb8();
        // The label sits at the element's top left: (20, 20) points → (25.6, 25.6) px.
        let p = img.get_pixel(27, 27);
        assert!(p[0] > 180 && p[1] < 120, "{p:?}");
    }

    #[test]
    fn small_shots_keep_their_size() {
        let frame = (0.0, 0.0, 300.0, 200.0);
        let pic = prepare(
            &Shot {
                bytes: sketch(frame, &[], 1.0),
                frame,
            },
            MAX_EDGE,
            &[],
        )
        .unwrap();
        assert_eq!((pic.width, pic.height, pic.marks), (300, 200, 0));
    }

    #[test]
    fn maps_screen_points_to_pixels() {
        assert_eq!(
            to_pixels((100.0, 50.0, 200.0, 100.0), (400, 200), (150.0, 100.0)),
            (100.0, 100.0)
        );
    }

    #[test]
    fn every_ref_character_has_a_glyph() {
        assert!("e0123456789".chars().all(|c| glyph(c).is_some()));
    }
}
