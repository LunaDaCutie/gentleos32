// Copyright (c) 2025-2026 luke8086, 2026 Luna
// Distributed under the terms of GPL-2 License
//
// File: gui/rect.rs - Operations on rectangles (was gui/rect.c)

use super::{Point, Rect};

impl Rect {
    pub fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }

    pub fn area(&self) -> i32 {
        self.width * self.height
    }

    /// Whether the rectangles overlap or are next to each other
    pub fn touches(&self, b: Rect) -> bool {
        self.x <= b.x + b.width && b.x <= self.x + self.width && self.y <= b.y + b.height && b.y <= self.y + self.height
    }

    pub fn translate(mut self, v: Point) -> Rect {
        self.x += v.x;
        self.y += v.y;
        self
    }

    pub fn translate_back(mut self, v: Point) -> Rect {
        self.x -= v.x;
        self.y -= v.y;
        self
    }

    /// Centered in the container, but not above or left of it
    pub fn center(mut self, container: Rect) -> Rect {
        self.x = (container.x + (container.width - self.width) / 2).max(container.x);
        self.y = (container.y + (container.height - self.height) / 2).max(container.y);
        self
    }

    /// Moved to be inside the container
    pub fn limit(mut self, container: Rect) -> Rect {
        self.x = self.x.max(container.x);
        self.y = self.y.max(container.y);

        if self.x + self.width > container.x + container.width {
            self.x = container.x + container.width - self.width;
        }

        if self.y + self.height > container.y + container.height {
            self.y = container.y + container.height - self.height;
        }

        self
    }

    /// Snap the position of a window to the 8 pixel grid
    pub fn snap_window_pos(mut self) -> Rect {
        self.x &= !7;
        self.y &= !7;
        self
    }

    /// Widen a region of a window to the 8 pixel grid, which is faster to
    /// draw in the planar mode. This makes sense only for windows snapped to
    /// the grid too. The region may then be bigger than the window, it's
    /// clipped later.
    pub fn snap_window_reg(mut self) -> Rect {
        let lx = self.x & !7;
        let rx = (self.x + self.width + 7) & !7;

        self.x = lx;
        self.width = rx - lx;
        self
    }

    pub fn shrink(mut self, amount: i32) -> Rect {
        self.x += amount;
        self.y += amount;
        self.width = (self.width - amount * 2).max(0);
        self.height = (self.height - amount * 2).max(0);
        self
    }

    /// The smallest rectangle around both
    pub fn enclose(self, b: Rect) -> Rect {
        if self.is_empty() {
            return b;
        }

        if b.is_empty() {
            return self;
        }

        let x = self.x.min(b.x);
        let y = self.y.min(b.y);
        let x2 = (self.x + self.width).max(b.x + b.width);
        let y2 = (self.y + self.height).max(b.y + b.height);

        Rect::new(x, y, x2 - x, y2 - y)
    }

    /// The part inside the clipper
    pub fn clip(mut self, clipper: Rect) -> Rect {
        if self.x < clipper.x {
            self.width = (self.width - (clipper.x - self.x)).max(0);
            self.x = clipper.x;
        }

        if self.y < clipper.y {
            self.height = (self.height - (clipper.y - self.y)).max(0);
            self.y = clipper.y;
        }

        if self.x + self.width > clipper.x + clipper.width {
            self.width = clipper.x + clipper.width - self.x;
        }

        if self.y + self.height > clipper.y + clipper.height {
            self.height = clipper.y + clipper.height - self.y;
        }

        if self.width < 0 || self.height < 0 {
            self.width = 0;
            self.height = 0;
        }

        self
    }
}

pub fn gui_rect_center(r: Rect, container: Rect) -> Rect {
    r.center(container)
}

pub fn gui_rect_snap_window_pos(r: Rect) -> Rect {
    r.snap_window_pos()
}

pub fn gui_rect_shrink(r: Rect, amount: i32) -> Rect {
    r.shrink(amount)
}

pub fn gui_rect_clip(r: Rect, clipper: Rect) -> Rect {
    r.clip(clipper)
}

pub fn gui_rect_enclose(a: Rect, b: Rect) -> Rect {
    a.enclose(b)
}
