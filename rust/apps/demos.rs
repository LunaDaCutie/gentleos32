// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/demos.rs - Graphics demos, in the style of the old demoscene
// and of the pseudo 3D arcade games (was apps/demos.c)
//
// The demos draw shades into a small buffer, which is dithered to the
// window, see apps/shade.rs.

use super::shade::{self, cos, shade, sin, Canvas, Colors, SHADE_MAX};
use crate::base::key::code;
use crate::gui::*;
use crate::kernel::event::Event;
use crate::kernel::timer::krn_timer_get_precise_msecs as krn_timer_get_msecs;
use crate::os::AppState;
use crate::text;
use core::ffi::CStr;

const VIEW_W: i32 = 256;
const VIEW_H: i32 = 160;
const HEADER_H: i32 = 20;

const HEADER_Y: i32 = TITLE_BAR_HEIGHT;
const VIEW_X: i32 = 1;
const VIEW_Y: i32 = HEADER_Y + HEADER_H;

const WIDTH: i32 = VIEW_X + VIEW_W + 1;
const HEIGHT: i32 = VIEW_Y + VIEW_H + 1;

const VIEW_SIZE: usize = (VIEW_W * VIEW_H) as usize;

const FRAME_MSECS: u32 = 20; // At most 50 frames per second
const MAX_FRAME_MSECS: u32 = 100; // Slow machines get slow motion instead of jumps
const AUTO_MSECS: u32 = 15000; // How long each demo runs in the auto mode

const STAR_COUNT: usize = 320;
const STAR_FAR: i32 = 1024;
const TEX_SIZE: usize = 64;
const TEXT_W: usize = 64;
const TEXT_H: usize = 16;
const NOISE_SIZE: usize = 1024;

/// atan(i / 32), in 1/256 of a full circle
const ATAN_TABLE: [u8; 33] = [
    0, 1, 3, 4, 5, 6, 8, 9, 10, 11, 12, 13, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 25, 26, 27, 28, 29, 29, 30,
    31, 31, 32,
];

#[derive(Clone, Copy)]
struct Star {
    x: i32,
    y: i32,
    z: i32,
}

struct Demo {
    name: &'static CStr,
    colors: Colors,
    render: fn(&mut State, i32, i32, i32, i32),
}

const DEMOS: [Demo; 8] = [
    Demo {
        name: c"Plasma",
        colors: [0x1a0a40, 0x3a1070, 0x701890, 0xb02080, 0xe04060, 0xff7040, 0xffa830, 0xffe070],
        render: render_plasma,
    },
    Demo {
        name: c"Fire",
        colors: [0x300000, 0x600400, 0x981000, 0xc82800, 0xe85000, 0xf88000, 0xffb020, 0xffe060],
        render: render_fire,
    },
    Demo {
        name: c"Starfield",
        colors: [0x101830, 0x203058, 0x384878, 0x506898, 0x7088b8, 0x90a8d0, 0xb0c8e8, 0xd8e4f8],
        render: render_stars,
    },
    Demo {
        name: c"Rotozoom",
        colors: [0x0c1a2c, 0x10364e, 0x185870, 0x207c90, 0x30a0a0, 0x58c0a0, 0x90dc98, 0xd0f0b0],
        render: render_zoomer,
    },
    Demo {
        name: c"Tunnel",
        colors: [0x200a30, 0x401060, 0x601a90, 0x8030b0, 0xa050d0, 0xc078e8, 0xe0a0f8, 0xf8d0ff],
        render: render_tunnel,
    },
    Demo {
        name: c"3D Cube",
        colors: [0x101040, 0x182070, 0x2040a0, 0x3060c8, 0x4080e0, 0x60a8f0, 0x88c8f8, 0xb8e4ff],
        render: render_cube,
    },
    Demo {
        name: c"Road",
        colors: [0x2a7a1a, 0x3fa02a, 0x606068, 0x74747c, 0xd02020, 0x2050c0, 0x90c8f0, 0x6a5a9a],
        render: render_road,
    },
    Demo {
        name: c"Floor",
        colors: [0x7a4418, 0x1f7a2a, 0x7fa868, 0xc8d048, 0xd09860, 0x2848c8, 0x98c0f8, 0xffe8a0],
        render: render_floor,
    },
];

const DEMO_COUNT: i32 = DEMOS.len() as i32;

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, 2>,

    /// Shades of the current frame, VIEW_W x VIEW_H or half of it
    buf: [u8; VIEW_SIZE],

    demo: i32,
    low_detail: bool,
    paused: bool,
    auto_mode: bool,
    unlocked: bool,

    last_msecs: u32,
    t: u32,
    demo_msecs: u32,
    fps_msecs: u32,
    frames: i32,
    fps: i32,
    seed: u32,

    plasma_ramp: [u8; 256],

    fire: [u8; (VIEW_W * (VIEW_H + 2)) as usize],
    fire_shade: [u8; 256],
    fire_text: [u8; TEXT_W * TEXT_H],
    noise: [u8; NOISE_SIZE],
    fire_clear: bool,

    stars: [Star; STAR_COUNT],

    tex: [u8; TEX_SIZE * TEX_SIZE],

    tunnel_angle: [u8; VIEW_SIZE],
    tunnel_depth: [u8; VIEW_SIZE],
    tunnel_light: [u8; 256],
    tunnel_shade: [[u8; 32]; 8],

    span_left: [i16; VIEW_H as usize],
    span_right: [i16; VIEW_H as usize],

    road_pos: u32,
    road_scroll: u32,
    floor_pos: u32,
}

static STATE: AppSlot<State> = AppSlot::new();

use crate::data::icon_demos;

pub static app_demos: AppState<App> = app(c"Demos", &raw const icon_demos, init_app);

impl State {
    fn random(&mut self) -> u32 {
        shade::next_random(&mut self.seed)
    }

    fn canvas(&mut self, w: i32, h: i32) -> Canvas<'_> {
        Canvas { buf: &mut self.buf[..(w * h) as usize], w, h }
    }
}

fn isqrt(mut n: i32) -> i32 {
    let mut root = 0;
    let mut bit = 1 << 30;

    while bit > n {
        bit >>= 2;
    }

    while bit != 0 {
        if n >= root + bit {
            n -= root + bit;
            root = (root >> 1) + bit;
        } else {
            root >>= 1;
        }

        bit >>= 2;
    }

    root
}

/// The angle of a vector, in 1/256 of a full circle
fn angle_of(x: i32, y: i32) -> u8 {
    let (ax, ay) = (x.abs(), y.abs());

    if ax == 0 && ay == 0 {
        return 0;
    }

    let mut angle = if ax >= ay {
        ATAN_TABLE[(ay * 32 / ax) as usize] as i32
    } else {
        64 - ATAN_TABLE[(ax * 32 / ay) as usize] as i32
    };

    if x < 0 {
        angle = 128 - angle;
    }

    if y < 0 {
        angle = 256 - angle;
    }

    angle as u8
}

/// Plasma: sums of sine waves, the last one bent by another wave
fn render_plasma(a: &mut State, w: i32, h: i32, sh: i32, _dt: i32) {
    let t = a.t as i32;
    let (p1, p2, p3) = (t / 8, t / 12, t / 20);
    let mut col_a = [0; VIEW_W as usize];
    let mut col_b = [0; VIEW_W as usize];

    for x in 0..w as usize {
        let xs = (x as i32) << sh;

        col_a[x] = sin(xs * 2 + p1) + sin(xs + p2 * 2);
        col_b[x] = xs * 3 / 2 + p3;
    }

    for y in 0..h {
        let ys = y << sh;
        let row_a = sin(ys * 3 - p2) + sin(ys - p3);
        let row_b = sin(ys * 2 + p1) >> 2;
        let row = &mut a.buf[(y * w) as usize..][..w as usize];

        for (x, px) in row.iter_mut().enumerate() {
            let v = col_a[x] + row_a + sin(col_b[x] + row_b);
            *px = a.plasma_ramp[((v >> 3) + p3 * 2) as u8 as usize];
        }
    }
}

/// Fire: each pixel is the average of the ones below it, a bit cooled
/// down. The bottom and the letters keep the fire burning.
fn render_fire(a: &mut State, w: i32, h: i32, sh: i32, _dt: i32) {
    let offset = a.random() as usize & (NOISE_SIZE - 1);
    let tx0 = (w - (TEXT_W as i32 >> sh)) / 2;
    let ty0 = h * 5 / 8;
    let wu = w as usize;

    if a.fire_clear {
        a.fire.fill(0);
        a.fire_clear = false;
    }

    for i in (h * w) as usize..((h + 2) * w) as usize {
        let r = a.random();
        a.fire[i] = if (r & 255) > 64 { 255 } else { ((r >> 8) & 127) as u8 };
    }

    for y in 0..h as usize {
        let (rows, below) = a.fire.split_at_mut((y + 1) * wu);
        let row = &mut rows[y * wu..];
        let dst = &mut a.buf[y * wu..][..wu];

        // Random cooling makes the flames ragged and flicker
        for x in 1..wu - 1 {
            let heat = (below[x - 1] as i32 + below[x] as i32 + below[x + 1] as i32 + below[wu + x] as i32) >> 2;
            let cool = ((a.noise[(offset + x + y * 7) & (NOISE_SIZE - 1)] & 3) as i32) << sh;
            row[x] = (heat - cool).max(0) as u8;
            dst[x] = a.fire_shade[row[x] as usize];
        }

        dst[0] = 0;
        dst[wu - 1] = 0;
    }

    // The letters glow, and heat up the rows above them
    for y in 0..TEXT_H >> sh {
        for x in 0..TEXT_W >> sh {
            if a.fire_text[(y << sh) * TEXT_W + (x << sh)] != 0 {
                let i = ((ty0 + y as i32) * w + tx0 + x as i32) as usize;
                a.fire[i] = 192 + (a.random() & 63) as u8;
                a.buf[i] = a.fire_shade[a.fire[i] as usize];
            }
        }
    }
}

fn reset_star(a: &mut State, i: usize, z: i32) {
    let x = (a.random() % 1536) as i32 - 768;
    let y = (a.random() % 1536) as i32 - 768;

    a.stars[i] = Star { x, y, z };
}

/// Starfield: 3D points flying towards the screen, while the view rolls
fn render_stars(a: &mut State, w: i32, h: i32, _sh: i32, dt: i32) {
    let t = a.t as i32;
    let (cx, cy, fov) = (w / 2, h / 2, w / 2);
    let (c, s) = (cos(t / 40), sin(t / 40));
    let speed = 512 + sin(t / 37);
    let dz = dt * speed / 512;

    a.buf[..(w * h) as usize].fill(0);

    for i in 0..STAR_COUNT {
        a.stars[i].z -= dz;

        if a.stars[i].z <= 16 {
            let z = a.stars[i].z + STAR_FAR;
            reset_star(a, i, z);
        }

        let star = a.stars[i];
        let xr = (star.x * c - star.y * s) >> 8;
        let yr = (star.x * s + star.y * c) >> 8;
        let x0 = cx + xr * fov / star.z;
        let y0 = cy + yr * fov / star.z;

        if x0 < -w || x0 > 2 * w || y0 < -h || y0 > 2 * h {
            continue;
        }

        let shade = ((STAR_FAR - star.z) * SHADE_MAX / (STAR_FAR * 3 / 4)).clamp(12, SHADE_MAX);
        let mut cv = a.canvas(w, h);

        // A short trail towards where the star was a moment ago
        let x1 = cx + xr * fov / (star.z + 24 + dz * 2);
        let y1 = cy + yr * fov / (star.z + 24 + dz * 2);
        let steps = (x1 - x0).abs().max((y1 - y0).abs()).min(8);

        for j in (1..=steps).rev() {
            cv.plot(x0 + (x1 - x0) * j / steps, y0 + (y1 - y0) * j / steps, (shade * (steps - j + 1) / (steps + 2)) as u8);
        }

        cv.plot(x0, y0, shade as u8);

        if star.z < STAR_FAR / 3 {
            cv.plot(x0 + 1, y0, shade as u8);
            cv.plot(x0, y0 + 1, shade as u8);
            cv.plot(x0 + 1, y0 + 1, shade as u8);
        }
    }
}

/// Rotozoom: a texture, turned and scaled by stepping through it at an
/// angle
fn render_zoomer(a: &mut State, w: i32, h: i32, sh: i32, _dt: i32) {
    let t = a.t as i32;
    let angle = t / 24;
    let zoom = 176 + sin(t / 16) / 2;
    let du = (cos(angle) * zoom >> 8) << sh;
    let dv = (sin(angle) * zoom >> 8) << sh;
    let cu = t * 8;
    let cv = sin(t / 30) * 40;
    let u0 = cu - (w / 2) * du + (h / 2) * dv;
    let v0 = cv - (w / 2) * dv - (h / 2) * du;
    let mask = TEX_SIZE as i32 - 1;

    for y in 0..h {
        let mut u = u0 - y * dv;
        let mut v = v0 + y * du;

        for px in &mut a.buf[(y * w) as usize..][..w as usize] {
            *px = a.tex[((((v >> 8) & mask) << 6) | ((u >> 8) & mask)) as usize];
            u += du;
            v += dv;
        }
    }
}

/// Tunnel: the angle and the distance of each pixel are worked out at the
/// start, and used as the place in a texture which scrolls and twists
fn render_tunnel(a: &mut State, w: i32, h: i32, sh: i32, _dt: i32) {
    let t = a.t as i32;
    let step = 1 << sh;
    let twist: [u8; 256] = core::array::from_fn(|d| (t / 24 + (sin(d as i32 * 2 + t / 8) >> 5)) as u8);

    for y in 0..h as usize {
        let src = (y << sh) * VIEW_W as usize;
        let angle = &a.tunnel_angle[src..][..VIEW_W as usize];
        let depth = &a.tunnel_depth[src..][..VIEW_W as usize];
        let dst = &mut a.buf[y * w as usize..][..w as usize];

        for (x, px) in dst.iter_mut().enumerate() {
            let dp = depth[x * step] as usize;
            let u = angle[x * step] as i32 + twist[dp] as i32;
            let v = dp as i32 + t / 6;

            *px = a.tunnel_shade[a.tunnel_light[dp] as usize & 7][((u ^ v) & 31) as usize];
        }
    }
}

/// Add an edge to the spans of the polygon being drawn
fn add_edge(a: &mut State, mut x0: i32, mut y0: i32, mut x1: i32, mut y1: i32, h: i32) {
    if y0 > y1 {
        core::mem::swap(&mut x0, &mut x1);
        core::mem::swap(&mut y0, &mut y1);
    }

    let mut x = x0 << 16;
    let step = if y1 > y0 { ((x1 - x0) << 16) / (y1 - y0) } else { 0 };

    for y in y0..=y1 {
        let xi = if y == y1 { x1 } else { x >> 16 };
        x += step;

        if y < 0 || y >= h {
            continue;
        }

        let y = y as usize;
        a.span_left[y] = (a.span_left[y] as i32).min(xi) as i16;
        a.span_right[y] = (a.span_right[y] as i32).max(xi) as i16;
    }
}

/// 3D Cube: a solid cube with flat shading, over moving copper bars
fn render_cube(a: &mut State, w: i32, h: i32, _sh: i32, _dt: i32) {
    // Vertex i is at -1 or +1 on each axis, given by its bits 0, 1 and 2
    const FACES: [[usize; 4]; 6] = [[0, 2, 6, 4], [1, 3, 7, 5], [0, 1, 5, 4], [2, 3, 7, 6], [0, 1, 3, 2], [4, 5, 7, 6]];
    const NORMALS: [[i32; 3]; 6] = [[-1, 0, 0], [1, 0, 0], [0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1]];

    const SIZE: i32 = 44 * 16;
    const DIST: i32 = 320 * 16;

    // Towards the light, which is up left behind the viewer
    const LIGHT: [i32; 3] = [-102, -128, -197];

    let t = a.t as i32;
    let (cx, cy, focal) = (w / 2, h / 2, h * 3 / 2);
    let (sxa, cxa) = (sin(t / 20), cos(t / 20));
    let (sya, cya) = (sin(t / 27), cos(t / 27));
    let (sza, cza) = (sin(t / 43), cos(t / 43));
    let mut rot = [[0; 3]; 8];
    let mut screen = [[0; 2]; 8];

    // The background: three bars bouncing up and down
    for y in 0..h {
        let mut shade = 0;

        for i in 0..3 {
            let center = cy + (sin(t / 10 + i * 85) * (h * 3 / 8) >> 8);
            let half = h / 10 + 1;
            let dist = (y - center).abs();

            if dist < half {
                shade = shade.max((half - dist) * 30 / half);
            }
        }

        a.canvas(w, h).row(y).fill(shade as u8);
    }

    // Turn the corners and the normals around the y, x and z axes
    for i in 0..8 + 6 {
        let [x, yy, z] = if i < 8 {
            [i & 1, i & 2, i & 4].map(|bit| if bit != 0 { SIZE } else { -SIZE })
        } else {
            NORMALS[i - 8].map(|n| n * 256)
        };

        let x1 = (x * cya - z * sya) >> 8;
        let z1 = (x * sya + z * cya) >> 8;
        let y1 = (yy * cxa - z1 * sxa) >> 8;
        let z2 = (yy * sxa + z1 * cxa) >> 8;
        let nx = (x1 * cza - y1 * sza) >> 8;
        let ny = (x1 * sza + y1 * cza) >> 8;

        if i < 8 {
            rot[i] = [nx, ny, z2 + DIST];
            screen[i] = [cx + nx * focal / rot[i][2], cy + ny * focal / rot[i][2]];
            continue;
        }

        let face = FACES[i - 8];
        let nz = z2;

        // Seen when the normal points towards the eye at the origin
        let view: i32 = face.iter().map(|&v| rot[v][0] * nx + rot[v][1] * ny + rot[v][2] * nz).sum();

        if view >= 0 {
            continue;
        }

        let light = (nx * LIGHT[0] + ny * LIGHT[1] + nz * LIGHT[2]) >> 8;
        let shade = 14 + light.max(0) * (SHADE_MAX - 14) / 256;

        a.span_left[..h as usize].fill(i16::MAX);
        a.span_right[..h as usize].fill(i16::MIN);

        for j in 0..4 {
            let (p0, p1) = (screen[face[j]], screen[face[(j + 1) & 3]]);
            add_edge(a, p0[0], p0[1], p1[0], p1[1], h);
        }

        for y in 0..h as usize {
            let (l, r) = (a.span_left[y] as i32, a.span_right[y] as i32);

            if l <= r {
                a.canvas(w, h).span(y as i32, l, r + 1, shade as u8);
            }
        }
    }
}

/// Road: each row of the screen below the horizon is a slice of the road
/// at some distance, shifted sideways more and more as the road bends
fn render_road(a: &mut State, w: i32, h: i32, sh: i32, dt: i32) {
    const CAM_HEIGHT: i32 = 1000;
    const ROAD_WIDTH: i32 = 1000;
    const SIGN_SPACING: u32 = 2400;
    const SIGN_COUNT: i32 = 12;

    let t = a.t as i32;
    let (cx, hy) = (w / 2, h * 3 / 8);
    let focal = w;
    let z_bottom = CAM_HEIGHT * focal / (h - hy);

    a.road_pos = a.road_pos.wrapping_add(dt as u32 * 6);
    let curve = sin((a.road_pos >> 13) as i32) / 4;
    a.road_scroll = a.road_scroll.wrapping_add((curve * dt) as u32);

    let (pos, scroll) = (a.road_pos, (a.road_scroll >> 11) as i32);
    let mut c = a.canvas(w, h);

    // Sky and mountains, which slide sideways in the bends
    c.fill_gradient(0, hy, 6);

    for x in 0..w {
        let xs = (x << sh) + scroll;
        let mh = (h / 9) + ((sin(xs) + (sin(xs * 3 + 40) >> 1)) * (h / 12) >> 8);

        for y in (hy - mh).max(0)..hy {
            c.buf[(y * w + x) as usize] = shade(8);
        }
    }

    for y in hy..h {
        let r = y - hy + 1;
        let z = CAM_HEIGHT * focal / r;
        let center = cx + ((curve * ((z - z_bottom) >> 4) * w) >> 16);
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

    // Billboards on both sides, from the farthest one
    for k in (1..=SIGN_COUNT).rev() {
        let z = k * SIGN_SPACING as i32 - (pos % SIGN_SPACING) as i32;
        let side = if (pos / SIGN_SPACING + k as u32) & 1 != 0 { 1 } else { -1 };

        if z < 300 {
            continue;
        }

        let r = CAM_HEIGHT * focal / z;
        let ground = hy + r;
        let center = cx + ((curve * ((z - z_bottom) >> 4) * w) >> 16);
        let sx = center + side * (ROAD_WIDTH * 3 / 2) * r / CAM_HEIGHT;
        let height = 1300 * r / CAM_HEIGHT;
        let half = 500 * r / CAM_HEIGHT;
        let board = 550 * r / CAM_HEIGHT;
        let post = (half / 8).max(1);

        c.fill_rect(sx - half * 2 / 3 - post, ground - height, sx - half * 2 / 3, ground, 0);
        c.fill_rect(sx + half * 2 / 3, ground - height, sx + half * 2 / 3 + post, ground, 0);
        c.fill_rect(sx - half, ground - height - board, sx + half, ground - height, shade(9));
        c.fill_rect(sx - half + post, ground - height - board + post, sx + half - post, ground - height - post, shade(5));
        c.fill_rect(
            sx - half + post,
            ground - height - board / 2 - post / 2,
            sx + half - post,
            ground - height - board / 2 + post / 2 + 1,
            shade(9),
        );
    }

    // The car, drifting a bit out of the bends
    let cw = w / 4;
    let ch = cw * 5 / 12;
    let car_x = cx - curve * w / 512 - cw / 2;
    let car_y = h - ch - 2 - ((t / 70) & 1);
    let tire = cw / 6;

    c.fill_rect(car_x - 2, h - 4, car_x + cw + 2, h, 0);
    c.fill_rect(car_x, car_y + ch / 2, car_x + tire, car_y + ch + 1, 0);
    c.fill_rect(car_x + cw - tire, car_y + ch / 2, car_x + cw, car_y + ch + 1, 0);
    c.fill_rect(car_x + tire / 2, car_y + ch / 3, car_x + cw - tire / 2, car_y + ch - 1, shade(5));
    c.fill_rect(car_x + cw / 4, car_y, car_x + cw * 3 / 4, car_y + ch / 3, shade(5));
    c.fill_rect(car_x + cw / 4 + 2, car_y + 1, car_x + cw * 3 / 4 - 2, car_y + ch / 3, shade(7));
    c.fill_rect(car_x + tire / 2 + 1, car_y + ch / 2, car_x + tire + 2, car_y + ch / 2 + 2, shade(9));
    c.fill_rect(car_x + cw - tire - 2, car_y + ch / 2, car_x + cw - tire / 2 - 1, car_y + ch / 2 + 2, shade(9));
}

/// Floor: a checkerboard plane with fog, and pillars flying by
fn render_floor(a: &mut State, w: i32, h: i32, _sh: i32, dt: i32) {
    const CAM_HEIGHT: i32 = 800;
    const PILLAR_SPACING: u32 = 2400;
    const PILLAR_COUNT: i32 = 10;
    const PILLAR_X: [i32; 4] = [-1500, 2000, -2800, 1100];

    let t = a.t as i32;
    let (cx, hy) = (w / 2, h * 2 / 5);
    let focal = w;
    let cam_x = sin(t / 24) * 3;
    let fog_rows = (h - hy) / 3;

    a.floor_pos = a.floor_pos.wrapping_add(dt as u32 * 5);

    let pos = a.floor_pos;
    let mut c = a.canvas(w, h);

    c.fill_gradient(0, hy, 6);

    for y in hy..h {
        let r = y - hy + 1;
        let z = CAM_HEIGHT * focal / r;
        let du = (z << 8) / focal;
        let mut u = (cam_x << 8) - cx * du;
        let v = (((z as u32).wrapping_add(pos) >> 10) & 1) as i32;
        let fog = if r < fog_rows { (fog_rows - r) * 8 / fog_rows } else { 0 } as u8;
        let colors = [shade(2) + fog, shade(4) - fog];

        for px in c.row(y) {
            *px = colors[(((u >> 18) ^ v) & 1) as usize];
            u += du;
        }
    }

    for k in (1..=PILLAR_COUNT).rev() {
        let z = k * PILLAR_SPACING as i32 - (pos % PILLAR_SPACING) as i32;
        let lx = PILLAR_X[((pos / PILLAR_SPACING + k as u32) & 3) as usize];

        if z < 200 {
            continue;
        }

        let r = CAM_HEIGHT * focal / z;
        let ground = hy + r;
        let sx = cx + (lx - cam_x) * r / CAM_HEIGHT;
        let height = 2600 * r / CAM_HEIGHT;
        let half = 260 * r / CAM_HEIGHT + 1;
        let cap = (half / 3).max(1);

        c.fill_rect(sx - half * 3 / 2, ground - (half / 4).max(1), sx + half * 3 / 2, ground + 1, 0);
        c.fill_rect(sx - half, ground - height, sx + half / 3, ground, shade(5));
        c.fill_rect(sx + half / 3, ground - height, sx + half, ground, shade(1));
        c.fill_rect(sx - half - cap / 2, ground - height - cap, sx + half + cap / 2, ground - height, shade(8));
    }
}

fn init_tables(a: &mut State) {
    for i in 0..256 {
        let ii = i as i32;

        a.plasma_ramp[i] = ((if ii < 128 { ii } else { 255 - ii }) * SHADE_MAX / 127) as u8;
        a.fire_shade[i] = if ii < 24 { 0 } else { SHADE_MAX.min((ii - 24) * 80 / 231) as u8 };
        a.tunnel_light[i] = (7 - (ii - 30) * 8 / 226).clamp(0, 7) as u8;
    }

    for s in 0..8 {
        for i in 0..32 {
            let base = if i < 16 { i * 2 } else { (31 - i) * 2 };
            a.tunnel_shade[s as usize][i as usize] = ((8 + base * (SHADE_MAX - 8) / 30) * s / 7) as u8;
        }
    }

    for y in 0..TEX_SIZE {
        for x in 0..TEX_SIZE {
            let mut v = (sin(x as i32 * 16) + sin(y as i32 * 16) + 512) * SHADE_MAX / 1024;

            if ((x >> 5) ^ (y >> 5)) & 1 != 0 {
                v = v * 2 / 3;
            }

            a.tex[y * TEX_SIZE + x] = v as u8;
        }
    }

    for y in 0..VIEW_H {
        for x in 0..VIEW_W {
            // Doubled, to keep the center between pixels
            let dx = 2 * x + 1 - VIEW_W;
            let dy = 2 * y + 1 - VIEW_H;
            let dist = isqrt(dx * dx + dy * dy);
            let i = (y * VIEW_W + x) as usize;

            a.tunnel_angle[i] = angle_of(dx, dy);
            a.tunnel_depth[i] = (8192 / dist.max(1)).min(255) as u8;
        }
    }

    for i in 0..NOISE_SIZE {
        a.noise[i] = a.random() as u8;
    }

    // The word in the fire, as 1s and 0s
    let mut text = Surface {
        size: Size { width: TEXT_W as i32, height: TEXT_H as i32 },
        pitch: TEXT_W as i32,
        pixels: a.fire_text.as_mut_ptr(),
    };
    unsafe { gui_surface_draw_str_at(&mut text, 0, 0, font_8x16(), c"GentleOS".as_ptr(), 1, 0) };

    for i in 0..STAR_COUNT {
        let z = 16 + (a.random() % STAR_FAR as u32) as i32;
        reset_star(a, i, z);
    }
}

fn view_rect() -> Rect {
    Rect::new(VIEW_X, VIEW_Y, VIEW_W, VIEW_H)
}

fn update_status(a: &State) {
    if a.win.window.active == 0 {
        return;
    }

    let play = if a.paused { c"Play" } else { c"Pause" };

    let fps = if a.unlocked { c"50 fps" } else { c"Unlock" };

    unsafe { crate::status!(c"\x1b\x1a: Demo  \xb3  Space: %s  \xb3  D: Detail  \xb3  A: Auto  \xb3  U: %s", play.as_ptr(), fps.as_ptr()) };
}

/// Draw frames as fast as the machine can when unlocked, while active
fn update_busy(a: &mut State) {
    let busy = crate::gui::main::BUSY_WINDOW.get();

    *busy = if a.unlocked && a.win.window.active != 0 { a.win.win() } else { core::ptr::null_mut() };
}

fn draw_header(a: &mut State) {
    let t = theme();
    let rect = Rect::new(VIEW_X, HEADER_Y, VIEW_W, HEADER_H - 1);
    let demo = &DEMOS[a.demo as usize];
    let auto = if a.auto_mode { "Auto" } else { "" };

    a.win.rect(rect, t.widget_bg);
    a.win.h_seg(VIEW_X, VIEW_Y - 1, VIEW_W, t.border);

    let name = demo.name.to_str().unwrap_or("");
    let left = text!(32, "{}/{}  {}", a.demo + 1, DEMO_COUNT, name);
    a.win.text_cl(rect, 6, font_8x16(), left.as_cstr(), t.widget_fg, t.widget_bg);

    let right = if a.paused {
        text!(32, "Paused")
    } else if a.win.window.active != 0 && a.fps > 0 {
        text!(32, "{}{}{} fps", auto, if a.auto_mode { "  " } else { "" }, a.fps)
    } else {
        text!(32, "{}", auto)
    };

    a.win.text_cr(rect, 6, font_8x16(), right.as_cstr(), t.widget_fg, t.widget_bg);
    a.win.render(rect);
}

fn render_frame(a: &mut State, dt: i32) {
    let sh = a.low_detail as i32;

    (DEMOS[a.demo as usize].render)(a, VIEW_W >> sh, VIEW_H >> sh, sh, dt);

    let start = (VIEW_Y * WIDTH + VIEW_X) as usize;
    shade::blit(&a.buf, &mut a.win.pixels[start..], WIDTH as usize, VIEW_W as usize, VIEW_H as usize, sh as u32);
    a.win.render(view_rect());
}

fn draw_view(a: &mut State) {
    // While another window is active, the palette belongs to the wallpaper
    if a.win.window.active != 0 {
        render_frame(a, 0);
    } else {
        let t = theme();

        a.win.rect(view_rect(), t.widget_bg);
        a.win.text_cc(view_rect(), font_8x16(), c"Click to watch", t.widget_fg, t.widget_bg);
        a.win.render(view_rect());
    }
}

fn select_demo(a: &mut State, index: i32) {
    a.demo = (index + DEMO_COUNT) % DEMO_COUNT;
    a.demo_msecs = 0;
    a.fire_clear = true;

    if a.win.window.active != 0 {
        shade::set_palette(&DEMOS[a.demo as usize].colors);
    }

    draw_header(a);
    draw_view(a);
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

    if dt < FRAME_MSECS && !a.unlocked {
        return;
    }

    a.last_msecs = now;
    let dt = dt.min(MAX_FRAME_MSECS);

    if a.paused {
        return;
    }

    a.t += dt;
    a.frames += 1;

    if now.wrapping_sub(a.fps_msecs) >= 1000 {
        a.fps = a.frames * 1000 / now.wrapping_sub(a.fps_msecs) as i32;
        a.frames = 0;
        a.fps_msecs = now;
        draw_header(a);
    }

    if a.auto_mode {
        a.demo_msecs += dt;

        if a.demo_msecs >= AUTO_MSECS {
            select_demo(a, a.demo + 1);
            return;
        }
    }

    render_frame(a, dt as i32);
}

unsafe extern "C" fn on_key_down(_: *mut Window, event: Event) {
    let a = STATE.get();

    match event.key_code() {
        code::LEFT => select_demo(a, a.demo - 1),
        code::RIGHT => select_demo(a, a.demo + 1),
        code::SPACE => {
            a.paused = !a.paused;

            // Don't count the paused time in the frame rate
            a.last_msecs = krn_timer_get_msecs();
            a.fps_msecs = a.last_msecs;
            a.frames = 0;

            draw_header(a);
            update_status(a);
        }
        code::D => {
            a.low_detail = !a.low_detail;
            a.fire_clear = true;
            draw_view(a);
            update_status(a);
        }
        code::U => {
            a.unlocked = !a.unlocked;
            a.last_msecs = krn_timer_get_msecs();
            a.fps_msecs = a.last_msecs;
            a.frames = 0;
            update_busy(a);
            update_status(a);
        }
        code::A => {
            a.auto_mode = !a.auto_mode;
            a.demo_msecs = 0;
            draw_header(a);
            update_status(a);
        }
        _ => {}
    }
}

unsafe extern "C" fn on_active_change(window: *mut Window) {
    let a = STATE.get();

    if (*window).active != 0 {
        shade::set_palette(&DEMOS[a.demo as usize].colors);
        a.last_msecs = krn_timer_get_msecs();
        a.fps_msecs = a.last_msecs;
        a.frames = 0;
        update_status(a);
    } else {
        gui_wallpaper_restore_colors();
        a.fps = 0;
    }

    update_busy(a);

    if (*window).visible != 0 {
        draw_header(a);
        draw_view(a);
    }
}

/// Removing the window makes it inactive, which gives back the colors
unsafe extern "C" fn close_window(window: *mut Window) {
    *crate::gui::main::BUSY_WINDOW.get() = core::ptr::null_mut();
    STATE.close(window, &app_demos);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Demos app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.seed = krn_timer_get_msecs() | 1;
    a.auto_mode = true;
    a.fire_clear = true;

    init_tables(a);

    a.win.init(WIDTH, HEIGHT, c"Demos");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_key_down = Some(on_key_down);
    a.win.window.on_active_change = Some(on_active_change);
    a.win.window.on_tick = Some(on_tick);
    a.win.window.on_close = Some(close_window);

    app_demos.get().main_window = a.win.win();

    E_OK
}
