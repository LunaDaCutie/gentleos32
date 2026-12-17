/*
 * Copyright (c) 2026 Luna
 * Distributed under the terms of GPL-2 License
 *
 * File: notepad.c - Simple text editor
 *
 * The text and its editing are written in Rust (rust/notepad.rs), this
 * file draws the window and passes on the keys. The text is kept in memory
 * only, there is no saving yet. Long lines wrap at the edge of the window.
 */

#include <gui.h>
#include <rust.h>

enum {
    PADDING = 6,
    COLS = 64,
    ROWS = 20,
    CHAR_W = 8,
    CHAR_H = 16,

    TEXT_X = PADDING + 2,
    TEXT_Y = TITLE_BAR_HEIGHT + PADDING + 2,
    TEXT_W = COLS * CHAR_W,
    TEXT_H = ROWS * CHAR_H,

    INFO_Y = TEXT_Y + TEXT_H + 2 + PADDING,
    INFO_H = 8,

    WINDOW_WIDTH = TEXT_X + TEXT_W + 2 + PADDING,
    WINDOW_HEIGHT = INFO_Y + INFO_H + PADDING,

    TEXT_MAX = 8000,
    TAB_SPACES = 4,

    MOVE_LEFT = 0,
    MOVE_RIGHT = 1,
    MOVE_HOME = 2,
    MOVE_END = 3,
};

typedef struct {
    uint8_t window_pixels[WINDOW_WIDTH * WINDOW_HEIGHT];
    surface_st window_surface;
    window_st window;

    widget_st title_bar;
    widget_st close_button;
    widget_st *widgets[2];

    int top;                /* first row shown */
} app_state_st;

static app_state_st *app_state = NULL;

static void
draw_info(void)
{
    app_state_st *a = app_state;
    rect_st rect = gui_rect_make(PADDING, INFO_Y, WINDOW_WIDTH - 2 * PADDING, INFO_H);
    int cursor = rust_notepad_cursor();
    int row = rust_notepad_row_of(cursor);
    char buf[64];

    gui_surface_draw_rect(a->window.surface, rect, COLOR_WIDGET_BG);
    snprintf(buf, sizeof(buf), "Ln %d, Col %d   %d/%d chars", row + 1,
        cursor - rust_notepad_row_start(row) + 1, rust_notepad_len(), TEXT_MAX);
    gui_surface_draw_str_at(a->window.surface, PADDING, INFO_Y, font_8x8, buf,
        COLOR_WIDGET_FG, COLOR_WIDGET_BG);
    gui_surface_draw_str_cr(a->window.surface, rect, 0, font_8x8,
        "Not saved, text is lost on close", COLOR_TITLE_INACT_FG, COLOR_WIDGET_BG);
    gui_wm_render_window_region(&a->window, rect);
}

static void
draw_text(void)
{
    app_state_st *a = app_state;
    surface_st *sf = a->window.surface;
    rect_st rect = gui_rect_make(TEXT_X, TEXT_Y, TEXT_W, TEXT_H);
    const uint8_t *text = rust_notepad_text();
    int cursor = rust_notepad_cursor();
    int rows = rust_notepad_rows();
    int row, i;

    gui_surface_draw_rect(sf, rect, COLOR_CARD_FRONT_BG);

    for (row = 0; row < ROWS && a->top + row < rows; ++row) {
        int start = rust_notepad_row_start(a->top + row);
        int end = rust_notepad_row_end(a->top + row);

        for (i = start; i <= end; ++i) {
            int x = TEXT_X + (i - start) * CHAR_W;
            int y = TEXT_Y + row * CHAR_H;
            int is_cursor = i == cursor && a->window.active;
            uint8_t ch = i < end ? text[i] : ' ';

            if ((i == end && !is_cursor) || x + CHAR_W > TEXT_X + TEXT_W) {
                break;
            }

            gui_surface_draw_char(sf, (uint16_t)x, (uint16_t)y, font_8x16, ch,
                is_cursor ? COLOR_ACCENT_FG : COLOR_CARD_BLACK_FG,
                is_cursor ? COLOR_ACCENT : COLOR_CARD_FRONT_BG);
        }
    }

    gui_wm_render_window_region(&a->window, rect);
}

/* Scroll to keep the cursor visible, and show the changes */
static void
update(void)
{
    app_state_st *a = app_state;
    int row = rust_notepad_row_of(rust_notepad_cursor());

    if (row < a->top) {
        a->top = row;
    } else if (row >= a->top + ROWS) {
        a->top = row - ROWS + 1;
    }

    a->top = MAX(0, MIN(a->top, rust_notepad_rows() - 1));

    draw_text();
    draw_info();
}

static void
insert(char ch)
{
    if (!rust_notepad_insert((uint8_t)ch)) {
        gui_status_set("Notepad is full");
    }
}

static void
on_key_down(window_st *window _unsd, event_st event)
{
    char ch;
    int i;

    switch (event.key_code) {
    case KEY_LEFT: rust_notepad_move(MOVE_LEFT); break;
    case KEY_RIGHT: rust_notepad_move(MOVE_RIGHT); break;
    case KEY_HOME: rust_notepad_move(MOVE_HOME); break;
    case KEY_END: rust_notepad_move(MOVE_END); break;
    case KEY_UP: rust_notepad_move_rows(-1); break;
    case KEY_DOWN: rust_notepad_move_rows(1); break;
    case KEY_PGUP: rust_notepad_move_rows(-ROWS); break;
    case KEY_PGDN: rust_notepad_move_rows(ROWS); break;
    case KEY_BKSP: rust_notepad_backspace(); break;
    case KEY_DEL: rust_notepad_delete(); break;
    case KEY_TAB:
        for (i = 0; i < TAB_SPACES; ++i) {
            insert(' ');
        }
        break;
    default:
        if (event.key_mods & (KEY_MOD_CTRL | KEY_MOD_ALT)) {
            return;
        }

        ch = key_char_for_code(event.key_code, event.key_mods);

        if (ch == '\n' || (ch >= ' ' && ch <= '~')) {
            insert(ch);
        } else {
            return;
        }
        break;
    }

    update();
}

static void
on_active_change(window_st *window)
{
    if (window->visible) {
        draw_text();
    }

    if (window->active) {
        gui_status_set("Type to write  \xb3  Arrows, Home, End, PgUp, PgDn to move");
    }
}

static void
draw_window(window_st *window)
{
    rect_st frame = gui_rect_make(TEXT_X - 2, TEXT_Y - 2, TEXT_W + 4, TEXT_H + 4);

    gui_window_draw_frame(window, COLOR_WIDGET_BG);
    gui_surface_draw_border(window->surface, frame, COLOR_BORDER);
    gui_surface_draw_border(window->surface, gui_rect_make(frame.x + 1, frame.y + 1,
        frame.width - 2, frame.height - 2), COLOR_CARD_FRONT_BG);
    gui_window_draw_widgets(window);

    draw_text();
    draw_info();
}

static void
close_window(window_st *window)
{
    gui_wm_remove_window(window);
    app_notepad.main_window = NULL;

    heap_free(app_state);
    app_state = NULL;
}

static void
init_window(void)
{
    app_state_st *a = app_state;

    a->window_surface.size.width = WINDOW_WIDTH;
    a->window_surface.size.height = WINDOW_HEIGHT;
    a->window_surface.pitch = WINDOW_WIDTH;
    a->window_surface.pixels = a->window_pixels;

    a->window.surface = &a->window_surface;
    a->window.title = "Notepad";
    a->window.widgets = a->widgets;
    a->window.widgets_capacity = sizeof(a->widgets) / sizeof(a->widgets[0]);
    a->window.draw = draw_window;
    a->window.on_close = close_window;
    a->window.on_key_down = on_key_down;
    a->window.on_active_change = on_active_change;

    gui_window_init_frame(&a->window, &a->title_bar, &a->close_button);
}

static int
init_app(void)
{
    ASSERT(!app_state);

    app_state = heap_alloc(sizeof(app_state_st), "Notepad app", 0);

    if (!app_state) {
        return E_NOT_ENOUGH_MEMORY;
    }

    memset(app_state, 0, sizeof(app_state_st));
    rust_notepad_reset();
    init_window();

    app_notepad.main_window = &app_state->window;

    return E_OK;
}

global app_st app_notepad = {
    .name = "Notepad",
    .icon = &icon_notepad,
    .init = init_app,
};
