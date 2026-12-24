// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/player.rs - Music player app (was apps/player.c)
//
// Plays the songs on the PC speaker, and a .wav file opened from Files
// on the Sound Blaster 16, at the end of the list.

use crate::base::file::{file_count, file_get, FileSt, NoteSt, FILE_TYPE_SONG};
use crate::base::heap::{heap_alloc, heap_free};
use crate::kernel::sb16;
use crate::base::song::song_get_total_ticks;
use crate::base::string::strncmp;
use crate::gui::*;
use crate::kernel::event::Event;
use crate::kernel::speaker::{self, *};
use crate::os::{rand_below, AppState};
use crate::text;
use core::ffi::{c_char, CStr};
use core::ptr::{null, null_mut};

const PADDING: i32 = 8;

const BUTTON_COUNT: usize = 7;
const BUTTON_WIDTH: i32 = 25;
const BUTTON_HEIGHT: i32 = 23;
const BUTTON_GAP: i32 = 4;

const CONTENT_X: i32 = PADDING;
const CONTENT_Y: i32 = TITLE_BAR_HEIGHT + PADDING - 1;
const CONTENT_WIDTH: i32 = BUTTON_COUNT as i32 * BUTTON_WIDTH + (BUTTON_COUNT as i32 - 1) * BUTTON_GAP;

const TITLE_Y: i32 = CONTENT_Y;
const TITLE_HEIGHT: i32 = 8;

const PROGRESS_Y: i32 = TITLE_Y + TITLE_HEIGHT + PADDING;
const PROGRESS_HEIGHT: i32 = 12;

const TIME_Y: i32 = PROGRESS_Y + PROGRESS_HEIGHT + 6;
const TIME_HEIGHT: i32 = 8;

const BUTTON_Y: i32 = TIME_Y + TIME_HEIGHT + PADDING;

const LIST_ROWS: i32 = 8;
const LIST_CELL_HEIGHT: i32 = 16;
const LIST_Y: i32 = BUTTON_Y + BUTTON_HEIGHT + PADDING;
const LIST_HEIGHT: i32 = grid_size_spaced(LIST_CELL_HEIGHT, LIST_ROWS, 1);

const PAGE_BUTTON_SIZE: i32 = 15;
const PAGE_BUTTON_GAP: i32 = 4;
const PAGE_BUTTON_Y: i32 = LIST_Y + LIST_HEIGHT + PADDING;
const PAGE_BUTTON_PREV_X: i32 = CONTENT_X + (CONTENT_WIDTH - 2 * PAGE_BUTTON_SIZE - PAGE_BUTTON_GAP) / 2;
const PAGE_BUTTON_NEXT_X: i32 = PAGE_BUTTON_PREV_X + PAGE_BUTTON_SIZE + PAGE_BUTTON_GAP;

const WIDTH: i32 = CONTENT_X + CONTENT_WIDTH + PADDING;
const HEIGHT: i32 = PAGE_BUTTON_Y + PAGE_BUTTON_SIZE + PADDING;

const SONG_MAX_COUNT: usize = 33;
const REFRESH_TICKS: u32 = TICK_FREQUENCY * 25 / 100; // 0.25s

// The buttons, in order
const PREV: i32 = 0;
const PLAY: i32 = 1;
const PAUSE: i32 = 2;
const STOP: i32 = 3;
const NEXT: i32 = 4;
const AUTOPLAY: usize = 5;
const SHUFFLE: usize = 6;

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, { BUTTON_COUNT + 6 }>,
    progress_bar: ProgressBar,
    buttons: [Widget; BUTTON_COUNT],
    play_list: ListWidget,
    prev_page_button: Widget,
    next_page_button: Widget,

    songs: [*mut FileSt; SONG_MAX_COUNT],
    song_ticks: [u32; SONG_MAX_COUNT],
    song_count: i32,

    play_state: u8,
    total_ticks: u32,
    last_elapsed_secs: u32,
    last_total_secs: u32,
    refresh_ticks: u32,
    right_label: Text<8>,

    /// The .wav file: its entry in the list, and its sound
    wav_file: FileSt,
    wav: Wav,
}

#[derive(Clone, Copy)]
struct Wav {
    /// The whole file, on the heap
    buf: *mut u8,
    start: usize,
    len: usize,
    rate: u32,
    channels: usize,
    bits: usize,
}

static STATE: AppSlot<State> = AppSlot::new();

use crate::data::{icon_player, icon_player_prev, icon_player_play, icon_player_pause, icon_player_stop, icon_player_next, icon_player_autoplay, icon_player_shuffle};

pub static app_player: AppState<App> = app(c"Player", &raw const icon_player, init_app);

/// The speaker knows which app plays by this pointer
fn owner() -> *const u8 {
    &app_player as *const _ as *const u8
}

fn song_name(a: &State, index: i32) -> *const c_char {
    if index < 0 || index >= a.song_count {
        return c"-".as_ptr();
    }

    unsafe { (*a.songs[index as usize]).name.as_ptr() as *const c_char }
}

fn song_notes(a: &State, index: i32) -> *const NoteSt {
    static STOP_NOTE: NoteSt = NoteSt { pitch: 0, duration: 0 };

    if index < 0 || index >= a.song_count {
        return &STOP_NOTE;
    }

    unsafe { (*a.songs[index as usize]).addr as *const NoteSt }
}

/// The state of the speaker, or of the Sound Blaster when it plays for
/// this app
fn speaker_state() -> SpeakerState {
    let (state, sb_owner, ticks) = sb16::state();
    let mut st = speaker::IDLE;

    if sb_owner == owner() {
        st.state = state;
        st.song_owner = sb_owner;
        st.song_elapsed_ticks = ticks;
        return st;
    }

    unsafe { krn_speaker_get_state(&mut st) };
    st
}

fn is_wav(a: &mut State, index: i32) -> bool {
    index >= 0 && index < a.song_count && a.songs[index as usize] == &raw mut a.wav_file
}

/// Play a song on the speaker, or the .wav on the Sound Blaster
fn play_index(a: &mut State, index: i32) {
    if is_wav(a, index) {
        krn_speaker_stop(owner());
        let w = a.wav;
        sb16::play(owner(), unsafe { w.buf.add(w.start) }, w.len, w.rate, w.channels, w.bits);
    } else {
        sb16::stop(owner());
        krn_speaker_play_song(song_notes(a, index), owner());
    }
}

fn stop_all() {
    sb16::stop(owner());
    krn_speaker_stop(owner());
}

/// Stopped, playing or paused, as far as this app is concerned
fn play_state(st: &SpeakerState) -> u8 {
    if st.song_owner != owner() {
        speaker::STOPPED
    } else {
        st.state
    }
}

fn cur_index(a: &State) -> i32 {
    a.play_list.cur_index
}

fn update_status(a: &State) {
    if a.win.window.active == 0 {
        return;
    }

    let fmt = match a.play_state {
        _ if a.song_count == 0 => return unsafe { crate::status!(c"No songs found") },
        speaker::PLAYING => c"Playing: %s",
        speaker::PAUSED => c"Paused: %s",
        _ => c"Stopped: %s",
    };

    unsafe { crate::status!(fmt, song_name(a, cur_index(a))) };
}

fn draw_title(a: &mut State) {
    let t = theme();
    let rect = Rect::new(CONTENT_X, TITLE_Y, CONTENT_WIDTH, TITLE_HEIGHT);
    let title = song_name(a, cur_index(a));

    a.win.rect(rect, t.widget_bg);
    unsafe { gui_surface_draw_str_cc(a.win.sf(), rect, font_5x8(), title, t.widget_fg, t.widget_bg) };
    a.win.render(rect);
}

/// Minutes and seconds, as mm:ss
fn mm_ss(ticks: u32) -> (u32, u32) {
    let secs = ticks / TICK_FREQUENCY;
    ((secs / 60).min(99), secs % 60)
}

fn draw_time(a: &mut State, elapsed_ticks: u32) {
    let t = theme();
    let rect = Rect::new(CONTENT_X, TIME_Y, CONTENT_WIDTH, TIME_HEIGHT);
    let (em, es) = mm_ss(elapsed_ticks);
    let (tm, ts) = mm_ss(a.total_ticks);
    let time = text!(16, "{:02}:{:02} / {:02}:{:02}", em, es, tm, ts);

    a.win.rect(rect, t.widget_bg);
    a.win.text_cc(rect, font_5x8(), time.as_cstr(), t.widget_fg, t.widget_bg);
    a.win.render(rect);

    a.last_elapsed_secs = elapsed_ticks / TICK_FREQUENCY;
    a.last_total_secs = a.total_ticks / TICK_FREQUENCY;
}

fn sync_playback(a: &mut State, st: Option<&SpeakerState>, refresh_status: bool) {
    let st = match st {
        Some(st) => *st,
        None => speaker_state(),
    };

    a.play_state = play_state(&st);

    let elapsed = if a.play_state != speaker::STOPPED { st.song_elapsed_ticks.min(a.total_ticks) } else { 0 };

    if elapsed / TICK_FREQUENCY != a.last_elapsed_secs || a.total_ticks / TICK_FREQUENCY != a.last_total_secs {
        draw_time(a, elapsed);
    }

    unsafe { gui_progress_bar_set_values(&mut a.progress_bar, a.total_ticks as i32, elapsed as i32) };

    if refresh_status {
        update_status(a);
    }
}

fn select_song(a: &mut State, index: i32) {
    if index < 0 || index >= a.song_count {
        return;
    }

    unsafe { gui_list_widget_set_index(&mut a.play_list, index) };

    a.total_ticks = a.song_ticks[index as usize];
    unsafe { gui_progress_bar_set_values(&mut a.progress_bar, a.total_ticks as i32, 0) };

    draw_title(a);
}

fn set_song(a: &mut State, index: i32, force_play: bool) {
    if a.song_count == 0 {
        return;
    }

    let index = (index + a.song_count) % a.song_count;

    select_song(a, index);

    match play_state(&speaker_state()) {
        speaker::PLAYING => play_index(a, index),
        _ if force_play => play_index(a, index),
        speaker::PAUSED => stop_all(),
        _ => {}
    }

    sync_playback(a, None, true);
}

fn stop_song(a: &mut State) {
    stop_all();
    sync_playback(a, None, true);
}

fn seek_song(a: &mut State, ticks: u32) {
    let index = cur_index(a);

    if a.total_ticks == 0 {
        return;
    }

    if play_state(&speaker_state()) == speaker::STOPPED {
        if index < 0 || index >= a.song_count {
            return;
        }

        play_index(a, index);
    }

    let ticks = ticks.min(a.total_ticks - 1);

    if is_wav(a, index) {
        sb16::seek(owner(), (ticks as u64 * a.wav.rate as u64 / TICK_FREQUENCY as u64) as usize);
    } else {
        krn_speaker_seek(owner(), ticks);
    }
    sync_playback(a, None, true);
}

/// Go on after a song ends
fn advance_song(a: &mut State) {
    let cur = cur_index(a);

    if a.buttons[AUTOPLAY].active == 0 {
        stop_song(a);
    } else if a.buttons[SHUFFLE].active != 0 && a.song_count > 1 {
        let mut next = cur;

        while next == cur {
            next = rand_below(a.song_count as u32) as i32;
        }

        set_song(a, next, true);
    } else if cur + 1 >= a.song_count {
        select_song(a, 0);
        stop_song(a);
    } else {
        set_song(a, cur + 1, true);
    }
}

unsafe extern "C" fn on_progress_bar_down(_: *mut ProgressBar, value: i32) {
    seek_song(STATE.get(), value as u32);
}

fn toggle_mode(widget: &mut Widget, name: &CStr) {
    widget.active ^= 1;

    let state = if widget.active != 0 { c"enabled" } else { c"disabled" };
    unsafe { crate::status!(c"%s %s", name.as_ptr(), state.as_ptr()) };
}

unsafe extern "C" fn on_button_down(widget: *mut Widget, event: Event, pos: Point) {
    let a = STATE.get();
    let cur = cur_index(a);

    match (*widget).tag1 {
        PREV => set_song(a, cur - 1, false),
        PLAY => match play_state(&speaker_state()) {
            speaker::PLAYING => {}
            speaker::PAUSED => {
                sb16::resume(owner());
                krn_speaker_resume(owner());
                sync_playback(a, None, true);
            }
            _ => set_song(a, cur, true),
        },
        PAUSE => {
            sb16::pause(owner());
            krn_speaker_pause(owner());
            sync_playback(a, None, true);
        }
        STOP => stop_song(a),
        NEXT => set_song(a, cur + 1, false),
        5 => toggle_mode(&mut *widget, c"Autoplay"),
        6 => toggle_mode(&mut *widget, c"Shuffle"),
        _ => {}
    }

    gui_button_on_pointer_down(widget, event, pos);
}

unsafe extern "C" fn on_list_select(_: *mut ListWidget, index: i32) {
    set_song(STATE.get(), index, false);
}

unsafe extern "C" fn list_label(_: *mut ListWidget, index: i32) -> *const c_char {
    song_name(STATE.get(), index)
}

unsafe extern "C" fn list_right_label(_: *mut ListWidget, index: i32) -> *const c_char {
    let a = STATE.get();

    if index < 0 || index >= a.song_count {
        return null();
    }

    let (m, s) = mm_ss(a.song_ticks[index as usize]);
    a.right_label = text!(8, "  {:02}:{:02}", m, s);
    a.right_label.ptr()
}

unsafe extern "C" fn on_tick(window: *mut Window) {
    let a = STATE.get();
    let st = speaker_state();
    let prev = a.play_state;

    a.play_state = play_state(&st);

    if st.song_owner != owner() {
        if prev != speaker::STOPPED {
            sync_playback(a, Some(&st), true);
        }

        return;
    }

    if a.play_state == speaker::STOPPED {
        advance_song(a);
        return;
    }

    if a.play_state != speaker::PLAYING || (*window).visible == 0 {
        return;
    }

    a.refresh_ticks += 1;

    if a.refresh_ticks >= REFRESH_TICKS {
        a.refresh_ticks = 0;
        sync_playback(a, Some(&st), false);
    }
}

unsafe extern "C" fn draw_window(_: *mut Window) {
    let a = STATE.get();

    a.last_elapsed_secs = u32::MAX;
    a.last_total_secs = u32::MAX;

    a.win.draw_frame(theme().widget_bg);
    draw_title(a);
    sync_playback(a, None, false);
}

unsafe extern "C" fn on_active_change(window: *mut Window) {
    if (*window).active != 0 {
        sync_playback(STATE.get(), None, true);
    }
}

unsafe extern "C" fn close_window(window: *mut Window) {
    stop_all();

    let a = STATE.get();

    if !a.wav.buf.is_null() {
        heap_free(a.wav.buf);
        a.wav.buf = null_mut();
    }

    STATE.close(window, &app_player);
}

/// Find the songs among the files, sorted by name
fn init_songs(a: &mut State) {
    for i in 0..file_count() {
        if a.song_count as usize == SONG_MAX_COUNT {
            break;
        }

        let file = file_get(i);

        if !file.is_null() && unsafe { (*file).kind } == FILE_TYPE_SONG {
            a.songs[a.song_count as usize] = file;
            a.song_count += 1;
        }
    }

    let songs = &mut a.songs[..a.song_count as usize];

    for i in 1..songs.len() {
        let mut j = i;

        while j > 0 && unsafe { strncmp((*songs[j - 1]).name.as_ptr() as _, (*songs[j]).name.as_ptr() as _, 31) } > 0 {
            songs.swap(j - 1, j);
            j -= 1;
        }
    }

    for i in 0..songs.len() {
        a.song_ticks[i] = unsafe { song_get_total_ticks((*songs[i]).addr as *const NoteSt) };
    }
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Player app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.wav = Wav { buf: null_mut(), start: 0, len: 0, rate: 0, channels: 1, bits: 8 };
    init_songs(a);

    a.win.init(WIDTH, HEIGHT, c"Player");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_tick = Some(on_tick);
    a.win.window.on_active_change = Some(on_active_change);
    a.win.window.on_close = Some(close_window);

    gui_progress_bar_init(&mut a.progress_bar, 0, 0);
    a.progress_bar.widget.rect = Rect::new(CONTENT_X, PROGRESS_Y, CONTENT_WIDTH, PROGRESS_HEIGHT);
    a.progress_bar.on_pointer_down = Some(on_progress_bar_down);
    a.win.add(&mut a.progress_bar.widget);

    let icons = [
        &raw const icon_player_prev,
        &raw const icon_player_play,
        &raw const icon_player_pause,
        &raw const icon_player_stop,
        &raw const icon_player_next,
        &raw const icon_player_autoplay,
        &raw const icon_player_shuffle,
    ];

    for (i, b) in a.buttons.iter_mut().enumerate() {
        gui_button_init(b);
        b.rect = Rect::new(CONTENT_X + i as i32 * (BUTTON_WIDTH + BUTTON_GAP), BUTTON_Y, BUTTON_WIDTH, BUTTON_HEIGHT);
        b.tag1 = i as i32;
        b.bitmap = icons[i] as *mut Bitmap;
        b.on_pointer_down = Some(on_button_down);
        a.win.add(b);
    }

    a.buttons[AUTOPLAY].active = 1;

    let l = &mut a.play_list;
    l.grid = Grid {
        cell_width: CONTENT_WIDTH - 2,
        cell_height: LIST_CELL_HEIGHT,
        cols: 1,
        rows: LIST_ROWS,
        border: 1,
        x: CONTENT_X,
        y: LIST_Y,
    };
    l.widget.font = font_5x8();
    l.get_label = Some(list_label);
    l.get_right_label = Some(list_right_label);
    l.on_select = Some(on_list_select);

    gui_list_widget_init(l);
    gui_list_widget_set_item_count(l, a.song_count);
    a.win.add(&mut a.play_list.widget);

    gui_list_widget_init_page_buttons(&mut a.play_list, &mut a.prev_page_button, &mut a.next_page_button);
    a.prev_page_button.rect = Rect::new(PAGE_BUTTON_PREV_X, PAGE_BUTTON_Y, PAGE_BUTTON_SIZE, PAGE_BUTTON_SIZE);
    a.next_page_button.rect = Rect::new(PAGE_BUTTON_NEXT_X, PAGE_BUTTON_Y, PAGE_BUTTON_SIZE, PAGE_BUTTON_SIZE);
    a.win.add(&mut a.prev_page_button);
    a.win.add(&mut a.next_page_button);

    select_song(a, a.play_list.cur_index);
    app_player.get().main_window = a.win.win();

    E_OK
}

fn le16(d: &[u8], at: usize) -> usize {
    d[at] as usize | (d[at + 1] as usize) << 8
}

fn le32(d: &[u8], at: usize) -> usize {
    le16(d, at) | le16(d, at + 2) << 16
}

/// The sound of a .wav file: where it starts, its length, rate, channels
/// and bits. Only PCM, which is what nearly all of them are.
fn parse_wav(d: &[u8]) -> Result<(usize, usize, u32, usize, usize), &'static CStr> {
    if d.len() < 12 || &d[0..4] != b"RIFF" || &d[8..12] != b"WAVE" {
        return Err(c"%s is not a .wav file");
    }

    let mut at = 12;
    let mut fmt = None;

    while at + 8 <= d.len() {
        let size = le32(d, at + 4);
        let body = at + 8;

        if &d[at..at + 4] == b"fmt " && size >= 16 && body + 16 <= d.len() {
            fmt = Some((le16(d, body), le16(d, body + 2), le32(d, body + 4), le16(d, body + 14)));
        } else if &d[at..at + 4] == b"data" {
            let Some((format, channels, rate, bits)) = fmt else {
                break;
            };

            if format != 1 || !(1..=2).contains(&channels) || (bits != 8 && bits != 16) || !(4000..=48000).contains(&rate) {
                return Err(c"%s: only 8 or 16-bit PCM sound is played");
            }

            return Ok((body, size.min(d.len() - body), rate as u32, channels, bits));
        }

        // A damaged size could go past the end, or back to the start
        if size >= d.len() - body {
            break;
        }

        at = body + size + (size & 1);
    }

    Err(c"%s is not a .wav file")
}

/// Open a .wav file from Files, and play it on the Sound Blaster
pub unsafe fn open_wav(name: &[u8], data: &[u8]) {
    let cname = text!(32, "{}", core::str::from_utf8(&name[..name.len().min(31)]).unwrap_or("Sound"));

    if !sb16::present() {
        crate::status!(c"No Sound Blaster 16 found to play %s", cname.ptr());
        return;
    }

    let (start, len, rate, channels, bits) = match parse_wav(data) {
        Ok(w) => w,
        Err(why) => {
            crate::status!(why, cname.ptr());
            return;
        }
    };

    let buf = heap_alloc(data.len().max(1), c"Sound".as_ptr() as *const u8, 0);

    if buf.is_null() {
        crate::status!(c"Not enough memory to play %s", cname.ptr());
        return;
    }

    core::ptr::copy_nonoverlapping(data.as_ptr(), buf, data.len());
    gui_launch_app(app_player.get());

    if !STATE.is_open() {
        heap_free(buf);
        return;
    }

    let a = STATE.get();
    stop_all();

    if !a.wav.buf.is_null() {
        heap_free(a.wav.buf);
    }

    a.wav = Wav { buf, start, len, rate, channels, bits };

    let n = name.len().min(a.wav_file.name.len() - 1);
    a.wav_file.name = [0; 31];
    a.wav_file.name[..n].copy_from_slice(&name[..n]);

    // At the end of the list, once
    let index = match (0..a.song_count).find(|&i| is_wav(a, i)) {
        Some(i) => i,
        None => {
            let i = a.song_count;
            a.songs[i as usize] = &raw mut a.wav_file;
            a.song_count += 1;
            gui_list_widget_set_item_count(&mut a.play_list, a.song_count);
            i
        }
    };

    let frames = len / (channels * bits / 8);
    a.song_ticks[index as usize] = (frames as u64 * TICK_FREQUENCY as u64 / rate as u64) as u32;
    set_song(a, index, true);
}
