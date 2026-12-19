// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: base/song.rs - Operations on songs (was lib/song.c)

use super::file::{FileSt, NoteSt};

const TICK_FREQUENCY: u32 = 100;

#[no_mangle]
pub unsafe extern "C" fn song_init_notes(song: *mut FileSt) {
    let mut note = (*song).addr as *mut NoteSt;
    let count = (*song).size as usize / core::mem::size_of::<NoteSt>();

    if count == 0 {
        return;
    }

    (*note.add(count - 1)).duration = 0; // Just in case

    // Durations are stored in milliseconds, convert them to ticks
    while (*note).duration != 0 {
        let ms = (*note).duration as u32;
        (*note).duration = ((ms * TICK_FREQUENCY + 999) / 1000) as u16;
        note = note.add(1);
    }
}

#[no_mangle]
pub unsafe extern "C" fn song_get_total_ticks(mut note: *const NoteSt) -> u32 {
    let mut ticks = 0;

    while (*note).duration != 0 {
        ticks += (*note).duration as u32;
        note = note.add(1);
    }

    ticks
}
