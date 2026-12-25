// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/notepad.rs - Simple text editor (was apps/notepad.c)
//
// Files opens text files in it, see open_text(). Ctrl+S saves the text as
// a .txt file: back to the file it came from, or under a new name, in the
// folder shown in Files (or C:\).
//
// The text is one buffer of chars. Rows are the lines as shown: a line
// longer than the window wraps onto the next row.

use crate::os::AppState;

const TEXT_MAX: usize = 8000;
const COLS: usize = 64;

// Cursor moves, see rust_notepad_move()
const MOVE_LEFT: i32 = 0;
const MOVE_RIGHT: i32 = 1;
const MOVE_HOME: i32 = 2;
const MOVE_END: i32 = 3;

struct Editor {
    text: [u8; TEXT_MAX],
    len: usize,
    cursor: usize,
    row_starts: [u16; TEXT_MAX + 1],
    rows: usize,
}

static EDITOR: AppState<Editor> = AppState::new(Editor {
    text: [0; TEXT_MAX],
    len: 0,
    cursor: 0,
    row_starts: [0; TEXT_MAX + 1],
    rows: 0, // all zeros keeps the buffer out of the disk image, see reset
});

impl Editor {
    fn find_rows(&mut self) {
        let mut col = 0;

        self.rows = 1;
        self.row_starts[0] = 0;

        for i in 0..self.len {
            // A full row wraps, the rest of the line goes on the next one
            if col == COLS {
                self.row_starts[self.rows] = i as u16;
                self.rows += 1;
                col = 0;
            }

            if self.text[i] == b'\n' {
                self.row_starts[self.rows] = (i + 1) as u16;
                self.rows += 1;
                col = 0;
            } else {
                col += 1;
            }
        }
    }

    fn row_of(&self, pos: usize) -> usize {
        let mut row = 0;

        while row + 1 < self.rows && self.row_starts[row + 1] as usize <= pos {
            row += 1;
        }

        row
    }

    fn row_start(&self, row: usize) -> usize {
        self.row_starts[row.min(self.rows.max(1) - 1)] as usize
    }

    /// Where a row ends: before its newline, or where it wraps
    fn row_end(&self, row: usize) -> usize {
        if row + 1 >= self.rows {
            return self.len;
        }

        let next = self.row_starts[row + 1] as usize;

        if self.text[next - 1] == b'\n' {
            next - 1
        } else {
            next
        }
    }

    fn insert(&mut self, ch: u8) -> bool {
        if self.len >= TEXT_MAX {
            return false;
        }

        self.text.copy_within(self.cursor..self.len, self.cursor + 1);
        self.text[self.cursor] = ch;
        self.cursor += 1;
        self.len += 1;
        self.find_rows();
        true
    }

    fn delete_at(&mut self, pos: usize) {
        if pos >= self.len {
            return;
        }

        self.text.copy_within(pos + 1..self.len, pos);
        self.len -= 1;

        if self.cursor > pos {
            self.cursor -= 1;
        }

        self.find_rows();
    }

    fn move_rows(&mut self, delta: i32) {
        let row = self.row_of(self.cursor);
        let col = self.cursor - self.row_start(row);
        let target = (row as i32 + delta).clamp(0, self.rows.max(1) as i32 - 1) as usize;

        self.cursor = (self.row_start(target) + col).min(self.row_end(target));
    }
}

pub extern "C" fn rust_notepad_reset() {
    let e = EDITOR.get();

    e.len = 0;
    e.cursor = 0;
    e.find_rows();
}

/// Type a char at the cursor, return 0 when the text is full
pub extern "C" fn rust_notepad_insert(ch: u8) -> i32 {
    EDITOR.get().insert(ch) as i32
}

/// Backspace: delete the char before the cursor
pub extern "C" fn rust_notepad_backspace() {
    let e = EDITOR.get();

    if e.cursor > 0 {
        e.delete_at(e.cursor - 1);
    }
}

/// Delete: delete the char at the cursor
pub extern "C" fn rust_notepad_delete() {
    let e = EDITOR.get();
    e.delete_at(e.cursor);
}

/// Move the cursor: 0 left, 1 right, 2 to the start of the row, 3 to its end
pub extern "C" fn rust_notepad_move(how: i32) {
    let e = EDITOR.get();
    let row = e.row_of(e.cursor);

    e.cursor = match how {
        MOVE_LEFT => e.cursor.saturating_sub(1),
        MOVE_RIGHT => (e.cursor + 1).min(e.len),
        MOVE_HOME => e.row_start(row),
        MOVE_END => e.row_end(row),
        _ => e.cursor,
    };
}

/// Move the cursor up (negative) or down by rows, keeping its column
pub extern "C" fn rust_notepad_move_rows(delta: i32) {
    EDITOR.get().move_rows(delta);
}

pub extern "C" fn rust_notepad_text() -> *const u8 {
    EDITOR.get().text.as_ptr()
}

pub extern "C" fn rust_notepad_len() -> i32 {
    EDITOR.get().len as i32
}

pub extern "C" fn rust_notepad_cursor() -> i32 {
    EDITOR.get().cursor as i32
}

pub extern "C" fn rust_notepad_rows() -> i32 {
    EDITOR.get().rows as i32
}

pub extern "C" fn rust_notepad_row_of(pos: i32) -> i32 {
    EDITOR.get().row_of(pos.max(0) as usize) as i32
}

pub extern "C" fn rust_notepad_row_start(row: i32) -> i32 {
    EDITOR.get().row_start(row.max(0) as usize) as i32
}

pub extern "C" fn rust_notepad_row_end(row: i32) -> i32 {
    EDITOR.get().row_end(row.max(0) as usize) as i32
}

// The window

use crate::base::key::{code, key_char_for_code, KEY_MOD_ALT, KEY_MOD_CTRL};
use crate::gui::*;
use crate::kernel::event::Event;
use crate::base::fat;
use crate::base::heap::{heap_alloc, heap_free};
use crate::text;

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

const TAB_SPACES: usize = 4;

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, 2>,
    top: i32, // The first row shown
    /// Changed since it was opened or saved
    unsaved: bool,
    warning: super::files::Warning,

    file_name: Text<64>,
    /// Where the file is: its drive, or -1 if not saved yet, and folder
    file_vol: i32,
    file_dir: u32,
}

static STATE: AppSlot<State> = AppSlot::new();

use crate::data::icon_notepad;

pub static app_notepad: AppState<App> = app(c"Notepad", &raw const icon_notepad, init_app);

fn draw_info(a: &mut State) {
    let t = theme();
    let rect = Rect::new(PADDING, INFO_Y, WIDTH - 2 * PADDING, INFO_H);
    let cursor = rust_notepad_cursor();
    let row = rust_notepad_row_of(cursor);
    let info = text!(
        64,
        "Ln {}, Col {}   {}/{} chars",
        row + 1,
        cursor - rust_notepad_row_start(row) + 1,
        rust_notepad_len(),
        TEXT_MAX
    );

    a.win.rect(rect, t.widget_bg);


    a.win.text_at(PADDING, INFO_Y, font_8x8(), info.as_cstr(), t.widget_fg, t.widget_bg);

    let note = if a.file_vol < 0 {
        text!(64, "Ctrl+S: Save")
    } else {
        text!(64, "{}  Ctrl+S: Save", core::str::from_utf8(super::files::fit(a.file_name.as_bytes(), 18, false).as_bytes()).unwrap_or("File"))
    };

    a.win.text_cr(rect, 0, font_8x8(), note.as_cstr(), t.title_inact_fg, t.widget_bg);
    a.win.render(rect);
}

fn draw_text(a: &mut State) {
    let t = theme();
    let rect = Rect::new(TEXT_X, TEXT_Y, TEXT_W, TEXT_H);
    let text = rust_notepad_text();
    let cursor = rust_notepad_cursor();
    let rows = rust_notepad_rows();
    let active = a.win.window.active != 0;

    a.win.rect(rect, t.card_front_bg);

    for row in 0..ROWS.min(rows - a.top) {
        let start = rust_notepad_row_start(a.top + row);
        let end = rust_notepad_row_end(a.top + row);

        for i in start..=end {
            let x = TEXT_X + (i - start) * CHAR_W;
            let is_cursor = i == cursor && active;

            if (i == end && !is_cursor) || x + CHAR_W > TEXT_X + TEXT_W {
                break;
            }

            let ch = if i < end { unsafe { *text.add(i as usize) } } else { b' ' };
            let (fg, bg) = if is_cursor { (t.accent_fg, t.accent) } else { (t.card_black_fg, t.card_front_bg) };

            a.win.char_at(x, TEXT_Y + row * CHAR_H, font_8x16(), ch, fg, bg);
        }
    }

    a.win.render(rect);
}

/// Scroll to keep the cursor in view, and show the changes
fn update(a: &mut State) {
    let row = rust_notepad_row_of(rust_notepad_cursor());

    if row < a.top {
        a.top = row;
    } else if row >= a.top + ROWS {
        a.top = row - ROWS + 1;
    }

    a.top = a.top.min(rust_notepad_rows() - 1).max(0);

    draw_text(a);
    draw_info(a);
}

fn insert(ch: u8) {
    if rust_notepad_insert(ch) == 0 {
        unsafe { crate::status!(c"Notepad is full") };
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

unsafe extern "C" fn on_key_down(_: *mut Window, event: Event) {
    let a = STATE.get();

    // F12: Save as, like on Windows (Ctrl+Shift+S is the serial mouse)
    if event.key_code() == code::F12 {
        if crate::base::fat::drives() == 0 {
            crate::status!(c"Not saved: no FAT disk found");
        } else {
            super::files::save_dialog(a.file_name.as_bytes(), super::files::SaveFor::Notepad);
        }

        return;
    }

    if event.key_mods() & KEY_MOD_CTRL != 0 {
        match event.key_code() {
            code::S => start_save(a),
            code::O => {
                gui_launch_app(super::files::app_files.get());
            }
            _ => {}
        }

        if matches!(event.key_code(), code::S | code::O) {
            return;
        }
    }

    let len = rust_notepad_len();

    match event.key_code() {
        code::LEFT => rust_notepad_move(MOVE_LEFT),
        code::RIGHT => rust_notepad_move(MOVE_RIGHT),
        code::HOME => rust_notepad_move(MOVE_HOME),
        code::END => rust_notepad_move(MOVE_END),
        code::UP => rust_notepad_move_rows(-1),
        code::DOWN => rust_notepad_move_rows(1),
        code::PGUP => rust_notepad_move_rows(-ROWS),
        code::PGDN => rust_notepad_move_rows(ROWS),
        code::BKSP => rust_notepad_backspace(),
        code::DEL => rust_notepad_delete(),
        code::TAB => (0..TAB_SPACES).for_each(|_| insert(b' ')),
        _ => {
            if event.key_mods() & (KEY_MOD_CTRL | KEY_MOD_ALT) != 0 {
                return;
            }

            let ch = key_char_for_code(event.key_code(), event.key_mods());

            if ch == b'\n' || (b' '..=b'~').contains(&ch) {
                insert(ch);
            } else {
                return;
            }
        }
    }

    // Every edit makes the text longer or shorter
    if rust_notepad_len() != len {
        a.unsaved = true;
        a.warning.clear();
    }

    update(a);
}

/// Save the text to a file, with CR LF line ends like DOS and Windows
/// Returns whether it was saved
fn save(a: &mut State, vol: usize, dir: u32, name: &[u8]) -> bool {
    let e = EDITOR.get();
    let text = &e.text[..e.len];
    let lines = text.iter().filter(|&&c| c == b'\n').count();
    let size = text.len() + lines;
    let buf = unsafe { heap_alloc(size.max(1), c"Notepad file".as_ptr() as *const u8, 0) };

    if buf.is_null() {
        unsafe { crate::status!(c"Not enough memory to save") };
        return false;
    }

    let data = unsafe { core::slice::from_raw_parts_mut(buf, size) };
    let mut n = 0;

    for &c in text {
        if c == b'\n' {
            data[n] = b'\r';
            n += 1;
        }

        data[n] = c;
        n += 1;
    }

    let result = fat::write_file(vol, dir, name, data);
    unsafe { heap_free(buf) };

    let saved = result.is_ok();

    match result {
        Ok(()) => {
            a.unsaved = false;
            a.file_vol = vol as i32;
            a.file_dir = dir;
            a.file_name.clear();
            name.iter().for_each(|&c| a.file_name.push(c));

            let shown = core::str::from_utf8(name).unwrap_or("the file");
            let msg = text!(80, "Saved {}", shown);
            unsafe { crate::status!(c"%s", msg.ptr()) };
            unsafe { super::files::refresh() };
        }
        Err(why) => {
            let msg = text!(80, "Not saved: {}", why);
            unsafe { crate::status!(c"%s", msg.ptr()) };
        }
    }

    draw_info(a);
    saved
}

/// Ctrl+S: save to the file the text came from, or ask for a name in
/// Files, which works as the Save dialog
fn start_save(a: &mut State) {
    if a.file_vol >= 0 {
        let name = a.file_name;
        save(a, a.file_vol as usize, a.file_dir, name.as_bytes());
    } else if fat::drives() == 0 {
        unsafe { crate::status!(c"Not saved: no FAT disk found") };
    } else {
        unsafe { super::files::save_dialog(a.file_name.as_bytes(), super::files::SaveFor::Notepad) };
    }
}

/// Called by the Save dialog: save in the folder picked, .txt is added
/// to a name without an extension
pub fn save_as(vol: usize, dir: u32, name: &[u8]) -> bool {
    if !STATE.is_open() {
        unsafe { crate::status!(c"Notepad was closed, there is nothing to save") };
        return false;
    }

    let a = STATE.get();
    let mut full = Text::<72>::new();

    name.iter().for_each(|&c| full.push(c));

    if !name.contains(&b'.') {
        b".txt".iter().for_each(|&c| full.push(c));
    }

    save(a, vol, dir, full.as_bytes())
}

/// Open the text of a file in Notepad, in place of what was there. It is
/// saved back to vol and dir.
pub unsafe fn open_text(name: &[u8], data: &[u8], vol: usize, dir: u32) {
    if STATE.is_open() {
        let a = STATE.get();

        if a.unsaved && !a.warning.again(super::files::LOSE_OPEN, c"Notepad has unsaved changes  \xb3  Open again to lose them") {
            return;
        }
    }

    gui_launch_app(app_notepad.get());

    if !STATE.is_open() {
        return;
    }

    let a = STATE.get();
    let mut full = false;
    let mut odd = false;

    rust_notepad_reset();

    for &c in data {
        let ok = match c {
            b'\r' => true,
            b'\t' => (0..TAB_SPACES).all(|_| rust_notepad_insert(b' ') != 0),
            b'\n' | b' '..=b'~' => rust_notepad_insert(c) != 0,
            _ => {
                odd = true;
                rust_notepad_insert(b'?') != 0
            }
        };

        if !ok {
            full = true;
            break;
        }
    }

    EDITOR.get().cursor = 0;
    a.top = 0;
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

unsafe extern "C" fn on_active_change(window: *mut Window) {
    if (*window).visible != 0 {
        draw_text(STATE.get());
    }

    if (*window).active != 0 {
        crate::status!(c"Type to write  \xb3  Ctrl+O: Open  Ctrl+S: Save  F12: Save as");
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

    if a.unsaved && !a.warning.again(super::files::LOSE_CLOSE, c"Changes are not saved  \xb3  Close again to lose them") {
        return;
    }

    STATE.close(window, &app_notepad);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Notepad app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    rust_notepad_reset();
    a.file_name.clear();
    a.unsaved = false;
    a.warning.clear();
    a.file_vol = -1;
    a.file_dir = 0;

    a.win.init(WIDTH, HEIGHT, c"Notepad");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_close = Some(close_window);
    a.win.window.on_key_down = Some(on_key_down);
    a.win.window.on_wheel = Some(on_wheel);
    a.win.window.on_active_change = Some(on_active_change);

    app_notepad.get().main_window = a.win.win();

    E_OK
}
