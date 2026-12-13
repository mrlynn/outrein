//! `transform_image`: plain image edits that need no model. Resize, crop,
//! rotate, flip, convert between formats, and annotate with boxes, arrows
//! and labels. Any model that can call a tool can use it, so even a small
//! text-only model can prepare a screenshot or shrink a generated image.
//!
//! The work happens in-process with the `image` crate, so it behaves the same
//! on every Mac and in tests. The source is never changed: the result is a new
//! file, saved where image_generate saves (`images/` in the workspace).

use std::io::Cursor;

use ab_glyph::{FontVec, PxScale};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use image::{DynamicImage, ImageFormat, Rgba};
use serde_json::{Value, json};

use crate::imagegen::{self, Env, Outcome, num_arg, str_arg};

pub const TRANSFORM_TOOL: &str = "transform_image";
/// On by default; Settings → Images can turn it off to save a small model's context.
pub const SETTING_ENABLED: &str = "transform_image_enabled";

pub fn enabled(conn: &rusqlite::Connection) -> crate::error::AppResult<bool> {
    Ok(crate::db::get_setting(conn, SETTING_ENABLED)?.as_deref() != Some("false"))
}

pub fn set_enabled(conn: &rusqlite::Connection, on: bool) -> crate::error::AppResult<()> {
    crate::db::set_setting(conn, SETTING_ENABLED, if on { "true" } else { "false" })
}
const MAX_SIDE: u32 = 8192;

/// Fonts tried in order for labels. The first that loads wins.
const FONT_PATHS: &[&str] = &[
    "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
    "/System/Library/Fonts/Supplemental/Arial.ttf",
    "/Library/Fonts/Arial Unicode.ttf",
    "/System/Library/Fonts/Helvetica.ttc",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
];

pub fn tool_def() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": TRANSFORM_TOOL,
            "description": "Edit an image without a model: resize, crop, rotate, flip, convert format, or annotate with boxes, arrows and labels. Steps run in order and the result is saved as a new file and shown to the user. With no path it uses the latest image in this chat. Coordinates are pixels from the top left.",
            "parameters": {
                "type": "object",
                "required": ["steps"],
                "properties": {
                    "path": { "type": "string", "description": "An image file in the workspace. Optional." },
                    "steps": {
                        "type": "array",
                        "description": "Edits to apply in order",
                        "items": {
                            "type": "object",
                            "required": ["op"],
                            "properties": {
                                "op": {
                                    "type": "string",
                                    "enum": ["resize", "crop", "rotate", "flip", "box", "arrow", "label"]
                                },
                                "width": { "type": "integer", "description": "resize, crop, box" },
                                "height": { "type": "integer", "description": "resize, crop, box" },
                                "x": { "type": "integer", "description": "crop, box, label; arrow start" },
                                "y": { "type": "integer", "description": "crop, box, label; arrow start" },
                                "to_x": { "type": "integer", "description": "arrow end" },
                                "to_y": { "type": "integer", "description": "arrow end" },
                                "degrees": { "type": "integer", "enum": [90, 180, 270], "description": "rotate, clockwise" },
                                "direction": { "type": "string", "enum": ["horizontal", "vertical"], "description": "flip" },
                                "text": { "type": "string", "description": "label" },
                                "color": { "type": "string", "description": "box, arrow, label: a name such as red or a hex such as #ff3b30. Default red." },
                                "size": { "type": "integer", "description": "label text height or line thickness, in pixels" }
                            }
                        }
                    },
                    "format": { "type": "string", "enum": ["png", "jpeg", "webp"], "description": "Output format. Default: the source's." },
                    "quality": { "type": "integer", "description": "JPEG quality, 1 to 100. Default 85." },
                    "file": { "type": "string", "description": "File name to save as. Optional." }
                }
            }
        }
    })
}

pub fn parse_color(text: Option<&str>) -> Result<Rgba<u8>, String> {
    let text = text.unwrap_or("red").trim().to_lowercase();
    let named = match text.as_str() {
        "red" => Some([255, 59, 48]),
        "orange" => Some([255, 149, 0]),
        "yellow" => Some([255, 204, 0]),
        "green" => Some([52, 199, 89]),
        "blue" => Some([0, 122, 255]),
        "purple" => Some([175, 82, 222]),
        "pink" => Some([255, 45, 85]),
        "white" => Some([255, 255, 255]),
        "black" => Some([0, 0, 0]),
        "gray" | "grey" => Some([142, 142, 147]),
        _ => None,
    };
    if let Some([r, g, b]) = named {
        return Ok(Rgba([r, g, b, 255]));
    }
    let hex = text.trim_start_matches('#');
    let full = match hex.len() {
        3 => hex.chars().flat_map(|c| [c, c]).collect::<String>(),
        6 => hex.to_string(),
        _ => {
            return Err(format!(
                "`{text}` is not a color: use a name such as red or a hex such as #ff3b30"
            ));
        }
    };
    let byte = |i: usize| u8::from_str_radix(&full[i..i + 2], 16);
    match (byte(0), byte(2), byte(4)) {
        (Ok(r), Ok(g), Ok(b)) => Ok(Rgba([r, g, b, 255])),
        _ => Err(format!("`{text}` is not a color")),
    }
}

fn load_font() -> Option<FontVec> {
    FONT_PATHS.iter().find_map(|path| {
        let bytes = std::fs::read(path).ok()?;
        FontVec::try_from_vec_and_index(bytes, 0).ok()
    })
}

fn int(step: &Value, key: &str) -> Option<i64> {
    num_arg(step, key).map(|n| n.round() as i64)
}

fn need(step: &Value, key: &str, op: &str) -> Result<i64, String> {
    int(step, key).ok_or_else(|| format!("`{op}` needs `{key}`"))
}

fn thick_line(
    img: &mut image::RgbaImage,
    from: (f32, f32),
    to: (f32, f32),
    color: Rgba<u8>,
    width: u32,
) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let len = (dx * dx + dy * dy).sqrt().max(1.0);
    let (nx, ny) = (-dy / len, dx / len);
    let half = width as f32 / 2.0;
    let mut offset = -half;
    while offset <= half {
        imageproc::drawing::draw_line_segment_mut(
            img,
            (from.0 + nx * offset, from.1 + ny * offset),
            (to.0 + nx * offset, to.1 + ny * offset),
            color,
        );
        offset += 0.5;
    }
}

/// Applies one step. Returns a short description for the result text.
fn apply(
    img: DynamicImage,
    step: &Value,
    font: &mut Option<Option<FontVec>>,
) -> Result<(DynamicImage, String), String> {
    let op = str_arg(step, "op").unwrap_or_default();
    let (w, h) = (img.width(), img.height());
    match op {
        "resize" => {
            let tw = int(step, "width").filter(|n| *n > 0).map(|n| n as u32);
            let th = int(step, "height").filter(|n| *n > 0).map(|n| n as u32);
            let (nw, nh) = match (tw, th) {
                (Some(a), Some(b)) => (a, b),
                (Some(a), None) => (
                    a,
                    ((h as f64) * a as f64 / w as f64).round().max(1.0) as u32,
                ),
                (None, Some(b)) => (
                    ((w as f64) * b as f64 / h as f64).round().max(1.0) as u32,
                    b,
                ),
                (None, None) => return Err("`resize` needs `width`, `height` or both".into()),
            };
            if nw > MAX_SIDE || nh > MAX_SIDE {
                return Err(format!(
                    "{nw}×{nh} is larger than {MAX_SIDE} pixels on a side"
                ));
            }
            let out = img.resize_exact(nw, nh, image::imageops::FilterType::Lanczos3);
            Ok((out, format!("resized to {nw}×{nh}")))
        }
        "crop" => {
            let (x, y) = (need(step, "x", op)?, need(step, "y", op)?);
            let (cw, ch) = (need(step, "width", op)?, need(step, "height", op)?);
            if x < 0 || y < 0 || cw <= 0 || ch <= 0 || x + cw > w as i64 || y + ch > h as i64 {
                return Err(format!(
                    "the crop {cw}×{ch} at ({x}, {y}) does not fit inside the {w}×{h} image"
                ));
            }
            let out = img.crop_imm(x as u32, y as u32, cw as u32, ch as u32);
            Ok((out, format!("cropped to {cw}×{ch} at ({x}, {y})")))
        }
        "rotate" => match int(step, "degrees") {
            Some(90) => Ok((img.rotate90(), "rotated 90°".into())),
            Some(180) => Ok((img.rotate180(), "rotated 180°".into())),
            Some(270) | Some(-90) => Ok((img.rotate270(), "rotated 270°".into())),
            _ => Err("`rotate` takes `degrees` of 90, 180 or 270".into()),
        },
        "flip" => match str_arg(step, "direction").unwrap_or("horizontal") {
            "horizontal" => Ok((img.fliph(), "flipped left to right".into())),
            "vertical" => Ok((img.flipv(), "flipped top to bottom".into())),
            other => Err(format!(
                "`flip` direction `{other}` is not horizontal or vertical"
            )),
        },
        "box" => {
            let color = parse_color(str_arg(step, "color"))?;
            let (x, y) = (need(step, "x", op)?, need(step, "y", op)?);
            let (bw, bh) = (need(step, "width", op)?, need(step, "height", op)?);
            if bw <= 0 || bh <= 0 {
                return Err("`box` needs a positive width and height".into());
            }
            let thick = int(step, "size")
                .unwrap_or_else(|| (w.max(h) as i64 / 250).max(3))
                .clamp(1, 64);
            let mut canvas = img.to_rgba8();
            for i in 0..thick {
                let (rw, rh) = (bw - 2 * i, bh - 2 * i);
                if rw <= 0 || rh <= 0 {
                    break;
                }
                let rect = imageproc::rect::Rect::at((x + i) as i32, (y + i) as i32)
                    .of_size(rw as u32, rh as u32);
                imageproc::drawing::draw_hollow_rect_mut(&mut canvas, rect, color);
            }
            Ok((
                DynamicImage::ImageRgba8(canvas),
                format!("drew a box {bw}×{bh} at ({x}, {y})"),
            ))
        }
        "arrow" => {
            let color = parse_color(str_arg(step, "color"))?;
            let from = (need(step, "x", op)? as f32, need(step, "y", op)? as f32);
            let to = (
                need(step, "to_x", op)? as f32,
                need(step, "to_y", op)? as f32,
            );
            let thick = int(step, "size")
                .unwrap_or_else(|| (w.max(h) as i64 / 250).max(3))
                .clamp(1, 64) as u32;
            let mut canvas = img.to_rgba8();
            thick_line(&mut canvas, from, to, color, thick);
            // Arrowhead: two short strokes back from the tip at ±28°.
            let angle = (from.1 - to.1).atan2(from.0 - to.0);
            let head = (thick as f32 * 5.0).max(14.0);
            for spread in [0.5f32, -0.5] {
                let a = angle + spread;
                thick_line(
                    &mut canvas,
                    to,
                    (to.0 + head * a.cos(), to.1 + head * a.sin()),
                    color,
                    thick,
                );
            }
            Ok((
                DynamicImage::ImageRgba8(canvas),
                format!("drew an arrow to ({}, {})", to.0, to.1),
            ))
        }
        "label" => {
            let text = str_arg(step, "text").ok_or("`label` needs `text`")?;
            let color = parse_color(str_arg(step, "color"))?;
            let (x, y) = (need(step, "x", op)?, need(step, "y", op)?);
            let size = int(step, "size")
                .unwrap_or_else(|| (h as i64 / 24).max(16))
                .clamp(8, 400) as f32;
            let font = font
                .get_or_insert_with(load_font)
                .as_ref()
                .ok_or("no font was found for labels on this machine")?;
            let scale = PxScale::from(size);
            let (tw, th) = imageproc::drawing::text_size(scale, font, text);
            let mut canvas = img.to_rgba8();
            // A contrasting plate behind the text keeps it readable on any image.
            let light = (color[0] as u32 * 299 + color[1] as u32 * 587 + color[2] as u32 * 114)
                / 1000
                > 140;
            let plate = if light {
                Rgba([0, 0, 0, 200])
            } else {
                Rgba([255, 255, 255, 220])
            };
            let pad = (size / 4.0) as i32;
            let rect = imageproc::rect::Rect::at(x as i32 - pad, y as i32 - pad)
                .of_size(tw + 2 * pad as u32, th + 2 * pad as u32);
            imageproc::drawing::draw_filled_rect_mut(&mut canvas, rect, plate);
            imageproc::drawing::draw_text_mut(
                &mut canvas,
                color,
                x as i32,
                y as i32,
                scale,
                font,
                text,
            );
            Ok((
                DynamicImage::ImageRgba8(canvas),
                format!("labeled \"{text}\" at ({x}, {y})"),
            ))
        }
        "" => Err("each step needs `op`".into()),
        other => Err(format!(
            "`{other}` is not a step: use resize, crop, rotate, flip, box, arrow or label"
        )),
    }
}

fn encode(img: &DynamicImage, format: &str, quality: u8) -> Result<Vec<u8>, String> {
    let mut out = Cursor::new(Vec::new());
    match format {
        "jpeg" => {
            let rgb = DynamicImage::ImageRgb8(img.to_rgb8());
            let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
            rgb.write_with_encoder(encoder).map_err(|e| e.to_string())?;
        }
        "webp" => {
            // The image crate writes lossless WebP.
            DynamicImage::ImageRgba8(img.to_rgba8())
                .write_to(&mut out, ImageFormat::WebP)
                .map_err(|e| e.to_string())?;
        }
        _ => img
            .write_to(&mut out, ImageFormat::Png)
            .map_err(|e| e.to_string())?,
    }
    Ok(out.into_inner())
}

pub fn run(env: &Env<'_>, args: &Value) -> Outcome {
    let fail = |text: String| Outcome {
        ok: false,
        text: format!("Error: {text}"),
        images: Vec::new(),
    };
    let steps = match args.get("steps") {
        Some(Value::Array(steps)) => steps.clone(),
        Some(Value::String(text)) => match serde_json::from_str::<Vec<Value>>(text) {
            Ok(steps) => steps,
            Err(_) => return fail("`steps` must be a list of steps".into()),
        },
        Some(step @ Value::Object(_)) => vec![step.clone()],
        _ => Vec::new(),
    };
    let format_arg = str_arg(args, "format").map(|f| f.to_lowercase());
    if steps.is_empty() && format_arg.is_none() {
        return fail("give at least one step, or a `format` to convert to".into());
    }
    let (bytes, source) = match imagegen::source_image(env, args) {
        Ok(found) => found,
        Err(err) => return fail(err),
    };
    let mut img = match image::load_from_memory(&bytes) {
        Ok(img) => img,
        Err(err) => return fail(format!("could not read {source}: {err}")),
    };
    let (w0, h0) = (img.width(), img.height());
    let mut done = Vec::new();
    let mut font = None;
    for (i, step) in steps.iter().enumerate() {
        match apply(img, step, &mut font) {
            Ok((next, what)) => {
                img = next;
                done.push(what);
            }
            Err(err) => return fail(format!("step {}: {err}", i + 1)),
        }
    }
    let format = match format_arg.as_deref() {
        Some("png") => "png",
        Some("jpeg" | "jpg") => "jpeg",
        Some("webp") => "webp",
        Some(other) => return fail(format!("`{other}` is not png, jpeg or webp")),
        None => match imagegen::extension(&bytes) {
            "jpg" => "jpeg",
            "webp" => "webp",
            _ => "png",
        },
    };
    if format_arg.is_some() {
        done.push(format!("converted to {}", format.to_uppercase()));
    }
    let quality = num_arg(args, "quality").map_or(85, |q| q.clamp(1.0, 100.0) as u8);
    let out = match encode(&img, format, quality) {
        Ok(out) => out,
        Err(err) => return fail(format!("could not encode the image: {err}")),
    };
    let ext = if format == "jpeg" { "jpg" } else { format };
    let stem_hint = str_arg(args, "path")
        .and_then(|p| std::path::Path::new(p).file_stem()?.to_str())
        .map(|s| format!("{s}-edited"))
        .unwrap_or_else(|| "edited".into());
    let (path, shown) = match imagegen::destination(env, str_arg(args, "file"), &stem_hint, ext) {
        Ok(found) => found,
        Err(err) => return fail(err),
    };
    if let Err(err) = std::fs::write(&path, &out) {
        return fail(format!("could not save {shown}: {err}"));
    }
    Outcome {
        ok: true,
        text: format!(
            "Saved {shown} ({}×{}, {} KB) from {source} ({w0}×{h0}): {}. The user can see it in the chat.",
            img.width(),
            img.height(),
            out.len().div_ceil(1024),
            if done.is_empty() {
                "re-saved".into()
            } else {
                done.join(", ")
            }
        ),
        images: vec![STANDARD.encode(&out)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::imagegen::{ImageGenSettings, dimensions, tests::png};

    fn with_env<T>(latest: Option<Vec<u8>>, f: impl FnOnce(&Env<'_>, &std::path::Path) -> T) -> T {
        let dir = std::env::temp_dir().join(format!("oh-ops-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let http = reqwest::Client::new();
        let settings = ImageGenSettings::default();
        let env = Env {
            http: &http,
            settings: &settings,
            workspace: Some(&dir),
            data_dir: &dir,
            latest_image: latest.map(|b| STANDARD.encode(b)),
            engine: None,
        };
        let out = f(&env, &dir);
        let _ = std::fs::remove_dir_all(&dir);
        out
    }

    fn decoded(out: &Outcome) -> Vec<u8> {
        STANDARD.decode(&out.images[0]).unwrap()
    }

    #[test]
    fn resizes_keeping_the_aspect_and_crops() {
        with_env(Some(png(400, 200)), |env, dir| {
            let out = run(env, &json!({"steps": [{"op": "resize", "width": 100}]}));
            assert!(out.ok, "{}", out.text);
            assert_eq!(dimensions(&decoded(&out)), Some((100, 50)));
            assert!(
                out.text.contains("Saved images/edited.png (100×50"),
                "{}",
                out.text
            );
            assert!(dir.join("images/edited.png").exists());

            let out = run(
                env,
                &json!({"steps": [{"op": "crop", "x": 10, "y": 20, "width": 50, "height": 40}, {"op": "rotate", "degrees": 90}]}),
            );
            assert!(out.ok, "{}", out.text);
            assert_eq!(dimensions(&decoded(&out)), Some((40, 50)));
            assert!(out.text.contains("images/edited-2.png"), "{}", out.text);

            let bad = run(
                env,
                &json!({"steps": [{"op": "crop", "x": 390, "y": 0, "width": 50, "height": 10}]}),
            );
            assert!(
                !bad.ok
                    && bad
                        .text
                        .contains("step 1: the crop 50×10 at (390, 0) does not fit"),
                "{}",
                bad.text
            );
        });
    }

    #[test]
    fn converts_a_workspace_file_and_leaves_the_source_alone() {
        with_env(None, |env, dir| {
            std::fs::write(dir.join("shot.png"), png(64, 64)).unwrap();
            let out = run(
                env,
                &json!({"path": "shot.png", "format": "jpeg", "quality": 70}),
            );
            assert!(out.ok, "{}", out.text);
            assert!(out.text.contains("images/shot-edited.jpg"), "{}", out.text);
            assert!(out.text.contains("converted to JPEG"));
            assert_eq!(
                crate::vision::sniff_mime(&decoded(&out)),
                Some("image/jpeg")
            );
            assert_eq!(std::fs::read(dir.join("shot.png")).unwrap(), png(64, 64));
            let outside = run(env, &json!({"path": "../x.png", "format": "png"}));
            assert!(!outside.ok);
        });
    }

    #[test]
    fn draws_boxes_and_arrows_in_the_given_color() {
        with_env(Some(png(200, 200)), |env, _| {
            let out = run(
                env,
                &json!({"steps": [
                    {"op": "box", "x": 20, "y": 20, "width": 60, "height": 60, "color": "#00ff00", "size": 4},
                    {"op": "arrow", "x": 150, "y": 150, "to_x": 120, "to_y": 120, "color": "blue"}
                ]}),
            );
            assert!(out.ok, "{}", out.text);
            let img = image::load_from_memory(&decoded(&out)).unwrap().to_rgba8();
            assert_eq!(img.get_pixel(20, 50), &Rgba([0, 255, 0, 255]));
            assert_eq!(img.get_pixel(23, 50), &Rgba([0, 255, 0, 255]));
            assert_ne!(img.get_pixel(50, 50), &Rgba([0, 255, 0, 255]));
            assert_eq!(img.get_pixel(135, 135), &Rgba([0, 122, 255, 255]));
        });
    }

    #[test]
    fn labels_when_a_font_is_available() {
        if load_font().is_none() {
            return;
        }
        with_env(Some(png(300, 120)), |env, _| {
            let out = run(
                env,
                &json!({"steps": [{"op": "label", "text": "Click here", "x": 10, "y": 10, "color": "white", "size": 32}]}),
            );
            assert!(out.ok, "{}", out.text);
            let img = image::load_from_memory(&decoded(&out)).unwrap().to_rgba8();
            let changed = (0..120u32)
                .flat_map(|x| (0..50u32).map(move |y| (x, y)))
                .filter(|&(x, y)| img.get_pixel(x, y) != &Rgba([200, 40, 90, 255]))
                .count();
            assert!(changed > 500, "the label drew something ({changed} pixels)");
        });
    }

    #[test]
    fn parses_colors_and_rejects_bad_steps() {
        assert_eq!(parse_color(Some("#f00")).unwrap(), Rgba([255, 0, 0, 255]));
        assert_eq!(parse_color(None).unwrap(), Rgba([255, 59, 48, 255]));
        assert!(parse_color(Some("chartreuse-ish")).is_err());
        with_env(Some(png(10, 10)), |env, _| {
            let out = run(env, &json!({"steps": [{"op": "blur"}]}));
            assert!(out.text.contains("`blur` is not a step"), "{}", out.text);
            let out = run(env, &json!({}));
            assert!(out.text.contains("at least one step"));
        });
        with_env(None, |env, _| {
            let out = run(env, &json!({"steps": [{"op": "flip"}]}));
            assert!(out.text.contains("no image in this chat"), "{}", out.text);
        });
    }
}
