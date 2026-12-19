// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/racer.rs - Racing game on the pseudo 3D road of the Road
// demo (was apps/racer.c)
//
// Drive as far as possible, avoiding the road blocks. Like the Demos app,
// the frame is drawn in shades and dithered, see apps/shade.rs.

use super::shade::{self, shade, sin, Canvas, Colors};
use crate::base::key::code;
use crate::gui::*;
use crate::kernel::event::Event;
use crate::kernel::speaker::{krn_speaker_play_freq, krn_speaker_stop};
use crate::kernel::timer::krn_timer_get_msecs;
use crate::os::AppState;
use crate::text;
use core::ffi::CStr;

const VIEW_W: i32 = 320;
const VIEW_H: i32 = 200;
const HEADER_H: i32 = 20;

const HEADER_Y: i32 = TITLE_BAR_HEIGHT;
const VIEW_X: i32 = 1;
const VIEW_Y: i32 = HEADER_Y + HEADER_H;

const WIDTH: i32 = VIEW_X + VIEW_W + 1;
const HEIGHT: i32 = VIEW_Y + VIEW_H + 1;

const FRAME_MSECS: u32 = 20;
const MAX_FRAME_MSECS: u32 = 60;
const HEADER_MSECS: u32 = 200;

// The world, in units where the road is 2000 wide
const HORIZON_Y: i32 = VIEW_H * 3 / 8;
const FOCAL: i32 = VIEW_W;
const CAM_HEIGHT: i32 = 1000;
const ROAD_WIDTH: i32 = 1000;
const LANE_X: i32 = ROAD_WIDTH * 2 / 3;
const CAR_Z: i32 = CAM_HEIGHT * FOCAL / (VIEW_H - HORIZON_Y);
const CAR_HALF: i32 = 280;
const MAX_X: i32 = ROAD_WIDTH + 150; // Off the road, but still in the way of the outer lanes

const SIGN_SPACING: u32 = 2400;
const SIGN_COUNT: i32 = 12;

const BLOCK_COUNT: usize = 16;
const BLOCK_HALF: i32 = 300;
const BLOCK_VISIBLE: u32 = 30000;

// Speeds are in 1/256 world units per msec
const SPEED_START_MAX: i32 = 7 * 256;
const SPEED_TOP_MAX: i32 = 12 * 256;
const SPEED_GRASS_MAX: i32 = 3 * 256;
const ACCEL: i32 = 2;
const BRAKE: i32 = 12;
const COAST: i32 = 1;

const LIVES: i32 = 3;
const CRASH_MSECS: i32 = 2000;
const BEEP_MSECS: i32 = 250;

/// Grass dark and light, road dark and light, red, sky top and bottom, hills
const COLORS: Colors = [0x2a7a1a, 0x3fa02a, 0x606068, 0x74747c, 0xd02020, 0x2050c0, 0x90c8f0, 0x6a5a9a];

#[derive(PartialEq, Clone, Copy)]
enum Phase {
    Ready,
    Playing,
    Paused,
    Over,
}

#[derive(Clone, Copy)]
struct Block {
    active: bool,
    z: u32, // Position along the road
    x: i32, // Position across the road
}

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, 2>,
    buf: [u8; (VIEW_W * VIEW_H) as usize],

    phase: Phase,
    last_msecs: u32,
    header_msecs: u32,
    t: u32,
    seed: u32,

    key_left: bool,
    key_right: bool,
    key_up: bool,
    key_down: bool,

    pos: u32,
    scroll: u32,
    speed: i32,
    player_x: i32,
    lives: i32,
    crash_msecs: i32,
    beep_msecs: i32,
    best: u32,

    blocks: [Block; BLOCK_COUNT],
    next_block_z: u32,
}

static STATE: AppSlot<State> = AppSlot::new();

extern "C" {
    static icon_racer: Bitmap;
}

#[no_mangle]
pub static app_racer: AppState<App> = app(c"Racer", &raw const icon_racer, init_app);

/// The speaker knows which app plays by this pointer
fn owner() -> *const u8 {
    &app_racer as *const _ as *const u8
}

impl State {
    fn canvas(&mut self) -> Canvas<'_> {
        Canvas { buf: &mut self.buf, w: VIEW_W, h: VIEW_H }
    }

    /// How much the road bends, from -64 to 64
    fn road_curve(&self) -> i32 {
        sin((self.pos >> 13) as i32) / 4
    }

    /// Where on the screen a point at distance z and x across the road is
    fn screen_x(&self, curve: i32, z: i32, x: i32) -> i32 {
        let r = CAM_HEIGHT * FOCAL / z;
        VIEW_W / 2 + ((curve * ((z - CAR_Z) >> 4) * VIEW_W) >> 16) + (x - self.player_x) * r / CAM_HEIGHT
    }

    fn score(&self) -> u32 {
        self.pos / 100
    }
}

fn draw_road(a: &mut State, curve: i32) {
    let scroll = (a.scroll >> 11) as i32;
    let pos = a.pos;
    let centers: [i32; (VIEW_H - HORIZON_Y) as usize] =
        core::array::from_fn(|i| a.screen_x(curve, CAM_HEIGHT * FOCAL / (i as i32 + 1), 0));
    let mut c = a.canvas();

    // Sky and hills, which slide sideways in the bends
    c.fill_gradient(0, HORIZON_Y, 6);

    for x in 0..VIEW_W {
        let xs = x + scroll;
        let mh = VIEW_H / 9 + ((sin(xs) + (sin(xs * 3 + 40) >> 1)) * (VIEW_H / 12) >> 8);

        for y in (HORIZON_Y - mh).max(0)..HORIZON_Y {
            c.buf[(y * VIEW_W + x) as usize] = shade(8);
        }
    }

    // Each row below the horizon is a slice of the road at some distance
    for y in HORIZON_Y..VIEW_H {
        let r = y - HORIZON_Y + 1;
        let z = CAM_HEIGHT * FOCAL / r;
        let center = centers[(r - 1) as usize];
        let half = ROAD_WIDTH * r / CAM_HEIGHT;
        let rumble = half / 6 + 1;
        let line = half / 24;
        let stripe = ((z as u32).wrapping_add(pos) >> 9) & 1 != 0;

        c.row(y).fill(if stripe { shade(1) } else { shade(2) });
        c.span(y, center - half - rumble, center + half + rumble, if stripe { shade(5) } else { shade(9) });
        c.span(y, center - half, center + half, if stripe { shade(3) } else { shade(4) });

        if stripe {
            c.span(y, center - half / 3 - line, center - half / 3 + line + 1, shade(9));
            c.span(y, center + half / 3 - line, center + half / 3 + line + 1, shade(9));
        }
    }
}

/// Billboards on both sides, from the farthest one
fn draw_signs(a: &mut State, curve: i32) {
    for k in (1..=SIGN_COUNT).rev() {
        let z = k * SIGN_SPACING as i32 - (a.pos % SIGN_SPACING) as i32;
        let side = if (a.pos / SIGN_SPACING + k as u32) & 1 != 0 { 1 } else { -1 };

        if z < 300 {
            continue;
        }

        let r = CAM_HEIGHT * FOCAL / z;
        let ground = HORIZON_Y + r;
        let sx = a.screen_x(curve, z, side * ROAD_WIDTH * 3 / 2);
        let height = 1300 * r / CAM_HEIGHT;
        let half = 500 * r / CAM_HEIGHT;
        let board = 550 * r / CAM_HEIGHT;
        let post = (half / 8).max(1);
        let mut c = a.canvas();

        c.fill_rect(sx - half * 2 / 3 - post, ground - height, sx - half * 2 / 3, ground, 0);
        c.fill_rect(sx + half * 2 / 3, ground - height, sx + half * 2 / 3 + post, ground, 0);
        c.fill_rect(sx - half, ground - height - board, sx + half, ground - height, shade(9));
        c.fill_rect(sx - half + post, ground - height - board + post, sx + half - post, ground - height - post, shade(5));
    }
}

/// The road blocks, from the farthest one
fn draw_blocks(a: &mut State, curve: i32) {
    let mut drawn = [false; BLOCK_COUNT];

    for _ in 0..BLOCK_COUNT {
        let mut far = None;
        let mut far_z = 0;

        for (i, b) in a.blocks.iter().enumerate() {
            let z = b.z.wrapping_sub(a.pos) as i32;

            if b.active && !drawn[i] && z > far_z {
                far = Some(i);
                far_z = z;
            }
        }

        let Some(far) = far else {
            break;
        };

        drawn[far] = true;
        let z = far_z;

        if z > BLOCK_VISIBLE as i32 || z < CAR_Z / 2 {
            continue;
        }

        let r = CAM_HEIGHT * FOCAL / z;
        let ground = HORIZON_Y + r;
        let sx = a.screen_x(curve, z, a.blocks[far].x);
        let half = BLOCK_HALF * r / CAM_HEIGHT + 1;
        let height = 320 * r / CAM_HEIGHT + 1;
        let legs = height / 3;
        let stripe = (half / 3).max(1);
        let leg = (half / 8).max(1);
        let mut c = a.canvas();

        c.fill_rect(sx - half * 3 / 4, ground - legs, sx - half * 3 / 4 + leg, ground, 0);
        c.fill_rect(sx + half * 3 / 4 - leg, ground - legs, sx + half * 3 / 4, ground, 0);

        let mut x = -half;

        while x < half {
            let s = if ((x + half) / stripe) & 1 != 0 { shade(9) } else { shade(5) };
            c.fill_rect(sx + x, ground - height, sx + (x + stripe).min(half), ground - legs, s);
            x += stripe;
        }
    }
}

fn draw_car(a: &mut State, curve: i32) {
    let cw = VIEW_W / 4;
    let ch = cw * 5 / 12;
    let car_x = VIEW_W / 2 - cw / 2 - curve * VIEW_W / 1024;
    let mut car_y = VIEW_H - ch - 2;
    let tire = cw / 6;

    // Blink after a crash
    if a.crash_msecs > 0 && (a.crash_msecs / 100) & 1 != 0 {
        return;
    }

    if a.speed > 0 && (a.t / 70) & 1 != 0 {
        car_y -= 1;
    }

    let mut c = a.canvas();

    c.fill_rect(car_x - 2, VIEW_H - 4, car_x + cw + 2, VIEW_H, 0);
    c.fill_rect(car_x, car_y + ch / 2, car_x + tire, car_y + ch + 1, 0);
    c.fill_rect(car_x + cw - tire, car_y + ch / 2, car_x + cw, car_y + ch + 1, 0);
    c.fill_rect(car_x + tire / 2, car_y + ch / 3, car_x + cw - tire / 2, car_y + ch - 1, shade(5));
    c.fill_rect(car_x + cw / 4, car_y, car_x + cw * 3 / 4, car_y + ch / 3, shade(5));
    c.fill_rect(car_x + cw / 4 + 2, car_y + 1, car_x + cw * 3 / 4 - 2, car_y + ch / 3, shade(7));
    c.fill_rect(car_x + tire / 2 + 1, car_y + ch / 2, car_x + tire + 2, car_y + ch / 2 + 2, shade(9));
    c.fill_rect(car_x + cw - tire - 2, car_y + ch / 2, car_x + cw - tire / 2 - 1, car_y + ch / 2 + 2, shade(9));
}

fn view_rect() -> Rect {
    Rect::new(VIEW_X, VIEW_Y, VIEW_W, VIEW_H)
}

fn draw_message(a: &mut State, line1: &CStr, line2: &CStr) {
    let t = theme();
    let b = Rect::new(VIEW_X + VIEW_W / 2 - 112, VIEW_Y + 36, 224, 48);

    a.win.rect(b, t.widget_bg);
    a.win.border(b, t.border);
    a.win.text_cc(Rect::new(b.x, b.y + 6, b.width, 16), font_8x16(), line1, t.widget_fg, t.widget_bg);
    a.win.text_cc(Rect::new(b.x, b.y + 26, b.width, 16), font_8x16(), line2, t.widget_fg, t.widget_bg);
}

fn draw_view(a: &mut State) {
    let t = theme();

    // While another window is active, the palette belongs to the wallpaper
    if a.win.window.active == 0 {
        a.win.rect(view_rect(), t.widget_bg);
        a.win.text_cc(view_rect(), font_8x16(), c"Click to continue", t.widget_fg, t.widget_bg);
        a.win.render(view_rect());
        return;
    }

    let curve = a.road_curve();

    draw_road(a, curve);
    draw_signs(a, curve);
    draw_blocks(a, curve);
    draw_car(a, curve);

    let start = (VIEW_Y * WIDTH + VIEW_X) as usize;
    shade::blit(&a.buf, &mut a.win.pixels[start..], WIDTH as usize, VIEW_W as usize, VIEW_H as usize, 0);

    match a.phase {
        Phase::Ready => draw_message(a, c"Avoid the road blocks!", c"Press space to start"),
        Phase::Paused => draw_message(a, c"Paused", c"Press 'p' to resume"),
        Phase::Over => {
            let line = text!(32, "Score {} - Space to retry", a.score());
            draw_message(a, c"Game over!", line.as_cstr());
        }
        Phase::Playing => {}
    }

    a.win.render(view_rect());
}

fn draw_header(a: &mut State) {
    let t = theme();
    let rect = Rect::new(VIEW_X, HEADER_Y, VIEW_W, HEADER_H - 1);
    let mut left = Text::<48>::new();

    a.win.rect(rect, t.widget_bg);
    a.win.h_seg(VIEW_X, VIEW_Y - 1, VIEW_W, t.border);

    for i in 0..LIVES {
        left.push(if i < a.lives { 0x03 } else { b'-' });
    }

    let _ = core::fmt::Write::write_fmt(&mut left, format_args!("  Score: {}", a.score()));
    a.win.text_cl(rect, 6, font_8x16(), left.as_cstr(), t.widget_fg, t.widget_bg);

    let right = text!(48, "Best: {}  {:3} km/h", a.best, a.speed * 25 / 256);
    a.win.text_cr(rect, 6, font_8x16(), right.as_cstr(), t.widget_fg, t.widget_bg);

    a.win.render(rect);
}

fn update_status(a: &State) {
    if a.win.window.active != 0 {
        unsafe { gui_status_set(c"\x1b\x1a: Steer  \xb3  \x18: Gas  \xb3  \x19: Brake  \xb3  P: Pause".as_ptr()) };
    }
}

fn stop_beep(a: &mut State) {
    if a.beep_msecs > 0 {
        a.beep_msecs = 0;
        krn_speaker_stop(owner());
    }
}

fn reset_game(a: &mut State) {
    a.pos = 0;
    a.speed = 0;
    a.player_x = 0;
    a.lives = LIVES;
    a.crash_msecs = 0;
    a.next_block_z = 12000;
    a.blocks.iter_mut().for_each(|b| b.active = false);
}

fn start_game(a: &mut State) {
    reset_game(a);
    a.phase = Phase::Playing;
    draw_header(a);
    draw_view(a);
}

/// Put new road blocks ahead, closer together the farther you get
fn add_blocks(a: &mut State) {
    while a.next_block_z < a.pos + BLOCK_VISIBLE {
        let free_lane = (shade::next_random(&mut a.seed) % 3) as i32;
        let lanes = if a.pos > 60000 && shade::next_random(&mut a.seed) & 3 == 0 { 2 } else { 1 };

        // Block 1 or 2 lanes, never the free one
        for lane in 0..lanes {
            let l = (free_lane + 1 + lane) % 3;

            if let Some(b) = a.blocks.iter_mut().find(|b| !b.active) {
                *b = Block { active: true, z: a.next_block_z, x: (l - 1) * LANE_X };
            }
        }

        let gap = (9000 - (a.pos / 100) as i32).max(4500);
        a.next_block_z += (gap + (shade::next_random(&mut a.seed) % 2000) as i32) as u32;
    }
}

fn crash(a: &mut State) {
    a.lives -= 1;
    a.speed = 0;
    a.crash_msecs = CRASH_MSECS;
    a.beep_msecs = BEEP_MSECS;
    krn_speaker_play_freq(110, owner() as *mut u8);

    if a.lives <= 0 {
        a.phase = Phase::Over;
        a.best = a.best.max(a.score());
    }

    draw_header(a);
}

fn move_car(a: &mut State, dt: i32) {
    let curve = a.road_curve();
    let on_grass = a.player_x.abs() > ROAD_WIDTH;
    let old_pos = a.pos;

    let top = if on_grass { SPEED_GRASS_MAX } else { SPEED_TOP_MAX.min(SPEED_START_MAX + (a.pos / 400) as i32) };

    a.speed += if a.key_up { ACCEL * dt } else { -COAST * dt };

    if a.key_down {
        a.speed -= BRAKE * dt;
    }

    if a.speed > top {
        a.speed = top.max(a.speed - BRAKE * dt);
    }

    a.speed = a.speed.max(0);

    // Steering works better at speed, and the bends push outwards
    a.player_x += (a.key_right as i32 - a.key_left as i32) * dt * (256 + a.speed / 3) / 256;
    a.player_x -= curve * (a.speed >> 4) * dt / 4800;
    a.player_x = a.player_x.clamp(-MAX_X, MAX_X);

    a.pos += ((a.speed * dt) as u32) >> 8;
    a.scroll = a.scroll.wrapping_add((curve * (a.speed >> 4) * dt / 96) as u32);

    for i in 0..BLOCK_COUNT {
        let b = a.blocks[i];

        if !b.active {
            continue;
        }

        // Hit when passing the front of the car
        if b.z.wrapping_sub(old_pos) >= CAR_Z as u32
            && b.z.wrapping_sub(a.pos) < (CAR_Z as u32)
            && a.crash_msecs <= 0
            && (b.x - a.player_x).abs() < BLOCK_HALF + CAR_HALF
        {
            a.blocks[i].active = false;
            crash(a);
        }

        if (b.z.wrapping_sub(a.pos) as i32) < CAR_Z / 2 {
            a.blocks[i].active = false;
        }
    }

    add_blocks(a);
}

unsafe extern "C" fn draw_window(_: *mut Window) {
    let a = STATE.get();

    a.win.draw_frame(theme().widget_bg);
    draw_header(a);
    draw_view(a);
}

unsafe extern "C" fn on_tick(window: *mut Window) {
    let a = STATE.get();

    if (*window).visible == 0 || (*window).active == 0 {
        return;
    }

    let now = krn_timer_get_msecs();
    let dt = now.wrapping_sub(a.last_msecs);

    if dt < FRAME_MSECS {
        return;
    }

    a.last_msecs = now;
    let dt = dt.min(MAX_FRAME_MSECS);

    if a.beep_msecs > 0 {
        a.beep_msecs -= dt as i32;

        if a.beep_msecs <= 0 {
            a.beep_msecs = 1;
            stop_beep(a);
        }
    }

    if a.phase != Phase::Playing {
        return;
    }

    a.t += dt;

    if a.crash_msecs > 0 {
        a.crash_msecs -= dt as i32;
    }

    move_car(a, dt as i32);

    if a.phase == Phase::Playing && now.wrapping_sub(a.header_msecs) >= HEADER_MSECS {
        a.header_msecs = now;
        draw_header(a);
    }

    draw_view(a);
}

fn set_key(a: &mut State, key: u8, down: bool) {
    match key {
        code::LEFT | code::A => a.key_left = down,
        code::RIGHT | code::D => a.key_right = down,
        code::UP | code::W => a.key_up = down,
        code::DOWN | code::S => a.key_down = down,
        _ => {}
    }
}

unsafe extern "C" fn on_key_down(_: *mut Window, event: Event) {
    let a = STATE.get();

    set_key(a, event.key_code(), true);

    match event.key_code() {
        code::SPACE if a.phase == Phase::Ready || a.phase == Phase::Over => start_game(a),
        code::P if a.phase == Phase::Playing => {
            a.phase = Phase::Paused;
            draw_view(a);
        }
        code::P if a.phase == Phase::Paused => {
            a.phase = Phase::Playing;
            a.last_msecs = krn_timer_get_msecs();
            draw_view(a);
        }
        _ => {}
    }
}

unsafe extern "C" fn on_key_up(_: *mut Window, event: Event) {
    set_key(STATE.get(), event.key_code(), false);
}

unsafe extern "C" fn on_active_change(window: *mut Window) {
    let a = STATE.get();

    if (*window).active != 0 {
        shade::set_palette(&COLORS);
        a.last_msecs = krn_timer_get_msecs();
        update_status(a);
    } else {
        // Key releases only go to the active window
        a.key_left = false;
        a.key_right = false;
        a.key_up = false;
        a.key_down = false;

        if a.phase == Phase::Playing {
            a.phase = Phase::Paused;
        }

        stop_beep(a);
        gui_wallpaper_restore_colors();
    }

    if (*window).visible != 0 {
        draw_view(a);
    }
}

/// Removing the window makes it inactive, which gives back the colors
unsafe extern "C" fn close_window(window: *mut Window) {
    STATE.close(window, &app_racer);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Racer app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.seed = krn_timer_get_msecs() | 1;
    a.phase = Phase::Ready;

    a.win.init(WIDTH, HEIGHT, c"Racer");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_key_down = Some(on_key_down);
    a.win.window.on_key_up = Some(on_key_up);
    a.win.window.on_active_change = Some(on_active_change);
    a.win.window.on_tick = Some(on_tick);
    a.win.window.on_close = Some(close_window);

    reset_game(a);
    app_racer.get().main_window = a.win.win();

    E_OK
}
