/*
 * Copyright (c) 2026 luke8086
 * Modified by Luna, December 2026
 * Distributed under the terms of GPL-2 License
 *
 * File: blackjack.c - Blackjack game
 *
 * The rules are written in Rust (rust/blackjack.rs), this file draws the
 * cards and the buttons.
 */

#include <feat.h>
#include <rust.h>

enum {
    SPACING = 10,

    CARD_WIDTH = 30,
    CARD_HEIGHT = 45,
    CARD_SPACING = 4,
    CARDS_X = SPACING,
    CARDS_MAX = 6,
    CARDS_WIDTH = CARDS_MAX * CARD_WIDTH + (CARDS_MAX - 1) * CARD_SPACING,
    CARDS_DEALER_Y = TITLE_BAR_HEIGHT + SPACING,
    DIVIDER_Y = CARDS_DEALER_Y + CARD_HEIGHT + SPACING,
    CARDS_PLAYER_Y = DIVIDER_Y + 1 + SPACING,

    WINDOW_WIDTH = CARDS_X + CARDS_WIDTH + SPACING,

    BUTTON_WIDTH = 60,
    BUTTON_HEIGHT = 28,
    BUTTON_SPACING = SPACING * 2,
    BUTTONS_Y = CARDS_PLAYER_Y + CARD_HEIGHT + SPACING,
    BUTTONS_TOTAL_W = 2 * BUTTON_WIDTH + BUTTON_SPACING,
    BUTTON_HIT_X = (WINDOW_WIDTH - BUTTONS_TOTAL_W) / 2,
    BUTTON_STAND_X = BUTTON_HIT_X + BUTTON_WIDTH + BUTTON_SPACING,
    BUTTON_DEAL_X = (WINDOW_WIDTH - BUTTON_WIDTH) / 2,

    WINDOW_HEIGHT = BUTTONS_Y + BUTTON_HEIGHT + SPACING,

    HAND_SIZE_MAX = 11, /* 4*A + 4*2 + 3*3 */
};

enum {
    PLAYER = 0,
    DEALER = 1,
};

typedef struct {
    uint8_t window_pixels[WINDOW_WIDTH * WINDOW_HEIGHT];
    surface_st window_surface;
    window_st window;

    widget_st title_bar;
    widget_st close_button;
    widget_st hit_button;
    widget_st stand_button;
    widget_st deal_button;
    widget_st *widgets[5];

    card_game_st game;

} app_state_st;

static app_state_st *app_state = NULL;

static void
draw_card(int x, int y, card_t card, int face_up)
{
    app_state_st *a = app_state;

    if (face_up) {
        card_draw(&a->game, x, y, card, 0);
    } else {
        card_back_draw(&a->game, x, y);
    }
}

static void
draw_hand(int who)
{
    app_state_st *a = app_state;
    int count = rust_blackjack_count(who);
    int y = who == PLAYER ? CARDS_PLAYER_Y : CARDS_DEALER_Y;
    int all_face_up = who == PLAYER || rust_blackjack_over();
    rect_st r = gui_rect_make(CARDS_X, y, CARDS_WIDTH, CARD_HEIGHT);

    gui_surface_draw_rect(a->window.surface, r, COLOR_WIDGET_BG);

    int step = CARD_WIDTH + CARD_SPACING;

    if (count > 1) {
        int max_step = (CARDS_WIDTH - CARD_WIDTH) / (count - 1);
        step = MIN(step, max_step);
    }

    for (int i = 0; i < count; i++) {
        int x = CARDS_X + i * step;
        draw_card(x, y, rust_blackjack_card(who, i), all_face_up || i == 0);
    }

    gui_wm_render_window_region(&a->window, r);
}

static void
update_buttons(void)
{
    app_state_st *a = app_state;
    int over = rust_blackjack_over();

    a->hit_button.hidden = over;
    a->stand_button.hidden = over;
    a->deal_button.hidden = !over;

    rect_st r = gui_rect_make(1, BUTTONS_Y, WINDOW_WIDTH - 2, BUTTON_HEIGHT);
    gui_surface_draw_rect(a->window.surface, r, COLOR_WIDGET_BG);

    gui_widget_draw(&a->hit_button);
    gui_widget_draw(&a->stand_button);
    gui_widget_draw(&a->deal_button);

    gui_wm_render_window_region(&a->window, r);
}

static void
update_status(void)
{
    if (!rust_blackjack_over()) {
        gui_status_set("Dealer: ?  You:%2d  \xb3  W:%d  L:%d",
            rust_blackjack_score(PLAYER), rust_blackjack_wins(), rust_blackjack_losses());
    } else {
        gui_status_set("Dealer:%2d  You:%2d  \xb3  %s  \xb3  W:%d  L:%d",
            rust_blackjack_score(DEALER), rust_blackjack_score(PLAYER),
            rust_blackjack_message(), rust_blackjack_wins(), rust_blackjack_losses());
    }
}

/* Show everything after a move */
static void
update_all(void)
{
    draw_hand(PLAYER);
    draw_hand(DEALER);
    update_buttons();
    update_status();
}

static void
restart_game(void)
{
    rust_blackjack_restart();
    update_all();
}

static void
on_hit_button(widget_st *widget, event_st event, point_st pos)
{
    gui_button_on_pointer_up(widget, event, pos);

    if (!rust_blackjack_over()) {
        rust_blackjack_hit();
        update_all();
    }
}

static void
on_stand_button(widget_st *widget, event_st event, point_st pos)
{
    gui_button_on_pointer_up(widget, event, pos);

    if (!rust_blackjack_over()) {
        rust_blackjack_stand();
        update_all();
    }
}

static void
on_deal_button(widget_st *widget, event_st event, point_st pos)
{
    gui_button_on_pointer_up(widget, event, pos);

    if (rust_blackjack_over()) {
        restart_game();
    }
}

static void
draw_window(window_st *window)
{
    app_state_st *a = app_state;

    gui_window_draw(window, COLOR_WIDGET_BG);
    gui_surface_draw_h_seg(window->surface, 1, DIVIDER_Y, WINDOW_WIDTH - 2, COLOR_BORDER);

    draw_hand(PLAYER);
    draw_hand(DEALER);

    gui_widget_draw(&a->hit_button);
    gui_widget_draw(&a->stand_button);
    gui_widget_draw(&a->deal_button);
}

static void
on_active_change(window_st *window)
{
    if (window->active) {
        update_status();
    }
}

static void
close_window(window_st *window _unsd)
{
    gui_wm_remove_window(window);
    app_blackjack.main_window = NULL;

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
    a->window.title = "Blackjack";
    a->window.widgets = a->widgets;
    a->window.widgets_capacity = sizeof(a->widgets) / sizeof(a->widgets[0]);
    a->window.draw = draw_window;
    a->window.on_active_change = on_active_change;
    a->window.on_close = close_window;

    a->game.surface = &a->window_surface;
    a->game.card_width = CARD_WIDTH;
    a->game.card_height = CARD_HEIGHT;

    gui_window_init_frame(&a->window, &a->title_bar, &a->close_button);
}

static void
init_buttons(void)
{
    app_state_st *a = app_state;

    gui_button_init(&a->hit_button);
    a->hit_button.rect = gui_rect_make(BUTTON_HIT_X, BUTTONS_Y, BUTTON_WIDTH, BUTTON_HEIGHT);
    a->hit_button.label = "Hit";
    a->hit_button.on_pointer_up = on_hit_button;
    gui_window_add_widget(&a->window, &a->hit_button);

    gui_button_init(&a->stand_button);
    a->stand_button.rect = gui_rect_make(BUTTON_STAND_X, BUTTONS_Y, BUTTON_WIDTH,
        BUTTON_HEIGHT);
    a->stand_button.label = "Stand";
    a->stand_button.on_pointer_up = on_stand_button;
    gui_window_add_widget(&a->window, &a->stand_button);

    gui_button_init(&a->deal_button);
    a->deal_button.rect = gui_rect_make(BUTTON_DEAL_X, BUTTONS_Y, BUTTON_WIDTH,
        BUTTON_HEIGHT);
    a->deal_button.label = "Deal";
    a->deal_button.hidden = 1;
    a->deal_button.on_pointer_up = on_deal_button;
    gui_window_add_widget(&a->window, &a->deal_button);
}

static int
init_app(void)
{
    ASSERT(!app_state);

    app_state = heap_alloc(sizeof(app_state_st), "Blackjack app", 0);

    if (!app_state) {
        return E_NOT_ENOUGH_MEMORY;
    }

    init_window();
    init_buttons();

    restart_game();

    app_blackjack.main_window = &app_state->window;

    return E_OK;
}

global app_st app_blackjack = {
    .name = "Blackjack",
    .icon = &icon_blackjack,
    .init = init_app,
};
