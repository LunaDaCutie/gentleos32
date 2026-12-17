// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: notepad.rs - The text editing of Notepad (apps/notepad.c draws it)
//
// The text is one buffer of chars. Rows are the lines as shown: a line
// longer than the window wraps onto the next row.

use crate::os::AppState;

const TEXT_MAX: usize = 8000;
const COLS: usize = 64;

// Cursor moves, see rust_notepad_move()
const MOVE_LEFT: i32 = 0;
const MOVE_RIGHT: i32 = 1;
const MOVE_HOME: i32 = 2;
const MOVE_END: i32 = 3;

struct Editor {
    text: [u8; TEXT_MAX],
    len: usize,
    cursor: usize,
    row_starts: [u16; TEXT_MAX + 1],
    rows: usize,
}

static EDITOR: AppState<Editor> = AppState::new(Editor {
    text: [0; TEXT_MAX],
    len: 0,
    cursor: 0,
    row_starts: [0; TEXT_MAX + 1],
    rows: 0, // all zeros keeps the buffer out of the disk image, see reset
});

impl Editor {
    fn find_rows(&mut self) {
        let mut col = 0;

        self.rows = 1;
        self.row_starts[0] = 0;

        for i in 0..self.len {
            // A full row wraps, the rest of the line goes on the next one
            if col == COLS {
                self.row_starts[self.rows] = i as u16;
                self.rows += 1;
                col = 0;
            }

            if self.text[i] == b'\n' {
                self.row_starts[self.rows] = (i + 1) as u16;
                self.rows += 1;
                col = 0;
            } else {
                col += 1;
            }
        }
    }

    fn row_of(&self, pos: usize) -> usize {
        let mut row = 0;

        while row + 1 < self.rows && self.row_starts[row + 1] as usize <= pos {
            row += 1;
        }

        row
    }

    fn row_start(&self, row: usize) -> usize {
        self.row_starts[row.min(self.rows.max(1) - 1)] as usize
    }

    /// Where a row ends: before its newline, or where it wraps
    fn row_end(&self, row: usize) -> usize {
        if row + 1 >= self.rows {
            return self.len;
        }

        let next = self.row_starts[row + 1] as usize;

        if self.text[next - 1] == b'\n' {
            next - 1
        } else {
            next
        }
    }

    fn insert(&mut self, ch: u8) -> bool {
        if self.len >= TEXT_MAX {
            return false;
        }

        self.text.copy_within(self.cursor..self.len, self.cursor + 1);
        self.text[self.cursor] = ch;
        self.cursor += 1;
        self.len += 1;
        self.find_rows();
        true
    }

    fn delete_at(&mut self, pos: usize) {
        if pos >= self.len {
            return;
        }

        self.text.copy_within(pos + 1..self.len, pos);
        self.len -= 1;

        if self.cursor > pos {
            self.cursor -= 1;
        }

        self.find_rows();
    }

    fn move_rows(&mut self, delta: i32) {
        let row = self.row_of(self.cursor);
        let col = self.cursor - self.row_start(row);
        let target = (row as i32 + delta).clamp(0, self.rows.max(1) as i32 - 1) as usize;

        self.cursor = (self.row_start(target) + col).min(self.row_end(target));
    }
}

#[no_mangle]
pub extern "C" fn rust_notepad_reset() {
    let e = EDITOR.get();

    e.len = 0;
    e.cursor = 0;
    e.find_rows();
}

/// Type a char at the cursor, return 0 when the text is full
#[no_mangle]
pub extern "C" fn rust_notepad_insert(ch: u8) -> i32 {
    EDITOR.get().insert(ch) as i32
}

/// Backspace: delete the char before the cursor
#[no_mangle]
pub extern "C" fn rust_notepad_backspace() {
    let e = EDITOR.get();

    if e.cursor > 0 {
        e.delete_at(e.cursor - 1);
    }
}

/// Delete: delete the char at the cursor
#[no_mangle]
pub extern "C" fn rust_notepad_delete() {
    let e = EDITOR.get();
    e.delete_at(e.cursor);
}

/// Move the cursor: 0 left, 1 right, 2 to the start of the row, 3 to its end
#[no_mangle]
pub extern "C" fn rust_notepad_move(how: i32) {
    let e = EDITOR.get();
    let row = e.row_of(e.cursor);

    e.cursor = match how {
        MOVE_LEFT => e.cursor.saturating_sub(1),
        MOVE_RIGHT => (e.cursor + 1).min(e.len),
        MOVE_HOME => e.row_start(row),
        MOVE_END => e.row_end(row),
        _ => e.cursor,
    };
}

/// Move the cursor up (negative) or down by rows, keeping its column
#[no_mangle]
pub extern "C" fn rust_notepad_move_rows(delta: i32) {
    EDITOR.get().move_rows(delta);
}

#[no_mangle]
pub extern "C" fn rust_notepad_text() -> *const u8 {
    EDITOR.get().text.as_ptr()
}

#[no_mangle]
pub extern "C" fn rust_notepad_len() -> i32 {
    EDITOR.get().len as i32
}

#[no_mangle]
pub extern "C" fn rust_notepad_cursor() -> i32 {
    EDITOR.get().cursor as i32
}

#[no_mangle]
pub extern "C" fn rust_notepad_rows() -> i32 {
    EDITOR.get().rows as i32
}

#[no_mangle]
pub extern "C" fn rust_notepad_row_of(pos: i32) -> i32 {
    EDITOR.get().row_of(pos.max(0) as usize) as i32
}

#[no_mangle]
pub extern "C" fn rust_notepad_row_start(row: i32) -> i32 {
    EDITOR.get().row_start(row.max(0) as usize) as i32
}

#[no_mangle]
pub extern "C" fn rust_notepad_row_end(row: i32) -> i32 {
    EDITOR.get().row_end(row.max(0) as usize) as i32
}
