// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/pong.rs - Pong game (was apps/pong.c)
//
// The ball position and speed are kept in 1/16ths of a pixel.

use crate::os::{rand_below, AppState};

const COURT_WIDTH: i32 = 320;
const COURT_HEIGHT: i32 = 200;

const BALL_SIZE: i32 = 8;
const PADDLE_WIDTH: i32 = 8;
const PADDLE_HEIGHT: i32 = 40;
const PADDLE_MARGIN: i32 = 8;
const PADDLE_MAX_Y: i32 = COURT_HEIGHT - PADDLE_HEIGHT;
const PLAYER_X: i32 = PADDLE_MARGIN;
const CPU_X: i32 = COURT_WIDTH - PADDLE_MARGIN - PADDLE_WIDTH;

const SERVE_STEPS: i32 = 40; // 0.8s

const FP: i32 = 16;
const BALL_MAX_X: i32 = (COURT_WIDTH - BALL_SIZE) * FP;
const BALL_MAX_Y: i32 = (COURT_HEIGHT - BALL_SIZE) * FP;
const BALL_START_SPEED: i32 = 3 * FP;
const BALL_MAX_SPEED: i32 = 6 * FP;
const BALL_SPEEDUP: i32 = 3;

const PLAYER_SPEED: i32 = 4;
const CPU_SPEED: i32 = 2;
const WIN_SCORE: i32 = 11;

// What rust_pong_step() returns
const STEP_NOTHING: i32 = 0;
const STEP_POINT: i32 = 1;
const STEP_OVER: i32 = 2;

struct Game {
    player_y: i32,
    cpu_y: i32,
    player_score: i32,
    cpu_score: i32,
    ball_x: i32,
    ball_y: i32,
    ball_vx: i32,
    ball_vy: i32,
    serve_steps: i32,
}

static GAME: AppState<Game> = AppState::new(Game {
    player_y: 0,
    cpu_y: 0,
    player_score: 0,
    cpu_score: 0,
    ball_x: 0,
    ball_y: 0,
    ball_vx: 0,
    ball_vy: 0,
    serve_steps: 0,
});

/// A random number from -n to n
fn rand_spread(n: i32) -> i32 {
    rand_below((2 * n + 1) as u32) as i32 - n
}

impl Game {
    fn serve(&mut self, dir: i32) {
        self.ball_x = BALL_MAX_X / 2;
        self.ball_y = BALL_MAX_Y / 2;
        self.ball_vx = dir * BALL_START_SPEED;
        self.ball_vy = rand_spread(FP);
        self.serve_steps = SERVE_STEPS;
    }

    fn reset(&mut self) {
        self.player_score = 0;
        self.cpu_score = 0;
        self.player_y = PADDLE_MAX_Y / 2;
        self.cpu_y = PADDLE_MAX_Y / 2;
        self.serve(if rand_below(2) == 1 { 1 } else { -1 });
    }

    fn move_cpu(&mut self) {
        // To stay beatable, only react once the ball enters the right half
        if self.ball_vx < 0 || self.ball_x < BALL_MAX_X / 2 {
            return;
        }

        let target = self.ball_y / FP + BALL_SIZE / 2 - PADDLE_HEIGHT / 2;
        let diff = (target - self.cpu_y).clamp(-CPU_SPEED, CPU_SPEED);
        self.cpu_y = (self.cpu_y + diff).clamp(0, PADDLE_MAX_Y);
    }

    fn ball_at_paddle(&self, paddle_y: i32) -> bool {
        let y = self.ball_y / FP;
        y + BALL_SIZE > paddle_y && y < paddle_y + PADDLE_HEIGHT
    }

    fn bounce(&mut self, paddle_y: i32) {
        let speed = (self.ball_vx.abs() + BALL_SPEEDUP).min(BALL_MAX_SPEED);
        let offset = (self.ball_y / FP + BALL_SIZE / 2) - (paddle_y + PADDLE_HEIGHT / 2);

        self.ball_vx = if self.ball_vx < 0 { speed } else { -speed };

        // The further from the paddle center, the steeper the angle. The
        // random part prevents endless rallies along the same line.
        self.ball_vy = offset * 2 + rand_spread(4);
    }

    fn score(&mut self, player_scored: bool) -> i32 {
        if player_scored {
            self.player_score += 1;
        } else {
            self.cpu_score += 1;
        }

        // Serve towards the side that lost the point
        self.serve(if player_scored { 1 } else { -1 });

        if self.player_score >= WIN_SCORE || self.cpu_score >= WIN_SCORE {
            STEP_OVER
        } else {
            STEP_POINT
        }
    }

    fn move_ball(&mut self) -> i32 {
        let left_x = (PLAYER_X + PADDLE_WIDTH) * FP;
        let right_x = (CPU_X - BALL_SIZE) * FP;
        let old_x = self.ball_x;

        if self.serve_steps > 0 {
            self.serve_steps -= 1;
            return STEP_NOTHING;
        }

        self.ball_x += self.ball_vx;
        self.ball_y += self.ball_vy;

        if self.ball_y < 0 {
            self.ball_y = -self.ball_y;
            self.ball_vy = -self.ball_vy;
        } else if self.ball_y > BALL_MAX_Y {
            self.ball_y = 2 * BALL_MAX_Y - self.ball_y;
            self.ball_vy = -self.ball_vy;
        }

        // Only bounce at the moment of crossing the front edge of a paddle
        if old_x >= left_x && self.ball_x < left_x && self.ball_at_paddle(self.player_y) {
            self.ball_x = left_x;
            self.bounce(self.player_y);
        } else if old_x <= right_x && self.ball_x > right_x && self.ball_at_paddle(self.cpu_y) {
            self.ball_x = right_x;
            self.bounce(self.cpu_y);
        } else if self.ball_x < 0 {
            return self.score(false);
        } else if self.ball_x > BALL_MAX_X {
            return self.score(true);
        }

        STEP_NOTHING
    }
}

pub extern "C" fn rust_pong_reset() {
    GAME.get().reset();
}

/// One step of 0.02s, with the keys held: returns 1 when a point was
/// scored, 2 when the game is won
pub extern "C" fn rust_pong_step(key_up: i32, key_down: i32) -> i32 {
    let g = GAME.get();

    g.player_y = (g.player_y + (key_down - key_up) * PLAYER_SPEED).clamp(0, PADDLE_MAX_Y);
    g.move_cpu();
    g.move_ball()
}

/// Positions in pixels: 0 player paddle y, 1 computer paddle y, 2 ball x,
/// 3 ball y
pub extern "C" fn rust_pong_pos(what: i32) -> i32 {
    let g = GAME.get();

    match what {
        0 => g.player_y,
        1 => g.cpu_y,
        2 => g.ball_x / FP,
        _ => g.ball_y / FP,
    }
}

/// Points: 0 for the player, 1 for the computer
pub extern "C" fn rust_pong_score(who: i32) -> i32 {
    let g = GAME.get();
    if who == 0 { g.player_score } else { g.cpu_score }
}

// The window

use crate::base::key::code;
use crate::gui::*;
use crate::kernel::event::Event;
use crate::text;

const HEADER_HEIGHT: i32 = 24;
const HEADER_X: i32 = 1;
const HEADER_Y: i32 = TITLE_BAR_HEIGHT;
const COURT_X: i32 = 1;
const COURT_Y: i32 = HEADER_Y + HEADER_HEIGHT;

const WIDTH: i32 = COURT_X + COURT_WIDTH + 1;
const HEIGHT: i32 = COURT_Y + COURT_HEIGHT + 1;

const NET_WIDTH: i32 = 2;
const NET_DASH: i32 = 8;
const NET_X: i32 = (COURT_WIDTH - NET_WIDTH) / 2;

const STEP_TICKS: u32 = TICK_FREQUENCY * 2 / 100; // 0.02s

#[derive(PartialEq, Clone, Copy)]
enum Phase {
    Ready,
    Playing,
    Paused,
    Over,
}

struct Ui {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, 2>,
    phase: Phase,
    step_ticks: u32,
    key_up: bool,
    key_down: bool,
}

static UI: AppSlot<Ui> = AppSlot::new();

extern "C" {
    static icon_pong: Bitmap;
}

#[no_mangle]
pub static app_pong: AppState<App> = app(c"Pong", &raw const icon_pong, init_app);

fn update_status(a: &Ui) {
    unsafe {
        match a.phase {
            Phase::Ready => gui_status_set(c"Press space to start  \xb3  Move with up/down or w/s".as_ptr()),
            Phase::Playing => gui_status_set(c"First to %d wins  \xb3  Press 'p' to pause".as_ptr(), WIN_SCORE),
            Phase::Paused => gui_status_set(c"Paused  \xb3  Press 'p' to resume".as_ptr()),
            Phase::Over => {
                let winner = if rust_pong_score(0) > rust_pong_score(1) { c"You win!" } else { c"Computer wins!" };
                gui_status_set(c"%s  \xb3  Press space to play again".as_ptr(), winner.as_ptr())
            }
        }
    }
}

fn ball_rect() -> Rect {
    Rect::new(COURT_X + rust_pong_pos(2), COURT_Y + rust_pong_pos(3), BALL_SIZE, BALL_SIZE)
}

fn paddle_rect(x: i32, y: i32) -> Rect {
    Rect::new(COURT_X + x, COURT_Y + y, PADDLE_WIDTH, PADDLE_HEIGHT)
}

fn draw_header(a: &mut Ui) {
    let t = theme();
    let rect = Rect::new(HEADER_X, HEADER_Y, COURT_WIDTH, HEADER_HEIGHT);

    a.win.rect(rect, t.widget_bg);
    a.win.h_seg(HEADER_X, COURT_Y - 1, COURT_WIDTH, t.border);

    let you = text!(16, "You: {}", rust_pong_score(0));
    a.win.text_cl(rect, PADDLE_MARGIN, font_8x16(), you.as_cstr(), t.widget_fg, t.widget_bg);

    let cpu = text!(16, "Computer: {}", rust_pong_score(1));
    a.win.text_cr(rect, PADDLE_MARGIN, font_8x16(), cpu.as_cstr(), t.widget_fg, t.widget_bg);

    a.win.render(rect);
}

/// Draw the net, paddles and ball, without showing them yet
fn draw_objects(a: &mut Ui) {
    let t = theme();
    let mut y = NET_DASH / 2;

    while y < COURT_HEIGHT {
        a.win.rect(Rect::new(COURT_X + NET_X, COURT_Y + y, NET_WIDTH, NET_DASH.min(COURT_HEIGHT - y)), t.border);
        y += NET_DASH * 2;
    }

    a.win.rect(paddle_rect(PLAYER_X, rust_pong_pos(0)), t.widget_fg);
    a.win.rect(paddle_rect(CPU_X, rust_pong_pos(1)), t.widget_fg);
    a.win.rect(ball_rect(), t.widget_fg);
}

fn draw_court(a: &mut Ui) {
    let rect = Rect::new(COURT_X, COURT_Y, COURT_WIDTH, COURT_HEIGHT);

    a.win.rect(rect, theme().widget_bg);
    draw_objects(a);
    a.win.render(rect);
}

/// Draw again only what moved from these places
fn draw_moved(a: &mut Ui, old_player: Rect, old_cpu: Rect, old_ball: Rect) {
    let bg = theme().widget_bg;
    let player = paddle_rect(PLAYER_X, rust_pong_pos(0));
    let cpu = paddle_rect(CPU_X, rust_pong_pos(1));
    let ball = ball_rect();

    a.win.rect(old_player, bg);
    a.win.rect(old_cpu, bg);
    a.win.rect(old_ball, bg);
    draw_objects(a);

    unsafe {
        if player.y != old_player.y {
            a.win.render(gui_rect_enclose(player, old_player));
        }

        if cpu.y != old_cpu.y {
            a.win.render(gui_rect_enclose(cpu, old_cpu));
        }
    }

    if ball.x != old_ball.x || ball.y != old_ball.y {
        a.win.render(old_ball);
        a.win.render(ball);
    }
}

fn start_game(a: &mut Ui) {
    rust_pong_reset();
    a.phase = Phase::Playing;
    draw_header(a);
    draw_court(a);
    update_status(a);
}

unsafe extern "C" fn draw_window(_: *mut Window) {
    let a = UI.get();

    a.win.draw_frame(theme().widget_bg);
    draw_header(a);
    draw_court(a);
}

unsafe extern "C" fn on_tick(window: *mut Window) {
    let a = UI.get();

    if (*window).visible == 0 || a.phase != Phase::Playing {
        return;
    }

    a.step_ticks += 1;

    if a.step_ticks < STEP_TICKS {
        return;
    }

    a.step_ticks = 0;

    let old_player = paddle_rect(PLAYER_X, rust_pong_pos(0));
    let old_cpu = paddle_rect(CPU_X, rust_pong_pos(1));
    let old_ball = ball_rect();

    match rust_pong_step(a.key_up as i32, a.key_down as i32) {
        STEP_OVER => {
            a.phase = Phase::Over;
            update_status(a);
            draw_header(a);
        }
        STEP_POINT => draw_header(a),
        _ => {}
    }

    draw_moved(a, old_player, old_cpu, old_ball);
}

unsafe extern "C" fn on_key_down(_: *mut Window, event: Event) {
    let a = UI.get();

    match event.key_code() {
        code::UP | code::W => a.key_up = true,
        code::DOWN | code::S => a.key_down = true,
        code::SPACE => {
            if a.phase == Phase::Ready || a.phase == Phase::Over {
                start_game(a);
            }
        }
        code::P => {
            if a.phase == Phase::Playing {
                a.phase = Phase::Paused;
            } else if a.phase == Phase::Paused {
                a.phase = Phase::Playing;
            }

            update_status(a);
        }
        _ => {}
    }
}

unsafe extern "C" fn on_key_up(_: *mut Window, event: Event) {
    let a = UI.get();

    match event.key_code() {
        code::UP | code::W => a.key_up = false,
        code::DOWN | code::S => a.key_down = false,
        _ => {}
    }
}

unsafe extern "C" fn on_active_change(window: *mut Window) {
    let a = UI.get();

    if (*window).active != 0 {
        update_status(a);
        return;
    }

    // Key releases only go to the active window
    a.key_up = false;
    a.key_down = false;

    if a.phase == Phase::Playing {
        a.phase = Phase::Paused;
    }
}

unsafe extern "C" fn close_window(window: *mut Window) {
    UI.close(window, &app_pong);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = UI.open(c"Pong app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.win.init(WIDTH, HEIGHT, c"Pong");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_key_down = Some(on_key_down);
    a.win.window.on_key_up = Some(on_key_up);
    a.win.window.on_active_change = Some(on_active_change);
    a.win.window.on_tick = Some(on_tick);
    a.win.window.on_close = Some(close_window);

    a.phase = Phase::Ready;
    rust_pong_reset();

    app_pong.get().main_window = a.win.win();

    E_OK
}
