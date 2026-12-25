// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/write.rs - Write, a simple word processor
//
// Lines wrap at the last space that fits. A line starting with "# " is a
// heading, and "**" turns bold on and off, like Markdown, so the files
// are .md files that other editors open too. The marks stay in the text,
// dimmed, so each char has its own cell and the cursor stays simple.
// Pages are 54 rows, with a line between them.

use super::files::{self, SaveFor};
use crate::base::fat;
use crate::base::key::{code, key_char_for_code, KEY_MOD_ALT, KEY_MOD_CTRL};
use crate::gui::*;
use crate::kernel::event::Event;
use crate::os::AppState;
use crate::text;

const TEXT_MAX: usize = 16000;
const COLS: usize = 64;
const PAGE_ROWS: usize = 54;

const PADDING: i32 = 6;
const ROWS: i32 = 20;
const CHAR_W: i32 = 8;
const CHAR_H: i32 = 16;

const TEXT_X: i32 = PADDING + 2;
const TEXT_Y: i32 = TITLE_BAR_HEIGHT + PADDING + 2;
const TEXT_W: i32 = COLS as i32 * CHAR_W;
const TEXT_H: i32 = ROWS * CHAR_H;

const INFO_Y: i32 = TEXT_Y + TEXT_H + 2 + PADDING;
const INFO_H: i32 = 8;

const WIDTH: i32 = TEXT_X + TEXT_W + 2 + PADDING;
const HEIGHT: i32 = INFO_Y + INFO_H + PADDING;

// What is known about a row when it starts
const ROW_HEADING: u8 = 1;
const ROW_BOLD: u8 = 2;

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, 2>,

    text: [u8; TEXT_MAX],
    len: usize,
    cursor: usize,
    row_starts: [u16; TEXT_MAX + 1],
    row_flags: [u8; TEXT_MAX + 1],
    rows: usize,
    words: usize,
    top: usize,

    /// Changed since it was opened or saved
    unsaved: bool,
    warning: files::Warning,

    file_name: Text<64>,
    file_vol: i32,
    file_dir: u32,
}

static STATE: AppSlot<State> = AppSlot::new();

use crate::data::icon_write;

pub static app_write: AppState<App> = app(c"Write", &raw const icon_write, init_app);

impl State {
    fn is_bold_mark(&self, i: usize) -> bool {
        i + 1 < self.len && self.text[i] == b'*' && self.text[i + 1] == b'*'
    }

    /// Where rows start, wrapping at the last space of a full row, and
    /// how many words there are
    fn find_rows(&mut self) {
        let mut row_start = 0;
        let mut last_space = None;
        let mut heading = self.text[..self.len].starts_with(b"# ");
        let mut bold = false;
        let mut in_word = false;

        self.rows = 1;
        self.row_starts[0] = 0;
        self.row_flags[0] = if heading { ROW_HEADING } else { 0 };
        self.words = 0;

        let mut i = 0;

        while i < self.len {
            let c = self.text[i];

            // Can be one more than a full row, after a ** split by its end
            if i - row_start >= COLS && c != b'\n' {
                // A full row: wrap after its last space, or right here
                row_start = match last_space {
                    Some(s) if s > row_start => s + 1,
                    _ => row_start + COLS,
                };

                self.new_row(row_start, heading, self.bold_at(row_start, bold, i));
                last_space = None;
            }

            if c == b'\n' {
                row_start = i + 1;
                heading = self.text[i + 1..self.len].starts_with(b"# ");
                bold = false;
                last_space = None;
                self.new_row(row_start, heading, false);
            } else if c == b' ' {
                last_space = Some(i);
            } else if self.is_bold_mark(i) {
                bold = !bold;
                i += 1;
            }

            let letter = c.is_ascii_alphanumeric();

            if letter && !in_word {
                self.words += 1;
            }

            in_word = letter || (in_word && c == b'\'');
            i += 1;
        }
    }

    /// Whether bold is on at a wrap point: it's on at the end of the scan
    /// (at i) and the marks between the wrap point and i are undone
    fn bold_at(&self, start: usize, bold_at_i: bool, i: usize) -> bool {
        let mut bold = bold_at_i;
        let mut j = start;

        while j < i {
            if self.is_bold_mark(j) {
                bold = !bold;
                j += 1;
            }

            j += 1;
        }

        bold
    }

    fn new_row(&mut self, start: usize, heading: bool, bold: bool) {
        self.row_starts[self.rows] = start as u16;
        self.row_flags[self.rows] = if heading { ROW_HEADING } else { 0 } | if bold { ROW_BOLD } else { 0 };
        self.rows += 1;
    }

    fn row_of(&self, pos: usize) -> usize {
        let mut row = 0;

        while row + 1 < self.rows && self.row_starts[row + 1] as usize <= pos {
            row += 1;
        }

        row
    }

    fn row_start(&self, row: usize) -> usize {
        self.row_starts[row.min(self.rows - 1)] as usize
    }

    /// Where a row ends: before its newline, or where it wraps
    fn row_end(&self, row: usize) -> usize {
        if row + 1 >= self.rows {
            return self.len;
        }

        let next = self.row_starts[row + 1] as usize;

        if next > 0 && self.text[next - 1] == b'\n' {
            next - 1
        } else {
            next
        }
    }

    fn insert_bytes(&mut self, s: &[u8]) -> bool {
        if self.len + s.len() > TEXT_MAX {
            return false;
        }

        self.text.copy_within(self.cursor..self.len, self.cursor + s.len());
        self.text[self.cursor..self.cursor + s.len()].copy_from_slice(s);
        self.cursor += s.len();
        self.len += s.len();
        true
    }

    fn delete_range(&mut self, from: usize, to: usize) {
        self.text.copy_within(to..self.len, from);
        self.len -= to - from;

        if self.cursor >= to {
            self.cursor -= to - from;
        } else if self.cursor > from {
            self.cursor = from;
        }
    }

    fn line_start(&self, pos: usize) -> usize {
        self.text[..pos].iter().rposition(|&c| c == b'\n').map_or(0, |i| i + 1)
    }

    /// Ctrl+H: make the line a heading, or a normal line again
    fn toggle_heading(&mut self) {
        let start = self.line_start(self.cursor);

        if self.text[start..self.len].starts_with(b"# ") {
            self.delete_range(start, start + 2);
        } else {
            let cursor = self.cursor;
            self.cursor = start;

            if self.insert_bytes(b"# ") {
                self.cursor = cursor + 2;
            } else {
                self.cursor = cursor;
            }
        }
    }

    fn move_rows(&mut self, delta: i32) {
        let row = self.row_of(self.cursor);
        let col = self.cursor - self.row_start(row);
        let target = (row as i32 + delta).clamp(0, self.rows as i32 - 1) as usize;

        self.cursor = (self.row_start(target) + col).min(self.row_end(target));
    }

    fn reset(&mut self) {
        self.len = 0;
        self.cursor = 0;
        self.top = 0;
        self.find_rows();
    }
}

fn draw_text(a: &mut State) {
    let t = theme();
    let rect = Rect::new(TEXT_X, TEXT_Y, TEXT_W, TEXT_H);
    let active = a.win.window.active != 0;

    a.win.rect(rect, t.card_front_bg);

    for r in 0..(ROWS as usize).min(a.rows - a.top) {
        let row = a.top + r;
        let start = a.row_start(row);
        let end = a.row_end(row);
        let flags = a.row_flags[row];
        let heading = flags & ROW_HEADING != 0;
        let mut bold = flags & ROW_BOLD != 0;
        let mut mark_left: u32 = 0;
        let y = TEXT_Y + r as i32 * CHAR_H;
        let line_first = start == 0 || a.text[start - 1] == b'\n';

        // A line between pages, at the top of a page's first row
        if row > 0 && row % PAGE_ROWS == 0 {
            for x in (TEXT_X..TEXT_X + TEXT_W).step_by(4) {
                a.win.rect(Rect::new(x, y, 2, 1), t.border);
            }
        }

        for i in start..=end {
            let x = TEXT_X + (i - start) as i32 * CHAR_W;
            let is_cursor = i == a.cursor && active;

            if (i == end && !is_cursor) || x + CHAR_W > TEXT_X + TEXT_W {
                break;
            }

            let ch = if i < end { a.text[i] } else { b' ' };

            if mark_left == 0 && i < end && a.is_bold_mark(i) {
                bold = !bold;
                mark_left = 2;
            }

            let is_mark = mark_left > 0 || (heading && line_first && i < start + 2);
            mark_left = mark_left.saturating_sub(1);

            let fg = if is_cursor {
                t.accent_fg
            } else if is_mark {
                t.border
            } else if heading {
                t.accent
            } else {
                t.card_black_fg
            };

            let bg = if is_cursor { t.accent } else { t.card_front_bg };

            if bold && !heading && !is_mark {
                a.win.char_bold_at(x, y, font_8x16(), ch, fg, bg);
            } else {
                a.win.char_at(x, y, font_8x16(), ch, fg, bg);
            }

            // Headings are underlined, bold would smear the 8x16 font
            if heading && !is_mark && !is_cursor && i < end {
                a.win.rect(Rect::new(x, y + CHAR_H - 1, CHAR_W, 1), t.accent);
            }
        }
    }

    a.win.render(rect);
}

fn draw_info(a: &mut State) {
    let t = theme();
    let rect = Rect::new(PADDING, INFO_Y, WIDTH - 2 * PADDING, INFO_H);
    let row = a.row_of(a.cursor);
    let pages = a.rows.div_ceil(PAGE_ROWS);
    let info = text!(64, "Page {}/{}   {} words   {}/{} chars", row / PAGE_ROWS + 1, pages, a.words, a.len, TEXT_MAX);

    a.win.rect(rect, t.widget_bg);
    a.win.text_at(PADDING, INFO_Y, font_8x8(), info.as_cstr(), t.widget_fg, t.widget_bg);

    if a.file_vol >= 0 {
        a.win.text_cr(rect, 0, font_8x8(), files::fit(a.file_name.as_bytes(), 14, false).as_cstr(), t.title_inact_fg, t.widget_bg);
    }

    a.win.render(rect);
}

/// Rows and words again after a change, scroll to keep the cursor in view
fn update(a: &mut State) {
    a.find_rows();

    let row = a.row_of(a.cursor);

    if row < a.top {
        a.top = row;
    } else if row >= a.top + ROWS as usize {
        a.top = row + 1 - ROWS as usize;
    }

    a.top = a.top.min(a.rows - 1);

    draw_text(a);
    draw_info(a);
}

/// Returns whether it was saved
fn save(a: &mut State, vol: usize, dir: u32, name: &[u8]) -> bool {
    let result = files::save_text(vol, dir, name, &a.text[..a.len]);
    let saved = result.is_ok();

    match result {
        Ok(()) => {
            a.unsaved = false;
            a.file_vol = vol as i32;
            a.file_dir = dir;
            a.file_name.clear();
            name.iter().for_each(|&c| a.file_name.push(c));

            let msg = text!(80, "Saved {}", core::str::from_utf8(name).unwrap_or("the file"));
            unsafe { crate::status!(c"%s", msg.ptr()) };
            unsafe { files::refresh() };
        }
        Err(why) => {
            let msg = text!(80, "Not saved: {}", why);
            unsafe { crate::status!(c"%s", msg.ptr()) };
        }
    }

    draw_info(a);
    saved
}

/// Called by the Save dialog, .md is added to a name without extension
pub fn save_as(vol: usize, dir: u32, name: &[u8]) -> bool {
    if !STATE.is_open() {
        unsafe { crate::status!(c"Write was closed, there is nothing to save") };
        return false;
    }

    let a = STATE.get();
    let mut full = Text::<72>::new();

    name.iter().for_each(|&c| full.push(c));

    if !name.contains(&b'.') {
        b".md".iter().for_each(|&c| full.push(c));
    }

    save(a, vol, dir, full.as_bytes())
}

/// Open a .md file from Files, in place of the text there
pub unsafe fn open_text(name: &[u8], data: &[u8], vol: usize, dir: u32) {
    if STATE.is_open() {
        let a = STATE.get();

        if a.unsaved && !a.warning.again(files::LOSE_OPEN, c"Write has unsaved changes  \xb3  Open again to lose them") {
            return;
        }
    }

    gui_launch_app(app_write.get());

    if !STATE.is_open() {
        return;
    }

    let a = STATE.get();
    let mut full = false;
    let mut odd = false;
    a.reset();

    for &c in data {
        let c = match c {
            b'\r' => continue,
            b'\t' => b' ',
            b'\n' | b' '..=b'~' => c,
            _ => {
                odd = true;
                b'?'
            }
        };

        if !a.insert_bytes(&[c]) {
            full = true;
            break;
        }
    }

    a.cursor = 0;
    a.unsaved = false;
    a.file_vol = vol as i32;
    a.file_dir = dir;
    a.file_name.clear();
    name.iter().for_each(|&c| a.file_name.push(c));

    // Ctrl+S must not replace the file with only a part of it
    if full || odd {
        a.file_vol = -1;
        a.file_name.clear();
    }

    update(a);

    if full {
        crate::status!(c"Too long, only the start is shown  \xb3  Save asks for a new name");
    } else if odd {
        crate::status!(c"Some chars are shown as ?  \xb3  Save asks for a new name");
    }
}

/// The wheel moves like the arrow keys
unsafe extern "C" fn on_wheel(window: *mut Window, steps: i32) {
    let (up, down) = (code::UP, code::DOWN);
    let key = if steps < 0 { up } else { down };

    for _ in 0..steps.unsigned_abs().min(10) * 3 {
        on_key_down(window, Event::key(crate::kernel::event::EVENT_KEY_DOWN, key, 0));
    }
}

/// Every edit makes the text longer or shorter
fn note_edit(a: &mut State, old_len: usize) {
    if a.len != old_len {
        a.unsaved = true;
        a.warning.clear();
    }
}

unsafe extern "C" fn on_key_down(_: *mut Window, event: Event) {
    let a = STATE.get();
    let mods = event.key_mods();

    // F12: Save as, like on Windows (Ctrl+Shift+S is the serial mouse)
    if event.key_code() == code::F12 {
        if fat::drives() == 0 {
            crate::status!(c"Not saved: no FAT disk found");
        } else {
            files::save_dialog(a.file_name.as_bytes(), files::SaveFor::Write);
        }

        return;
    }

    let len = a.len;

    if mods & KEY_MOD_CTRL != 0 {
        match event.key_code() {
            code::S if a.file_vol < 0 => {
                if fat::drives() == 0 {
                    crate::status!(c"Not saved: no FAT disk found");
                } else {
                    files::save_dialog(a.file_name.as_bytes(), SaveFor::Write);
                }
            }
            code::S => {
                let name = a.file_name;
                save(a, a.file_vol as usize, a.file_dir, name.as_bytes());
            }
            code::O => gui_launch_app(files::app_files.get()),
            code::B => {
                if a.insert_bytes(b"****") {
                    a.cursor -= 2;
                }
            }
            code::H => a.toggle_heading(),
            _ => return,
        }

        note_edit(a, len);
        update(a);
        return;
    }

    match event.key_code() {
        code::LEFT => a.cursor = a.cursor.saturating_sub(1),
        code::RIGHT => a.cursor = (a.cursor + 1).min(a.len),
        code::HOME => a.cursor = a.row_start(a.row_of(a.cursor)),
        code::END => a.cursor = a.row_end(a.row_of(a.cursor)),
        code::UP => a.move_rows(-1),
        code::DOWN => a.move_rows(1),
        code::PGUP => a.move_rows(-ROWS),
        code::PGDN => a.move_rows(ROWS),
        code::BKSP if a.cursor > 0 => a.delete_range(a.cursor - 1, a.cursor),
        code::DEL if a.cursor < a.len => a.delete_range(a.cursor, a.cursor + 1),
        code::TAB => {
            a.insert_bytes(b"    ");
        }
        _ => {
            if mods & KEY_MOD_ALT != 0 {
                return;
            }

            let ch = key_char_for_code(event.key_code(), mods);

            if ch != b'\n' && !(b' '..=b'~').contains(&ch) {
                return;
            }

            if !a.insert_bytes(&[ch]) {
                crate::status!(c"The document is full");
            }
        }
    }

    note_edit(a, len);
    update(a);
}

unsafe extern "C" fn on_active_change(window: *mut Window) {
    if (*window).visible != 0 {
        draw_text(STATE.get());
    }

    if (*window).active != 0 {
        crate::status!(c"Ctrl+H: Heading  Ctrl+B: Bold  \xb3  Ctrl+O, Ctrl+S, F12: Save as");
    }
}

unsafe extern "C" fn draw_window(window: *mut Window) {
    let a = STATE.get();
    let t = theme();
    let frame = Rect::new(TEXT_X - 2, TEXT_Y - 2, TEXT_W + 4, TEXT_H + 4);

    gui_window_draw_frame(window, t.widget_bg);
    a.win.border(frame, t.border);
    a.win.border(Rect::new(frame.x + 1, frame.y + 1, frame.width - 2, frame.height - 2), t.card_front_bg);
    gui_window_draw_widgets(window);

    draw_text(a);
    draw_info(a);
}

/// Whether a restart would lose changes
pub fn unsaved() -> bool {
    STATE.is_open() && STATE.get().unsaved
}

unsafe extern "C" fn close_window(window: *mut Window) {
    let a = STATE.get();

    if a.unsaved && !a.warning.again(files::LOSE_CLOSE, c"Changes are not saved  \xb3  Close again to lose them") {
        return;
    }

    STATE.close(window, &app_write);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Write app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.reset();
    a.file_name.clear();
    a.unsaved = false;
    a.warning.clear();
    a.file_vol = -1;
    a.file_dir = 0;

    a.win.init(WIDTH, HEIGHT, c"Write");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_close = Some(close_window);
    a.win.window.on_key_down = Some(on_key_down);
    a.win.window.on_wheel = Some(on_wheel);
    a.win.window.on_active_change = Some(on_active_change);

    app_write.get().main_window = a.win.win();

    E_OK
}
