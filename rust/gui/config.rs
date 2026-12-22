// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: gui/config.rs - Settings kept in a file on the first FAT drive
//
// GENTLEOS.INI in the root of the first drive (A: when booted from the
// floppy, else C:) holds the wallpaper and whether the
// desktop logo is shown, one "key=value" per line. It's read at boot and
// written when they change, if disk writing is on in Settings.

use super::wallpaper::{gui_logo_visible, gui_wallpaper_index, gui_wallpaper_set, WALLPAPER_COUNT};
use crate::base::fat;
use crate::text;

const FILE_NAME: &[u8] = b"GENTLEOS.INI";
const SIZE_MAX: usize = 512;

fn parse_number(s: &[u8]) -> Option<i32> {
    if s.is_empty() || s.len() > 4 || !s.iter().all(u8::is_ascii_digit) {
        return None;
    }

    Some(s.iter().fold(0, |n, &c| n * 10 + (c - b'0') as i32))
}

/// Read the settings at boot, and use them. Without the file, the first
/// wallpaper is used.
pub fn config_load() {
    let mut wallpaper = 0;
    let mut buf = [0u8; SIZE_MAX];

    if let Some(e) = fat::find_file(0, 0, FILE_NAME).filter(|e| e.size as usize <= SIZE_MAX) {
        let data = &mut buf[..e.size as usize];

        if fat::read_file(0, &e, data) {
            for line in data.split(|&c| c == b'\n') {
                let line = line.strip_suffix(b"\r").unwrap_or(line);
                let Some(eq) = line.iter().position(|&c| c == b'=') else { continue };
                let value = parse_number(&line[eq + 1..]);

                match (&line[..eq], value) {
                    (b"wallpaper", Some(n)) if n < WALLPAPER_COUNT => wallpaper = n,
                    (b"logo", Some(n)) => unsafe { gui_logo_visible = (n != 0) as i32 },
                    _ => {}
                }
            }
        }
    }

    gui_wallpaper_set(wallpaper);
}

/// Write the settings, if there's a FAT drive and writing is on
pub fn config_save() {
    if fat::count() == 0 || !*fat::WRITE_ENABLED.get() {
        return;
    }

    let (wallpaper, logo) = unsafe { (gui_wallpaper_index, gui_logo_visible) };
    let data = text!(96, "; GentleOS/32 Rust Edition settings\r\nwallpaper={}\r\nlogo={}\r\n", wallpaper, logo);

    if let Err(why) = fat::write_file(0, 0, FILE_NAME, data.as_bytes()) {
        let msg = text!(80, "Settings not saved: {}", why);
        unsafe { crate::status!(c"%s", msg.ptr()) };
    }
}
