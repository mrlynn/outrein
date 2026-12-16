//! Pointing: turning a model's answer into a point on screen.
//!
//! Vision models give coordinates in different ways. Qwen3-VL and models
//! built on Qwen 3.5 (Holo3.1, qwen4) answer on a 0–1000 grid over the
//! picture; Qwen2.5-VL and UI-TARS answer in pixels of the picture they were
//! sent; some answer 0–1 fractions. An adapter per family maps the answer to
//! a point in the picture, then to screen points through the window frame.

use serde::{Deserialize, Serialize};

/// How a model writes a point.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    /// Guess from the model's name.
    #[default]
    Auto,
    /// Pixels of the picture the model was sent.
    Pixels,
    /// 0 to 1000 across the picture's width and height.
    Rel1000,
    /// 0 to 1.
    Unit,
}

/// The format a model uses, from its name, when the setting says Auto.
pub fn family(model_key: &str) -> Format {
    let name = model_key.to_lowercase();
    let pixels = ["qwen2.5-vl", "qwen2.5vl", "ui-tars", "uitars", "showui"];
    if pixels.iter().any(|p| name.contains(p)) {
        Format::Pixels
    } else {
        // Qwen3-VL, Qwen 3.5, qwen4, Holo3.1, and the default for the rest:
        // most current local vision models were trained on Qwen's 0–1000 grid.
        Format::Rel1000
    }
}

/// The format to use: the setting, unless it says Auto.
pub fn resolve(setting: Format, model_key: &str) -> Format {
    match setting {
        Format::Auto => family(model_key),
        f => f,
    }
}

/// How to ask for a point, for the tool description and the pointer prompt.
pub fn explain(format: Format, size: Option<(u32, u32)>) -> String {
    match format {
        Format::Pixels => match size {
            Some((w, h)) => format!(
                "x and y in pixels of the picture, which is {w}×{h}, from its top left corner"
            ),
            None => "x and y in pixels of the latest screenshot, from its top left corner".into(),
        },
        Format::Unit => {
            "x and y from 0 to 1 across the picture's width and height, from its top left corner"
                .into()
        }
        _ => {
            "x and y from 0 to 1000 across the picture's width and height, from its top left corner"
                .into()
        }
    }
}

/// The first point in a model's answer: `(x, y)`, `[x, y]`, `x=…, y=…`,
/// `{"x": …, "y": …}`, `<point>x y</point>`, or a box `[x1, y1, x2, y2]`
/// (its middle).
pub fn parse_point(text: &str) -> Option<(f64, f64)> {
    let clean = crate::llmjson::strip_reasoning(text);
    let lower = clean.to_lowercase();
    // Named fields first: "x": 12 / x=12.
    let named = |key: char| -> Option<f64> {
        let bytes: Vec<char> = lower.chars().collect();
        for i in 0..bytes.len() {
            let before_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
            let after = bytes.get(i + 1).copied();
            if bytes[i] == key && before_ok && !after.is_some_and(|c| c.is_ascii_alphanumeric()) {
                let rest: String = bytes[i + 1..].iter().collect();
                let rest =
                    rest.trim_start_matches(|c: char| c == '"' || c == '\'' || c.is_whitespace());
                if let Some(rest) = rest.strip_prefix([':', '=']) {
                    return numbers(rest).first().copied();
                }
            }
        }
        None
    };
    if let (Some(x), Some(y)) = (named('x'), named('y')) {
        return Some((x, y));
    }
    let nums = numbers(&lower);
    match nums.len() {
        0 | 1 => None,
        2 | 3 => Some((nums[0], nums[1])),
        _ => Some(((nums[0] + nums[2]) / 2.0, (nums[1] + nums[3]) / 2.0)),
    }
}

/// Numbers in order, with words and units between them ignored.
fn numbers(text: &str) -> Vec<f64> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in text.chars().chain(std::iter::once(' ')) {
        if c.is_ascii_digit() || (c == '.' && !cur.is_empty() && !cur.contains('.')) {
            cur.push(c);
        } else if c == '-' && cur.is_empty() {
            cur.push(c);
        } else {
            if let Ok(n) = cur.trim_end_matches('.').parse::<f64>() {
                out.push(n);
            }
            cur.clear();
            if c == '-' {
                cur.push(c);
            }
        }
    }
    out
}

/// The answer as a point in the picture, in its pixels. Values that only
/// make sense as fractions are read as 0–1 whatever the format.
pub fn to_picture(point: (f64, f64), format: Format, size: (u32, u32)) -> (f64, f64) {
    let (w, h) = (size.0 as f64, size.1 as f64);
    let (x, y) = point;
    if x <= 1.0 && y <= 1.0 && (x.fract() != 0.0 || y.fract() != 0.0) {
        return (x * w, y * h);
    }
    match format {
        Format::Pixels => (x, y),
        Format::Unit => (x * w, y * h),
        _ => (x / 1000.0 * w, y / 1000.0 * h),
    }
}

/// A point in the picture as a point on screen, through the window's frame.
pub fn to_screen(at: (f64, f64), size: (u32, u32), frame: (f64, f64, f64, f64)) -> (f64, f64) {
    let (fx, fy, fw, fh) = frame;
    (
        fx + at.0 / size.0.max(1) as f64 * fw,
        fy + at.1 / size.1.max(1) as f64 * fh,
    )
}

/// Whether a screen point is inside the frame.
pub fn inside(at: (f64, f64), frame: (f64, f64, f64, f64)) -> bool {
    let (fx, fy, fw, fh) = frame;
    at.0 >= fx && at.1 >= fy && at.0 < fx + fw && at.1 < fy + fh
}

/// The pointer model's instructions.
pub fn pointer_prompt(description: &str, format: Format, size: (u32, u32)) -> String {
    format!(
        "This is a screenshot of one app window on a Mac. Find this element: {description}\n\n\
         Answer with only its center point as (x, y), with {}. If it is not in the picture, answer NONE.",
        explain(format, Some(size))
    )
}

/// Whether the pointer said the element isn't there.
pub fn said_none(text: &str) -> bool {
    let clean = crate::llmjson::strip_reasoning(text);
    let t = clean.trim().to_lowercase();
    t.starts_with("none") || t.contains("not in the picture") || t.contains("not visible")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn families_by_name() {
        assert_eq!(family("ollama::qwen3-vl:8b"), Format::Rel1000);
        assert_eq!(family("ollama::ahmadwaqar/holo-3.1:4b"), Format::Rel1000);
        assert_eq!(family("lmstudio::ui-tars-1.5-7b"), Format::Pixels);
        assert_eq!(family("ollama::qwen2.5vl:7b"), Format::Pixels);
        assert_eq!(resolve(Format::Unit, "qwen3-vl"), Format::Unit);
        assert_eq!(resolve(Format::Auto, "qwen4"), Format::Rel1000);
    }

    #[test]
    fn reads_points_in_many_shapes() {
        assert_eq!(parse_point("(412, 230)"), Some((412.0, 230.0)));
        assert_eq!(
            parse_point("The button is at [512,88]."),
            Some((512.0, 88.0))
        );
        assert_eq!(parse_point(r#"{"x": 0.25, "y": 0.5}"#), Some((0.25, 0.5)));
        assert_eq!(parse_point("x=10, y=20"), Some((10.0, 20.0)));
        assert_eq!(parse_point("<point>300 700</point>"), Some((300.0, 700.0)));
        assert_eq!(
            parse_point("click(start_box='(120,40)')"),
            Some((120.0, 40.0))
        );
        assert_eq!(
            parse_point("bbox [100, 200, 300, 400]"),
            Some((200.0, 300.0))
        );
        assert_eq!(
            parse_point("<think>maybe 5</think>(7, 8)"),
            Some((7.0, 8.0))
        );
        assert_eq!(parse_point("NONE"), None);
        assert!(said_none("None. It isn't there."));
    }

    #[test]
    fn maps_answers_to_the_screen() {
        let size = (460, 800);
        let frame = (100.0, 100.0, 230.0, 400.0);
        // The middle of the window, three ways.
        for (p, f) in [
            ((500.0, 500.0), Format::Rel1000),
            ((230.0, 400.0), Format::Pixels),
            ((0.5, 0.5), Format::Unit),
        ] {
            let pic = to_picture(p, f, size);
            assert_eq!(to_screen(pic, size, frame), (215.0, 300.0), "{f:?}");
        }
        // Fractions are fractions even from a 0–1000 model.
        assert_eq!(
            to_picture((0.5, 0.25), Format::Rel1000, size),
            (230.0, 200.0)
        );
        assert!(inside((215.0, 300.0), frame));
        assert!(!inside((99.0, 300.0), frame));
    }
}
