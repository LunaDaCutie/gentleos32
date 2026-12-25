// Copyright (c) 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: apps/slides.rs - Slides, simple presentations, part of GentleWorks
//
// A deck has up to 20 slides, each with a title and up to 8 points. F5
// shows them, one at a time. Decks are saved as .sld text files, like
//
//   # The title
//   - A point
//   - Another point
//
// or, with a name ending in .odp, as an OpenDocument presentation for
// LibreOffice Impress, or in .pptx, as a PowerPoint presentation.

use super::files::{self, SaveFor};
use crate::base::fat;
use crate::base::heap::{heap_alloc, heap_free};
use crate::base::key::{code, key_char_for_code, KEY_MOD_ALT, KEY_MOD_CTRL};
use crate::gui::*;
use crate::kernel::event::Event;
use crate::os::AppState;
use crate::text;

const SLIDES_MAX: usize = 20;
const POINTS: usize = 8;
const TITLE_MAX: usize = 30;
const POINT_MAX: usize = 48;
const FIELDS: usize = 1 + POINTS;

const PADDING: i32 = 6;
const CHAR_W: i32 = 8;
const CHAR_H: i32 = 16;

const SLIDE_X: i32 = PADDING;
const SLIDE_Y: i32 = TITLE_BAR_HEIGHT + PADDING;
const SLIDE_W: i32 = 512;
const SLIDE_H: i32 = 288;
const TITLE_Y: i32 = SLIDE_Y + 22;
const POINTS_X: i32 = SLIDE_X + 40;
const POINTS_Y: i32 = SLIDE_Y + 86;
const POINT_GAP: i32 = 24;

const INFO_Y: i32 = SLIDE_Y + SLIDE_H + PADDING;
const INFO_H: i32 = 8;

const WIDTH: i32 = SLIDE_X + SLIDE_W + PADDING;
const HEIGHT: i32 = INFO_Y + INFO_H + PADDING;

/// The square before each point, in the 8x16 font
const BULLET: u8 = 0xfe;

#[derive(Clone, Copy)]
struct Slide {
    title: [u8; TITLE_MAX],
    points: [[u8; POINT_MAX]; POINTS],
}

impl Slide {
    const EMPTY: Slide = Slide { title: [0; TITLE_MAX], points: [[0; POINT_MAX]; POINTS] };

    /// A field, 0 is the title and 1 to 8 the points
    fn field(&self, f: usize) -> &[u8] {
        let b: &[u8] = if f == 0 { &self.title } else { &self.points[f - 1] };
        &b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]
    }

    fn field_mut(&mut self, f: usize) -> &mut [u8] {
        if f == 0 {
            &mut self.title
        } else {
            &mut self.points[f - 1]
        }
    }

    /// The points up to the last one with text
    fn point_count(&self) -> usize {
        (1..FIELDS).rev().find(|&f| !self.field(f).is_empty()).unwrap_or(0)
    }
}

struct State {
    win: AppWindow<{ (WIDTH * HEIGHT) as usize }, 2>,

    slides: [Slide; SLIDES_MAX],
    count: usize,
    current: usize,
    field: usize,
    col: usize,
    showing: bool,
    /// Whether the last save worked
    saved: bool,

    /// Changed since it was opened or saved
    unsaved: bool,
    warning: files::Warning,

    file_name: Text<64>,
    file_vol: i32,
    file_dir: u32,
}

static STATE: AppSlot<State> = AppSlot::new();

use crate::data::icon_slides;

pub static app_slides: AppState<App> = app(c"Slides", &raw const icon_slides, init_app);

// Drawing

fn draw_slide(a: &mut State) {
    let t = theme();
    let rect = Rect::new(SLIDE_X, SLIDE_Y, SLIDE_W, SLIDE_H);
    let s = a.slides[a.current];
    let editing = !a.showing && a.win.window.active != 0;

    a.win.rect(rect, t.card_front_bg);
    a.win.border(rect, t.border);

    // A band of the accent color under the title
    a.win.rect(Rect::new(SLIDE_X + 24, TITLE_Y + 2 * CHAR_H + 8, SLIDE_W - 48, 2), t.accent);

    // The title is twice as big, in the middle
    let title = s.field(0);
    let title_x = SLIDE_X + (SLIDE_W - title.len().max(1) as i32 * 2 * CHAR_W) / 2;

    for f in 0..FIELDS {
        let text = s.field(f);
        let (x, y) = if f == 0 { (title_x, TITLE_Y) } else { (POINTS_X, POINTS_Y + (f as i32 - 1) * POINT_GAP) };
        let max = if f == 0 { TITLE_MAX } else { POINT_MAX };

        if f > 0 && !text.is_empty() {
            a.win.char_at(x - 2 * CHAR_W, y, font_8x16(), BULLET, t.accent, t.card_front_bg);
        }

        for i in 0..=text.len().min(max - 1) {
            let is_cursor = editing && f == a.field && i == a.col;

            if i == text.len() && !is_cursor {
                break;
            }

            let ch = text.get(i).copied().unwrap_or(b' ');
            let (fg, bg) = if is_cursor {
                (t.accent_fg, t.accent)
            } else if f == 0 {
                (t.accent, t.card_front_bg)
            } else {
                (t.card_black_fg, t.card_front_bg)
            };

            if f == 0 {
                a.win.char_2x_at(x + i as i32 * 2 * CHAR_W, y, font_8x16(), ch, fg, bg);
            } else {
                a.win.char_at(x + i as i32 * CHAR_W, y, font_8x16(), ch, fg, bg);
            }
        }
    }

    // Show where an empty title or point is being typed
    if editing && s.field(a.field).is_empty() && a.field > 0 {
        let y = POINTS_Y + (a.field as i32 - 1) * POINT_GAP;
        a.win.char_at(POINTS_X - 2 * CHAR_W, y, font_8x16(), BULLET, t.border, t.card_front_bg);
    }

    let num = text!(8, "{}", a.current + 1);
    a.win.text_at(SLIDE_X + SLIDE_W - 8 - num.as_bytes().len() as i32 * 8, SLIDE_Y + SLIDE_H - 14, font_8x8(), num.as_cstr(), t.border, t.card_front_bg);

    a.win.render(rect);
}

fn draw_info(a: &mut State) {
    let t = theme();
    let rect = Rect::new(PADDING, INFO_Y, WIDTH - 2 * PADDING, INFO_H);
    let info = if a.showing {
        text!(64, "Slide {}/{}   Arrows: Next, back   Esc: Stop", a.current + 1, a.count)
    } else {
        text!(64, "Slide {}/{}   Ctrl+N: New  Ctrl+D: Delete  F5: Show", a.current + 1, a.count)
    };

    a.win.rect(rect, t.widget_bg);
    a.win.text_at(PADDING, INFO_Y, font_8x8(), info.as_cstr(), t.widget_fg, t.widget_bg);

    if a.file_vol >= 0 {
        a.win.text_cr(rect, 0, font_8x8(), files::fit(a.file_name.as_bytes(), 14, false).as_cstr(), t.title_inact_fg, t.widget_bg);
    }

    a.win.render(rect);
}

fn update(a: &mut State) {
    draw_slide(a);
    draw_info(a);
}

// Editing

fn field_max(f: usize) -> usize {
    if f == 0 { TITLE_MAX - 1 } else { POINT_MAX - 1 }
}

fn changed(a: &mut State) {
    a.unsaved = true;
    a.warning.clear();
}

fn insert(a: &mut State, ch: u8) {
    let (f, col) = (a.field, a.col);
    let len = a.slides[a.current].field(f).len();

    if len >= field_max(f) {
        return;
    }

    let b = a.slides[a.current].field_mut(f);
    b.copy_within(col..len, col + 1);
    b[col] = ch;
    a.col += 1;
    changed(a);
}

fn delete_at(a: &mut State, col: usize) {
    let f = a.field;
    let len = a.slides[a.current].field(f).len();

    if col >= len {
        return;
    }

    let b = a.slides[a.current].field_mut(f);
    b.copy_within(col + 1..len, col);
    b[len - 1] = 0;
    changed(a);
}

fn go_field(a: &mut State, f: usize) {
    a.field = f.min(FIELDS - 1);
    a.col = a.col.min(a.slides[a.current].field(a.field).len());
}

fn go_slide(a: &mut State, n: usize) {
    a.current = n.min(a.count - 1);
    a.field = 0;
    a.col = a.slides[a.current].field(0).len();
}

fn new_slide(a: &mut State) {
    if a.count == SLIDES_MAX {
        unsafe { crate::status!(c"A deck has at most %u slides", SLIDES_MAX as u32) };
        return;
    }

    let at = a.current + 1;
    a.slides.copy_within(at..a.count, at + 1);
    a.slides[at] = Slide::EMPTY;
    a.count += 1;
    changed(a);
    go_slide(a, at);
}

fn delete_slide(a: &mut State) {
    if a.count == 1 {
        a.slides[0] = Slide::EMPTY;
    } else {
        a.slides.copy_within(a.current + 1..a.count, a.current);
        a.count -= 1;
    }

    changed(a);
    go_slide(a, a.current);
}

// Files: the .sld text format

fn to_sld(a: &State, out: &mut [u8]) -> usize {
    let mut n = 0;
    let mut put = |s: &[u8]| {
        out[n..n + s.len()].copy_from_slice(s);
        n += s.len();
    };

    for (i, s) in a.slides[..a.count].iter().enumerate() {
        if i > 0 {
            put(b"\n");
        }

        put(b"# ");
        put(s.field(0));
        put(b"\n");

        for f in 1..=s.point_count() {
            put(b"- ");
            put(s.field(f));
            put(b"\n");
        }
    }

    n
}

/// Read the slides, return whether all of the file was used
fn load_sld(a: &mut State, data: &[u8]) -> bool {
    a.count = 0;
    let mut next = 1;
    let mut all = true;

    for line in data.split(|&c| c == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let mut clean = |s: &[u8], b: &mut [u8]| {
            all &= s.len() < b.len() && s.iter().all(|c| (b' '..=b'~').contains(c));
            b.fill(0);
            let n = s.len().min(b.len() - 1);
            for (d, &c) in b.iter_mut().zip(&s[..n]) {
                *d = if (b' '..=b'~').contains(&c) { c } else { b'?' };
            }
        };

        if let Some(title) = line.strip_prefix(b"# ").or(line.strip_prefix(b"#")) {
            if a.count == SLIDES_MAX {
                all = false;
                break;
            }

            a.slides[a.count] = Slide::EMPTY;
            clean(title, &mut a.slides[a.count].title);
            a.count += 1;
            next = 1;
        } else if let Some(point) = line.strip_prefix(b"- ").or(line.strip_prefix(b"-")) {
            if a.count == 0 {
                a.slides[0] = Slide::EMPTY;
                a.count = 1;
            }

            if next < FIELDS {
                clean(point, a.slides[a.count - 1].field_mut(next));
                next += 1;
            } else {
                all = false;
            }
        } else if !line.is_empty() {
            all = false;
        }
    }

    if a.count == 0 {
        a.slides[0] = Slide::EMPTY;
        a.count = 1;
    }

    all
}

// Files: .odp and .pptx, ZIP files of XML files, stored without compression

const ZIP_FILES: usize = 2 * SLIDES_MAX + 12;

#[derive(Clone, Copy)]
struct ZipName {
    buf: [u8; 64],
    len: usize,
}

impl ZipName {
    fn new(s: &[u8]) -> ZipName {
        let mut n = ZipName { buf: [0; 64], len: s.len().min(64) };
        n.buf[..n.len].copy_from_slice(&s[..n.len]);
        n
    }

    fn get(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

struct Zip<'a> {
    buf: &'a mut [u8],
    len: usize,
    files: [(ZipName, usize, u32, u32); ZIP_FILES], // Name, header offset, CRC, size
    count: usize,
    start: usize,
    full: bool,
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;

    for &b in data {
        crc ^= b as u32;

        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }

    !crc
}

impl Zip<'_> {
    fn new(buf: &mut [u8]) -> Zip<'_> {
        Zip { buf, len: 0, files: [(ZipName::new(b""), 0, 0, 0); ZIP_FILES], count: 0, start: 0, full: false }
    }

    fn put(&mut self, s: &[u8]) {
        if self.len + s.len() > self.buf.len() {
            self.full = true;
            return;
        }

        self.buf[self.len..self.len + s.len()].copy_from_slice(s);
        self.len += s.len();
    }

    fn put16(&mut self, v: u16) {
        self.put(&v.to_le_bytes());
    }

    fn put32(&mut self, v: u32) {
        self.put(&v.to_le_bytes());
    }

    /// Text in XML, with & < > and " written as entities, and other than
    /// plain ASCII as ?
    fn put_xml(&mut self, s: &[u8]) {
        for &c in s {
            match c {
                b'&' => self.put(b"&amp;"),
                b'<' => self.put(b"&lt;"),
                b'>' => self.put(b"&gt;"),
                b'"' => self.put(b"&quot;"),
                b' '..=b'~' => self.put(&[c]),
                _ => self.put(b"?"),
            }
        }
    }

    fn begin(&mut self, name: &[u8]) {
        if self.count == ZIP_FILES {
            self.full = true;
            return;
        }

        let name = ZipName::new(name);
        let name = name.get();
        self.files[self.count] = (ZipName::new(name), self.len, 0, 0);
        self.put32(0x0403_4b50);
        self.put16(20); // Version needed, 2.0
        self.put16(0); // Flags
        self.put16(0); // Stored
        self.put16(0); // Time
        self.put16(DOS_DATE);
        self.put32(0); // CRC, set in end()
        self.put32(0); // Sizes, set in end()
        self.put32(0);
        self.put16(name.len() as u16);
        self.put16(0);
        self.put(name);
        self.start = self.len;
    }

    fn end(&mut self) {
        if self.full {
            return;
        }


        let (_, at, _, _) = self.files[self.count];
        let size = (self.len - self.start) as u32;
        let crc = crc32(&self.buf[self.start..self.len]);

        self.buf[at + 14..at + 18].copy_from_slice(&crc.to_le_bytes());
        self.buf[at + 18..at + 22].copy_from_slice(&size.to_le_bytes());
        self.buf[at + 22..at + 26].copy_from_slice(&size.to_le_bytes());
        self.files[self.count].2 = crc;
        self.files[self.count].3 = size;
        self.count += 1;
    }

    /// The central directory, at the end
    fn finish(&mut self) {
        let dir = self.len;

        for i in 0..self.count {
            let (name, at, crc, size) = self.files[i];
            let name = name.get();

            self.put32(0x0201_4b50);
            self.put16(20); // Made by
            self.put16(20); // Needed
            self.put16(0);
            self.put16(0);
            self.put16(0);
            self.put16(DOS_DATE);
            self.put32(crc);
            self.put32(size);
            self.put32(size);
            self.put16(name.len() as u16);
            self.put16(0); // Extra
            self.put16(0); // Comment
            self.put16(0); // Disk
            self.put16(0); // Internal attributes
            self.put32(0); // External attributes
            self.put32(at as u32);
            self.put(name);
        }

        let dir_size = self.len - dir;

        self.put32(0x0605_4b50);
        self.put16(0);
        self.put16(0);
        self.put16(self.count as u16);
        self.put16(self.count as u16);
        self.put32(dir_size as u32);
        self.put32(dir as u32);
        self.put16(0);
    }
}

/// 1 January 1980, a valid date for the files in the ZIP
const DOS_DATE: u16 = (1 << 5) | 1;

const ODP_MIME: &[u8] = b"application/vnd.oasis.opendocument.presentation";

const ODP_MANIFEST: &[u8] = b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.2\">\n\
 <manifest:file-entry manifest:full-path=\"/\" manifest:version=\"1.2\" manifest:media-type=\"application/vnd.oasis.opendocument.presentation\"/>\n\
 <manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/>\n\
</manifest:manifest>\n";

const ODP_HEAD: &[u8] = b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" \
xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" \
xmlns:presentation=\"urn:oasis:names:tc:opendocument:xmlns:presentation:1.0\" \
office:version=\"1.2\">\n<office:body>\n<office:presentation>\n";

const ODP_TAIL: &[u8] = b"</office:presentation>\n</office:body>\n</office:document-content>\n";

/// The deck as an .odp file in out, return its size, 0 if it didn't fit
fn to_odp(a: &State, out: &mut [u8]) -> usize {
    let mut z = Zip::new(out);

    // The type goes first and stored, so it can be read at a known place
    z.begin(b"mimetype");
    z.put(ODP_MIME);
    z.end();

    z.begin(b"META-INF/manifest.xml");
    z.put(ODP_MANIFEST);
    z.end();

    z.begin(b"content.xml");
    z.put(ODP_HEAD);

    for (i, s) in a.slides[..a.count].iter().enumerate() {
        let name = text!(16, "Slide {}", i + 1);

        z.put(b"<draw:page draw:name=\"");
        z.put(name.as_bytes());
        z.put(b"\">\n<draw:frame presentation:class=\"title\" svg:x=\"2cm\" svg:y=\"1cm\" svg:width=\"24cm\" svg:height=\"3cm\">");
        z.put(b"<draw:text-box><text:p>");
        z.put_xml(s.field(0));
        z.put(b"</text:p></draw:text-box></draw:frame>\n");

        if s.point_count() > 0 {
            z.put(b"<draw:frame presentation:class=\"outline\" svg:x=\"2cm\" svg:y=\"4.5cm\" svg:width=\"24cm\" svg:height=\"10cm\">");
            z.put(b"<draw:text-box><text:list>");

            for f in 1..=s.point_count() {
                z.put(b"<text:list-item><text:p>");
                z.put_xml(s.field(f));
                z.put(b"</text:p></text:list-item>");
            }

            z.put(b"</text:list></draw:text-box></draw:frame>\n");
        }

        z.put(b"</draw:page>\n");
    }

    z.put(ODP_TAIL);
    z.end();
    z.finish();

    if z.full { 0 } else { z.len }
}

// PowerPoint: a package of XML parts which point to each other. Each
// slide has two text boxes, a title and the points, on a 16:9 page.

const PPTX_NS: &[u8] = b"xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";

const XML_DECL: &[u8] = b"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const RELS_HEAD: &[u8] = b"<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">";
const REL_TYPE: &[u8] = b"http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
const PPTX_TYPE: &[u8] = b"application/vnd.openxmlformats-officedocument.";

const SP_TREE_HEAD: &[u8] = b"<p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>";

const PPTX_THEME: &[u8] = b"<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"GentleOS\"><a:themeElements>\
<a:clrScheme name=\"GentleOS\">\
<a:dk1><a:srgbClr val=\"000000\"/></a:dk1><a:lt1><a:srgbClr val=\"FFFFFF\"/></a:lt1>\
<a:dk2><a:srgbClr val=\"1A2658\"/></a:dk2><a:lt2><a:srgbClr val=\"E8ECF8\"/></a:lt2>\
<a:accent1><a:srgbClr val=\"5B86FF\"/></a:accent1><a:accent2><a:srgbClr val=\"2D3F85\"/></a:accent2>\
<a:accent3><a:srgbClr val=\"5068B8\"/></a:accent3><a:accent4><a:srgbClr val=\"98A2C4\"/></a:accent4>\
<a:accent5><a:srgbClr val=\"27336A\"/></a:accent5><a:accent6><a:srgbClr val=\"454E7C\"/></a:accent6>\
<a:hlink><a:srgbClr val=\"5B86FF\"/></a:hlink><a:folHlink><a:srgbClr val=\"5068B8\"/></a:folHlink>\
</a:clrScheme>\
<a:fontScheme name=\"GentleOS\">\
<a:majorFont><a:latin typeface=\"Arial\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:majorFont>\
<a:minorFont><a:latin typeface=\"Arial\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:minorFont>\
</a:fontScheme>\
<a:fmtScheme name=\"GentleOS\">\
<a:fillStyleLst><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:fillStyleLst>\
<a:lnStyleLst><a:ln w=\"9525\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln><a:ln w=\"19050\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln><a:ln w=\"28575\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln></a:lnStyleLst>\
<a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst>\
<a:bgFillStyleLst><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:bgFillStyleLst>\
</a:fmtScheme></a:themeElements></a:theme>\n";

impl Zip<'_> {
    fn rel(&mut self, id: usize, kind: &[u8], target: &[u8]) {
        self.put(b"<Relationship Id=\"rId");
        self.put(text!(8, "{}", id).as_bytes());
        self.put(b"\" Type=\"");
        self.put(REL_TYPE);
        self.put(kind);
        self.put(b"\" Target=\"");
        self.put(target);
        self.put(b"\"/>");
    }

    fn content_type(&mut self, part: &[u8], kind: &[u8]) {
        self.put(b"<Override PartName=\"");
        self.put(part);
        self.put(b"\" ContentType=\"");
        self.put(PPTX_TYPE);
        self.put(kind);
        self.put(b"+xml\"/>");
    }

    /// A text box: where and how big, in EMU (914400 an inch)
    fn text_box(&mut self, id: usize, name: &[u8], y: u32, height: u32) {
        self.put(b"<p:sp><p:nvSpPr><p:cNvPr id=\"");
        self.put(text!(8, "{}", id).as_bytes());
        self.put(b"\" name=\"");
        self.put(name);
        self.put(b"\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"457200\" y=\"");
        self.put(text!(12, "{}", y).as_bytes());
        self.put(b"\"/><a:ext cx=\"8229600\" cy=\"");
        self.put(text!(12, "{}", height).as_bytes());
        self.put(b"\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr wrap=\"square\"/><a:lstStyle/>");
    }
}

/// The deck as a .pptx file in out, return its size, 0 if it didn't fit
fn to_pptx(a: &State, out: &mut [u8]) -> usize {
    let mut z = Zip::new(out);
    let n = a.count;

    z.begin(b"[Content_Types].xml");
    z.put(XML_DECL);
    z.put(b"<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>");
    z.content_type(b"/ppt/presentation.xml", b"presentationml.presentation.main");
    z.content_type(b"/ppt/slideMasters/slideMaster1.xml", b"presentationml.slideMaster");
    z.content_type(b"/ppt/slideLayouts/slideLayout1.xml", b"presentationml.slideLayout");
    z.content_type(b"/ppt/theme/theme1.xml", b"theme");

    for i in 1..=n {
        z.content_type(text!(32, "/ppt/slides/slide{}.xml", i).as_bytes(), b"presentationml.slide");
    }

    z.put(b"</Types>\n");
    z.end();

    z.begin(b"_rels/.rels");
    z.put(XML_DECL);
    z.put(RELS_HEAD);
    z.rel(1, b"officeDocument", b"ppt/presentation.xml");
    z.put(b"</Relationships>\n");
    z.end();

    // The presentation: its master, then the slides from rId3
    z.begin(b"ppt/presentation.xml");
    z.put(XML_DECL);
    z.put(b"<p:presentation ");
    z.put(PPTX_NS);
    z.put(b"><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst><p:sldIdLst>");

    for i in 0..n {
        z.put(text!(48, "<p:sldId id=\"{}\" r:id=\"rId{}\"/>", 256 + i, 3 + i).as_bytes());
    }

    z.put(b"</p:sldIdLst><p:sldSz cx=\"9144000\" cy=\"5143500\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/></p:presentation>\n");
    z.end();

    z.begin(b"ppt/_rels/presentation.xml.rels");
    z.put(XML_DECL);
    z.put(RELS_HEAD);
    z.rel(1, b"slideMaster", b"slideMasters/slideMaster1.xml");
    z.rel(2, b"theme", b"theme/theme1.xml");

    for i in 1..=n {
        z.rel(2 + i, b"slide", text!(24, "slides/slide{}.xml", i).as_bytes());
    }

    z.put(b"</Relationships>\n");
    z.end();

    z.begin(b"ppt/slideMasters/slideMaster1.xml");
    z.put(XML_DECL);
    z.put(b"<p:sldMaster ");
    z.put(PPTX_NS);
    z.put(b">");
    z.put(SP_TREE_HEAD);
    z.put(b"</p:spTree></p:cSld><p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" \
accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/>\
<p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/></p:sldLayoutIdLst></p:sldMaster>\n");
    z.end();

    z.begin(b"ppt/slideMasters/_rels/slideMaster1.xml.rels");
    z.put(XML_DECL);
    z.put(RELS_HEAD);
    z.rel(1, b"slideLayout", b"../slideLayouts/slideLayout1.xml");
    z.rel(2, b"theme", b"../theme/theme1.xml");
    z.put(b"</Relationships>\n");
    z.end();

    z.begin(b"ppt/slideLayouts/slideLayout1.xml");
    z.put(XML_DECL);
    z.put(b"<p:sldLayout ");
    z.put(PPTX_NS);
    z.put(b" type=\"blank\" preserve=\"1\">");
    z.put(SP_TREE_HEAD);
    z.put(b"</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>\n");
    z.end();

    z.begin(b"ppt/slideLayouts/_rels/slideLayout1.xml.rels");
    z.put(XML_DECL);
    z.put(RELS_HEAD);
    z.rel(1, b"slideMaster", b"../slideMasters/slideMaster1.xml");
    z.put(b"</Relationships>\n");
    z.end();

    z.begin(b"ppt/theme/theme1.xml");
    z.put(XML_DECL);
    z.put(PPTX_THEME);
    z.end();

    for (i, s) in a.slides[..n].iter().enumerate() {
        z.begin(text!(32, "ppt/slides/slide{}.xml", i + 1).as_bytes());
        z.put(XML_DECL);
        z.put(b"<p:sld ");
        z.put(PPTX_NS);
        z.put(b">");
        z.put(SP_TREE_HEAD);

        z.text_box(2, b"Title", 300000, 900000);
        z.put(b"<a:p><a:r><a:rPr lang=\"en-US\" sz=\"3600\" b=\"1\"/><a:t>");
        z.put_xml(s.field(0));
        z.put(b"</a:t></a:r></a:p></p:txBody></p:sp>");

        z.text_box(3, b"Points", 1400000, 3400000);

        for f in 1..=s.point_count().max(1) {
            if s.point_count() == 0 {
                z.put(b"<a:p><a:endParaRPr lang=\"en-US\"/></a:p>");
                break;
            }

            z.put(b"<a:p><a:pPr marL=\"342900\" indent=\"-342900\"><a:buFont typeface=\"Arial\"/><a:buChar char=\"\xe2\x80\xa2\"/></a:pPr>\
<a:r><a:rPr lang=\"en-US\" sz=\"2400\"/><a:t>");
            z.put_xml(s.field(f));
            z.put(b"</a:t></a:r></a:p>");
        }

        z.put(b"</p:txBody></p:sp></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>\n");
        z.end();

        z.begin(text!(40, "ppt/slides/_rels/slide{}.xml.rels", i + 1).as_bytes());
        z.put(XML_DECL);
        z.put(RELS_HEAD);
        z.rel(1, b"slideLayout", b"../slideLayouts/slideLayout1.xml");
        z.put(b"</Relationships>\n");
        z.end();
    }

    z.finish();

    if z.full { 0 } else { z.len }
}

fn ends_with_ignore_case(s: &[u8], end: &[u8]) -> bool {
    s.len() >= end.len() && s[s.len() - end.len()..].eq_ignore_ascii_case(end)
}

fn save(a: &mut State, vol: usize, dir: u32, name: &[u8]) {
    let size = 256 * 1024;
    let buf = unsafe { heap_alloc(size, c"Slides file".as_ptr() as *const u8, 0) };

    if buf.is_null() {
        unsafe { crate::status!(c"Not enough memory to save") };
        return;
    }

    let out = unsafe { core::slice::from_raw_parts_mut(buf, size) };
    let pptx = ends_with_ignore_case(name, b".pptx");
    let odp = pptx || ends_with_ignore_case(name, b".odp");

    let result = if odp {
        match if pptx { to_pptx(a, out) } else { to_odp(a, out) } {
            0 => Err("The deck is too big"),
            len => fat::write_file(vol, dir, name, &out[..len]),
        }
    } else {
        let len = to_sld(a, out);
        files::save_text(vol, dir, name, &out[..len])
    };

    unsafe { heap_free(buf) };
    a.saved = result.is_ok();

    match result {
        // An .odp or .pptx is a copy for other apps, Ctrl+S keeps saving the .sld
        Ok(()) if odp => {
            let app = if pptx { "PowerPoint" } else { "LibreOffice" };
            let msg = text!(80, "Saved {} for {}", core::str::from_utf8(name).unwrap_or("the file"), app);
            unsafe { crate::status!(c"%s", msg.ptr()) };
            unsafe { files::refresh() };
        }
        Ok(()) => {
            a.unsaved = false;
            a.file_vol = vol as i32;
            a.file_dir = dir;
            a.file_name.clear();
            name.iter().for_each(|&c| a.file_name.push(c));

            let msg = text!(80, "Saved {}", core::str::from_utf8(name).unwrap_or("the file"));
            unsafe { crate::status!(c"%s", msg.ptr()) };
            unsafe { files::refresh() };
        }
        Err(why) => {
            let msg = text!(80, "Not saved: {}", why);
            unsafe { crate::status!(c"%s", msg.ptr()) };
        }
    }

    draw_info(a);
}

/// Called by the Save dialog, .sld is added to a name without extension
pub fn save_as(vol: usize, dir: u32, name: &[u8]) -> bool {
    if !STATE.is_open() {
        unsafe { crate::status!(c"Slides was closed, there is nothing to save") };
        return false;
    }

    let a = STATE.get();
    let mut full = Text::<72>::new();

    name.iter().for_each(|&c| full.push(c));

    if !name.contains(&b'.') {
        b".sld".iter().for_each(|&c| full.push(c));
    }

    save(a, vol, dir, full.as_bytes());
    a.saved
}

/// Open a .sld file from Files
pub unsafe fn open_sld(name: &[u8], data: &[u8], vol: usize, dir: u32) {
    if STATE.is_open() {
        let a = STATE.get();

        if a.unsaved && !a.warning.again(files::LOSE_OPEN, c"Slides has unsaved changes  \xb3  Open again to lose them") {
            return;
        }
    }

    gui_launch_app(app_slides.get());

    if !STATE.is_open() {
        return;
    }

    let a = STATE.get();

    let all = load_sld(a, data);
    a.showing = false;
    go_slide(a, 0);
    a.unsaved = false;
    a.file_vol = vol as i32;
    a.file_dir = dir;
    a.file_name.clear();
    name.iter().for_each(|&c| a.file_name.push(c));

    // Ctrl+S must not replace the file with only a part of it
    if !all {
        a.file_vol = -1;
        a.file_name.clear();
    }

    update(a);

    if !all {
        crate::status!(c"Not all of the file fits  \xb3  Save asks for a new name");
    }
}

// The window

fn show_key(a: &mut State, key: u8) {
    match key {
        code::ESC | code::F5 => a.showing = false,
        code::RIGHT | code::DOWN | code::PGDN | code::SPACE | code::ENTER => go_slide(a, a.current + 1),
        code::LEFT | code::UP | code::PGUP | code::BKSP => go_slide(a, a.current.saturating_sub(1)),
        code::HOME => go_slide(a, 0),
        code::END => go_slide(a, a.count - 1),
        _ => {}
    }
}

/// The wheel moves like the arrow keys
unsafe extern "C" fn on_wheel(window: *mut Window, steps: i32) {
    let (up, down) = (code::PGUP, code::PGDN);
    let key = if steps < 0 { up } else { down };

    for _ in 0..steps.unsigned_abs().min(10) * 1 {
        on_key_down(window, Event::key(crate::kernel::event::EVENT_KEY_DOWN, key, 0));
    }
}

unsafe extern "C" fn on_key_down(_: *mut Window, event: Event) {
    let a = STATE.get();
    let mods = event.key_mods();
    let key = event.key_code();

    if a.showing {
        show_key(a, key);
        update(a);
        return;
    }

    // F12: Save as, like on Windows (Ctrl+Shift+S is the serial mouse)
    if event.key_code() == code::F12 {
        if fat::drives() == 0 {
            crate::status!(c"Not saved: no FAT disk found");
        } else {
            files::save_dialog(a.file_name.as_bytes(), files::SaveFor::Slides);
        }

        return;
    }

    if mods & KEY_MOD_CTRL != 0 {
        match key {
            code::S if a.file_vol < 0 => {
                if fat::drives() == 0 {
                    crate::status!(c"Not saved: no FAT disk found");
                } else {
                    files::save_dialog(a.file_name.as_bytes(), SaveFor::Slides);
                }
            }
            code::S => {
                let name = a.file_name;
                save(a, a.file_vol as usize, a.file_dir, name.as_bytes());
            }
            code::O => gui_launch_app(files::app_files.get()),
            code::N => new_slide(a),
            code::D => delete_slide(a),
            _ => return,
        }

        update(a);
        return;
    }

    let len = a.slides[a.current].field(a.field).len();

    match key {
        code::F5 => {
            a.showing = true;
            crate::status!(c"Showing the slides, Esc to stop");
        }
        code::LEFT => a.col = a.col.saturating_sub(1),
        code::RIGHT => a.col = (a.col + 1).min(len),
        code::HOME => a.col = 0,
        code::END => a.col = len,
        code::UP => go_field(a, a.field.saturating_sub(1)),
        code::DOWN => go_field(a, a.field + 1),
        code::ENTER => {
            go_field(a, a.field + 1);
            a.col = a.slides[a.current].field(a.field).len();
        }
        code::PGUP => go_slide(a, a.current.saturating_sub(1)),
        code::PGDN => go_slide(a, a.current + 1),
        code::DEL => delete_at(a, a.col),
        code::BKSP if a.col > 0 => {
            a.col -= 1;
            delete_at(a, a.col);
        }
        code::BKSP if a.field > 0 => {
            go_field(a, a.field - 1);
            a.col = a.slides[a.current].field(a.field).len();
        }
        _ => {
            if mods & KEY_MOD_ALT != 0 {
                return;
            }

            let ch = key_char_for_code(key, mods);

            if !(b' '..=b'~').contains(&ch) {
                return;
            }

            insert(a, ch);
        }
    }

    update(a);
}

unsafe extern "C" fn on_active_change(window: *mut Window) {
    if (*window).visible != 0 {
        draw_slide(STATE.get());
    }

    if (*window).active != 0 {
        crate::status!(c"Type the title and points, PgUp/PgDn: Slides  \xb3  Ctrl+O, Ctrl+S");
    }
}

unsafe extern "C" fn draw_window(window: *mut Window) {
    let a = STATE.get();

    gui_window_draw_frame(window, theme().widget_bg);
    gui_window_draw_widgets(window);
    update(a);
}

/// Whether a restart would lose changes
pub fn unsaved() -> bool {
    STATE.is_open() && STATE.get().unsaved
}

unsafe extern "C" fn close_window(window: *mut Window) {
    let a = STATE.get();

    if a.unsaved && !a.warning.again(files::LOSE_CLOSE, c"Changes are not saved  \xb3  Close again to lose them") {
        return;
    }

    STATE.close(window, &app_slides);
}

unsafe extern "C" fn init_app() -> i32 {
    let Some(a) = STATE.open(c"Slides app") else {
        return E_NOT_ENOUGH_MEMORY;
    };

    a.slides[0] = Slide::EMPTY;
    a.count = 1;
    a.current = 0;
    a.field = 0;
    a.col = 0;
    a.showing = false;
    a.file_name.clear();
    a.unsaved = false;
    a.warning.clear();
    a.file_vol = -1;
    a.file_dir = 0;

    a.win.init(WIDTH, HEIGHT, c"Slides");
    a.win.window.draw = Some(draw_window);
    a.win.window.on_close = Some(close_window);
    a.win.window.on_key_down = Some(on_key_down);
    a.win.window.on_wheel = Some(on_wheel);
    a.win.window.on_active_change = Some(on_active_change);

    app_slides.get().main_window = a.win.win();

    E_OK
}
