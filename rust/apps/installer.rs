// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/installer.rs - Installer app, puts GentleOS on a hard disk
//
// Opens by itself when I was pressed while booting from a floppy, a CD or
// a USB key, see base/install.rs.

use crate::base::install;
use crate::base::key::code;
use crate::gui::*;
use crate::kernel::{ata, event::Event};
use crate::os::AppState;

const PADDING: i32 = 12;
const LINE: i32 = 12;
const DISKS_MAX: usize = 4;

const BUTTON_WIDTH: i32 = 120;
const BUTTON_HEIGHT: i32 = 28;

const TITLE_Y: i32 = TITLE_BAR_HEIGHT + PADDING;
const HINT_Y: i32 = TITLE_Y + LINE + 4;
const LIST_Y: i32 = HINT_Y + 2 * LINE + 6;
const ROW: i32 = 14;
const STATUS_Y: i32 = LIST_Y + DISKS_MAX as i32 * ROW + 8;
const BUTTON_Y: i32 = STATUS_Y + LINE + 10;

const WIDTH: i32 = 344;
const HEIGHT: i32 = BUTTON_Y + BUTTON_HEIGHT + PADDING;
const LIST_WIDTH: i32 = WIDTH - 2 * PADDING;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Pick,
    Confirm,
    Working(usize),
    Done,
}

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, 5>,
    list: Widget,
    install_button: Widget,
    restart_button: Widget,
    mode: Mode,
    disk: usize,
    status: Text<48>,
    error: bool,
    warning: super::files::Warning,
}

static STATE: AppSlot<State> = AppSlot::new();

use crate::data::icon_installer;

pub static app_installer: AppState<App> = app(c"Installer", &raw const icon_installer, init_app);

fn disk_count() -> usize {
    ata::count().min(DISKS_MAX)
}

fn set_status(a: &mut State, text: &str, error: bool) {
    a.status = crate::text!(48, "{}", text);
    a.error = error;
}

fn draw(a: &mut State) {
    let t = theme();
    let fg = t.widget_fg;
    let bg = t.widget_bg;
    let dim = t.title_inact_fg;

    a.win.rect(Rect::new(1, TITLE_BAR_HEIGHT, WIDTH - 2, HEIGHT - TITLE_BAR_HEIGHT - 1), bg);
    a.win.text_at(PADDING, TITLE_Y, font_8x8(), c"Install GentleOS/32 Rust Edition", fg, bg);

    if install::image().is_none() {
        a.win.text_at(PADDING, HINT_Y, font_8x8(), c"Boot from the floppy, CD or USB key,", dim, bg);
        a.win.text_at(PADDING, HINT_Y + LINE, font_8x8(), c"and press I while it loads.", dim, bg);
    } else {
        a.win.text_at(PADDING, HINT_Y, font_8x8(), c"Pick a hard disk. All its files", dim, bg);
        a.win.text_at(PADDING, HINT_Y + LINE, font_8x8(), c"will be erased.", dim, bg);
    }

    if disk_count() == 0 {
        a.win.text_at(PADDING, LIST_Y + 3, font_8x8(), c"No hard disks found", fg, bg);
    }

    for i in 0..disk_count() {
        let d = ata::disk(i);
        let model = core::str::from_utf8(ata::model(&d)).unwrap_or("Disk");
        let line = crate::text!(40, "Disk {}: {:.24} {} MB", i + 1, model, d.sectors >> 11);
        let sel = i == a.disk;
        let (lfg, lbg) = if sel { (t.widget_sel_fg, t.widget_sel_bg) } else { (fg, bg) };
        let y = LIST_Y + i as i32 * ROW;

        a.win.rect(Rect::new(PADDING, y, LIST_WIDTH, ROW), lbg);
        a.win.text_at(PADDING + 4, y + 3, font_8x8(), line.as_cstr(), lfg, lbg);
    }

    let color = if a.error { t.alert_fg } else { fg };
    a.win.text_at(PADDING, STATUS_Y, font_8x8(), a.status.as_cstr(), color, bg);

    let working = matches!(a.mode, Mode::Working(_));
    a.install_button.hidden = (working || a.mode == Mode::Done || disk_count() == 0 || install::image().is_none()) as i32;
    a.restart_button.hidden = working as i32;

    a.win.render_all();
    unsafe { gui_window_draw_widgets(a.win.win()) };
}

fn ask(a: &mut State) {
    if a.mode != Mode::Pick || disk_count() == 0 || install::image().is_none() {
        return;
    }

    if ata::disk(a.disk).sectors < install::MIN_SECTORS {
        set_status(a, "This disk is too small, 9 MB at least", true);
    } else {
        a.mode = Mode::Confirm;
        a.status = crate::text!(48, "Erase disk {}? Y: Install  N: Cancel", a.disk + 1);
        a.error = false;
    }

    draw(a);
}

unsafe extern "C" fn on_install_down(widget: *mut Widget, event: Event, pos: Point) {
    gui_button_on_pointer_down(widget, event, pos);
    ask(STATE.get());
}

unsafe extern "C" fn on_restart_down(widget: *mut Widget, event: Event, pos: Point) {
    gui_button_on_pointer_down(widget, event, pos);
    super::files::restart(&mut STATE.get().warning);
}

unsafe extern "C" fn on_list_down(_: *mut Widget, _: Event, pos: Point) {
    let a = STATE.get();
    let i = ((pos.y - LIST_Y) / ROW) as usize;

    if a.mode == Mode::Pick && i < disk_count() {
        a.disk = i;
        draw(a);
    }
}

unsafe extern "C" fn on_key_down(_: *mut Window, event: Event) {
    let a = STATE.get();
    let key = event.key_code();

    match (a.mode, key) {
        (Mode::Pick, code::UP) if a.disk > 0 => a.disk -= 1,
        (Mode::Pick, code::DOWN) if a.disk + 1 < disk_count() => a.disk += 1,
        (Mode::Pick, code::ENTER) => return ask(a),
        (Mode::Confirm, code::Y) => {
            a.mode = Mode::Working(0);
            set_status(a, install::STEPS[0].to_str().unwrap_or(""), false);
        }
        (Mode::Confirm, code::N | code::ESC) => {
            a.mode = Mode::Pick;
            set_status(a, "", false);
        }
        _ => return,
    }

    draw(a);
}

/// One step on each tick, so the window shows which one is running
unsafe extern "C" fn on_tick(_: *mut Window) {
    let a = STATE.get();

    let Mode::Working(step) = a.mode else {
        return;
    };

    if let Err(why) = install::step(a.disk, step) {
        a.mode = Mode::Pick;
        set_status(a, why, true);
    } else if step + 1 < install::STEPS.len() {
        a.mode = Mode::Working(step + 1);
        set_status(a, install::STEPS[step + 1].to_str().unwrap_or(""), false);
    } else {
        a.mode = Mode::Done;
        set_status(a, "Done! Remove the boot disk, restart.", false);
    }

    draw(a);
}

unsafe extern "C" fn draw_window(window: *mut Window) {
    let a = STATE.get();
    gui_window_draw_frame(window, theme().widget_bg);
    draw(a);
}

unsafe extern "C" fn close_window(window: *mut Window) {
    // Not in the middle of writing the disk
    if !matches!(STATE.get().mode, Mode::Working(_)) {
        STATE.close(window, &app_installer);
    }
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Installer app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.win.init(WIDTH, HEIGHT, c"Installer");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_close = Some(close_window);
    a.win.window.on_key_down = Some(on_key_down);
    a.win.window.on_tick = Some(on_tick);

    a.list.rect = Rect::new(PADDING, LIST_Y, LIST_WIDTH, DISKS_MAX as i32 * ROW);
    a.list.hide_border = 1;
    a.list.on_pointer_down = Some(on_list_down);
    a.win.add(&mut a.list);

    gui_button_init(&mut a.install_button);
    a.install_button.rect = Rect::new(PADDING, BUTTON_Y, BUTTON_WIDTH, BUTTON_HEIGHT);
    a.install_button.label = c"Install".as_ptr();
    a.install_button.on_pointer_down = Some(on_install_down);
    a.win.add(&mut a.install_button);

    gui_button_init(&mut a.restart_button);
    a.restart_button.rect = Rect::new(WIDTH - PADDING - BUTTON_WIDTH, BUTTON_Y, BUTTON_WIDTH, BUTTON_HEIGHT);
    a.restart_button.label = c"Restart".as_ptr();
    a.restart_button.on_pointer_down = Some(on_restart_down);
    a.win.add(&mut a.restart_button);

    a.mode = Mode::Pick;

    app_installer.get().main_window = a.win.win();

    E_OK
}
