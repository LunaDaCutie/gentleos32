/*
 * Copyright (c) 2026 Luna
 * Distributed under the terms of GPL-2 License
 *
 * File: notepad.c - Simple text editor
 *
 * The text is kept in memory only, there is no saving yet. Long lines
 * wrap at the edge of the window.
 */

#include <gui.h>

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
    LINES_MAX = TEXT_MAX + 1,
    TAB_SPACES = 4,
};

typedef struct {
    uint8_t window_pixels[WINDOW_WIDTH * WINDOW_HEIGHT];
    surface_st window_surface;
    window_st window;

    widget_st title_bar;
    widget_st close_button;
    widget_st *widgets[2];

    char text[TEXT_MAX];
    int len;
    int cursor;
    int top;                /* first line shown */

    /* Start of every line on screen, with long lines wrapped */
    uint16_t line_starts[LINES_MAX];
    int lines;
} app_state_st;

static app_state_st *app_state = NULL;

/* Move n chars from src to dst, the two may overlap */
static void
move_chars(char *dst, const char *src, int n)
{
    int i;

    if (dst < src) {
        for (i = 0; i < n; ++i) {
            dst[i] = src[i];
        }
    } else {
        for (i = n - 1; i >= 0; --i) {
            dst[i] = src[i];
        }
    }
}

static void
find_lines(void)
{
    app_state_st *a = app_state;
    int i, col = 0;

    a->lines = 1;
    a->line_starts[0] = 0;

    for (i = 0; i < a->len; ++i) {
        /* A full row wraps, the rest of the line goes on the next one */
        if (col == COLS) {
            a->line_starts[a->lines++] = (uint16_t)i;
            col = 0;
        }

        if (a->text[i] == '\n') {
            a->line_starts[a->lines++] = (uint16_t)(i + 1);
            col = 0;
        } else {
            ++col;
        }
    }
}

static int
line_of(int pos)
{
    app_state_st *a = app_state;
    int line = 0;

    while (line + 1 < a->lines && a->line_starts[line + 1] <= pos) {
        ++line;
    }

    return line;
}

static int
line_end(int line)
{
    app_state_st *a = app_state;

    if (line + 1 >= a->lines) {
        return a->len;
    }

    /* Before the newline, or at the wrap point */
    int next = a->line_starts[line + 1];

    return a->text[next - 1] == '\n' ? next - 1 : next;
}

static void
draw_info(void)
{
    app_state_st *a = app_state;
    rect_st rect = gui_rect_make(PADDING, INFO_Y, WINDOW_WIDTH - 2 * PADDING, INFO_H);
    int line = line_of(a->cursor);
    char buf[64];

    gui_surface_draw_rect(a->window.surface, rect, COLOR_WIDGET_BG);
    snprintf(buf, sizeof(buf), "Ln %d, Col %d   %d/%d chars", line + 1,
        a->cursor - a->line_starts[line] + 1, a->len, TEXT_MAX);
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
    int row, i;

    gui_surface_draw_rect(sf, rect, COLOR_CARD_FRONT_BG);

    for (row = 0; row < ROWS && a->top + row < a->lines; ++row) {
        int line = a->top + row;
        int end = line_end(line);

        for (i = a->line_starts[line]; i <= end; ++i) {
            int x = TEXT_X + (i - a->line_starts[line]) * CHAR_W;
            int y = TEXT_Y + row * CHAR_H;
            int is_cursor = i == a->cursor && a->window.active;
            uint8_t ch = i < end ? (uint8_t)a->text[i] : ' ';

            if (i == end && !is_cursor) {
                break;
            }

            if (x + CHAR_W > TEXT_X + TEXT_W) {
                break;
            }

            gui_surface_draw_char(sf, (uint16_t)x, (uint16_t)y, font_8x16, ch,
                is_cursor ? COLOR_ACCENT_FG : COLOR_CARD_BLACK_FG,
                is_cursor ? COLOR_ACCENT : COLOR_CARD_FRONT_BG);
        }
    }

    gui_wm_render_window_region(&a->window, rect);
}

static void
update(void)
{
    app_state_st *a = app_state;
    int line;

    find_lines();
    line = line_of(a->cursor);

    if (line < a->top) {
        a->top = line;
    } else if (line >= a->top + ROWS) {
        a->top = line - ROWS + 1;
    }

    a->top = MAX(0, MIN(a->top, a->lines - 1));

    draw_text();
    draw_info();
}

static void
insert(char ch)
{
    app_state_st *a = app_state;

    if (a->len >= TEXT_MAX) {
        gui_status_set("Notepad is full");
        return;
    }

    move_chars(a->text + a->cursor + 1, a->text + a->cursor, a->len - a->cursor);
    a->text[a->cursor++] = ch;
    ++a->len;
}

static void
delete_at(int pos)
{
    app_state_st *a = app_state;

    if (pos < 0 || pos >= a->len) {
        return;
    }

    move_chars(a->text + pos, a->text + pos + 1, a->len - pos - 1);
    --a->len;

    if (a->cursor > pos) {
        --a->cursor;
    }
}

static void
move_lines(int delta)
{
    app_state_st *a = app_state;
    int line = line_of(a->cursor);
    int col = a->cursor - a->line_starts[line];
    int target = MAX(0, MIN(a->lines - 1, line + delta));

    a->cursor = MIN(a->line_starts[target] + col, line_end(target));
}

static void
on_key_down(window_st *window _unsd, event_st event)
{
    app_state_st *a = app_state;
    char ch;
    int i;

    switch (event.key_code) {
    case KEY_LEFT:
        a->cursor = MAX(0, a->cursor - 1);
        break;
    case KEY_RIGHT:
        a->cursor = MIN(a->len, a->cursor + 1);
        break;
    case KEY_UP:
        move_lines(-1);
        break;
    case KEY_DOWN:
        move_lines(1);
        break;
    case KEY_PGUP:
        move_lines(-ROWS);
        break;
    case KEY_PGDN:
        move_lines(ROWS);
        break;
    case KEY_HOME:
        a->cursor = a->line_starts[line_of(a->cursor)];
        break;
    case KEY_END:
        a->cursor = line_end(line_of(a->cursor));
        break;
    case KEY_BKSP:
        delete_at(a->cursor - 1);
        break;
    case KEY_DEL:
        delete_at(a->cursor);
        break;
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

    find_lines();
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
    find_lines();
    init_window();

    app_notepad.main_window = &app_state->window;

    return E_OK;
}

global app_st app_notepad = {
    .name = "Notepad",
    .icon = &icon_notepad,
    .init = init_app,
};
