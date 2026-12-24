//! Read a JSON array (or one object) one value at a time, so a large export
//! never has to sit in memory as a whole.

use std::io::{BufRead, BufReader, Read};

use serde_json::Value;

use crate::error::{AppError, AppResult};

/// Calls `on_item` for each value in a JSON array, or once for a single object.
/// A value that is not valid JSON is reported as `Err` and the rest still run.
pub fn for_each_value<R, F>(reader: R, mut on_item: F) -> AppResult<()>
where
    R: Read,
    F: FnMut(Result<Value, String>),
{
    let mut buf = BufReader::new(reader);
    skip_ws(&mut buf)?;
    let first = peek_byte(&mut buf)?;
    match first {
        Some(b'[') => {
            let _ = read_byte(&mut buf)?;
            loop {
                skip_ws(&mut buf)?;
                match peek_byte(&mut buf)? {
                    None => {
                        return Err(AppError::Other(
                            "The conversations file ended before the list closed.".into(),
                        ));
                    }
                    Some(b']') => {
                        let _ = read_byte(&mut buf)?;
                        return Ok(());
                    }
                    Some(b',') => {
                        let _ = read_byte(&mut buf)?;
                    }
                    Some(_) => {
                        let raw = read_raw_value(&mut buf)?;
                        match serde_json::from_slice::<Value>(&raw) {
                            Ok(v) => on_item(Ok(v)),
                            Err(e) => on_item(Err(e.to_string())),
                        }
                    }
                }
            }
        }
        Some(b'{') => {
            let raw = read_raw_value(&mut buf)?;
            match serde_json::from_slice::<Value>(&raw) {
                Ok(v) => on_item(Ok(v)),
                Err(e) => on_item(Err(e.to_string())),
            }
            Ok(())
        }
        Some(_) => Err(AppError::Other(
            "The conversations file is not a JSON list.".into(),
        )),
        None => Err(AppError::Other("The conversations file is empty.".into())),
    }
}

fn skip_ws<R: BufRead>(r: &mut R) -> AppResult<()> {
    loop {
        let buf = r.fill_buf().map_err(io_err)?;
        if buf.is_empty() {
            return Ok(());
        }
        let n = buf.iter().take_while(|b| b.is_ascii_whitespace()).count();
        if n == 0 {
            return Ok(());
        }
        r.consume(n);
    }
}

fn peek_byte<R: BufRead>(r: &mut R) -> AppResult<Option<u8>> {
    let buf = r.fill_buf().map_err(io_err)?;
    Ok(buf.first().copied())
}

fn read_byte<R: BufRead>(r: &mut R) -> AppResult<Option<u8>> {
    let mut b = [0u8; 1];
    let n = r.read(&mut b).map_err(io_err)?;
    Ok(if n == 0 { None } else { Some(b[0]) })
}

fn read_raw_value<R: BufRead>(r: &mut R) -> AppResult<Vec<u8>> {
    skip_ws(r)?;
    let Some(first) = peek_byte(r)? else {
        return Err(AppError::Other(
            "The conversations file ended in the middle of a value.".into(),
        ));
    };
    match first {
        b'{' | b'[' => read_nested(r),
        b'"' => read_string(r),
        _ => read_atom(r),
    }
}

fn read_nested<R: BufRead>(r: &mut R) -> AppResult<Vec<u8>> {
    let mut out = Vec::new();
    let mut stack: Vec<u8> = Vec::new();
    let mut in_str = false;
    let mut escape = false;
    loop {
        let Some(b) = read_byte(r)? else {
            return Err(AppError::Other(
                "The conversations file ended in the middle of a value.".into(),
            ));
        };
        out.push(b);
        if in_str {
            if escape {
                escape = false;
            } else if b == b'\\' {
                escape = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'{' | b'[' => stack.push(b),
            b'}' => {
                if stack.pop() != Some(b'{') {
                    return Err(AppError::Other(
                        "The conversations file has mismatched braces.".into(),
                    ));
                }
                if stack.is_empty() {
                    return Ok(out);
                }
            }
            b']' => {
                if stack.pop() != Some(b'[') {
                    return Err(AppError::Other(
                        "The conversations file has mismatched brackets.".into(),
                    ));
                }
                if stack.is_empty() {
                    return Ok(out);
                }
            }
            _ => {}
        }
    }
}

fn read_string<R: BufRead>(r: &mut R) -> AppResult<Vec<u8>> {
    let mut out = Vec::new();
    let mut escape = false;
    loop {
        let Some(b) = read_byte(r)? else {
            return Err(AppError::Other(
                "The conversations file ended in the middle of a string.".into(),
            ));
        };
        out.push(b);
        if out.len() == 1 {
            continue;
        }
        if escape {
            escape = false;
        } else if b == b'\\' {
            escape = true;
        } else if b == b'"' {
            return Ok(out);
        }
    }
}

fn read_atom<R: BufRead>(r: &mut R) -> AppResult<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        match peek_byte(r)? {
            None => break,
            Some(b) if b.is_ascii_whitespace() || b == b',' || b == b']' || b == b'}' => break,
            Some(_) => {
                if let Some(b) = read_byte(r)? {
                    out.push(b);
                }
            }
        }
    }
    if out.is_empty() {
        return Err(AppError::Other(
            "The conversations file has an empty value.".into(),
        ));
    }
    Ok(out)
}

fn io_err(e: std::io::Error) -> AppError {
    AppError::Other(format!("Could not read the export: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streams_array_and_keeps_going_after_a_bad_value() {
        let json = r#"[{"a":1}, not_json, {"b":2}]"#;
        let mut got = Vec::new();
        for_each_value(json.as_bytes(), |item| got.push(item.is_ok())).unwrap();
        assert_eq!(got, vec![true, false, true]);
    }
}
