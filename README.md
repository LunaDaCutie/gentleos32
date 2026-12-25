# GentleOS/32 Rust Edition

A fantasy operating system for vintage 32-bit PCs,
built for tinkering with old hardware on the bare metal.
This edition by Luna is written in Rust.

You can find more information on the original's [website](https://luke8086.dev/gentleos/32).

<img src="docs/desktop.png" width="400" alt="Desktop with Klondike and About windows"> <img src="docs/apps.png" width="400" alt="Desktop with the app menu open">

## Installing

Download `gentleos32-disk.img` or `gentleos32-cd.iso` from the
[releases](https://github.com/LunaDaCutie/gentleos32/releases), then
boot one of them:

- **Floppy:** write `gentleos32-disk.img` to a 1.44 MB floppy
- **USB key:** write `gentleos32-disk.img` to the key, with `dd` on
  Linux or Rufus (DD mode) on Windows. It erases the key
- **CD:** burn `gentleos32-cd.iso`

It runs from there as it is. To put it on a hard disk, press I while
it loads: the Installer opens, lists the IDE and SATA hard disks and
copies GentleOS to the one picked, with a FAT16 or FAT32 drive C: on the
rest of it, up to 128 GB. **All the files on that disk are erased.** Then remove the
floppy, key or CD and restart.

<img src="docs/installer.png" width="400" alt="The Installer listing a hard disk">

## Boot screen

GentleOS/32 Rust Edition starts with an animated rainbow version of the logo, which plays
for 10 seconds.

<img src="docs/boot.png" width="400" alt="Boot screen with the rainbow logo">

## Screen modes

GentleOS starts in 640x480 with 16 colors, which works on any VGA card. Press
**M** while it loads to pick a resolution, up to what the graphics card offers
(1920x1080 and more), then 256, 65536 or 16.7 million colors. The choice is
saved, and Settings shows it.

The windows keep their 16 colors in every mode. With 65536 colors or
more, the sky of the wallpaper is a smooth gradient instead of a dither
pattern, and Pictures shows photos with all their colors.

<img src="docs/fullhd.png" width="600" alt="The desktop at 1920x1080 in 16.7 million colors">

## Wallpapers

Every wallpaper changes the colors of the whole OS. Pick one in **Apps > Wallpaper**.

| | |
|---|---|
| <img src="docs/wallpaper.png" width="400" alt="Wallpaper app with Luna selected"><br>Luna | <img src="docs/sunset.png" width="400" alt="Sunset"><br>Sunset |
| <img src="docs/aurora.png" width="400" alt="Aurora"><br>Aurora | <img src="docs/ocean.png" width="400" alt="Ocean"><br>Ocean |
| <img src="docs/forest.png" width="400" alt="Forest"><br>Forest | <img src="docs/neon.png" width="400" alt="Neon"><br>Neon |
| <img src="docs/daylight.png" width="400" alt="Daylight"><br>Daylight | <img src="docs/blossom.png" width="400" alt="Blossom"><br>Blossom |
| <img src="docs/classic.png" width="400" alt="Classic"><br>Classic | |

## Desktop logo

A GentleOS/32 Rust Edition logo sits in the top left corner of the desktop, and adapts
its colors to the wallpaper. Turn it on or off in **Apps > Settings**.

<img src="docs/settings.png" width="400" alt="Settings app with the desktop logo and disk writing on">

## Demos

Graphics demos in the style of the old demoscene and of the pseudo 3D arcade
games, made to run even on an old Pentium. Open **Apps > Demos**, change the
demo with the arrow keys, and press **D** for low detail on slow machines.

| | |
|---|---|
| <img src="docs/demo-road.png" width="400" alt="Road demo"><br>Road | <img src="docs/demo-floor.png" width="400" alt="Floor demo"><br>Floor |
| <img src="docs/demo-tunnel.png" width="400" alt="Tunnel demo"><br>Tunnel | <img src="docs/demo-cube.png" width="400" alt="3D Cube demo"><br>3D Cube |
| <img src="docs/demo-plasma.png" width="400" alt="Plasma demo"><br>Plasma | <img src="docs/demo-fire.png" width="400" alt="Fire demo"><br>Fire |
| <img src="docs/demo-starfield.png" width="400" alt="Starfield demo"><br>Starfield | <img src="docs/demo-rotozoom.png" width="400" alt="Rotozoom demo"><br>Rotozoom |

## Racer

A racing game on the road of the Road demo. Steer with the arrow keys, hold
up to speed up, and avoid the road blocks. You have 3 lives, and the road
gets faster and busier the farther you get.

<img src="docs/racer.png" width="400" alt="Racer game">

## Notepad

A simple text editor. Ctrl+S saves the text as a .txt file on a FAT
disk, after turning on Disks in Settings. New text is named in Files,
which works as the Save dialog.

<img src="docs/notepad.png" width="400" alt="Notepad">

The mouse wheel scrolls in Notepad, Files, Write and Sheet, and goes
between slides in Slides, with PS/2 and USB mice.

## Files

Browses the FAT12, FAT16 and FAT32 drives on IDE and SATA hard
disks, CompactFlash cards and USB drives, and opens text files in Notepad. The
floppy is A:, the hard disk GentleOS is installed on C:, and the other
drives get letters from D:. With disk writing
on in Settings, N makes a folder, F2 renames and Del deletes. The
wallpaper and desktop logo are kept in GENTLEOS.INI on the first drive:
A: when booted from the floppy, else C:.

The boot floppy is a FAT12 disk too. The system takes its first 640 KB,
and the rest is drive A:, with about 780 KB for files, which Windows and
Linux can read and write too.

<img src="docs/files.png" width="400" alt="Files app showing a folder on drive C:">
<img src="docs/save-dialog.png" width="400" alt="Notepad saving a file through the Save dialog in Files">

To try it in QEMU, make a disk image from a folder and add it as a hard
disk:

```
tools/mkfatimg.py --fat 16 --size 32 --mbr disk.img some/folder
qemu-system-i386 -fda gentleos32-disk.img -hda disk.img -boot a
```

## USB

USB 1.1 (UHCI and OHCI), USB 2.0 (EHCI) and USB 3 (xHCI) controllers,
kept basic:

- **Keyboards and mice** work like PS/2 ones, also when the BIOS has no
  USB legacy support
- **Flash drives** formatted FAT12, FAT16 or FAT32 are drives in Files,
  after the hard disks, with 512-byte sectors
- **Hubs** work too. On USB 1.1 and 2.0 controllers, USB 1.1 devices on
  USB 2.0 hubs don't, as they would need split transactions; USB 3
  controllers handle them. The USB 3 half of USB 3 hubs isn't used, so
  devices behind them work at USB 2.0 speed
- **USB 3** is what PCs from about 2011 on have, often as their only USB
  controller, so their USB keyboards, mice and drives work too

Devices can be plugged in and taken out while GentleOS runs: the status
bar says what happened, and Files shows new drives. Close the files of a
drive before taking it out, since saving is done at once.

## Pictures

Shows `.bmp` pictures opened in Files, made smaller to fit when they're
big: uncompressed ones with 1 to 32 bits per pixel, which is what most
programs save. With 65536 colors or more they have all their colors;
with 256 colors they're dithered, and with 16 colors they don't look
like much.

<img src="docs/pictures.png" width="400" alt="Pictures showing a sunset photo in 16.7 million colors">

## Sound

Player plays the built-in songs on the PC speaker, and `.wav` files on
a Sound Blaster 16: open one in Files and it plays at the end of
Player's list. 8 or 16-bit PCM sound, mono or stereo, at 4000 to 48000
Hz, which is what nearly all `.wav` files are. Only the Sound Blaster 16
and cards compatible with it are supported, not the older Sound
Blasters.

In QEMU, add the card with `-device sb16` (and an `-audiodev` to hear
it).


## GentleWorks

The office suite: Write, Sheet, Slides and Paint. They save through the
Save dialog in Files (Ctrl+S, or F12 to save as), and Files opens their
files in them.

### Write

A simple word processor. Lines wrap
at words, Ctrl+H turns a line into a heading and Ctrl+B makes bold text.
It shows the page and the number of words, and saves Markdown (.md)
files through the Save dialog in Files.

<img src="docs/write.png" width="400" alt="Write with a heading, bold text and a wrapped paragraph">

### Sheet

A simple spreadsheet: 26 columns and 99 rows of numbers, text and
formulas like `=A1+B2*3` or `=SUM(A1:A9)`, with AVG, MIN, MAX and COUNT
too. It saves .csv files, with the formulas, which LibreOffice and Excel
open.

<img src="docs/sheet.png" width="400" alt="Sheet with a shopping list, its total and average">

### Slides

Simple presentations: up to 20 slides, each with a title and 8 points.
PgUp and PgDn go between slides, Ctrl+N adds one and F5 shows them.
Decks are saved as .sld text files. A name ending in .pptx saves a copy
for PowerPoint, and one ending in .odp a copy for LibreOffice Impress.

<img src="docs/slides.png" width="400" alt="Slides showing a slide with a title and three points">

### Paint

A simple drawing app: a canvas of 480 x 300 pixels, 16 colors, 3 sizes,
and a brush, lines, boxes and filling (B, L, R and F). Pictures are
saved as 24-bit .bmp files. E in Pictures opens the picture in Paint.
It looks best with 256 colors or more.

<img src="docs/paint.png" width="400" alt="Paint with a red brush line, a green box and a yellow line">

## Life, written in Rust

Conway's Game of Life, the first app with Rust code. GentleOS/32 Rust Edition is now
written in Rust (`rust/`), built without the standard library: the kernel,
the GUI and all the apps. Only the boot loader (`boot/`, in C and
assembly) and the start-up and interrupt code of the kernel
(`kernel/core.s`) are not.

<img src="docs/life.png" width="400" alt="Life app">

Building now needs Rust and its 32-bit Pentium target:

```
rustup target add i586-unknown-linux-gnu
```

## Languages

<!-- languages:start -->
<img src="docs/languages.svg" width="640" alt="Languages">

| Language | Share | Size |
|---|---:|---:|
| Rust | 90.2% | 808.6 KB |
| Python | 4.1% | 36.6 KB |
| Assembly | 2.5% | 22.7 KB |
| C | 2.0% | 18.1 KB |
| Makefile | 0.5% | 4.8 KB |
| HTML | 0.4% | 3.7 KB |
| Perl | 0.2% | 1.8 KB |
| Shell | 0.0% | 0.2 KB |
| Dockerfile | 0.0% | 0.1 KB |

Counted by `tools/langstats.py` (`make languages`) from 897 KB of source, without vendor/ and the assets.
<!-- languages:end -->

## Credits

- This modified version is made by **Luna**
- Based on the original [GentleOS/32](https://github.com/luke8086/gentleos32)
  by **luke8086**

See the [changelog](CHANGELOG.md) for the list of changes.

The original version running on real hardware:

<img src="https://luke8086.dev/gentleos/images/gentleos32-photo-t1900c-nobg.webp" width="300">

## Attributions

- Assets in [vendor/icons8](vendor/icons8) have been sourced from
  [Icons8](https://icons8.com/) using the
  [free license](https://web.archive.org/web/20260325111643/https://icons8.com/license)
  and modified

- Assets in [vendor/mona](vendor/mona) have been extracted from the
  [Mona Font](https://github.com/MonadABXY/mona-font) and modified
  ([LICENSE](vendor/mona/LICENSE.txt))

- Assets in [vendor/int10h](vendor/int10h) have been extracted from the
  [The Ultimate Oldschool PC Font Pack](https://int10h.org/oldschool-pc-fonts/)
  and modified ([LICENSE](vendor/int10h/LICENSE.txt))

## License

Except where otherwise noted, GentleOS/32 Rust Edition is licensed under [GPLv2](LICENSE).
