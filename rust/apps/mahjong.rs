// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/mahjong.rs - Mahjong solitaire (was apps/mahjong.c)

use crate::base::key::code;
use crate::gui::*;
use crate::kernel::event::Event;
use crate::os::{rand_below, AppState};

const TILE_W: i32 = 26;
const TILE_H: i32 = 26;
const TILE_D: i32 = 2; // How far each layer is drawn up and left

const TILE_TYPES: usize = 36;
const TILES_PER_TYPE: usize = 4;
const EMPTY: u8 = 0;
const TILE_COUNT: usize = 144;

const LAYERS: usize = 4;
const COLS: usize = 14;
const ROWS: usize = 8;

const BOARD_X: i32 = 1;
const BOARD_Y: i32 = TITLE_BAR_HEIGHT;
const BOARD_W: i32 = COLS as i32 * (TILE_W - 1) + 1 + TILE_D;
const BOARD_H: i32 = ROWS as i32 * (TILE_H - 1) + 1 + TILE_D;

const WIDTH: i32 = BOARD_X + BOARD_W + 1;
const HEIGHT: i32 = BOARD_Y + BOARD_H + 1;

/// Where the tiles are, layer by layer: 88, 44, 8 and 4 tiles
const LAYOUT: [[&[u8; COLS]; ROWS]; LAYERS] = [
    [
        b"00011111111000",
        b"00111111111100",
        b"01111111111110",
        b"11111111111111",
        b"11111111111111",
        b"01111111111110",
        b"00111111111100",
        b"00011111111000",
    ],
    [
        b"00000000000000",
        b"00001111110000",
        b"00011111111000",
        b"00011111111000",
        b"00011111111000",
        b"00011111111000",
        b"00001111110000",
        b"00000000000000",
    ],
    [
        b"00000000000000",
        b"00000000000000",
        b"00000000000000",
        b"00000111100000",
        b"00000111100000",
        b"00000000000000",
        b"00000000000000",
        b"00000000000000",
    ],
    [
        b"00000000000000",
        b"00000000000000",
        b"00000000000000",
        b"00000011000000",
        b"00000011000000",
        b"00000000000000",
        b"00000000000000",
        b"00000000000000",
    ],
];

#[derive(PartialEq, Clone, Copy)]
enum Phase {
    Playing,
    Won,
    Stuck,
}

type Board = [[[u8; COLS]; ROWS]; LAYERS];

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, 3>,
    board_widget: Widget,

    board: Board,
    dirty: Board,

    sel: Option<(usize, usize, usize)>, // layer, col, row

    remaining_pairs: i32,
    valid_moves: i32,
    phase: Phase,
}

static STATE: AppSlot<State> = AppSlot::new();

extern "C" {
    static glyph_mn_central_icon: Bitmap;
    static sprite_mj_ci_1: Bitmap;
    static sprite_mj_ci_2: Bitmap;
    static sprite_mj_ci_3: Bitmap;
    static sprite_mj_ci_4: Bitmap;
    static sprite_mj_ci_5: Bitmap;
    static sprite_mj_ci_6: Bitmap;
    static sprite_mj_ci_7: Bitmap;
    static sprite_mj_ci_8: Bitmap;
    static sprite_mj_ci_9: Bitmap;
    static glyph_mn_bbchick: Bitmap;
    static sprite_mj_ba_2: Bitmap;
    static sprite_mj_ba_3: Bitmap;
    static sprite_mj_ba_4: Bitmap;
    static sprite_mj_ba_5: Bitmap;
    static sprite_mj_ba_6: Bitmap;
    static sprite_mj_ba_7: Bitmap;
    static sprite_mj_ba_8: Bitmap;
    static sprite_mj_ba_9: Bitmap;
    static glyph_mn_num_1: Bitmap;
    static glyph_mn_num_2: Bitmap;
    static glyph_mn_num_3: Bitmap;
    static glyph_mn_num_4: Bitmap;
    static glyph_mn_num_5: Bitmap;
    static glyph_mn_num_6: Bitmap;
    static glyph_mn_num_7: Bitmap;
    static glyph_mn_num_8: Bitmap;
    static glyph_mn_num_9: Bitmap;
    static glyph_mn_east: Bitmap;
    static glyph_mn_south: Bitmap;
    static glyph_mn_west: Bitmap;
    static glyph_mn_north: Bitmap;
    static glyph_mn_white: Bitmap;
    static glyph_mn_issue: Bitmap;
    static glyph_mn_central: Bitmap;
    static glyph_mn_tulip: Bitmap;
    static glyph_mn_herb: Bitmap;
}

#[no_mangle]
pub static app_mahjong: AppState<App> = app(c"Mahjong", &raw const glyph_mn_central_icon, init_app);

/// The picture on a tile of a type, from 1 to 36
fn tile_bitmap(t: u8) -> *const Bitmap {
    const BITMAPS: [*const Bitmap; TILE_TYPES] = [
        &raw const sprite_mj_ci_1,
        &raw const sprite_mj_ci_2,
        &raw const sprite_mj_ci_3,
        &raw const sprite_mj_ci_4,
        &raw const sprite_mj_ci_5,
        &raw const sprite_mj_ci_6,
        &raw const sprite_mj_ci_7,
        &raw const sprite_mj_ci_8,
        &raw const sprite_mj_ci_9,
        &raw const glyph_mn_bbchick,
        &raw const sprite_mj_ba_2,
        &raw const sprite_mj_ba_3,
        &raw const sprite_mj_ba_4,
        &raw const sprite_mj_ba_5,
        &raw const sprite_mj_ba_6,
        &raw const sprite_mj_ba_7,
        &raw const sprite_mj_ba_8,
        &raw const sprite_mj_ba_9,
        &raw const glyph_mn_num_1,
        &raw const glyph_mn_num_2,
        &raw const glyph_mn_num_3,
        &raw const glyph_mn_num_4,
        &raw const glyph_mn_num_5,
        &raw const glyph_mn_num_6,
        &raw const glyph_mn_num_7,
        &raw const glyph_mn_num_8,
        &raw const glyph_mn_num_9,
        &raw const glyph_mn_east,
        &raw const glyph_mn_south,
        &raw const glyph_mn_west,
        &raw const glyph_mn_north,
        &raw const glyph_mn_white,
        &raw const glyph_mn_issue,
        &raw const glyph_mn_central,
        &raw const glyph_mn_tulip,
        &raw const glyph_mn_herb,
    ];

    BITMAPS[(t as usize - 1) % TILE_TYPES]
}

/// Every place on the board, bottom layer first
fn places() -> impl Iterator<Item = (usize, usize, usize)> {
    (0..LAYERS).flat_map(|l| (0..ROWS).flat_map(move |r| (0..COLS).map(move |c| (l, c, r))))
}

fn update_status(a: &State) {
    unsafe {
        if a.phase == Phase::Won {
            gui_status_set(c"You Won! Press R to play again".as_ptr());
        } else {
            gui_status_set(
                c"Pairs: %d  Moves: %d  |  S: Shuffle  R: Restart".as_ptr(),
                a.remaining_pairs,
                a.valid_moves,
            );
        }
    }
}

fn topmost_layer_at(a: &State, col: usize, row: usize) -> Option<usize> {
    (0..LAYERS).rev().find(|&l| a.board[l][row][col] != EMPTY)
}

/// A tile can be taken when nothing is on it and one side is open
fn is_free(a: &State, l: usize, col: usize, row: usize) -> bool {
    let b = &a.board[l][row];

    if b[col] == EMPTY || topmost_layer_at(a, col, row) != Some(l) {
        return false;
    }

    col == 0 || b[col - 1] == EMPTY || col == COLS - 1 || b[col + 1] == EMPTY
}

fn tile_pos(l: usize, col: usize, row: usize) -> Point {
    Point {
        x: BOARD_X + col as i32 * (TILE_W - 1) - l as i32 * TILE_D,
        y: BOARD_Y + row as i32 * (TILE_H - 1) - l as i32 * TILE_D,
    }
}

fn count_valid_moves(a: &State) -> i32 {
    let mut free = [0u8; TILE_TYPES + 1];

    for (l, c, r) in places() {
        if is_free(a, l, c, r) {
            free[a.board[l][r][c] as usize] += 1;
        }
    }

    free.iter().skip(1).map(|&n| n as i32 / 2).sum()
}

fn draw_tile(a: &mut State, l: usize, col: usize, row: usize) {
    let t = theme();
    let kind = a.board[l][row][col];
    let Point { x, y } = tile_pos(l, col, row);
    let whole = Rect::new(x, y, TILE_W + TILE_D, TILE_H + TILE_D);

    if kind == EMPTY {
        a.win.rect(whole, t.widget_bg);
        a.win.render(whole);
        return;
    }

    let selected = a.sel == Some((l, col, row));
    let (face, glyph) = if selected { (t.mj_face_sel_bg, t.mj_face_sel_fg) } else { (t.mj_face_bg, t.mj_face_fg) };
    let b = &a.board[l];
    let has_right = col < COLS - 1 && b[row][col + 1] != EMPTY;
    let has_bottom = row < ROWS - 1 && b[row + 1][col] != EMPTY;
    let has_diag = col < COLS - 1 && row < ROWS - 1 && b[row + 1][col + 1] != EMPTY;

    let rect = Rect::new(x, y, TILE_W, TILE_H);
    a.win.rect(rect, face);
    a.win.border(rect, t.mj_edge);
    a.win.bitmap_centered(rect, tile_bitmap(kind), glyph);

    // The edges seen where no tile is next to it
    if !has_right {
        a.win.rect(Rect::new(x + TILE_W, y + 2, 2, TILE_H - 2), t.mj_edge);
        a.win.h_seg(x + TILE_W, y + 1, 1, t.mj_edge);
    }

    if !has_bottom {
        a.win.rect(Rect::new(x + 2, y + TILE_H, TILE_W - 2, 2), t.mj_edge);
        a.win.h_seg(x + 1, y + TILE_H, 1, t.mj_edge);
    }

    if !has_diag {
        a.win.rect(Rect::new(x + TILE_W, y + TILE_H, 2, 2), t.mj_edge);
    }

    a.win.render(whole);
}

fn draw_dirty_tiles(a: &mut State) {
    // Clear the empty places first, then draw the tiles over them
    for pass in 0..2 {
        for (l, c, r) in places() {
            if a.dirty[l][r][c] != 0 && (pass == 1 || a.board[l][r][c] == EMPTY) {
                draw_tile(a, l, c, r);
                a.dirty[l][r][c] = 0;
            }
        }
    }
}

fn mark_dirty(a: &mut State, l: usize, col: usize, row: usize) {
    if col >= COLS || row >= ROWS || a.board[l][row][col] == EMPTY {
        return;
    }

    a.dirty[l][row][col] = 1;

    // The tiles right, below and diagonal in higher layers are drawn over
    // this one, so they have to be drawn again too
    for (dc, dr) in [(1, 0), (0, 1), (1, 1)] {
        for nl in l + 1..LAYERS {
            mark_dirty(a, nl, col + dc, row + dr);
        }
    }
}

fn redraw_board(a: &mut State) {
    let rect = Rect::new(BOARD_X, BOARD_Y, BOARD_W, BOARD_H);

    a.win.rect(rect, theme().widget_bg);

    for (l, c, r) in places() {
        a.dirty[l][r][c] = (a.board[l][r][c] != EMPTY) as u8;
    }

    draw_dirty_tiles(a);
    a.win.render(rect);
}

fn remove_tile(a: &mut State, l: usize, col: usize, row: usize) {
    a.board[l][row][col] = EMPTY;
    a.dirty[l][row][col] = 1;

    // All tiles around have to be drawn again
    for nl in 0..LAYERS {
        for nr in row.saturating_sub(1)..=(row + 1).min(ROWS - 1) {
            for nc in col.saturating_sub(1)..=(col + 1).min(COLS - 1) {
                mark_dirty(a, nl, nc, nr);
            }
        }
    }

    draw_dirty_tiles(a);
}

fn shuffle_tiles(a: &mut State) {
    let mut deck = [0u8; TILE_COUNT];
    let mut count = 0;

    if a.phase == Phase::Won {
        return;
    }

    for (l, c, r) in places() {
        if a.board[l][r][c] != EMPTY {
            deck[count] = a.board[l][r][c];
            count += 1;
        }
    }

    for i in (1..count).rev() {
        deck.swap(i, rand_below(i as u32 + 1) as usize);
    }

    let mut i = 0;

    for (l, c, r) in places() {
        if a.board[l][r][c] != EMPTY {
            a.board[l][r][c] = deck[i];
            i += 1;
        }
    }

    a.sel = None;
    a.valid_moves = count_valid_moves(a);
    a.phase = if a.valid_moves > 0 { Phase::Playing } else { Phase::Stuck };

    redraw_board(a);
    update_status(a);
}

fn restart_game(a: &mut State) {
    let mut i = 0;

    a.sel = None;
    a.remaining_pairs = TILE_COUNT as i32 / 2;
    a.phase = Phase::Playing;

    for (l, c, r) in places() {
        a.board[l][r][c] = if LAYOUT[l][r][c] == b'1' {
            i += 1;
            ((i - 1) / TILES_PER_TYPE + 1) as u8
        } else {
            EMPTY
        };
    }

    shuffle_tiles(a);
}

fn select_tile(a: &mut State, l: usize, col: usize, row: usize) {
    if a.phase != Phase::Playing || !is_free(a, l, col, row) {
        return;
    }

    match a.sel {
        // Clicked the selected tile again
        Some(s) if s == (l, col, row) => {
            a.sel = None;
            mark_dirty(a, l, col, row);
            draw_dirty_tiles(a);
            update_status(a);
        }

        // The first tile of a pair
        None => {
            a.sel = Some((l, col, row));
            mark_dirty(a, l, col, row);
            draw_dirty_tiles(a);
            update_status(a);
        }

        Some((pl, pc, pr)) if a.board[l][row][col] != a.board[pl][pr][pc] => {
            a.sel = None;
            mark_dirty(a, pl, pc, pr);
            draw_dirty_tiles(a);
            unsafe { gui_status_set(c"No match".as_ptr()) };
        }

        Some((pl, pc, pr)) => {
            a.sel = None;
            a.remaining_pairs -= 1;

            remove_tile(a, l, col, row);
            remove_tile(a, pl, pc, pr);

            a.valid_moves = count_valid_moves(a);

            if a.remaining_pairs == 0 {
                a.phase = Phase::Won;
            } else if a.valid_moves == 0 {
                a.phase = Phase::Stuck;
            }

            update_status(a);
        }
    }
}

unsafe extern "C" fn on_board_up(_: *mut Widget, _: Event, pos: Point) {
    let a = STATE.get();

    if a.phase != Phase::Playing {
        return;
    }

    // The top layers first, as they are drawn over the others
    for l in (0..LAYERS).rev() {
        for r in 0..ROWS {
            for c in 0..COLS {
                let p = tile_pos(l, c, r);

                if a.board[l][r][c] != EMPTY && Rect::new(p.x, p.y, TILE_W, TILE_H).contains(pos) {
                    select_tile(a, l, c, r);
                    return;
                }
            }
        }
    }
}

unsafe extern "C" fn draw_window(_: *mut Window) {
    let a = STATE.get();

    a.win.draw_frame(theme().widget_bg);
    redraw_board(a);
}

unsafe extern "C" fn on_key_down(_: *mut Window, event: Event) {
    let a = STATE.get();

    match event.key_code() {
        code::R => restart_game(a),
        code::S if a.phase != Phase::Won => shuffle_tiles(a),
        _ => {}
    }
}

unsafe extern "C" fn on_active_change(window: *mut Window) {
    if (*window).active != 0 {
        update_status(STATE.get());
    }
}

unsafe extern "C" fn close_window(window: *mut Window) {
    STATE.close(window, &app_mahjong);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Mahjong app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.win.init(WIDTH, HEIGHT, c"Mahjong");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_key_down = Some(on_key_down);
    a.win.window.on_active_change = Some(on_active_change);
    a.win.window.on_close = Some(close_window);

    a.board_widget.rect = Rect::new(BOARD_X, BOARD_Y, BOARD_W, BOARD_H);
    a.board_widget.on_pointer_up = Some(on_board_up);
    a.win.add(&mut a.board_widget);

    restart_game(a);
    app_mahjong.get().main_window = a.win.win();

    E_OK
}
