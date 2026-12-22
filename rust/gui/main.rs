// Copyright (c) 2025-2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: gui/main.rs - The GUI main loop and the list of apps (was
// gui/main.c)

use super::fb::{gui_fb_flush, gui_fb_init, gui_planar_init, gui_pointer_init, gui_pointer_move};
use super::splash::gui_splash;
use super::widget::{gui_window_on_pointer_alt, gui_window_on_pointer_down, gui_window_on_pointer_move, gui_window_on_pointer_up};
use super::wm::{gui_wm_add_window, gui_wm_find_window, gui_wm_free_slots, gui_wm_init, gui_wm_on_tick, gui_wm_raise_window, gui_wm_top_window, gui_wm_update_hover};
use super::{status, App, Window, E_OK, E_TOO_MANY_WINDOWS};
use crate::apps::*;
use crate::base::heap::heap_dump;
use crate::base::key::{code, KEY_MOD_CTRL, KEY_MOD_SHIFT};
use crate::kernel::debug::krn_debug_status_cb;
use crate::kernel::event::*;
use crate::kernel::timer::krn_timer_is_cpu_idle;
use crate::kernel::uart::krn_uart_set_mode;
use crate::os::AppState;

/// A window which wants its on_tick called whenever there is nothing else
/// to do, instead of 100 times a second, like Demos with its frame rate
/// unlocked. Null if none.
pub static BUSY_WINDOW: AppState<*mut Window> = AppState::new(null_mut());
use core::ptr::null_mut;

const UART_MODE_MOUSE: i32 = 1;

/// The apps in the launcher, in this order
static APPS: [&AppState<App>; 31] = [
    &about::app_about,
    &clock::app_clock,
    &calendar::app_calendar,
    &calc::app_calc,
    &player::app_player,
    &sounds::app_sounds,
    &keys::app_keys,
    &wallpaper::app_wallpaper,
    &settings::app_settings,
    &notepad::app_notepad,
    &fonts::app_fonts,
    &snake::app_snake,
    &mines::app_mines,
    &tetris::app_tetris,
    &pairs::app_pairs,
    &mahjong::app_mahjong,
    &game2048::app_2048,
    &freecell::app_freecell,
    &klondike::app_klondike,
    &blackjack::app_blackjack,
    &pong::app_pong,
    &demos::app_demos,
    &racer::app_racer,
    &life::app_life,
    &files::app_files,
    &write::app_write,
    &sheet::app_sheet,
    &slides::app_slides,
    &pictures::app_pictures,
    &paint::app_paint,
    &installer::app_installer,
];

pub fn app_count() -> usize {
    APPS.len()
}

pub fn app_at(index: usize) -> *mut App {
    APPS[index].get()
}

unsafe fn launch(app: *mut App) -> i32 {
    if !(*app).main_window.is_null() {
        return gui_wm_add_window((*app).main_window);
    }

    if gui_wm_free_slots() == 0 {
        return E_TOO_MANY_WINDOWS;
    }

    if let Some(init) = (*app).init {
        let err = init();

        if err != E_OK {
            return err;
        }
    }

    crate::kassert!(!(*app).main_window.is_null());

    gui_wm_add_window((*app).main_window)
}

/// Open the app, or bring its window to the top if it's open
pub unsafe fn gui_launch_app(app: *mut App) {
    let err = launch(app);

    if err != E_OK {
        status::set_error(err);
    }
}

/// The keys with Ctrl and Shift which work everywhere
fn handle_key(event: Event) -> bool {
    let mods = event.key_mods();

    if mods & KEY_MOD_CTRL == 0 || mods & KEY_MOD_SHIFT == 0 {
        return false;
    }

    unsafe {
        match event.key_code() {
            code::M => heap_dump(),
            code::D => gui_launch_app(logview::app_logview.get()),
            code::A => gui_launch_app(launcher::app_launcher.get()),
            code::S => {
                let ok = krn_uart_set_mode(UART_MODE_MOUSE) != 0;
                status::set(if ok { c"Serial mouse activated" } else { c"Serial port unavailable" });
            }
            _ => return false,
        }
    }

    true
}

/// Called by the kernel once it's ready, never returns
/// Every quarter of a second: USB devices plugged in or taken out
fn check_usb() {
    static TICKS: AppState<u32> = AppState::new(0);
    let ticks = TICKS.get();
    *ticks += 1;

    if *ticks < 25 {
        return;
    }

    *ticks = 0;
    let (news, drives_changed) = crate::kernel::usb::krn_usb_hotplug();

    if drives_changed {
        unsafe { crate::apps::files::drives_changed() };
    }

    if let Some(news) = news {
        unsafe { crate::status!(c"%s", news.as_ptr()) };
    }
}

pub fn gui_main() -> ! {
    let mut event = Event::EMPTY;
    let mut pressed_window: *mut Window = null_mut();

    gui_fb_init();
    gui_planar_init();
    gui_splash();
    gui_pointer_init();
    super::config::config_load();
    gui_wm_init();

    // I was pressed while booting, to install GentleOS on a hard disk
    if crate::base::install::image().is_some() {
        unsafe { gui_launch_app(crate::apps::installer::app_installer.get()) };
    }

    gui_fb_flush();

    *krn_debug_status_cb.get() = Some(status::set_alert);

    loop {
        if krn_event_count() == 0 {
            let busy = *BUSY_WINDOW.get();

            if !busy.is_null() {
                if let Some(on_tick) = unsafe { (*busy).on_tick } {
                    unsafe { on_tick(busy) };
                    continue;
                }
            }

            krn_timer_is_cpu_idle.write(1);
            crate::os::hlt();
            krn_timer_is_cpu_idle.write(0);
            continue;
        }

        if unsafe { krn_event_pop(&mut event) } != 0 {
            continue;
        }

        let (x, y) = (event.pointer_x(), event.pointer_y());

        unsafe {
            match event.kind {
                EVENT_TIMER_TICK => {
                    gui_wm_on_tick();
                    check_usb();
                }
                EVENT_POINTER_DOWN => {
                    gui_pointer_move(x, y);

                    let w = gui_wm_find_window(x, y);

                    if !w.is_null() {
                        pressed_window = w;
                        gui_wm_raise_window(w);
                        gui_window_on_pointer_down(w, event);
                    }
                }
                EVENT_POINTER_MOVE => {
                    gui_pointer_move(x, y);

                    if !pressed_window.is_null() {
                        gui_window_on_pointer_move(pressed_window, event);
                    } else {
                        gui_wm_update_hover(x, y);
                    }
                }
                EVENT_POINTER_UP => {
                    gui_pointer_move(x, y);

                    if !pressed_window.is_null() {
                        gui_window_on_pointer_up(pressed_window, event);
                    }

                    pressed_window = null_mut();
                    gui_wm_update_hover(x, y);
                }
                EVENT_POINTER_ALT => {
                    gui_pointer_move(x, y);

                    let w = gui_wm_find_window(x, y);

                    if !w.is_null() && pressed_window.is_null() {
                        gui_wm_raise_window(w);
                        gui_window_on_pointer_alt(w, event);
                    }
                }
                EVENT_POINTER_WHEEL => {
                    let p = super::fb::gui_pointer_pos();
                    let w = gui_wm_find_window(p.x, p.y);

                    if !w.is_null() && pressed_window.is_null() {
                        if let Some(f) = (*w).on_wheel {
                            f(w, event.wheel_steps());
                        }
                    }
                }
                EVENT_KEY_DOWN => {
                    let w = gui_wm_top_window();

                    if !handle_key(event) && !w.is_null() {
                        if let Some(f) = (*w).on_key_down {
                            f(w, event);
                        }
                    }
                }
                EVENT_KEY_UP => {
                    let w = gui_wm_top_window();

                    if !w.is_null() {
                        if let Some(f) = (*w).on_key_up {
                            f(w, event);
                        }
                    }
                }
                _ => {}
            }
        }

        if krn_event_count() == 0 {
            gui_fb_flush();
        }
    }
}
