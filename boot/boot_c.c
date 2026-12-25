/*
 * Copyright (c) 2026 luke8086
 * Distributed under the terms of GPL-2 License
 *
 * File: boot_c.c - Combined 2-stage bootloader, C parts
 */

#include <stdint.h>

#include <boot.h>

extern mboot_info_st mboot_info;
extern uint16_t stage2_sectors;
extern uint16_t kernel_sectors;
extern uint16_t initrd_sectors;
extern uint16_t boot_flags;
extern uint16_t saved_video_mode;
extern uint8_t boot_drive_index;

extern uint32_t get_elapsed_ticks(void);
extern uint16_t get_far_word(uint16_t seg, uint16_t ofs);
extern int has_key(void);
extern int get_key(void);
extern void print_char(char c);
extern void print_str(const char *s);
extern void print_ushort(uint16_t n);
extern void safe_load_remaining_sectors_c(uint16_t dest_seg, uint16_t lba, uint16_t count);
extern void stop_floppy_motor(void);
extern int write_sector_c(uint16_t src_seg, uint16_t lba);
extern void copy_ext_mem(uint32_t dest, uint32_t src, uint16_t words);
extern int vbe_load_ctrl_info(vbe_ctrl_info_st *buf);
extern int vbe_load_mode_info(uint16_t mode, vbe_mode_info_st *buf);
extern int vbe_set_mode(uint16_t mode);

/* One color depth of a resolution: 256 colors, 65536 or 16.7 million */
typedef struct {
    uint16_t number;
    uint16_t pitch;
    unsigned int fb_addr;
    uint8_t bpp;
    /* VBE order: red size, red position, green..., blue... */
    uint8_t rgb[6];
    uint8_t pad;
} vbe_depth_st;

typedef struct {
    uint16_t width;
    uint16_t height;
    vbe_depth_st depth[3];
} vbe_mode_st;

enum {
    MENU_WAIT_TICKS = 16,
    VBE_MODES_MAX = 30,
    VBE_MODE_NUMBERS_MAX = 255,
    DEPTHS = 3,
};

static const char *DEPTH_NAMES[DEPTHS] = { "256 colors", "65536 colors", "16.7 million colors" };

enum {
    STAGE2_START_LBA = 2,
    KERNEL_DEST = 0x10000,
    UPPER_MEM = 0x100000,
    /* After the kernel's BSS, see misc/kernel-lomem.ld */
    INITRD_DEST = 0x140000,
    /* Low memory for loading the system image before it's copied up */
    INSTALL_BUF_SEG = 0x9000,
    INSTALL_CHUNK = 64,
    INSTALL_BUF_END_KB = 608,
};

enum {
    /* Where the sector with saved_video_mode is copied to be changed */
    SECTOR_BUF_SEG = 0x200,
    PLANAR_MODE = 0x12,
};

enum {
    BOOT_FLAG_NO_MENU    = 1 << 0,
    BOOT_FLAG_UART_DEBUG = 1 << 1,
};

static const char *UART_CMDLINES[UART_MODE_COUNT] = {
    "",
    "uart=mouse",
    "uart=debug",
};

/* Use arbitrary locations in the available memory for the data */
static vbe_ctrl_info_st *vbe_ctrl_info = (vbe_ctrl_info_st *)0x1000;
static uint16_t *vbe_mode_numbers = (uint16_t *)0x1200;
static vbe_mode_info_st *vbe_mode_info = (vbe_mode_info_st *)0x1400;
static vbe_mode_st *vbe_modes = (vbe_mode_st *)0x1600;

/* The initrd, and the system image when installing */
static mboot_mod_st mboot_mods[2];

static struct {
    int uart_mode;
    int video_mode;
    int video_depth;
} kernel_config = { 0 };

static void
load_kernel(void)
{
    safe_load_remaining_sectors_c(KERNEL_DEST >> 4, STAGE2_START_LBA + stage2_sectors, kernel_sectors);
}

static int
initrd_fits_upper_mem(void)
{
    uint32_t initrd_size = (uint32_t)initrd_sectors * 512;
    uint32_t upper_mem_size = mboot_info.mem_upper * 1024;

    return INITRD_DEST - UPPER_MEM + initrd_size <= upper_mem_size;
}

static void
load_initrd(void)
{
    uint16_t lba = STAGE2_START_LBA + stage2_sectors + kernel_sectors;
    uint16_t remaining = initrd_sectors;
    uint32_t dest = INITRD_DEST;
    uint16_t sectors;

    while (remaining > 0) {
        sectors = remaining < 128 ? remaining : 128;

        safe_load_remaining_sectors_c(KERNEL_DEST >> 4, lba, sectors);
        copy_ext_mem(dest, KERNEL_DEST, sectors * 512 / 2);

        lba += sectors;
        dest += sectors * 512;
        remaining -= sectors;
    }

    mboot_mods[0].mod_start = INITRD_DEST;
    mboot_mods[0].mod_end = INITRD_DEST + initrd_sectors * 512;

    mboot_info.flags |= MBOOT_FLAG_MODS;
    mboot_info.mods_count = 1;
    mboot_info.mods_addr = (uint32_t)mboot_mods;
}

/*
 * Load the whole system, from the boot sector to the end of the initrd,
 * after the initrd, for the Installer app to copy it to a hard disk. It's
 * read through the BIOS, so it works from a floppy, a CD or a USB key.
 */
static void
load_install_image(void)
{
    uint16_t total = STAGE2_START_LBA + stage2_sectors + kernel_sectors + initrd_sectors;
    uint32_t start = (INITRD_DEST + (uint32_t)initrd_sectors * 512 + 0xfff) & ~(uint32_t)0xfff;
    uint32_t dest = start;
    uint16_t lba = 0, sectors;

    if (initrd_sectors == 0 || mboot_info.mods_count != 1
        || start + (uint32_t)total * 512 > 0x100000 + mboot_info.mem_upper * 1024
        || mboot_info.mem_lower < INSTALL_BUF_END_KB
        || KERNEL_DEST + (uint32_t)kernel_sectors * 512 > ((uint32_t)INSTALL_BUF_SEG << 4)) {
        print_str("\r\nNot enough memory to install\r\n");
        return;
    }

    print_str("\r\nLoading the system to install it");

    while (lba < total) {
        sectors = total - lba < INSTALL_CHUNK ? total - lba : INSTALL_CHUNK;

        safe_load_remaining_sectors_c(INSTALL_BUF_SEG, lba, sectors);
        copy_ext_mem(dest, (uint32_t)INSTALL_BUF_SEG << 4, sectors * 512 / 2);

        lba += sectors;
        dest += (uint32_t)sectors * 512;
    }

    mboot_mods[1].mod_start = start;
    mboot_mods[1].mod_end = dest;
    mboot_info.mods_count = 2;
    print_str("\r\n");
}

static int
select_menu_item(int count)
{
    int key, ret;

    print_str("\r\nSelected option: ");

    while (1) {
        key = get_key();

        if (key == '\r') {
            key = '0';
        }

        if (key >= 'A' && key <= 'Z') {
            key += 'a' - 'A';
        }

        ret = key >= 'a' ? key - 'a' + 10 : key - '0';

        if (key >= '0' && ret >= 0 && ret < count && (key <= '9' || key >= 'a')) {
            print_char(key);
            break;
        }
    }

    print_str("\r\n");

    return ret;
}

static int
load_vbe_modes(void)
{
    uint32_t addr;
    uint16_t *vmn = vbe_mode_numbers;
    vbe_mode_info_st *vmi = vbe_mode_info;
    vbe_ctrl_info_st *vci = vbe_ctrl_info;
    vbe_mode_st *mode;
    vbe_depth_st *depth;
    int i, j, d, count = 0;

    if (!vbe_load_ctrl_info(vci)) {
        return 0;
    }

    for (i = 0; i < VBE_MODE_NUMBERS_MAX; ++i) {
        addr = (vci->mode_list.segment << 4) + vci->mode_list.offset + i * 2;

        vmn[i] = get_far_word(addr >> 4, addr & 0xf);

        if (vmn[i] == 0xffff) {
            break;
        }
    }

    vmn[VBE_MODE_NUMBERS_MAX] = 0xffff;

    for (i = 0; vmn[i] != 0xffff; ++i) {
        if (!vbe_load_mode_info(vmn[i], vmi)) {
            continue;
        }

        /* Keep only supported modes with a linear framebuffer */
        if ((vmi->attrs & 0x81) != 0x81) {
            continue;
        }

        /* 256 colors with a palette, or direct colors of 15 to 32 bits */
        if (vmi->memory_model == 0x04 && vmi->bpp == 8) {
            d = 0;
        } else if (vmi->memory_model == 0x06 && (vmi->bpp == 15 || vmi->bpp == 16)) {
            d = 1;
        } else if (vmi->memory_model == 0x06 && (vmi->bpp == 24 || vmi->bpp == 32)) {
            d = 2;
        } else {
            continue;
        }

        /* Keep only modes of supported size */
        if (vmi->width < GUI_MIN_WIDTH || vmi->height < GUI_MIN_HEIGHT) {
            continue;
        }

        /* The resolution, new or already listed */
        for (j = 0; j < count; ++j) {
            if (vbe_modes[j].width == vmi->width && vbe_modes[j].height == vmi->height) {
                break;
            }
        }

        if (j == count) {
            if (count >= VBE_MODES_MAX) {
                continue;
            }

            mode = &vbe_modes[count++];
            for (d = 0; d < DEPTHS; ++d) {
                mode->depth[d].number = 0;
            }

            mode->width = vmi->width;
            mode->height = vmi->height;
        }

        /* 16 bits are preferred to 15, and 32 to 24 */
        d = vmi->memory_model == 0x04 ? 0 : vmi->bpp <= 16 ? 1 : 2;
        depth = &vbe_modes[j].depth[d];

        if (depth->number != 0 && depth->bpp >= vmi->bpp) {
            continue;
        }

        depth->number = vmn[i];
        depth->bpp = vmi->bpp;
        depth->pitch = (vci->version >= 0x0300 && vmi->lin_pitch != 0)
            ? vmi->lin_pitch : vmi->pitch;
        depth->fb_addr = vmi->fb_addr;
        for (d = 0; d < 6; ++d) {
            depth->rgb[d] = vmi->color_fields[d];
        }
    }

    /* Sort by size, smallest first, so the list is easy to read */
    for (i = 1; i < count; ++i) {
        vbe_mode_st tmp = vbe_modes[i];
        int j = i;

        while (j > 0 && (uint32_t)vbe_modes[j - 1].width * vbe_modes[j - 1].height
                        > (uint32_t)tmp.width * tmp.height) {
            vbe_modes[j] = vbe_modes[j - 1];
            --j;
        }

        vbe_modes[j] = tmp;
    }

    return count;
}

static int
digits(uint16_t n)
{
    return n >= 10000 ? 5 : n >= 1000 ? 4 : n >= 100 ? 3 : n >= 10 ? 2 : 1;
}

static char
menu_key(int index)
{
    return index < 10 ? '0' + index : 'a' + index - 10;
}

/* Save the chosen mode in its field of the stage 2 sector on the disk */
static void
save_video_mode(uint16_t mode)
{
    uint16_t *buf = (uint16_t *)(SECTOR_BUF_SEG << 4);
    uint16_t *field = &saved_video_mode;
    int ofs = (int)((uintptr_t)field - (uintptr_t)&kernel_sectors) / 2;

    if (saved_video_mode == mode) {
        return;
    }

    safe_load_remaining_sectors_c(SECTOR_BUF_SEG, STAGE2_START_LBA, 1);
    buf[ofs] = mode;

    if (write_sector_c(SECTOR_BUF_SEG, STAGE2_START_LBA)) {
        saved_video_mode = mode;
        print_str("Video mode saved\r\n");
    } else {
        print_str("Could not save the video mode\r\n");
    }

    if (boot_drive_index == 0 || boot_drive_index == 1) {
        stop_floppy_motor();
    }
}

/* The menu index (0 for 640x480x16) of the saved mode, or 0, and its depth */
static int
find_saved_mode(int vbe_mode_count, int *depth)
{
    int i, d;

    for (i = 0; i < vbe_mode_count; ++i) {
        for (d = 0; d < DEPTHS; ++d) {
            if (vbe_modes[i].depth[d].number != 0 && vbe_modes[i].depth[d].number == saved_video_mode) {
                *depth = d;
                return i + 1;
            }
        }
    }

    return 0;
}

static void
enable_vbe_mode(int index, int d)
{
    vbe_mode_st *mode = &vbe_modes[index];
    vbe_depth_st *depth = &mode->depth[d];

    if (!vbe_set_mode(depth->number)) {
        print_str("\r\nFailed to enable the selected video mode\r\n");
        return;
    }

    mboot_info.flags |= MBOOT_FLAG_FRAMEBUFFER;
    mboot_info.fb_addr = (uint8_t *)depth->fb_addr;
    mboot_info.fb_pitch = depth->pitch;
    mboot_info.fb_width = mode->width;
    mboot_info.fb_height = mode->height;
    mboot_info.fb_bpp = depth->bpp;
    mboot_info.fb_type = depth->bpp == 8 ? 0 : 1;
    mboot_info.fb_red_size = depth->rgb[0];
    mboot_info.fb_red_pos = depth->rgb[1];
    mboot_info.fb_green_size = depth->rgb[2];
    mboot_info.fb_green_pos = depth->rgb[3];
    mboot_info.fb_blue_size = depth->rgb[4];
    mboot_info.fb_blue_pos = depth->rgb[5];

    return;
}

/* The colors of a resolution, when it has more than one */
static int
select_depth(vbe_mode_st *mode, int current)
{
    int d, n = 0, key_of[DEPTHS];

    for (d = 0; d < DEPTHS; ++d) {
        if (mode->depth[d].number != 0) {
            key_of[n++] = d;
        }
    }

    if (n == 1) {
        return key_of[0];
    }

    print_str("\r\nColors:\r\n\r\n");

    for (d = 0; d < n; ++d) {
        print_char(menu_key(d));
        print_str(": ");
        print_str(DEPTH_NAMES[key_of[d]]);
        print_str(key_of[d] == current ? " (current)\r\n" : "\r\n");
    }

    return key_of[select_menu_item(n)];
}

static void
show_vbe_menu(void)
{
    int i, r, c, rows, len, vbe_mode_count, current, current_depth = 0;

    vbe_mode_count = load_vbe_modes();

    if (vbe_mode_count == 0) {
        print_str("\r\nNo supported VESA modes found, using 640x480x16\r\n");
        return;
    }

    current = find_saved_mode(vbe_mode_count, &current_depth);

    print_str("\r\nAvailable video modes:\r\n\r\n");

    /* Two columns, so that 30 fit on the screen */
    rows = (vbe_mode_count + 2) / 2;

    for (r = 0; r < rows; ++r) {
        for (c = 0; c < 2; ++c) {
            i = r + c * rows;

            if (i > vbe_mode_count) {
                break;
            }

            print_char(menu_key(i));
            print_str(": ");

            if (i == 0) {
                print_str("640x480, 16 colors");
                len = 21;
            } else {
                print_ushort(vbe_modes[i - 1].width);
                print_char('x');
                print_ushort(vbe_modes[i - 1].height);
                len = 3 + digits(vbe_modes[i - 1].width) + 1 + digits(vbe_modes[i - 1].height);
            }

            if (current == i) {
                print_str(" (current)");
                len += 10;
            }

            while (c == 0 && len++ < 36) {
                print_char(' ');
            }
        }

        print_str("\r\n");
    }

    kernel_config.video_mode = select_menu_item(vbe_mode_count + 1);

    if (kernel_config.video_mode == 0) {
        save_video_mode(PLANAR_MODE);
        return;
    }

    kernel_config.video_depth = select_depth(&vbe_modes[kernel_config.video_mode - 1],
        kernel_config.video_mode == current ? current_depth : -1);
    save_video_mode(vbe_modes[kernel_config.video_mode - 1].depth[kernel_config.video_depth].number);
}

static void
show_uart_menu(void)
{
    print_str("\r\nSerial port mode:\r\n\r\n");

    print_str("0: none (default)\r\n");
    print_str("1: mouse\r\n");
    print_str("2: debug\r\n");

    kernel_config.uart_mode = select_menu_item(3);
}

static void
show_boot_menu(void)
{
    show_vbe_menu();
    show_uart_menu();
}

void
stage2_cmain(void)
{
    int key, initrd_skipped = 0, install = 0;

    print_str("\r\nLoading GentleOS/32 Rust Edition.");

    if (!(boot_flags & BOOT_FLAG_NO_MENU)) {
        print_str(" Press 'm' to show boot menu, 'i' to install.");
    }

    if (initrd_sectors > 0) {
        if (initrd_fits_upper_mem()) {
            /* Must be called before load_kernel since it temporarily uses the same memory */
            load_initrd();
        } else {
            initrd_skipped = 1;
        }
    }

    load_kernel();

    if (boot_drive_index == 0 || boot_drive_index == 1) {
        stop_floppy_motor();
    }

    print_str("\r\n");

    if (initrd_skipped) {
        print_str("Not enough upper memory for initrd, skipped\r\n");
    }

    if (boot_flags & BOOT_FLAG_UART_DEBUG) {
        kernel_config.uart_mode = UART_MODE_DEBUG;
    }

    /* Boot into the mode saved from the menu, if the card still has it */
    if (saved_video_mode != 0 && saved_video_mode != PLANAR_MODE) {
        kernel_config.video_mode = find_saved_mode(load_vbe_modes(), &kernel_config.video_depth);
    }

    if (!(boot_flags & BOOT_FLAG_NO_MENU)) {
        do {
            key = has_key() ? get_key() : 0;

            if (key == 'm' || key == 'M') {
                show_boot_menu();
                break;
            }

            if (key == 'i' || key == 'I') {
                install = 1;
                break;
            }
        } while (has_key() || get_elapsed_ticks() < MENU_WAIT_TICKS);
    }

    if (install) {
        load_install_image();

        if (boot_drive_index == 0 || boot_drive_index == 1) {
            stop_floppy_motor();
        }
    }

    mboot_info.flags |= MBOOT_FLAG_CMDLINE;
    mboot_info.cmdline = UART_CMDLINES[kernel_config.uart_mode];

    if (kernel_config.video_mode > 0) {
        enable_vbe_mode(kernel_config.video_mode - 1, kernel_config.video_depth);
    }
}
