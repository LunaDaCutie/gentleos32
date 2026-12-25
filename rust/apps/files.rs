// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/files.rs - Files app, to browse the FAT disks
//
// It starts with the list of drives. Open a drive or a folder to go in,
// Up or Backspace to go back. Text files open in Notepad. N makes a
// folder, F2 renames and Del deletes, when disk writing is on.
//
// It's also Notepad's Save dialog: then a name is typed in the line at
// the bottom, and Enter saves in the folder shown.

use super::notepad;
use crate::base::fat::{self, DirEntry};
use crate::base::heap::{heap_alloc, heap_free};
use crate::base::key::{code, key_char_for_code};
use crate::gui::*;
use crate::kernel::event::Event;
use crate::kernel::timer::krn_timer_get_msecs;
use crate::os::AppState;
use crate::text;
use core::ffi::{c_char, CStr};
use core::ptr::null;

const PADDING: i32 = 6;

const CONTENT_X: i32 = PADDING;
const CONTENT_WIDTH: i32 = 352;

const UP_Y: i32 = TITLE_BAR_HEIGHT + PADDING - 1;
const UP_WIDTH: i32 = 40;
const UP_HEIGHT: i32 = 18;
const PATH_X: i32 = CONTENT_X + UP_WIDTH + PADDING;

const LIST_ROWS: i32 = 16;
const LIST_CELL_HEIGHT: i32 = 14;
const LIST_Y: i32 = UP_Y + UP_HEIGHT + PADDING;
const LIST_HEIGHT: i32 = grid_size_spaced(LIST_CELL_HEIGHT, LIST_ROWS, 1);

const PAGE_BUTTON_SIZE: i32 = 15;
const PAGE_BUTTON_GAP: i32 = 4;
const PAGE_BUTTON_Y: i32 = LIST_Y + LIST_HEIGHT + PADDING;
const PAGE_BUTTON_PREV_X: i32 = CONTENT_X + (CONTENT_WIDTH - 2 * PAGE_BUTTON_SIZE - PAGE_BUTTON_GAP) / 2;
const PAGE_BUTTON_NEXT_X: i32 = PAGE_BUTTON_PREV_X + PAGE_BUTTON_SIZE + PAGE_BUTTON_GAP;

const WIDTH: i32 = CONTENT_X + CONTENT_WIDTH + PADDING;
// The line at the bottom, for hints and for typing names
const INPUT_Y: i32 = PAGE_BUTTON_Y + PAGE_BUTTON_SIZE + PADDING;
const INPUT_HEIGHT: i32 = 8;

const HEIGHT: i32 = INPUT_Y + INPUT_HEIGHT + PADDING;

const ENTRIES_MAX: usize = 256;
const DEPTH_MAX: usize = 8;
const DOUBLE_CLICK_MSECS: u32 = 500;

/// Text files bigger than this aren't opened, Notepad holds less anyway
const OPEN_MAX: u32 = 64 * 1024;
/// Sound files and pictures are read whole too
const MEDIA_MAX: u32 = 16 * 1024 * 1024;

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, 6>,
    up_button: Widget,
    list: ListWidget,
    prev_page_button: Widget,
    next_page_button: Widget,

    /// The drive shown, or -1 for the list of drives
    vol: i32,
    /// The folders opened on the drive, and their names for the path
    dirs: [u32; DEPTH_MAX],
    names: [[u8; 16]; DEPTH_MAX],
    depth: usize,

    entries: [DirEntry; ENTRIES_MAX],
    count: usize,

    last_click: (i32, u32),
    mode: Mode,
    save_for: SaveFor,
    /// The name typed, and the one of the entry being renamed or deleted
    input: Text<64>,
    target: Text<72>,
    target_short: [u8; 11],
    label: Text<72>,
    right_label: Text<16>,
}

// What would lose changes, see Warning
pub const LOSE_CLOSE: u8 = 1;
pub const LOSE_OPEN: u8 = 2;
pub const LOSE_NEW: u8 = 3;
pub const LOSE_RESTART: u8 = 4;

/// The second try has to come after a double click, and while the user
/// still knows about the warning
const AGAIN_MIN_MSECS: u32 = 500;
const AGAIN_MAX_MSECS: u32 = 15000;

/// Warns once before unsaved changes are lost, doing it again goes on
pub struct Warning {
    what: u8,
    at: u32,
}

impl Warning {
    pub fn clear(&mut self) {
        self.what = 0;
    }

    /// Whether the user was warned about this just before, else warn now
    pub fn again(&mut self, what: u8, msg: &CStr) -> bool {
        let now = krn_timer_get_msecs();
        let passed = now.wrapping_sub(self.at);

        if self.what == what && (AGAIN_MIN_MSECS..=AGAIN_MAX_MSECS).contains(&passed) {
            self.what = 0;
            return true;
        }

        // A double click doesn't start the wait over
        if self.what != what || passed > AGAIN_MAX_MSECS {
            self.what = what;
            self.at = now;
        }

        unsafe { crate::status!(c"%s", msg.as_ptr()) };
        false
    }
}

/// Restart the PC, after a warning when an app has unsaved changes
pub fn restart(warning: &mut Warning) {
    let apps = [
        (super::notepad::unsaved(), "Notepad"),
        (super::write::unsaved(), "Write"),
        (super::sheet::unsaved(), "Sheet"),
        (super::slides::unsaved(), "Slides"),
        (super::paint::unsaved(), "Paint"),
    ];

    if let Some((_, name)) = apps.iter().find(|a| a.0) {
        // The line is one byte in the font, not UTF-8
        let mut msg = crate::text!(80, "{} has unsaved changes  ", name);
        msg.push(0xb3);
        let _ = core::fmt::Write::write_str(&mut msg, "  Restart again to lose them");

        if !warning.again(LOSE_RESTART, msg.as_cstr()) {
            return;
        }
    }

    crate::kernel::ps2::krn_ps2_reboot();
}

/// The app the Save dialog saves for
#[derive(Clone, Copy, PartialEq)]
pub enum SaveFor {
    Notepad,
    Write,
    Sheet,
    Slides,
    Paint,
}

/// The extension of a file name, in lowercase
fn extension(name: &[u8]) -> Option<&'static [u8]> {
    let dot = name.iter().rposition(|&c| c == b'.')?;
    let ext = &name[dot + 1..];

    [b"md".as_slice(), b"csv", b"sld", b"txt", b"wav", b"bmp"].into_iter().find(|e| ext.eq_ignore_ascii_case(e))
}

/// Save text to a file, with CR LF line ends like DOS and Windows
pub fn save_text(vol: usize, dir: u32, name: &[u8], text: &[u8]) -> Result<(), &'static str> {
    let size = text.len() + text.iter().filter(|&&c| c == b'\n').count();
    let buf = unsafe { heap_alloc(size.max(1), c"Saved file".as_ptr() as *const u8, 0) };

    if buf.is_null() {
        return Err("Not enough memory");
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
    result
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Browse,
    NewFolder,
    Rename,
    Delete,
    /// Notepad's Save dialog
    Save,
}

static STATE: AppSlot<State> = AppSlot::new();

const INPUT_MAX: usize = fat::NAME_MAX;

/// The most chars of a name shown in the list, next to its size
const SHOWN_MAX: usize = 30;

/// A name cut to max chars: its start, or its end while it's typed
pub fn fit(name: &[u8], max: usize, end: bool) -> Text<72> {
    let mut t = Text::new();

    if name.len() <= max {
        name.iter().for_each(|&c| t.push(c));
    } else if end {
        b"..".iter().chain(&name[name.len() + 2 - max..]).for_each(|&c| t.push(c));
    } else {
        name[..max - 2].iter().chain(b"..").for_each(|&c| t.push(c));
    }

    t
}

use crate::data::icon_files;

pub static app_files: AppState<App> = app(c"Files", &raw const icon_files, init_app);

fn lower(c: u8) -> u8 {
    c.to_ascii_lowercase()
}

/// Folders first, then by name, ignoring case
fn before(a: &DirEntry, b: &DirEntry) -> bool {
    if a.is_dir() != b.is_dir() {
        return a.is_dir();
    }

    a.name().iter().map(|&c| lower(c)).lt(b.name().iter().map(|&c| lower(c)))
}

fn sort(entries: &mut [DirEntry]) {
    for i in 1..entries.len() {
        let mut j = i;

        while j > 0 && before(&entries[j], &entries[j - 1]) {
            entries.swap(j, j - 1);
            j -= 1;
        }
    }
}

fn item_count(a: &State) -> usize {
    if a.vol < 0 {
        fat::drives()
    } else {
        a.count
    }
}

/// Read the current folder, and show it from the top
fn load(a: &mut State) {
    if a.vol >= 0 {
        let cluster = if a.depth == 0 { 0 } else { a.dirs[a.depth - 1] };
        a.count = fat::read_dir(a.vol as usize, cluster, &mut a.entries);
        sort(&mut a.entries[..a.count]);
    }

    unsafe {
        gui_list_widget_set_index(&mut a.list, 0);
        gui_list_widget_set_page(&mut a.list, 0);
        gui_list_widget_set_item_count(&mut a.list, item_count(a) as i32);
    }

    draw_path(a);

    // The file to rename or delete was in the folder shown before
    if matches!(a.mode, Mode::Rename | Mode::Delete) {
        set_mode(a, Mode::Browse);
    }

    update_status(a);
}

/// The drive, folder and path shown, if one is
pub fn current_folder() -> Option<(usize, u32, Text<72>)> {
    if !STATE.is_open() {
        return None;
    }

    let a = STATE.get();

    if a.vol < 0 {
        return None;
    }

    let dir = if a.depth == 0 { 0 } else { a.dirs[a.depth - 1] };
    Some((a.vol as usize, dir, path_text(a)))
}

/// Read the folder again, after a file was saved in it
pub unsafe fn refresh() {
    if STATE.is_open() && STATE.get().vol >= 0 {
        let a = STATE.get();
        let (index, page) = (a.list.cur_index, a.list.cur_page);
        load(a);
        gui_list_widget_set_page(&mut a.list, page);
        gui_list_widget_set_index(&mut a.list, index.min(item_count(a) as i32 - 1).max(0));
    }
}

/// Drives came or went: back to the list of drives if this one went
pub unsafe fn drives_changed() {
    if !STATE.is_open() {
        return;
    }

    let a = STATE.get();

    if a.vol >= 0 && !fat::present(a.vol as usize) {
        a.vol = -1;
        a.depth = 0;
    }

    if a.vol < 0 {
        load(a);
    }
}

fn path_text(a: &State) -> Text<72> {
    let mut path = Text::<72>::new();

    if a.vol < 0 {
        "Computer".bytes().for_each(|c| path.push(c));
    } else {
        path.push(fat::volume(a.vol as usize).letter);
        path.push(b':');
        path.push(b'\\');

        for name in &a.names[..a.depth] {
            name.iter().take_while(|&&c| c != 0).for_each(|&c| path.push(c));
            path.push(b'\\');
        }
    }

    path
}

fn draw_path(a: &mut State) {
    let t = theme();
    let rect = Rect::new(PATH_X, UP_Y, CONTENT_X + CONTENT_WIDTH - PATH_X, UP_HEIGHT);
    let path = path_text(a);

    a.win.rect(rect, t.widget_bg);
    a.win.text_cl(rect, 0, font_8x8(), path.as_cstr(), t.widget_fg, t.widget_bg);
    a.win.render(rect);
}

fn draw_input(a: &mut State) {
    let t = theme();
    let rect = Rect::new(CONTENT_X, INPUT_Y, CONTENT_WIDTH, INPUT_HEIGHT);
    let (name, target) = (fit(a.input.as_bytes(), 30, true), fit(a.target.as_bytes(), 20, false));
    let name = core::str::from_utf8(name.as_bytes()).unwrap_or("");
    let target = core::str::from_utf8(target.as_bytes()).unwrap_or("this");

    let line = match a.mode {
        Mode::Browse => text!(80, "N: New folder  F2: Rename  Del: Delete"),
        Mode::NewFolder => text!(80, "New folder: {}_", name),
        Mode::Rename => text!(80, "Rename to: {}_", name),
        Mode::Delete => text!(80, "Delete {}? Y: Yes  N: No", target),
        Mode::Save => text!(80, "Save as: {}_", name),
    };

    let fg = if a.mode == Mode::Browse { t.title_inact_fg } else { t.widget_fg };

    a.win.rect(rect, t.widget_bg);
    a.win.text_at(CONTENT_X, INPUT_Y, font_8x8(), line.as_cstr(), fg, t.widget_bg);
    a.win.render(rect);
}

fn set_mode(a: &mut State, mode: Mode) {
    a.mode = mode;
    draw_input(a);
    update_status(a);
}

fn report(result: Result<(), &'static str>, done: &str) {
    let msg = match result {
        Ok(()) => text!(80, "{}", done),
        Err(why) => text!(80, "{}", why),
    };

    unsafe { crate::status!(c"%s", msg.ptr()) };
}

/// The folder shown, or None in the list of drives
fn here(a: &State) -> Option<(usize, u32)> {
    if a.vol < 0 {
        None
    } else {
        Some((a.vol as usize, if a.depth == 0 { 0 } else { a.dirs[a.depth - 1] }))
    }
}

fn selected(a: &State) -> Option<DirEntry> {
    let i = a.list.cur_index;

    if a.vol < 0 || i < 0 || i as usize >= a.count {
        None
    } else {
        Some(a.entries[i as usize])
    }
}

/// Enter in one of the modes that type a name
fn finish(a: &mut State) {
    let Some((vol, dir)) = here(a) else {
        unsafe { crate::status!(c"Open a drive first") };
        return;
    };

    let name = a.input;
    let name = name.as_bytes();

    if name.is_empty() && a.mode != Mode::Delete {
        return;
    }

    match a.mode {
        Mode::NewFolder => report(fat::make_dir(vol, dir, name), "Folder made"),
        Mode::Rename => report(fat::rename(vol, dir, &a.target_short, name), "Renamed"),
        Mode::Delete => report(fat::delete(vol, dir, &a.target_short), "Deleted"),
        Mode::Save => {
            let (saved, app) = match a.save_for {
                SaveFor::Notepad => (notepad::save_as(vol, dir, name), &notepad::app_notepad),
                SaveFor::Write => (super::write::save_as(vol, dir, name), &super::write::app_write),
                SaveFor::Sheet => (super::sheet::save_as(vol, dir, name), &super::sheet::app_sheet),
                SaveFor::Slides => (super::slides::save_as(vol, dir, name), &super::slides::app_slides),
                SaveFor::Paint => (super::paint::save_as(vol, dir, name), &super::paint::app_paint),
            };

            if !saved {
                return;
            }

            set_mode(a, Mode::Browse);
            unsafe { refresh() };
            unsafe { gui_launch_app(app.get()) };
            return;
        }
        Mode::Browse => {}
    }

    a.mode = Mode::Browse;
    unsafe { refresh() };
    draw_input(a);
}

/// Open Files as the Save dialog of Notepad, with a name to start from
pub unsafe fn save_dialog(name: &[u8], save_for: SaveFor) {
    gui_launch_app(app_files.get());

    if !STATE.is_open() {
        return;
    }

    let a = STATE.get();
    a.save_for = save_for;
    a.input.clear();
    name.iter().take(INPUT_MAX).for_each(|&c| a.input.push(c));
    set_mode(a, Mode::Save);

    if a.vol < 0 && fat::drives() > 0 {
        a.vol = fat::nth(0) as i32;
        a.depth = 0;
        load(a);
    }
}

/// Keys while typing a name, or answering Delete
fn input_key(a: &mut State, event: Event) -> bool {
    let key = event.key_code();

    if a.mode == Mode::Delete {
        match key {
            code::Y => finish(a),
            code::N | code::ESC => set_mode(a, Mode::Browse),
            _ => {}
        }

        return true;
    }

    match key {
        code::ESC => set_mode(a, Mode::Browse),
        code::ENTER if !a.input.as_bytes().is_empty() => finish(a),
        code::BKSP if !a.input.as_bytes().is_empty() => {
            let mut t = Text::<64>::new();
            let b = a.input.as_bytes();
            b[..b.len() - 1].iter().for_each(|&c| t.push(c));
            a.input = t;
            draw_input(a);
        }
        code::UP | code::DOWN | code::PGUP | code::PGDN | code::ENTER | code::BKSP => return false,
        _ => {
            let ch = key_char_for_code(key, event.key_mods());

            if (b' '..=b'~').contains(&ch) && a.input.as_bytes().len() < INPUT_MAX {
                a.input.push(ch);
                draw_input(a);
            }
        }
    }

    true
}

fn update_status(a: &State) {
    if a.win.window.active == 0 {
        return;
    }

    unsafe {
        if a.vol < 0 && fat::drives() == 0 {
            crate::status!(c"No FAT disks found");
        } else if a.mode == Mode::Save {
            crate::status!(c"Type a name, Enter: Save here  \xb3  Esc: Cancel");
        } else if a.mode != Mode::Browse {
            crate::status!(c"Enter: OK  \xb3  Esc: Cancel");
        } else {
            crate::status!(c"Enter or double click: Open  \xb3  Backspace: Up");
        }
    }
}

fn go_up(a: &mut State) {
    if a.depth > 0 {
        a.depth -= 1;
    } else if a.vol >= 0 {
        a.vol = -1;
    } else {
        return;
    }

    load(a);
}

/// Read a small file and show it in Notepad, if it's text
fn open_file(e: &DirEntry) {
    let a = STATE.get();
    let name = e.name();
    let media = matches!(extension(name), Some(b"wav") | Some(b"bmp"));

    if e.size > if media { MEDIA_MAX } else { OPEN_MAX } {
        unsafe { crate::status!(c"%s is too big to open", e.name.as_ptr()) };
        return;
    }

    let size = e.size as usize;
    let buf = unsafe { heap_alloc(size.max(1), c"File".as_ptr() as *const u8, 0) };

    if buf.is_null() {
        unsafe { crate::status!(c"Not enough memory to open %s", e.name.as_ptr()) };
        return;
    }

    let data = unsafe { core::slice::from_raw_parts_mut(buf, size) };

    if !fat::read_file(a.vol as usize, e, data) {
        unsafe { crate::status!(c"Could not read %s", e.name.as_ptr()) };
    } else if media && extension(name) == Some(b"bmp") {
        unsafe { super::pictures::open_bmp(name, data) };
    } else if media {
        unsafe { super::player::open_wav(name, data) };
    } else if !looks_like_text(data) {
        unsafe { crate::status!(c"%s is not a text file", e.name.as_ptr()) };
    } else {
        let dir = if a.depth == 0 { 0 } else { a.dirs[a.depth - 1] };
        let vol = a.vol as usize;

        unsafe {
            match extension(name) {
                Some(b"md") => super::write::open_text(name, data, vol, dir),
                Some(b"csv") => super::sheet::open_csv(name, data, vol, dir),
                Some(b"sld") => super::slides::open_sld(name, data, vol, dir),
                _ => notepad::open_text(name, data, vol, dir),
            }
        }
    }

    unsafe { heap_free(buf) };
}

/// Mostly printable chars at the start, like a text file
fn looks_like_text(data: &[u8]) -> bool {
    let head = &data[..data.len().min(512)];
    let odd = head.iter().filter(|&&c| c < 9 || (c > 13 && c < 32) || c == 127).count();

    odd * 20 <= head.len()
}

fn open(a: &mut State, index: i32) {
    if index < 0 || index as usize >= item_count(a) {
        return;
    }

    if a.vol < 0 {
        a.vol = fat::nth(index as usize) as i32;
        a.depth = 0;
        load(a);
        return;
    }

    let e = a.entries[index as usize];

    if !e.is_dir() {
        open_file(&e);
        return;
    }

    if a.depth == DEPTH_MAX {
        unsafe { crate::status!(c"Too many folders deep") };
        return;
    }

    a.dirs[a.depth] = e.cluster;
    a.names[a.depth] = [0; 16];
    let n = e.len.min(15);
    a.names[a.depth][..n].copy_from_slice(&e.name[..n]);
    a.depth += 1;

    // A folder entry with cluster 0 means the root, in "..", never here
    load(a);
}

unsafe extern "C" fn on_list_select(list: *mut ListWidget, index: i32) {
    let a = STATE.get();
    let now = krn_timer_get_msecs();
    let (last, at) = a.last_click;

    a.last_click = (index, now);

    if a.mode == Mode::Save {
        if let Some(e) = selected(a).filter(|e| !e.is_dir()) {
            a.input.clear();
            e.name().iter().take(INPUT_MAX).for_each(|&c| a.input.push(c));
            draw_input(a);
        }
    }

    if last == index && now.wrapping_sub(at) < DOUBLE_CLICK_MSECS {
        a.last_click = (-1, 0);
        open(a, (*list).cur_index);
    }
}

fn size_text(bytes: u32) -> Text<16> {
    if bytes >= 10 * 1024 * 1024 {
        text!(16, "{} MB  ", bytes >> 20)
    } else if bytes >= 10 * 1024 {
        text!(16, "{} KB  ", bytes >> 10)
    } else {
        text!(16, "{} B  ", bytes)
    }
}

unsafe extern "C" fn list_label(_: *mut ListWidget, index: i32) -> *const c_char {
    let a = STATE.get();

    if index < 0 || index as usize >= item_count(a) {
        return null();
    }

    a.label.clear();

    if a.vol < 0 {
        let v = fat::volume(fat::nth(index as usize));
        a.label = text!(72, "  {}:  ", v.letter as char);
        fat::label(&v).iter().for_each(|&c| a.label.push(c));
    } else {
        let e = &a.entries[index as usize];
        a.label.push(b' ');
        a.label.push(b' ');
        fit(e.name(), SHOWN_MAX, false).as_bytes().iter().for_each(|&c| a.label.push(c));

        if e.is_dir() {
            a.label.push(b'\\');
        }
    }

    a.label.ptr()
}

unsafe extern "C" fn list_right_label(_: *mut ListWidget, index: i32) -> *const c_char {
    let a = STATE.get();

    if index < 0 || index as usize >= item_count(a) {
        return null();
    }

    a.right_label = if a.vol < 0 {
        let v = fat::volume(fat::nth(index as usize));
        match v.size_kb >> 10 {
            mb if mb >= 10000 => text!(16, "{}  {} GB  ", fat::kind_name(v.kind), mb >> 10),
            mb => text!(16, "{}  {} MB  ", fat::kind_name(v.kind), mb),
        }
    } else if a.entries[index as usize].is_dir() {
        text!(16, "Folder  ")
    } else {
        size_text(a.entries[index as usize].size)
    };

    a.right_label.ptr()
}

unsafe extern "C" fn on_up_button_down(widget: *mut Widget, event: Event, pos: Point) {
    go_up(STATE.get());
    gui_button_on_pointer_down(widget, event, pos);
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
    let index = a.list.cur_index;
    let count = item_count(a) as i32;

    if a.mode != Mode::Browse && input_key(a, event) {
        return;
    }

    let select = |a: &mut State, i: i32| {
        if count > 0 {
            let i = i.clamp(0, count - 1);
            gui_list_widget_set_page(&mut a.list, i / a.list.page_size);
            gui_list_widget_set_index(&mut a.list, i);
        }
    };

    match event.key_code() {
        code::UP => select(a, index - 1),
        code::DOWN => select(a, index + 1),
        code::PGUP => select(a, index - LIST_ROWS),
        code::PGDN => select(a, index + LIST_ROWS),
        code::HOME => select(a, 0),
        code::END => select(a, count - 1),
        code::ENTER => open(a, index),
        code::BKSP => go_up(a),
        _ if a.mode != Mode::Browse => {}
        code::N if a.vol >= 0 => {
            a.input.clear();
            set_mode(a, Mode::NewFolder);
        }
        code::F2 | code::DEL => {
            let Some(e) = selected(a) else { return };

            a.target_short = e.short;
            a.target.clear();
            e.name().iter().for_each(|&c| a.target.push(c));
            a.input.clear();

            if event.key_code() == code::F2 {
                e.name().iter().take(INPUT_MAX).for_each(|&c| a.input.push(c));
                set_mode(a, Mode::Rename);
            } else {
                set_mode(a, Mode::Delete);
            }
        }
        _ => {}
    }
}

unsafe extern "C" fn on_active_change(window: *mut Window) {
    if (*window).active != 0 {
        update_status(STATE.get());
    }
}

unsafe extern "C" fn draw_window(window: *mut Window) {
    let a = STATE.get();

    gui_window_draw_frame(window, theme().widget_bg);
    gui_window_draw_widgets(window);
    draw_path(a);
    draw_input(a);
}

unsafe extern "C" fn close_window(window: *mut Window) {
    STATE.close(window, &app_files);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Files app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.vol = -1;
    a.depth = 0;
    a.count = 0;
    a.last_click = (-1, 0);
    a.mode = Mode::Browse;
    a.save_for = SaveFor::Notepad;
    a.input.clear();
    a.target.clear();
    a.label.clear();
    a.right_label.clear();

    a.win.init(WIDTH, HEIGHT, c"Files");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_close = Some(close_window);
    a.win.window.on_key_down = Some(on_key_down);
    a.win.window.on_wheel = Some(on_wheel);
    a.win.window.on_active_change = Some(on_active_change);

    gui_button_init(&mut a.up_button);
    a.up_button.rect = Rect::new(CONTENT_X, UP_Y, UP_WIDTH, UP_HEIGHT);
    a.up_button.label = c"Up".as_ptr();
    a.up_button.on_pointer_down = Some(on_up_button_down);
    a.win.add(&mut a.up_button);

    let l = &mut a.list;
    l.grid = Grid {
        cell_width: CONTENT_WIDTH - 2,
        cell_height: LIST_CELL_HEIGHT,
        cols: 1,
        rows: LIST_ROWS,
        border: 1,
        x: CONTENT_X,
        y: LIST_Y,
    };
    l.widget.font = font_8x8();
    l.get_label = Some(list_label);
    l.get_right_label = Some(list_right_label);
    l.on_select = Some(on_list_select);

    gui_list_widget_init(l);
    gui_list_widget_set_item_count(l, item_count(a) as i32);
    a.win.add(&mut a.list.widget);

    gui_list_widget_init_page_buttons(&mut a.list, &mut a.prev_page_button, &mut a.next_page_button);
    a.prev_page_button.rect = Rect::new(PAGE_BUTTON_PREV_X, PAGE_BUTTON_Y, PAGE_BUTTON_SIZE, PAGE_BUTTON_SIZE);
    a.next_page_button.rect = Rect::new(PAGE_BUTTON_NEXT_X, PAGE_BUTTON_Y, PAGE_BUTTON_SIZE, PAGE_BUTTON_SIZE);
    a.win.add(&mut a.prev_page_button);
    a.win.add(&mut a.next_page_button);

    app_files.get().main_window = a.win.win();

    E_OK
}
