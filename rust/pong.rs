// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: pong.rs - The physics of the Pong game (apps/pong.c draws it)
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

#[no_mangle]
pub extern "C" fn rust_pong_reset() {
    GAME.get().reset();
}

/// One step of 0.02s, with the keys held: returns 1 when a point was
/// scored, 2 when the game is won
#[no_mangle]
pub extern "C" fn rust_pong_step(key_up: i32, key_down: i32) -> i32 {
    let g = GAME.get();

    g.player_y = (g.player_y + (key_down - key_up) * PLAYER_SPEED).clamp(0, PADDLE_MAX_Y);
    g.move_cpu();
    g.move_ball()
}

/// Positions in pixels: 0 player paddle y, 1 computer paddle y, 2 ball x,
/// 3 ball y
#[no_mangle]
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
#[no_mangle]
pub extern "C" fn rust_pong_score(who: i32) -> i32 {
    let g = GAME.get();
    if who == 0 { g.player_score } else { g.cpu_score }
}
