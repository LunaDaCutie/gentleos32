# Changelog

Changes made in GentleOS/32 Rust Edition, Luna's version of GentleOS/32.

## R0.0.12a

- SATA hard disks (AHCI): files, installing and booting, next to IDE ones
- Settings, Installer: Restart warns when an app has unsaved changes
- The kernel has room to grow: its working memory moved above 1 MB
- The Installer makes a partition of at most 128 GB on bigger disks
- Restarting also works on PCs without a keyboard controller

Bug fixes:

- USB: all controllers of chipsets with many of them are used, up to 8
  UHCI, 6 OHCI and 4 EHCI, so no port is left out
- USB: keyboards and mice with reports over 8 bytes work, and on USB 3
  controllers they recover from errors
- USB: slow drives get up to 10 seconds, and drives with small packets
  work on UHCI controllers
- Files: the size of a drive over 100 GB isn't cut off

## R0.0.11c

- Notepad, Write, Sheet, Slides and Paint warn before unsaved changes are
  lost, when they're closed or another file is opened: doing it again
  within 15 seconds goes on

## R0.0.11b

Bug fixes:

- Files: Delete and Rename are cancelled when the folder changes, before
  they could act on a file of the same name in another folder
- Notepad, Write, Sheet, Slides: a file which doesn't fit whole is not
  replaced by the part shown, saving asks for a new name
- Files with names over 40 chars are saved back to the same file
- Pictures and Player: damaged .bmp and .wav files don't stop the system
- Saving for an app closed meanwhile, or in a deleted folder, is refused,
  and a failed save keeps the Save dialog open
- Sheet: formulas can depend on each other in chains of any length
- Write: lines wrap when a ** is at their end
- Paint: asks before an unsaved drawing is replaced
- FAT: a new file never gets the short name of another one, and deleting a
  file with a very long name removes all of its entries
- Files: long names don't cover the sizes

## R0.0.11a - 2026-12-22

### Added

- Paint: a canvas of 480 x 300 pixels with 16 colors, 3 sizes, and a
  brush, lines, boxes and filling. It saves 24-bit .bmp files, and E in
  Pictures opens a picture in it
- Slides saves .pptx files for PowerPoint, with a name ending in .pptx
- The mouse wheel, with PS/2 and USB mice. It scrolls in Notepad, Files,
  Write and Sheet, and goes between slides in Slides
- The launcher has a sixth row

### Fixed

- With two windows showing pictures with all their colors, one in front
  of the other, the screen could show the one behind

## R0.0.10a - 2026-12-22

### Added

- Pictures app: shows `.bmp` files opened in Files, made smaller to fit.
  With 65536 colors or more with all their colors, with 256 colors
  dithered
- With 65536 colors or more, the sky of the wallpaper is a smooth
  gradient. The screen draws these two with all its colors, the rest
  keeps its 16

## R0.0.9a - 2026-12-22

### Added

- Sound Blaster 16 driver: 8 or 16-bit sound, mono or stereo, through
  DMA
- Player plays `.wav` files opened in Files, at the end of its list, with
  pause, stop and seeking like the songs

## R0.0.8a - 2026-12-22

### Added

- USB 3 (xHCI) driver: keyboards, mice, drives and hubs on the USB 3
  controllers of newer PCs, which often have no other. Drives work at USB
  3 speed, and USB 1.1 devices behind USB 2.0 hubs work on them too.
  Intel chipsets which share their ports with EHCI give them all to xHCI

### Changed

- C: is kept for the hard disk GentleOS is installed on, and USB drives
  get letters from D:, also when there's no hard disk
- The USB controllers' memory comes from the heap, so the kernel has room
  to grow below 640 KB

### Fixed

- A USB drive plugged in at boot showed up twice in Files

## R0.0.7a - 2026-12-22

### Added

- Screen modes with 65536 and 16.7 million colors, so resolutions which
  graphics cards only offer that way work too, like 1920x1080. The screen
  is still drawn with 256 colors at a time, and turned into the card's
  pixels when shown
- The boot menu asks for the resolution, then the colors, and lists up to
  30 resolutions in two columns

### Fixed

- The moon and sun of the wallpapers stay round on wide screens

## R0.0.6b - 2026-12-22

### Added

- USB hot plug: keyboards, mice, drives and hubs can be plugged in and
  taken out while GentleOS runs. The status bar says what happened, and
  Files updates its list of drives
- Drives keep their letters when another one is taken out, and a new
  drive gets the first letter free

### Changed

- The boot floppy is no longer a size limit for the system

## R0.0.6a - 2026-12-22

### Added

- USB drivers: UHCI and OHCI for USB 1.1, and EHCI for USB 2.0, which
  hands the USB 1.1 devices to the controllers next to it
- USB keyboards and mice, in the boot protocol, working like PS/2 ones
  with held keys repeating. The BIOS lets go of the controllers first
- USB flash drives with FAT file systems, as drives after the hard
  disks. The USB key GentleOS was booted from is one of them
- USB hubs, for USB 1.1 devices on USB 1.1 hubs and USB 2.0 devices on
  USB 2.0 hubs
- A PCI bus scan, to find the controllers

## R0.0.5a - 2026-12-22

### Added

- An installer: press I while booting from the floppy, a CD or a USB
  key, and the Installer app opens to copy GentleOS to an IDE hard disk.
  The disk gets the system in its first 1 MB and a FAT16 (up to 1 GB) or
  FAT32 partition on the rest, drive C:, then boots by itself
- `gentleos32-cd.iso`, a bootable CD with the floppy image on it, made
  by `tools/mkiso.py`
- The Installer is in the launcher too, with a hint when not booted
  with I

## R0.0.4a - 2026-12-22

### Added

- A driver for 1.44 MB floppy drives, with DMA. The floppy is drive A:
  in Files, and can be read and written like the hard disks
- The boot floppy is a FAT12 disk: the system stays in its first 640 KB,
  and the rest, about 780 KB, is free for files, which Windows and Linux
  can read and write too. GENTLEOS.INI goes on it when booted from it

### Changed

- The disk image is always 1.44 MB now, a whole floppy

## R0.0.3d - 2026-12-22

### Changed

- Write, Sheet and Slides have matching GentleWorks icons: a page with
  the moon of GentleOS in its header
- Slide titles are twice as big and sharp, and headings in Write are
  underlined, instead of a bold that smeared the letters together

## R0.0.3c - 2026-12-22

### Added

- Slides, for simple presentations: up to 20 slides with a title and 8
  points each, and F5 to show them. Decks are saved as .sld text files,
  or as .odp with a name ending in .odp, which LibreOffice Impress and
  PowerPoint open
- Write, Sheet and Slides are now called GentleWorks, the office suite

### Fixed

- Save as is F12 in Notepad, Write, Sheet and Slides. It was Ctrl+Shift+S,
  which the system uses for the serial mouse, so it never reached them

## R0.0.3b - 2026-12-22

### Added

- Sheet, a simple spreadsheet with 26 columns and 99 rows. Cells hold
  numbers, text or formulas like =A1+B2*3 or =SUM(A1:A9), with AVG, MIN,
  MAX and COUNT too. It saves .csv files with the formulas, which
  LibreOffice and Excel open, and Files opens them in Sheet

## R0.0.3a - 2026-12-22

### Added

- Write, a simple word processor. Lines wrap at words, Ctrl+H makes a
  heading and Ctrl+B bold text, and it counts pages and words. Its files
  are Markdown (.md), so other editors open them too, and Files opens
  them in Write

## R0.0.2b - 2026-12-21

### Added

- Files makes folders (N), renames (F2) and deletes (Del) files and empty
  folders, when disk writing is on
- Files is Notepad's Save dialog: Ctrl+S on new text, or F12 to
  save under another name, opens it to pick a folder and type a name.
  Clicking a file takes its name. Ctrl+O in Notepad opens Files
- The wallpaper and the desktop logo are saved in GENTLEOS.INI on C:,
  and used at the next boots

## R0.0.2a - 2026-12-21

### Added

- Hard disks and CompactFlash cards on IDE (ATA) are found at boot, with
  their FAT12, FAT16 and FAT32 partitions, as drives from C:
- A Files app, to browse the drives and folders, with long file names.
  Enter or a double click opens a folder, or a text file in Notepad
- Notepad saves with Ctrl+S, as a .txt file: back to the file it opened,
  or under a new name in the folder shown in Files
- Settings has a Disks section, to turn on saving to the disks. It is off
  at each boot, to keep the disks of a real machine safe
- `tools/mkfatimg.py` makes FAT disk images from a folder, for testing

## R0.0.1d - 2026-12-19

### Changed

- The OS is now called GentleOS/32 Rust Edition. The boot screen, the
  desktop logo and About say "Rust Edition by Luna", and the boot loader,
  the README and the web page use the new name

## R0.0.1c - 2026-12-19

### Added

- The video mode picked in the boot menu is saved on the disk, and the
  next boots use it without pressing M. If the graphics card no longer
  has that mode, 640x480 in 16 colors is used
- Settings has a Display section with the screen's size and colors, and a
  Restart button
- Demos has U: Unlock, which draws frames as fast as the machine can
  instead of at most 50 per second, to see what it can do. U again goes
  back to 50
- Demos times its frames with the CPU's cycle counter, measured against
  the timer after boot, so the motion stays smooth at high frame rates
- About shows the CPU's speed in MHz next to its usage
- `make languages` counts the code by language, into a bar and a table
  in the README

### Changed

- The boot menu lists up to 15 VESA modes instead of 8, sorted by size,
  and marks the current one. Modes after 9 are picked with a to f

## R0.0.1b - 2026-12-19

The GUI is now written in Rust, which makes everything after the boot
loader Rust. Only the boot loader (`boot/`, in C and assembly) and the
start-up and interrupt code of the kernel (`kernel/core.s`) are left.

### Changed

- The GUI is now written in Rust, in `rust/gui/`: the window manager,
  windows, buttons, lists and progress bars, drawing on surfaces, the
  screen in both the 16 and the 256 color modes, the mouse pointer,
  dragging windows, the panel, the status bar, the wallpapers, the themes
  and the boot screen. It looks and works the same as before
- The bitmaps, fonts and built-in songs are now made into Rust
  (`build/data.rs`) instead of C, by `tools/mkdata.py`
- The last C of the kernel is gone: the `snprintf` of `lib/printf.c` is
  replaced by Rust, which passes the arguments as an array, and the unused
  `lib/cpu.s` and C headers are removed, with `tools/cproto.pl` which made
  them
- Apps set the status bar with `status!()`, which takes the same
  printf-style formats as before
- The disk image is 18 KB smaller

## R0.0.1a - 2026-12-19

All the apps are now written in Rust, windows and drawing included. The
GUI is the last big part in C, and comes next.

### Changed

- All 27 apps are now written in Rust, in `rust/apps/`, and the `apps/`
  folder of C files is gone. They look and work the same as before. The
  games whose rules were already in Rust now draw in Rust too, and the
  others moved whole: Clock, Calendar, Player, Sounds, Keys, Wallpaper,
  Settings, Fonts, About, the Launcher, the Log Viewer, Klondike, FreeCell,
  Mahjong, Racer, Demos and the unfinished Sudoku
- The shared code of the card games is now in Rust (`rust/apps/card.rs`),
  and the `feat/` folder is gone. Klondike and FreeCell now share their
  rules for moving cards to the foundations by themselves
- Demos and Racer share their drawing in shades and dithering
  (`rust/apps/shade.rs`), and their sine and dithering tables are now made
  when compiling instead of when the window opens
- The apps reach the GUI, still in C, through Rust bindings in
  `rust/gui.rs`

## R0.0.1 - 2026-12-18

The first release numbered R0.0.1, after 0.0.1ea. GentleOS/32 is now
being converted to Rust entirely, a part at a time: the basic library and
the kernel first, then the GUI, then the apps. Only the start-up code and
the interrupt entry points stay in assembly.

### Changed

- The kernel is now written in Rust, in `rust/kernel/`: memory and
  interrupt setup, the event queue, the timer and the real time clock,
  and the drivers for the keyboard, the mouse (PS/2, serial and VMware),
  the serial port, the VGA card and the PC speaker. It works the same as
  before, and the kernel is 4 KB smaller
- The basic library is now written in Rust, in `rust/base/`: text and
  memory functions, `snprintf`, the heap, dates and times, files, songs,
  keys and random numbers. Only the few lines of the functions that take
  any number of arguments, like `snprintf`, stay in C, since stable Rust
  cannot write those yet
- When the Rust code stops on an error, the message now names the file and
  line where it happened, instead of only `rust/lib.rs`

## 0.0.1ea - 2026-12-17

GentleOS/32 is preparing for a mostly full conversion to Rust. This
release moves the rules of most apps to Rust, and the card games, Mahjong,
Racer and Demos are planned next.

### Added

- First Rust code in GentleOS/32. The new `rust/` folder is built with
  only Rust's core library (`#![no_std]`) for the Pentium, and linked into
  the kernel next to the C code
- Life app, Conway's Game of Life. Its rules and random start are written
  in Rust, and the C side only draws the window. Space pauses, R starts
  again with new random cells

### Changed

- The rules of most apps are now written in Rust, in `rust/`, while C
  still draws their windows. They play the same as before:
  - Calculator: its math, with ERR when a number gets too big
  - 2048, Snake, Tetris, Mines, Pairs and Blackjack: the game rules
  - Pong: the ball, the paddles and the computer player
  - Notepad: the text and its editing
- Blackjack: Wins and losses now count over the whole session, instead
  of starting again each time the window opens

## 0.0.1e - 2026-12-17

### Changed

- The minimum CPU is now an Intel Pentium (i586) or a compatible CPU. This
  prepares for writing parts of the OS in Rust, whose x86 support starts at
  the Pentium. The OS is now built for the Pentium, which also lets the
  compiler use its faster instructions

### No longer supported

These CPUs are older than the Pentium, and GentleOS/32 is no longer built
or tested for them. It may still start on some of them, but it is not
expected to work:

- Intel 80386 (386DX, 386SX, 386SL, 376)
- Intel 80486 (486DX, 486SX, 486DX2, 486DX4, 486SL)
- AMD Am386 and Am486, and the AMD 5x86 (a 486-class CPU)
- Cyrix Cx486SLC, Cx486DLC, Cx486 and the Cyrix 5x86 (486-class)
- IBM 386SLC, 486SLC and 486BL (Blue Lightning)
- Texas Instruments TI486SXL
- UMC U5S and U5D
- NexGen Nx586 (lacks some Pentium instructions)

Pentium OverDrive chips in 486 boards, and later CPUs such as the Pentium
MMX, Pentium Pro, AMD K5 and K6, and the Cyrix 6x86, are supported.

## 0.0.1da - 2026-12-17

### Added

- Notepad app, a simple text editor with up to 8000 characters. Long
  lines wrap, and the arrows, Home, End, Page Up, Page Down, Backspace,
  Delete and Tab work as usual. There is no saving yet: the text is lost
  when the window closes

### Fixed

- Demos: The frame rate no longer shows a wrong, very low number for a
  second after unpausing

## 0.0.1d - 2026-12-17

### Added

- Animated boot screen with a big rainbow version of the desktop logo.
  The rainbow flows over the logo and fills a loading bar, then the screen
  fades out to the desktop after 10 seconds. The animation only changes
  palette colors, so it stays smooth even on a 386

## 0.0.1cb - 2026-12-17

### Added

- GentleOS/32 logo by Luna in the top left corner of the desktop, on top
  of the wallpaper. It is shown by default, and adapts to every wallpaper:
  light letters on dark skies, dark letters on light ones, and the moon
  and "/32" in the accent color of the wallpaper
- Settings app, with a button to turn the desktop logo on or off. The
  choice lasts until the computer restarts

### Changed

- The button in the top right corner shows the version number instead of
  "GentleOS/32 - Luna", now that the logo is on the desktop. It still
  opens About, and leaves more room for the status messages

## 0.0.1ca - 2026-12-17

### Added

- Racer game, on the road of the Road demo. Steer between the 3 lanes,
  speed up and brake, and avoid the road blocks. You have 3 lives, the
  bends push the car outwards, the grass slows it down, and the road gets
  faster and busier the farther you get. The best score is kept until
  the game is closed

## 0.0.1c - 2026-12-17

### Added

- Demos app, with 8 graphics demos: Plasma, Fire, Starfield, Rotozoom,
  Tunnel, 3D Cube, Road and Floor. Road and Floor are pseudo 3D
- The demos use only integer math and lookup tables, so they run without
  a math coprocessor. Low detail mode (D key) halves the resolution for
  slow PCs, and Auto mode (A key) shows each demo for 15 seconds
- While the Demos window is active, the wallpaper takes the colors of the
  current demo, since the screen has only 16 colors. It gets its own colors
  back when another window is active or Demos is closed

## 0.0.1b - 2026-12-16

### Added

- 8 new wallpapers: Luna, Sunset, Aurora, Ocean, Forest, Neon, Daylight and
  Blossom. They are drawn in code, so they fit any screen size
- Classic wallpaper, with the plain desktop and colors of the original version
- Every wallpaper changes the colors of the whole OS to match
- Wallpaper app, with a list of all the wallpapers and a preview
- Version number in the About window

### Changed

- Luna is the new default wallpaper
- Tetris restarts with R after a game over, instead of with any key
- Right-clicking a window brings it to the front

### Removed

- Colors and Settings apps, replaced by the Wallpaper app
- Separate themes, desktop colors and desktop patterns. Classic is now
  a wallpaper, Mono and the old Neon theme are gone
- Old wallpapers and pictures, including those of unknown origin

### Fixed

- Snake froze the whole system when the snake filled the board
- Clicks and key presses could get lost while the system was busy,
  leaving buttons or window dragging stuck
- In 256-color screen modes, dragging a window could leave pieces of
  its outline on the screen
- The clock went back 49 days after running for 49 days
- Ctrl and Shift with the arrow keys could be mixed up on real keyboards,
  and keys could stay held after using the keyboard mouse (Ctrl+Shift+arrows)
- Keys app showed keys as still pressed after switching to another window
- Fonts app's back button did nothing on the first font
- Clock app went blank for up to a second after changing the wallpaper
- Calendar didn't move the highlight to the new day after midnight
- Pairs, FreeCell and Klondike could change the status bar while another
  window was in front
- Long log messages were read past their end

## 0.0.1 - 2026-12-16

First version, based on the original
[GentleOS/32](https://github.com/luke8086/gentleos32) by luke8086
(commit `a769b8f`).

### Added

- Pong, a one-player game against the computer
- Dark and Light themes
- Taskbar with the open windows, date and time
- App names in the app menu, and room for 24 apps
- Hover effects on buttons
- Gradient desktop background

### Changed

- Dark is now the default theme, the original look is available as Classic
- Windows have rounded corners and a new close button
- The status bar is now at the top of the screen
- The About window has a new layout, and credits Luna and luke8086

### Fixed

- Wrong time at noon and midnight on PCs with a 12-hour hardware clock
