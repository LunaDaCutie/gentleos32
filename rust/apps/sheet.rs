// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/sheet.rs - Sheet, a simple spreadsheet
//
// 26 columns (A to Z) and 99 rows of cells, each with a number, a text or
// a formula. Formulas start with "=" and have + - * /, brackets, cells
// like B2, and SUM, AVG, MIN, MAX and COUNT of a range like A1:A9. They
// are worked out each time the sheet is drawn. Files are saved as .csv,
// with the formulas, which LibreOffice and Excel open.

use super::files::{self, SaveFor};
use crate::base::fat;
use crate::base::heap::{heap_alloc, heap_free};
use crate::base::key::{code, key_char_for_code, KEY_MOD_ALT, KEY_MOD_CTRL, KEY_MOD_SHIFT};
use crate::gui::*;
use crate::kernel::event::Event;
use crate::os::AppState;
use crate::text;

const COLS: usize = 26;
const ROWS: usize = 99;
const CELL_MAX: usize = 24; // With the final 0, so 23 chars

const PADDING: i32 = 6;
const CHAR_W: i32 = 8;
const ROW_HEADER_W: i32 = 24;
const CELL_W: i32 = 64;
const CELL_H: i32 = 12;
const VIEW_COLS: usize = 7;
const VIEW_ROWS: usize = 20;

const EDIT_Y: i32 = TITLE_BAR_HEIGHT + PADDING;
const EDIT_H: i32 = 12;
const GRID_X: i32 = PADDING;
const GRID_Y: i32 = EDIT_Y + EDIT_H + PADDING;
const GRID_W: i32 = ROW_HEADER_W + VIEW_COLS as i32 * CELL_W + 1;
const GRID_H: i32 = (VIEW_ROWS as i32 + 1) * CELL_H + 1;
const INFO_Y: i32 = GRID_Y + GRID_H + PADDING;
const INFO_H: i32 = 8;

const WIDTH: i32 = GRID_X + GRID_W + PADDING;
const HEIGHT: i32 = INFO_Y + INFO_H + PADDING;

/// A .csv file bigger than this isn't opened
const OPEN_MAX: usize = 32 * 1024;

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, 3>,
    grid: Widget,

    cells: [[u8; CELL_MAX]; COLS * ROWS],
    /// What each cell is worth, see recalc
    values: [Value; COLS * ROWS],
    col: usize,
    row: usize,
    left: usize,
    top: usize,

    editing: bool,
    edit: Text<CELL_MAX>,

    /// Changed since it was opened or saved
    unsaved: bool,
    warning: files::Warning,

    file_name: Text<64>,
    file_vol: i32,
    file_dir: u32,
}

static STATE: AppSlot<State> = AppSlot::new();

use crate::data::icon_sheet;

pub static app_sheet: AppState<App> = app(c"Sheet", &raw const icon_sheet, init_app);

// Working out values

#[derive(Clone, Copy, PartialEq)]
enum Value {
    Empty,
    Number(f64),
    Text,
    Error,
    /// A formula not worked out yet
    Pending,
}

fn cell(a: &State, col: usize, row: usize) -> &[u8] {
    let c = &a.cells[row * COLS + col];
    &c[..c.iter().position(|&b| b == 0).unwrap_or(CELL_MAX)]
}

/// A number like "12", "-3.5" or ".25", all of s
fn parse_number(s: &[u8]) -> Option<f64> {
    let (neg, s) = match s.first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };

    let mut n = 0.0;
    let mut scale = 0.0;
    let mut digits = 0;

    for &c in s {
        match c {
            b'0'..=b'9' if scale == 0.0 => n = n * 10.0 + (c - b'0') as f64,
            b'0'..=b'9' => {
                n += (c - b'0') as f64 * scale;
                scale /= 10.0;
            }
            b'.' if scale == 0.0 => scale = 0.1,
            _ => return None,
        }

        digits += c.is_ascii_digit() as u32;
    }

    if digits == 0 {
        return None;
    }

    Some(if neg { -n } else { n })
}

/// Work out a formula, Pending if it needs a cell which still is
fn formula(a: &State, s: &[u8]) -> Value {
    let mut p = Parser { a, s, at: 0, pending: false };

    match p.expr() {
        _ if p.pending => Value::Pending,
        Some(n) if p.done() && n.is_finite() => Value::Number(n),
        _ => Value::Error,
    }
}

/// Work out all the cells after a change. Formulas wait for the ones they
/// need, those left waiting in the end need each other: a loop.
fn recalc(a: &mut State) {
    let mut waiting = 0;

    for i in 0..COLS * ROWS {
        let s = cell(a, i % COLS, i / COLS);

        a.values[i] = if s.is_empty() {
            Value::Empty
        } else if s[0] == b'=' {
            waiting += 1;
            Value::Pending
        } else {
            parse_number(s).map_or(Value::Text, Value::Number)
        };
    }

    // Down and up in turns, as formulas can need cells above or below
    let mut down = true;

    while waiting > 0 {
        let before = waiting;

        for n in 0..COLS * ROWS {
            let i = if down { n } else { COLS * ROWS - 1 - n };

            if a.values[i] == Value::Pending {
                a.values[i] = formula(a, &cell(a, i % COLS, i / COLS)[1..]);
                waiting -= (a.values[i] != Value::Pending) as usize;
            }
        }

        if waiting == before {
            a.values.iter_mut().filter(|v| **v == Value::Pending).for_each(|v| *v = Value::Error);
            return;
        }

        down = !down;
    }
}

/// Reads and works out a formula, None for an error
struct Parser<'a> {
    a: &'a State,
    s: &'a [u8],
    at: usize,
    pending: bool,
}

impl Parser<'_> {
    fn value(&mut self, col: usize, row: usize) -> Value {
        let v = self.a.values[row * COLS + col];
        self.pending |= v == Value::Pending;
        v
    }

    fn peek(&mut self) -> u8 {
        while self.s.get(self.at) == Some(&b' ') {
            self.at += 1;
        }

        self.s.get(self.at).copied().unwrap_or(0)
    }

    fn done(&mut self) -> bool {
        self.peek() == 0
    }

    fn eat(&mut self, c: u8) -> bool {
        if self.peek() == c {
            self.at += 1;
            true
        } else {
            false
        }
    }

    fn expr(&mut self) -> Option<f64> {
        let mut n = self.term()?;

        loop {
            if self.eat(b'+') {
                n += self.term()?;
            } else if self.eat(b'-') {
                n -= self.term()?;
            } else {
                return Some(n);
            }
        }
    }

    fn term(&mut self) -> Option<f64> {
        let mut n = self.factor()?;

        loop {
            if self.eat(b'*') {
                n *= self.factor()?;
            } else if self.eat(b'/') {
                let d = self.factor()?;

                if d == 0.0 {
                    return None;
                }

                n /= d;
            } else {
                return Some(n);
            }
        }
    }

    fn factor(&mut self) -> Option<f64> {
        let c = self.peek();

        if self.eat(b'-') {
            return Some(-self.factor()?);
        }

        if self.eat(b'(') {
            let n = self.expr()?;
            return self.eat(b')').then_some(n);
        }

        if c.is_ascii_digit() || c == b'.' {
            let start = self.at;

            while self.s.get(self.at).is_some_and(|c| c.is_ascii_digit() || *c == b'.') {
                self.at += 1;
            }

            return parse_number(&self.s[start..self.at]);
        }

        if !c.is_ascii_alphabetic() {
            return None;
        }

        // A name: a function, or a cell like B12
        let start = self.at;

        while self.s.get(self.at).is_some_and(|c| c.is_ascii_alphanumeric()) {
            self.at += 1;
        }

        let name = &self.s[start..self.at];

        if self.eat(b'(') {
            let (c1, r1) = self.cell_ref()?;
            let (c2, r2) = if self.eat(b':') { self.cell_ref()? } else { (c1, r1) };

            if !self.eat(b')') {
                return None;
            }

            return self.function(name, (c1.min(c2), r1.min(r2)), (c1.max(c2), r1.max(r2)));
        }

        let (col, row) = parse_ref(name)?;

        match self.value(col, row) {
            Value::Empty => Some(0.0),
            Value::Number(n) => Some(n),
            _ => None,
        }
    }

    fn cell_ref(&mut self) -> Option<(usize, usize)> {
        self.peek();
        let start = self.at;

        while self.s.get(self.at).is_some_and(|c| c.is_ascii_alphanumeric()) {
            self.at += 1;
        }

        parse_ref(&self.s[start..self.at])
    }

    /// SUM, AVG, MIN, MAX or COUNT of the numbers in a range, text and
    /// empty cells are left out
    fn function(&mut self, name: &[u8], from: (usize, usize), to: (usize, usize)) -> Option<f64> {
        let (mut sum, mut count) = (0.0, 0u32);
        let (mut min, mut max) = (f64::MAX, f64::MIN);

        for row in from.1..=to.1 {
            for col in from.0..=to.0 {
                match self.value(col, row) {
                    Value::Number(n) => {
                        sum += n;
                        count += 1;
                        min = min.min(n);
                        max = max.max(n);
                    }
                    Value::Error | Value::Pending => return None,
                    _ => {}
                }
            }
        }

        let is = |s: &[u8]| name.eq_ignore_ascii_case(s);

        if is(b"SUM") {
            Some(sum)
        } else if is(b"COUNT") {
            Some(count as f64)
        } else if count == 0 {
            None
        } else if is(b"AVG") || is(b"AVERAGE") {
            Some(sum / count as f64)
        } else if is(b"MIN") {
            Some(min)
        } else if is(b"MAX") {
            Some(max)
        } else {
            None
        }
    }
}

/// A cell name like "B12", as its column and row from 0
fn parse_ref(s: &[u8]) -> Option<(usize, usize)> {
    let (&letter, digits) = s.split_first()?;

    if !letter.is_ascii_alphabetic() || digits.is_empty() || digits.len() > 2 || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }

    let row = digits.iter().fold(0, |n, &c| n * 10 + (c - b'0') as usize);

    if row == 0 || row > ROWS {
        return None;
    }

    Some(((letter.to_ascii_uppercase() - b'A') as usize, row - 1))
}

/// A number with at most 2 decimals, like "-12.5"
fn format_number(n: f64) -> Text<16> {
    if n.abs() >= 1e12 {
        return text!(16, "#BIG");
    }

    let cents = (n * 100.0 + if n < 0.0 { -0.5 } else { 0.5 }) as i64;
    let sign = if cents < 0 { "-" } else { "" };
    let (whole, frac) = (cents.unsigned_abs() / 100, cents.unsigned_abs() % 100);

    match frac {
        0 => text!(16, "{}{}", sign, whole),
        f if f % 10 == 0 => text!(16, "{}{}.{}", sign, whole, f / 10),
        f if f < 10 => text!(16, "{}{}.0{}", sign, whole, f),
        f => text!(16, "{}{}.{}", sign, whole, f),
    }
}

// Drawing

fn col_name(col: usize) -> u8 {
    b'A' + col as u8
}

fn draw_edit_line(a: &mut State) {
    let t = theme();
    let rect = Rect::new(GRID_X, EDIT_Y, GRID_W, EDIT_H);
    let name = text!(8, "{}{}", col_name(a.col) as char, a.row + 1);
    let content = if a.editing { a.edit.as_bytes() } else { cell(a, a.col, a.row) };
    let mut line = Text::<40>::new();

    content.iter().for_each(|&c| line.push(c));

    if a.editing {
        line.push(b'_');
    }

    a.win.rect(rect, t.widget_bg);
    a.win.text_at(GRID_X, EDIT_Y + 2, font_8x8(), name.as_cstr(), t.accent, t.widget_bg);
    a.win.text_at(GRID_X + 5 * CHAR_W, EDIT_Y + 2, font_8x8(), line.as_cstr(), t.widget_fg, t.widget_bg);
    a.win.render(rect);
}

fn draw_cell(a: &mut State, col: usize, row: usize) {
    let t = theme();
    let x = GRID_X + ROW_HEADER_W + (col - a.left) as i32 * CELL_W + 1;
    let y = GRID_Y + (row - a.top + 1) as i32 * CELL_H + 1;
    let rect = Rect::new(x, y, CELL_W - 1, CELL_H - 1);
    let selected = col == a.col && row == a.row;
    let (fg, bg) = if selected { (t.accent_fg, t.accent) } else { (t.card_black_fg, t.card_front_bg) };

    a.win.rect(rect, bg);

    let v = a.values[row * COLS + col];
    let shown: Text<CELL_MAX> = match v {
        Value::Empty => return,
        Value::Number(n) => {
            let s = format_number(n);
            let mut out = Text::new();
            s.as_bytes().iter().for_each(|&c| out.push(c));
            out
        }
        Value::Text => {
            let mut out = Text::new();
            cell(a, col, row).iter().for_each(|&c| out.push(c));
            out
        }
        Value::Error | Value::Pending => {
            let mut out = Text::new();
            b"#ERR".iter().for_each(|&c| out.push(c));
            out
        }
    };

    // Numbers go right, text left, cut to fit the cell
    let max = ((CELL_W - 4) / CHAR_W) as usize;
    let s = shown.as_bytes();
    let s = &s[..s.len().min(max)];
    let is_number = matches!(v, Value::Number(_));
    let tx = if is_number { x + CELL_W - 3 - s.len() as i32 * CHAR_W } else { x + 2 };

    for (i, &c) in s.iter().enumerate() {
        a.win.char_at(tx + i as i32 * CHAR_W, y + 2, font_8x8(), c, fg, bg);
    }
}

fn draw_grid(a: &mut State) {
    let t = theme();
    let rect = Rect::new(GRID_X, GRID_Y, GRID_W, GRID_H);

    a.win.rect(rect, t.border);

    // The column letters and the row numbers
    let header = Rect::new(GRID_X + 1, GRID_Y + 1, ROW_HEADER_W - 1, CELL_H - 1);
    a.win.rect(header, t.widget_bg);

    for c in 0..VIEW_COLS {
        let r = Rect::new(GRID_X + ROW_HEADER_W + c as i32 * CELL_W + 1, GRID_Y + 1, CELL_W - 1, CELL_H - 1);
        let name = text!(2, "{}", col_name(a.left + c) as char);
        let fg = if a.left + c == a.col { t.accent } else { t.widget_fg };

        a.win.rect(r, t.widget_bg);
        a.win.text_cc(r, font_8x8(), name.as_cstr(), fg, t.widget_bg);
    }

    for r in 0..VIEW_ROWS {
        let rr = Rect::new(GRID_X + 1, GRID_Y + (r as i32 + 1) * CELL_H + 1, ROW_HEADER_W - 1, CELL_H - 1);
        let num = text!(4, "{}", a.top + r + 1);
        let fg = if a.top + r == a.row { t.accent } else { t.widget_fg };

        a.win.rect(rr, t.widget_bg);
        a.win.text_cc(rr, font_8x8(), num.as_cstr(), fg, t.widget_bg);

        for c in 0..VIEW_COLS {
            draw_cell(a, a.left + c, a.top + r);
        }
    }

    a.win.render(rect);
}

fn draw_info(a: &mut State) {
    let t = theme();
    let rect = Rect::new(GRID_X, INFO_Y, GRID_W, INFO_H);

    a.win.rect(rect, t.widget_bg);
    a.win.text_at(GRID_X, INFO_Y, font_8x8(), c"=A1+B2  =SUM(A1:A9)  AVG MIN MAX COUNT", t.title_inact_fg, t.widget_bg);

    if a.file_vol >= 0 {
        a.win.text_cr(rect, 0, font_8x8(), files::fit(a.file_name.as_bytes(), 14, false).as_cstr(), t.title_inact_fg, t.widget_bg);
    }

    a.win.render(rect);
}

/// Scroll to keep the selected cell in view, and show everything again
fn update(a: &mut State) {
    if a.col < a.left {
        a.left = a.col;
    } else if a.col >= a.left + VIEW_COLS {
        a.left = a.col + 1 - VIEW_COLS;
    }

    if a.row < a.top {
        a.top = a.row;
    } else if a.row >= a.top + VIEW_ROWS {
        a.top = a.row + 1 - VIEW_ROWS;
    }

    draw_edit_line(a);
    draw_grid(a);
}

// Editing

fn set_cell(a: &mut State, col: usize, row: usize, s: &[u8]) {
    let c = &mut a.cells[row * COLS + col];
    let n = s.len().min(CELL_MAX - 1);
    let mut new = [0; CELL_MAX];
    new[..n].copy_from_slice(&s[..n]);

    if *c != new {
        *c = new;
        a.unsaved = true;
        a.warning.clear();
    }
}

fn commit(a: &mut State) {
    if a.editing {
        let s = a.edit;
        set_cell(a, a.col, a.row, s.as_bytes());
        recalc(a);
        a.editing = false;
    }
}

fn move_by(a: &mut State, dc: i32, dr: i32) {
    a.col = (a.col as i32 + dc).clamp(0, COLS as i32 - 1) as usize;
    a.row = (a.row as i32 + dr).clamp(0, ROWS as i32 - 1) as usize;
}

// Files

/// The sheet as CSV, up to the last row and column with something
fn to_csv(a: &State, out: &mut [u8]) -> usize {
    let mut last_col = 0;
    let mut last_row = 0;
    let mut any = false;

    for row in 0..ROWS {
        for col in 0..COLS {
            if !cell(a, col, row).is_empty() {
                last_col = last_col.max(col);
                last_row = row;
                any = true;
            }
        }
    }

    if !any {
        return 0;
    }

    let mut n = 0;
    let mut put = |c: u8| {
        out[n] = c;
        n += 1;
    };

    for row in 0..=last_row {
        for col in 0..=last_col {
            if col > 0 {
                put(b',');
            }

            let s = cell(a, col, row);
            let quote = s.iter().any(|&c| c == b',' || c == b'"');

            if quote {
                put(b'"');
            }

            for &c in s {
                if c == b'"' {
                    put(b'"');
                }

                put(c);
            }

            if quote {
                put(b'"');
            }
        }

        put(b'\n');
    }

    n
}

/// Returns whether it was saved
fn save(a: &mut State, vol: usize, dir: u32, name: &[u8]) -> bool {
    // At most every cell quoted, with its quotes doubled, and a comma
    let size = COLS * ROWS * (CELL_MAX * 2 + 3) + ROWS;
    let buf = unsafe { heap_alloc(size, c"Sheet file".as_ptr() as *const u8, 0) };

    if buf.is_null() {
        unsafe { crate::status!(c"Not enough memory to save") };
        return false;
    }

    let out = unsafe { core::slice::from_raw_parts_mut(buf, size) };
    let len = to_csv(a, out);
    let result = files::save_text(vol, dir, name, &out[..len]);

    unsafe { heap_free(buf) };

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

/// Called by the Save dialog, .csv is added to a name without extension
pub fn save_as(vol: usize, dir: u32, name: &[u8]) -> bool {
    if !STATE.is_open() {
        unsafe { crate::status!(c"Sheet was closed, there is nothing to save") };
        return false;
    }

    let a = STATE.get();
    let mut full = Text::<72>::new();

    name.iter().for_each(|&c| full.push(c));

    if !name.contains(&b'.') {
        b".csv".iter().for_each(|&c| full.push(c));
    }

    save(a, vol, dir, full.as_bytes())
}

/// Open a .csv file from Files, cells past Z or row 99 are left out
pub unsafe fn open_csv(name: &[u8], data: &[u8], vol: usize, dir: u32) {
    if STATE.is_open() {
        let a = STATE.get();

        if a.editing {
            commit(a);
            update(a);
        }

        if a.unsaved && !a.warning.again(files::LOSE_OPEN, c"Sheet has unsaved changes  \xb3  Open again to lose them") {
            return;
        }
    }

    gui_launch_app(app_sheet.get());

    if !STATE.is_open() {
        return;
    }

    let a = STATE.get();
    let mut all = data.len() <= OPEN_MAX;
    let data = &data[..data.len().min(OPEN_MAX)];
    let (mut col, mut row) = (0, 0);
    let mut field = Text::<{ CELL_MAX + 1 }>::new();
    let mut quoted = false;
    let mut odd = false;
    let mut i = 0;

    a.cells.iter_mut().for_each(|c| *c = [0; CELL_MAX]);

    let mut end_field = |a: &mut State, field: &mut Text<{ CELL_MAX + 1 }>, col: usize, row: usize| {
        let there = col < COLS && row < ROWS;

        // Cut off if it's longer than a cell, or outside of the sheet
        all &= field.as_bytes().len() < CELL_MAX && (there || field.as_bytes().is_empty());

        if there {
            set_cell(a, col, row, field.as_bytes());
        }

        field.clear();
    };

    while i < data.len() {
        let c = data[i];

        if quoted {
            if c == b'"' && data.get(i + 1) == Some(&b'"') {
                field.push(b'"');
                i += 1;
            } else if c == b'"' {
                quoted = false;
            } else if (b' '..=b'~').contains(&c) {
                field.push(c);
            } else {
                odd = true;
            }
        } else {
            match c {
                b'"' => quoted = true,
                b',' | b';' => {
                    end_field(a, &mut field, col, row);
                    col += 1;
                }
                b'\n' => {
                    end_field(a, &mut field, col, row);
                    col = 0;
                    row += 1;
                }
                b' '..=b'~' => field.push(c),
                b'\r' => {}
                _ => odd = true,
            }
        }

        i += 1;
    }

    end_field(a, &mut field, col, row);
    recalc(a);

    a.col = 0;
    a.row = 0;
    a.left = 0;
    a.top = 0;
    a.editing = false;
    a.unsaved = false;
    a.file_vol = vol as i32;
    a.file_dir = dir;
    a.file_name.clear();
    name.iter().for_each(|&c| a.file_name.push(c));

    // Ctrl+S must not replace the file with only a part of it
    if !all || odd {
        a.file_vol = -1;
        a.file_name.clear();
    }

    update(a);
    draw_info(a);

    if !all || odd {
        crate::status!(c"Not all of the file fits  \xb3  Save asks for a new name");
    }
}

// The window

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
    let mods = event.key_mods();
    let key = event.key_code();

    // F12: Save as, like on Windows (Ctrl+Shift+S is the serial mouse)
    if event.key_code() == code::F12 {
        commit(a);
        update(a);

        if fat::drives() == 0 {
            crate::status!(c"Not saved: no FAT disk found");
        } else {
            files::save_dialog(a.file_name.as_bytes(), files::SaveFor::Sheet);
        }

        return;
    }

    if mods & KEY_MOD_CTRL != 0 {
        commit(a);

        match key {
            code::S if a.file_vol < 0 => {
                if fat::drives() == 0 {
                    crate::status!(c"Not saved: no FAT disk found");
                } else {
                    files::save_dialog(a.file_name.as_bytes(), SaveFor::Sheet);
                }
            }
            code::S => {
                let name = a.file_name;
                save(a, a.file_vol as usize, a.file_dir, name.as_bytes());
            }
            code::O => gui_launch_app(files::app_files.get()),
            _ => {}
        }

        update(a);
        return;
    }

    match key {
        code::ESC => a.editing = false,
        code::ENTER => {
            commit(a);
            move_by(a, 0, 1);
        }
        code::TAB => {
            commit(a);
            move_by(a, if mods & KEY_MOD_SHIFT != 0 { -1 } else { 1 }, 0);
        }
        code::UP | code::DOWN | code::LEFT | code::RIGHT | code::PGUP | code::PGDN | code::HOME => {
            commit(a);

            match key {
                code::UP => move_by(a, 0, -1),
                code::DOWN => move_by(a, 0, 1),
                code::LEFT => move_by(a, -1, 0),
                code::RIGHT => move_by(a, 1, 0),
                code::PGUP => move_by(a, 0, -(VIEW_ROWS as i32)),
                code::PGDN => move_by(a, 0, VIEW_ROWS as i32),
                _ => {
                    a.col = 0;
                    a.row = 0;
                }
            }
        }
        code::F2 if !a.editing => {
            a.edit.clear();
            let s = cell(a, a.col, a.row);
            let mut t = Text::<CELL_MAX>::new();
            s.iter().for_each(|&c| t.push(c));
            a.edit = t;
            a.editing = true;
        }
        code::DEL if !a.editing => {
            set_cell(a, a.col, a.row, b"");
            recalc(a);
        }
        code::BKSP => {
            if !a.editing {
                a.edit.clear();
                a.editing = true;
            } else {
                let mut t = Text::<CELL_MAX>::new();
                let b = a.edit.as_bytes();
                b[..b.len().saturating_sub(1)].iter().for_each(|&c| t.push(c));
                a.edit = t;
            }
        }
        _ => {
            if mods & KEY_MOD_ALT != 0 {
                return;
            }

            let ch = key_char_for_code(key, mods);

            if !(b' '..=b'~').contains(&ch) {
                return;
            }

            if !a.editing {
                a.edit.clear();
                a.editing = true;
            }

            if a.edit.as_bytes().len() < CELL_MAX - 1 {
                a.edit.push(ch);
            }

            draw_edit_line(a);
            return;
        }
    }

    update(a);
}

/// A click on a cell selects it
unsafe extern "C" fn on_grid_down(_: *mut Widget, _: Event, pos: Point) {
    let a = STATE.get();
    let x = pos.x - GRID_X - ROW_HEADER_W;
    let y = pos.y - GRID_Y - CELL_H;

    if x < 0 || y < 0 {
        return;
    }

    commit(a);
    a.col = (a.left + (x / CELL_W) as usize).min(COLS - 1);
    a.row = (a.top + (y / CELL_H) as usize).min(ROWS - 1);
    update(a);
}

unsafe extern "C" fn on_active_change(window: *mut Window) {
    if (*window).active != 0 {
        crate::status!(c"Type in a cell, Enter: OK  F2: Edit  Del: Clear  \xb3  Ctrl+O, Ctrl+S");
    }
}

unsafe extern "C" fn draw_window(window: *mut Window) {
    let a = STATE.get();

    gui_window_draw_frame(window, theme().widget_bg);
    draw_edit_line(a);
    draw_grid(a);
    draw_info(a);
}

/// Whether a restart would lose changes, a cell being typed too
pub fn unsaved() -> bool {
    STATE.is_open() && (STATE.get().unsaved || STATE.get().editing)
}

unsafe extern "C" fn close_window(window: *mut Window) {
    let a = STATE.get();

    if a.editing {
        commit(a);
        update(a);
    }

    if a.unsaved && !a.warning.again(files::LOSE_CLOSE, c"Changes are not saved  \xb3  Close again to lose them") {
        return;
    }

    STATE.close(window, &app_sheet);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Sheet app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.cells.iter_mut().for_each(|c| *c = [0; CELL_MAX]);
    a.values.fill(Value::Empty);
    a.col = 0;
    a.row = 0;
    a.left = 0;
    a.top = 0;
    a.editing = false;
    a.edit.clear();
    a.file_name.clear();
    a.unsaved = false;
    a.warning.clear();
    a.file_vol = -1;
    a.file_dir = 0;

    a.win.init(WIDTH, HEIGHT, c"Sheet");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_close = Some(close_window);
    a.win.window.on_key_down = Some(on_key_down);
    a.win.window.on_wheel = Some(on_wheel);
    a.win.window.on_active_change = Some(on_active_change);

    a.grid.rect = Rect::new(GRID_X, GRID_Y, GRID_W, GRID_H);
    a.grid.on_pointer_down = Some(on_grid_down);
    a.win.add(&mut a.grid);

    app_sheet.get().main_window = a.win.win();

    E_OK
}
