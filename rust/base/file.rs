// Copyright (c) 2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: base/file.rs - Operations on files (was lib/file.c)
//
// Files come from the initrd, loaded from the disk, and from the kernel
// itself (built-in files, see tools/mkdata.py).

use super::CStr;
use crate::cstr;
use crate::os;

/// file_st in C
#[repr(C, packed)]
pub struct FileSt {
    pub name: [u8; 31],
    pub kind: u8,
    pub addr: *mut u8,
    pub size: u32,
}

/// note_st in C, one note of a song
#[repr(C)]
pub struct NoteSt {
    pub pitch: u16,
    pub duration: u16,
}

pub const FILE_TYPE_SONG: u8 = 2;

extern "C" {
    static mut builtin_files: [FileSt; 0];
    static builtin_files_count: usize;
}

#[no_mangle]
pub static file_type_names: [CStr; 3] = [cstr!("unknown"), cstr!("bitmap"), cstr!("song")];

unsafe fn builtin() -> *mut FileSt {
    core::ptr::addr_of_mut!(builtin_files) as *mut FileSt
}

#[no_mangle]
pub extern "C" fn file_count() -> usize {
    unsafe { builtin_files_count + os::system_info().initrd_files_count }
}

#[no_mangle]
pub extern "C" fn file_get(index: usize) -> *mut FileSt {
    let si = os::system_info();

    unsafe {
        if index < si.initrd_files_count {
            return si.initrd_files.add(index);
        }

        let index = index - si.initrd_files_count;

        if index < builtin_files_count {
            return builtin().add(index);
        }
    }

    core::ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn file_lookup(name: *const i8) -> *mut FileSt {
    for i in 0..file_count() {
        let file = file_get(i);

        if super::string::strncmp(name, (*file).name.as_ptr() as *const i8, 31) == 0 {
            return file;
        }
    }

    core::ptr::null_mut()
}

unsafe fn init_group(label: &[u8], files: *mut FileSt, count: usize) {
    let mut total_size = 0;

    for i in 0..count {
        let file = files.add(i);

        if (*file).kind == FILE_TYPE_SONG {
            super::song::song_init_notes(file);
        }

        total_size += (*file).size as usize;
    }

    let show_kb = (total_size >> 10) > 4;

    os::debug_printf(
        b"%s files: %u (%u %s)\n\0".as_ptr(),
        label.as_ptr(),
        count,
        if show_kb { total_size >> 10 } else { total_size },
        if show_kb { b"KB\0".as_ptr() } else { b"B\0".as_ptr() },
    );
}

#[no_mangle]
pub unsafe extern "C" fn file_init_all() {
    let si = os::system_info();

    init_group(b"Initrd\0", si.initrd_files, si.initrd_files_count);
    init_group(b"Built-in\0", builtin(), builtin_files_count);
}
