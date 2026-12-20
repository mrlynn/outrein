use super::{App, Prompt};
use crossterm::{
    cursor::{Hide, MoveTo, RestorePosition, SavePosition, Show},
    event::{DisableBracketedPaste, EnableBracketedPaste},
    execute, queue,
    style::{Color, Print, ResetColor, SetForegroundColor},
    terminal::{
        self, BeginSynchronizedUpdate, Clear, ClearType, EndSynchronizedUpdate,
        EnterAlternateScreen, LeaveAlternateScreen,
    },
};
use std::io::{self, Write};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub(super) struct Terminal {
    cleanup: super::pip::Cleanup,
}
impl Terminal {
    pub fn enter(cleanup: super::pip::Cleanup) -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        let guard = Self { cleanup };
        execute!(
            io::stdout(),
            EnterAlternateScreen,
            EnableBracketedPaste,
            Hide
        )?;
        // Restore before reporting a panic (also works for panic=abort builds).
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            restore(cleanup);
            previous(info);
        }));
        Ok(guard)
    }
}
fn restore(cleanup: super::pip::Cleanup) {
    let _ = cleanup.write(&mut io::stdout());
    let _ = execute!(
        io::stdout(),
        EndSynchronizedUpdate,
        DisableBracketedPaste,
        Show,
        LeaveAlternateScreen
    );
    let _ = terminal::disable_raw_mode();
}
impl Drop for Terminal {
    fn drop(&mut self) {
        restore(self.cleanup);
    }
}

/// Never interpret terminal controls supplied by models, tools, paths or paste.
pub(super) fn safe_text(text: &str) -> String {
    text.chars()
        .filter(|c| *c == '\n' || *c == '\t' || !c.is_control())
        .collect::<String>()
        .replace('\t', "    ")
}

fn lines(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut result = vec![String::new()];
    let mut used = 0;
    let safe = safe_text(text);
    for c in safe.graphemes(true) {
        if c == "\n" {
            result.push(String::new());
            used = 0;
            continue;
        }
        let cells = c.width();
        if cells > width {
            continue;
        }
        if used + cells > width {
            result.push(String::new());
            used = 0;
        }
        result.last_mut().unwrap().push_str(c);
        used += cells;
    }
    result
}

struct Layout {
    width: usize,
    composer_rows: usize,
    body_rows: usize,
    pip_rows: usize,
}
impl Layout {
    fn new(app: &App, cols: u16, rows: u16) -> Self {
        let width = usize::from(cols - 1);
        let pip_rows = app.pip.borrow().height(cols, rows);
        let composer_rows = lines(&format!("> {}", app.input), width)
            .len()
            .min(5)
            .min(usize::from(rows) - pip_rows - 3);
        let body_rows = usize::from(rows) - composer_rows - pip_rows - 2;
        Self {
            width,
            composer_rows,
            body_rows,
            pip_rows,
        }
    }
    fn activity_top(&self) -> usize {
        self.body_rows + 1
    }
    fn hint_row(&self) -> usize {
        self.activity_top() + self.pip_rows
    }
    fn composer_top(&self) -> usize {
        self.hint_row() + 1
    }
}

// Build a complete frame before touching the terminal. Cursor hiding also
// protects terminals that ignore synchronized-update mode.
fn paint(app: &App, render: impl FnOnce(&mut Vec<u8>) -> io::Result<()>) -> io::Result<()> {
    let mut frame = Vec::new();
    queue!(frame, BeginSynchronizedUpdate, Hide)?;
    render(&mut frame)?;
    if app.pip_settings.is_none()
        && app
            .picker
            .as_ref()
            .is_none_or(|picker| picker.details.is_none())
    {
        queue!(frame, Show)?;
    }
    queue!(frame, EndSynchronizedUpdate)?;
    let mut out = io::stdout().lock();
    out.write_all(&frame)?;
    out.flush()
}

pub(super) fn draw(app: &App) -> io::Result<()> {
    paint(app, |out| draw_inner(app, out))
}

pub(super) fn draw_activity(app: &App, force: bool) -> io::Result<()> {
    paint(app, |out| draw_activity_inner(app, force, out))
}

fn draw_inner(app: &App, mut out: &mut Vec<u8>) -> io::Result<()> {
    if let Some(panel) = &app.pip_settings {
        app.pip.borrow_mut().invalidate_layout();
        app.pip.borrow_mut().hide(out)?;
        let (cols, rows) = terminal::size()?;
        queue!(out, Clear(ClearType::All))?;
        if cols > 1 {
            let content = panel.lines(app.timing_source);
            let start = if rows < 14 {
                (panel.selected + 6).saturating_sub(rows as usize)
            } else {
                0
            };
            for (row, text) in content.iter().skip(start).take(rows as usize).enumerate() {
                queue!(
                    out,
                    MoveTo(0, row as u16),
                    Print(&lines(text, cols as usize - 1)[0])
                )?;
            }
        }
        return Ok(());
    }
    if let Some(picker) = &app.picker {
        return draw_picker(app, picker, out);
    }
    let (cols, rows) = terminal::size()?;
    if cols < 2 || rows < 5 {
        app.pip.borrow_mut().invalidate_layout();
        app.pip.borrow_mut().hide(out)?;
        return Ok(());
    }
    let layout = Layout::new(app, cols, rows);
    let width = layout.width;
    let header = format!(
        "Outrein | {} | {} | {}",
        app.session.model,
        app.session.workspace.as_deref().unwrap_or("scratch"),
        if app.job.is_some() {
            "running"
        } else {
            "ready"
        }
    );
    let composer = lines(&format!("> {}", app.input), width);
    let (cursor_col, cursor_row) = composer_cursor(&app.input, width);
    let composer_rows = layout.composer_rows;
    let body_rows = layout.body_rows;
    let body = lines(&app.transcript, width);
    let end = body
        .len()
        .saturating_sub(app.scroll.min(body.len().saturating_sub(body_rows)));
    let start = end.saturating_sub(body_rows);
    let hint = match app.prompts.front() {
        Some(Prompt::Tool { branch: true, .. }) => {
            "/approve: new branch | /stay: current branch | /deny"
        }
        Some(Prompt::Tool { .. }) => "/approve: allow once | /deny: deny",
        Some(Prompt::Plan(_)) => "/approve: run plan | /deny: reject plan",
        Some(Prompt::Edits(_)) => "/approve: apply changes | /deny: reject changes",
        None => "Enter send · Alt+Enter newline · Ctrl+P models · Ctrl+R sessions · Ctrl+O tools",
    };
    let layout_changed = app
        .pip
        .borrow_mut()
        .layout_changed(cols, rows, layout.activity_top());
    if layout_changed {
        app.pip.borrow_mut().hide(&mut out)?;
        queue!(out, Clear(ClearType::All))?;
    }
    // Streaming and typing must not erase/re-upload an unchanged avatar.
    for row in 0..rows as usize {
        if row < layout.activity_top() || row >= layout.hint_row() {
            queue!(out, MoveTo(0, row as u16), Clear(ClearType::CurrentLine))?;
        }
    }
    queue!(out, MoveTo(0, 0), Print(&lines(&header, width)[0]))?;
    for (row, text) in body[start..end].iter().enumerate() {
        queue!(out, MoveTo(0, row as u16 + 1))?;
        if std::env::var_os("NO_COLOR").is_none() && text.starts_with('┌') {
            queue!(
                out,
                SetForegroundColor(if text.contains("failed") {
                    Color::Red
                } else {
                    Color::Cyan
                })
            )?;
        }
        queue!(out, Print(text), ResetColor)?;
    }
    queue!(
        out,
        MoveTo(0, layout.hint_row() as u16),
        Print(&lines(hint, width)[0])
    )?;
    let composer_start = cursor_row.saturating_sub(composer_rows - 1);
    for (row, text) in composer
        .iter()
        .skip(composer_start)
        .take(composer_rows)
        .enumerate()
    {
        queue!(
            out,
            MoveTo(0, (layout.composer_top() + row) as u16),
            Print(text)
        )?;
    }
    queue!(
        out,
        MoveTo(
            cursor_col as u16,
            (layout.composer_top() + cursor_row - composer_start) as u16
        )
    )?;
    draw_activity_inner(app, layout_changed, out)
}

/// Animation only updates the footer.
fn draw_activity_inner(app: &App, force: bool, mut out: &mut Vec<u8>) -> io::Result<()> {
    if app.pip_settings.is_some() {
        return Ok(());
    }
    if let Some(picker) = &app.picker {
        if picker.loading {
            let (cols, rows) = terminal::size()?;
            if cols >= 2 && rows >= 5 {
                queue!(
                    out,
                    SavePosition,
                    MoveTo(0, 1),
                    Clear(ClearType::CurrentLine),
                    Print(
                        &lines(
                            &app.activity.line(!app.pip.borrow().still(), None, false),
                            usize::from(cols - 1)
                        )[0]
                    ),
                    RestorePosition
                )?;
                out.flush()?;
            }
        }
        return Ok(());
    }
    let (cols, rows) = terminal::size()?;
    if cols < 2 || rows < 5 {
        app.pip.borrow_mut().invalidate_layout();
        app.pip.borrow_mut().hide(out)?;
        return Ok(());
    }
    let layout = Layout::new(app, cols, rows);
    let row = layout.activity_top();
    let state = app.pip_state();
    let waiting = match app.prompts.front() {
        Some(Prompt::Tool { .. }) => Some("Your approval is needed"),
        Some(Prompt::Plan(_)) => Some("A plan is ready for you"),
        Some(Prompt::Edits(_)) => Some("Your changes are ready to review"),
        None => None,
    };
    let still = app.pip.borrow().still();
    let text = app
        .activity
        .line(app.job.is_some() && !still, waiting, app.cancelling);
    queue!(out, SavePosition)?;
    if layout.pip_rows == 1 {
        app.pip.borrow_mut().hide(&mut out)?;
        let text = format!("{}{text}", app.pip.borrow().compact(state));
        queue!(
            out,
            MoveTo(0, row as u16),
            Clear(ClearType::CurrentLine),
            Print(&lines(&text, layout.width)[0])
        )?;
    } else {
        let x = super::pip::WIDTH + 2;
        let width = layout.width - usize::from(x);
        let status = lines(&text, width);
        for dy in 0..layout.pip_rows {
            queue!(
                out,
                MoveTo(x, (row + dy) as u16),
                Clear(ClearType::UntilNewLine)
            )?;
            if dy < 2
                && let Some(line) = status.get(dy)
            {
                queue!(out, Print(line))?;
            }
            if dy == 2 {
                queue!(
                    out,
                    Print(
                        &lines(
                            &format!(
                                "Timings: {}{}",
                                app.timing_source,
                                app.timing_notice
                                    .map(|(message, _)| format!(" · {message}"))
                                    .unwrap_or_default()
                            ),
                            width
                        )[0]
                    )
                )?;
            }
            if dy == 3 {
                queue!(out, Print(app.pip.borrow().caption(state)))?;
            }
        }
        queue!(out, RestorePosition)?;
        app.pip
            .borrow_mut()
            .draw(&mut out, state, 0, row as u16, force)?;
        return out.flush();
    }
    queue!(out, RestorePosition)?;
    out.flush()
}

fn composer_cursor(input: &super::composer::Composer, width: usize) -> (usize, usize) {
    let mut col = 0;
    let mut row = 0;
    let text = format!("> {}", &input.text[..input.cursor]);
    for cluster in text.graphemes(true) {
        if cluster == "\n" {
            row += 1;
            col = 0;
            continue;
        }
        let cells = cluster.width();
        if cells > width {
            continue;
        }
        if col + cells > width {
            row += 1;
            col = 0;
        }
        col += cells;
    }
    // At a wrapped boundary the next character lives on the following row.
    if col == width
        && input.cursor < input.text.len()
        && !input.text[input.cursor..].starts_with('\n')
    {
        col = 0;
        row += 1;
    }
    (col, row)
}

fn draw_picker(app: &App, picker: &super::picker::Picker, mut out: &mut Vec<u8>) -> io::Result<()> {
    let (cols, rows) = terminal::size()?;
    if cols < 2 || rows < 5 {
        return Ok(());
    }
    let width = usize::from(cols - 1);
    app.pip.borrow_mut().invalidate_layout();
    app.pip.borrow_mut().hide(&mut out)?;
    queue!(out, Hide, MoveTo(0, 0), Clear(ClearType::All))?;
    if std::env::var_os("NO_COLOR").is_none() {
        queue!(out, SetForegroundColor(Color::Cyan))?;
    }
    queue!(
        out,
        Print(&lines(&format!("Outrein · {}", picker.title()), width)[0]),
        ResetColor
    )?;
    if let Some(details) = &picker.details {
        queue!(
            out,
            MoveTo(0, 1),
            Print(&lines("Full tool details · ↑/↓ scroll · Esc back", width)[0])
        )?;
        let text = lines(details, width);
        let height = usize::from(rows - 3);
        let start = picker.scroll.min(text.len().saturating_sub(height));
        for (row, line) in text.iter().skip(start).take(height).enumerate() {
            queue!(out, MoveTo(0, row as u16 + 2), Print(line))?;
        }
    } else {
        let filtered = picker.filtered();
        let status = if picker.loading {
            app.activity.line(!app.pip.borrow().still(), None, false)
        } else if filtered.is_empty() && !picker.notice.is_empty() {
            picker.notice.clone()
        } else if filtered.is_empty() {
            if picker.kind == super::picker::Kind::Models && picker.query.is_empty() {
                "No models found. Start your model server; Ctrl+R retries.".into()
            } else {
                "Nothing matches yet. Try another search.".into()
            }
        } else {
            if picker.notice.is_empty() {
                format!("{} choices · type to search", filtered.len())
            } else {
                format!("{} choices · {}", filtered.len(), picker.notice)
            }
        };
        queue!(
            out,
            MoveTo(0, 1),
            Print(&lines(&status, width)[0]),
            MoveTo(0, 2),
            Print(&lines(&format!("Find > {}", picker.query), width)[0])
        )?;
        let count = (usize::from(rows - 5) / 2).max(1);
        let start = picker.selected.saturating_sub(count - 1);
        for (i, item) in filtered.iter().enumerate().skip(start).take(count) {
            let y = (4 + (i - start) * 2) as u16;
            if y >= rows - 1 {
                break;
            }
            if i == picker.selected && std::env::var_os("NO_COLOR").is_none() {
                queue!(out, SetForegroundColor(Color::Cyan))?;
            }
            queue!(
                out,
                MoveTo(0, y),
                Print(
                    &lines(
                        &format!(
                            "{} {}",
                            if i == picker.selected { "›" } else { " " },
                            item.label
                        ),
                        width
                    )[0]
                ),
                ResetColor
            )?;
            if y + 1 < rows - 1 {
                queue!(
                    out,
                    MoveTo(0, y + 1),
                    Print(&lines(&format!("  {}", item.detail), width)[0])
                )?;
            }
        }
    }
    queue!(
        out,
        MoveTo(0, rows - 1),
        Print(&lines("↑/↓ choose · Enter select · Esc back to your draft", width)[0])
    )?;
    if picker.details.is_none() {
        let x = (7 + picker.query.width()).min(width);
        queue!(out, MoveTo(x as u16, 2))?;
    }
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pip_layout_reserves_space_without_overlapping_the_composer() {
        let mut app = App::new(
            crate::runtime::Session {
                id: "test".into(),
                model: "test".into(),
                workspace: None,
            },
            true,
        );
        app.input.insert("one\ntwo\nthree\nfour\nfive\nsix");
        for cols in [2, 20, 32, 80] {
            for rows in [5, 6, 9, 10, 15, 30] {
                let layout = Layout::new(&app, cols, rows);
                assert!(layout.body_rows >= 1);
                assert_eq!(layout.composer_top() + layout.composer_rows, rows as usize);
                assert!(layout.pip_rows == 1 || layout.pip_rows == 4);
            }
        }
    }
    #[test]
    fn composer_cursor_follows_wrapped_text_and_graphemes() {
        let mut input = super::super::composer::Composer::default();
        input.insert("ab");
        assert_eq!(composer_cursor(&input, 3), (1, 1));
        input.left();
        assert_eq!(composer_cursor(&input, 3), (0, 1));
        input.clear();
        input.insert("👩‍💻");
        assert_eq!(composer_cursor(&input, 3), (2, 1));
    }
    #[test]
    fn strips_terminal_controls_and_wraps_unicode_by_cells() {
        assert_eq!(safe_text("hi\x1b[2J\r\x07\u{009b}x"), "hi[2Jx");
        assert_eq!(lines("a界b", 3), vec!["a界", "b"]);
        assert_eq!(lines("é\n🙂", 2), vec!["é", "🙂"]);
    }
}
