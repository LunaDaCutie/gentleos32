// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/calc.rs - Calculator app (was apps/calc.c)
//
// Whole numbers only, from -2147483648 to 2147483647. Anything that would
// go outside that, or a division by zero, shows ERR until C is pressed.

struct Calc {
    current: i32,
    stored: i32,
    last_operand: i32,
    op: u8,
    last_op: u8,
    new_number: bool,
    error: bool,
}

const RESET: Calc = Calc {
    current: 0,
    stored: 0,
    last_operand: 0,
    op: 0,
    last_op: 0,
    new_number: true,
    error: false,
};

// There is only ever one Calculator window
static mut CALC: Calc = RESET;

impl Calc {
    fn exec(&mut self) {
        let a = self.stored;
        let b = self.current;

        let result = match self.op {
            b'+' => a.checked_add(b),
            b'-' => a.checked_sub(b),
            b'*' => a.checked_mul(b),
            b'/' => a.checked_div(b),
            _ => Some(b),
        };

        match result {
            Some(value) => self.current = value,
            None => self.error = true,
        }

        self.op = 0;
        self.new_number = true;
    }

    fn press(&mut self, key: u8) {
        if self.error && key != b'C' {
            return;
        }

        match key {
            b'0'..=b'9' => {
                let digit = (key - b'0') as i32;

                if self.new_number {
                    self.current = digit;
                    self.new_number = false;
                } else if let Some(value) =
                    self.current.checked_mul(10).and_then(|v| v.checked_add(digit))
                {
                    self.current = value;
                }
            }
            b'C' => *self = RESET,
            b'=' => {
                if self.op != 0 {
                    self.last_op = self.op;
                    self.last_operand = self.current;
                    self.exec();
                } else if self.last_op != 0 {
                    // Pressing = again repeats the last operation
                    self.stored = self.current;
                    self.current = self.last_operand;
                    self.op = self.last_op;
                    self.exec();
                }
            }
            b'+' | b'-' | b'*' | b'/' => {
                if self.op != 0 && !self.new_number {
                    self.exec();
                }

                self.stored = self.current;
                self.op = key;
                self.last_op = 0;
                self.new_number = true;
            }
            _ => {}
        }
    }

    // Write the display text as a C string, return its length
    fn display(&self, buf: &mut [u8]) -> usize {
        let mut digits = [0u8; 12];
        let mut n = 0;

        if self.error {
            digits[..3].copy_from_slice(b"ERR");
            n = 3;
        } else {
            // Work with the negative value, which also fits -2147483648
            let negative = self.current < 0;
            let mut v = if negative { self.current } else { -self.current };

            loop {
                digits[n] = b'0' + (-(v % 10)) as u8;
                n += 1;
                v /= 10;

                if v == 0 {
                    break;
                }
            }

            if negative {
                digits[n] = b'-';
                n += 1;
            }

            digits[..n].reverse();
        }

        let len = n.min(buf.len().saturating_sub(1));
        buf[..len].copy_from_slice(&digits[..len]);

        if len < buf.len() {
            buf[len] = 0;
        }

        len
    }
}

fn calc() -> &'static mut Calc {
    unsafe { &mut *core::ptr::addr_of_mut!(CALC) }
}

// The window

use crate::gui::*;
use crate::kernel::event::Event;
use crate::os::AppState;

const BUTTON_SIZE: i32 = 36;
const BUTTON_COLS: i32 = 4;
const BUTTON_ROWS: i32 = 4;
const BUTTONS: usize = (BUTTON_COLS * BUTTON_ROWS) as usize;

const DISPLAY_Y: i32 = TITLE_BAR_HEIGHT - 1;
const DISPLAY_HEIGHT: i32 = BUTTON_SIZE;

const GRID_BORDER: i32 = 1;
const GRID_Y: i32 = DISPLAY_Y + DISPLAY_HEIGHT - 1;
const GRID_WIDTH: i32 = grid_size_spaced(BUTTON_SIZE, BUTTON_COLS, GRID_BORDER);
const GRID_HEIGHT: i32 = grid_size_spaced(BUTTON_SIZE, BUTTON_ROWS, GRID_BORDER);

const WIDTH: i32 = GRID_WIDTH;
const HEIGHT: i32 = GRID_Y + GRID_HEIGHT;

const LABELS: [&core::ffi::CStr; BUTTONS] = [
    c"7", c"8", c"9", c"/", //
    c"4", c"5", c"6", c"*", //
    c"1", c"2", c"3", c"-", //
    c"0", c"C", c"=", c"+",
];

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, { BUTTONS + 2 }>,
    buttons: [Widget; BUTTONS],
    grid: Grid,
}

static STATE: AppSlot<State> = AppSlot::new();

extern "C" {
    static icon_calc: Bitmap;
}

#[no_mangle]
pub static app_calc: AppState<App> = app(c"Calculator", &raw const icon_calc, init_app);

fn update_display(a: &mut State) {
    let t = theme();
    let mut buf = [0u8; 32];
    let len = calc().display(&mut buf);
    let text = core::ffi::CStr::from_bytes_until_nul(&buf).unwrap_or(c"");
    let rect = unsafe { gui_rect_shrink(Rect::new(0, DISPLAY_Y, GRID_WIDTH, DISPLAY_HEIGHT), 1) };
    let font = font_8x16();
    let (fw, fh) = unsafe { ((*font).size.width, (*font).size.height) };

    a.win.rect(rect, t.widget_bg);
    a.win.text_at(
        rect.x + rect.width - len as i32 * fw - 10,
        rect.y + (rect.height - fh) / 2 + 1,
        font,
        text,
        t.widget_fg,
        t.widget_bg,
    );
    a.win.render(rect);
}

unsafe extern "C" fn draw_window(_: *mut Window) {
    let a = STATE.get();

    a.win.draw_frame(theme().border);
    update_display(a);
}

unsafe extern "C" fn on_button_press(widget: *mut Widget, event: Event, pos: Point) {
    gui_button_on_pointer_up(widget, event, pos);

    calc().press(*(*widget).label as u8);
    update_display(STATE.get());
}

unsafe extern "C" fn close_window(window: *mut Window) {
    STATE.close(window, &app_calc);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Calc app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.win.init(WIDTH, HEIGHT, c"Calculator");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_close = Some(close_window);

    a.grid = Grid {
        cell_width: BUTTON_SIZE,
        cell_height: BUTTON_SIZE,
        cols: BUTTON_COLS,
        rows: BUTTON_ROWS,
        border: GRID_BORDER,
        x: 0,
        y: GRID_Y,
    };

    for i in 0..BUTTONS {
        let button = &mut a.buttons[i];

        gui_button_init(button);
        button.rect = gui_grid_cell_rect(&mut a.grid, i as i32 % BUTTON_COLS, i as i32 / BUTTON_COLS);
        button.hide_border = 1;
        button.label = LABELS[i].as_ptr();
        button.font = font_8x16();
        button.on_pointer_up = Some(on_button_press);

        a.win.add(button);
    }

    *calc() = RESET;
    app_calc.get().main_window = a.win.win();

    E_OK
}
