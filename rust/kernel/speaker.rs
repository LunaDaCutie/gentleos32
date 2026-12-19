// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: kernel/speaker.rs - Driver for PC speaker (was kernel/speaker.c)
//
// A song is a list of notes ending with one of duration 0. The timer
// interrupt moves it on, every tick. An owner is any pointer an app
// chooses, so that one app doesn't stop another app's song.

use super::cpu::{inb, outb, Lock};
use crate::base::file::NoteSt;
use crate::os::AppState;
use core::ptr::null;

const PIT_CR2: u16 = 0x42; // PIT counter 2 data port
const PIT_CWR: u16 = 0x43; // PIT control word register
const PPI_PB: u16 = 0x61; // Port B of 8255A-5 PPI

/// Played instead of silence, to prevent glitching in QEMU
const REST_PITCH: u32 = 59659;

pub const STOPPED: u8 = 0;
pub const PLAYING: u8 = 1;
pub const PAUSED: u8 = 2;

/// speaker_state_st in C
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SpeakerState {
    pub state: u8,

    pub song: *const NoteSt,
    pub song_owner: *const u8,
    pub song_elapsed_ticks: u32,

    note: *const NoteSt,
    note_ticks_left: u32,
}

pub const IDLE: SpeakerState = SpeakerState {
    state: STOPPED,
    song: null(),
    song_owner: null(),
    song_elapsed_ticks: 0,
    note: null(),
    note_ticks_left: 0,
};

static SPEAKER: AppState<SpeakerState> = AppState::new(IDLE);

fn set_freq(hz: u32) {
    // 0 turns the speaker off
    if hz == 0 {
        outb(inb(PPI_PB) & !0x03, PPI_PB);
        return;
    }

    // Counter 2 of the PIT in mode 3 (square wave), at that frequency
    let divisor = 1_193_180 / hz;
    outb(0xB6, PIT_CWR);
    outb(divisor as u8, PIT_CR2);
    outb((divisor >> 8) as u8, PIT_CR2);

    // Speaker enable and gate bits on
    outb(inb(PPI_PB) | 0x03, PPI_PB);
}

fn note_freq(note: *const NoteSt) -> u32 {
    match unsafe { (*note).pitch } {
        0 => REST_PITCH,
        pitch => pitch as u32,
    }
}

/// Start the current note. Call it locked or in the interrupt.
fn start_note(s: &mut SpeakerState) {
    if s.note.is_null() || unsafe { (*s.note).duration } == 0 {
        // Keep the song, owner and elapsed time, to be inspected
        s.state = STOPPED;
        s.note = null();
        set_freq(0);
        return;
    }

    s.note_ticks_left = unsafe { (*s.note).duration } as u32;
    set_freq(note_freq(s.note));
}

#[no_mangle]
pub unsafe extern "C" fn krn_speaker_get_state(out: *mut SpeakerState) {
    let _lock = Lock::new();

    *out = *SPEAKER.get();
}

#[no_mangle]
pub extern "C" fn krn_speaker_play_song(notes: *const NoteSt, owner: *const u8) {
    let _lock = Lock::new();
    let s = SPEAKER.get();

    *s = SpeakerState {
        state: PLAYING,
        song: notes,
        song_owner: owner,
        song_elapsed_ticks: 0,
        note: notes,
        note_ticks_left: 0,
    };

    start_note(s);
}

#[no_mangle]
pub extern "C" fn krn_speaker_play_freq(hz: u32, owner: *mut u8) {
    static NOTES: AppState<[NoteSt; 2]> =
        AppState::new([NoteSt { pitch: 0, duration: 0 }, NoteSt { pitch: 0, duration: 0 }]);
    let _lock = Lock::new();
    let notes = NOTES.get();

    notes[0] = NoteSt { pitch: hz as u16, duration: 0xffff };
    notes[1] = NoteSt { pitch: 0, duration: 0 };

    krn_speaker_play_song(notes.as_ptr(), owner);
}

/// The state, locked, if the owner's song is the one playing
fn owned_by(owner: *const u8) -> Option<(Lock, &'static mut SpeakerState)> {
    let lock = Lock::new();
    let s = SPEAKER.get();

    if s.song_owner == owner {
        Some((lock, s))
    } else {
        None
    }
}

#[no_mangle]
pub extern "C" fn krn_speaker_pause(owner: *const u8) {
    if let Some((_lock, s)) = owned_by(owner) {
        if s.state == PLAYING {
            s.state = PAUSED;
            set_freq(REST_PITCH);
        }
    }
}

#[no_mangle]
pub extern "C" fn krn_speaker_resume(owner: *const u8) {
    if let Some((_lock, s)) = owned_by(owner) {
        if s.state == PAUSED {
            s.state = PLAYING;
            set_freq(note_freq(s.note));
        }
    }
}

#[no_mangle]
pub extern "C" fn krn_speaker_stop(owner: *const u8) {
    if let Some((_lock, s)) = owned_by(owner) {
        *s = IDLE;
        set_freq(0);
    }
}

#[no_mangle]
pub extern "C" fn krn_speaker_seek(owner: *const u8, ticks: u32) {
    let Some((_lock, s)) = owned_by(owner) else {
        return;
    };

    if s.song.is_null() {
        return;
    }

    let mut note = s.song;
    let mut ticks_before_note = 0;

    unsafe {
        while (*note).duration != 0 {
            let duration = (*note).duration as u32;

            if ticks_before_note + duration > ticks {
                break;
            }

            ticks_before_note += duration;
            note = note.add(1);
        }

        // Past the end of the song
        if (*note).duration == 0 {
            return;
        }

        s.song_elapsed_ticks = ticks;
        s.note = note;
        s.note_ticks_left = (*note).duration as u32 - (ticks - ticks_before_note);
    }

    if s.state == PLAYING {
        set_freq(note_freq(note));
    }
}

/// Called by the timer interrupt, every tick
#[no_mangle]
pub extern "C" fn krn_speaker_on_tick() {
    let s = SPEAKER.get();

    if s.state != PLAYING {
        return;
    }

    s.song_elapsed_ticks += 1;
    s.note_ticks_left -= 1;

    if s.note_ticks_left > 0 {
        return;
    }

    s.note = unsafe { s.note.add(1) };
    start_note(s);
}
