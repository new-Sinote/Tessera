/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! GPUI painting and hit-region plumbing for the Ren UI translation.
//!
//! Ren drew with egui's immediate-mode painter and collected `UiAction`s while
//! laying out. GPUI paints through a `Window` inside a `canvas` element, so
//! this module keeps Ren's f32 layout maths in [`UiRect`], paints with
//! `paint_quad` / `paint_path` / shaped text, and records the interactive
//! rectangles ("hit regions") that the root view's event handlers dispatch.
//! Pure helpers (`UiRect`, `toast_alpha`, etc.) are unit-tested; the GPUI
//! painting methods are exercised by the live application.

use gpui::{
    fill, outline, point, px, size, App, BorderStyle, Bounds, ContentMask, FontWeight, Pixels,
    TextAlign, TextRun, Window,
};

use super::icons::{self, Icon};
use super::theme::{Color32, Palette, FONT_FAMILY};
use super::{SliderKind, UiAction};

/// Symbol font used for the workspace icon glyphs (`⌂ ★ ✦ …`).
pub const SYMBOL_FONT: &str = "Segoe UI Symbol";

/// A rectangle in window logical pixels (Ren's `egui::Rect` maths in f32).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UiRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl UiRect {
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0, 0.0);

    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub const fn from_min_size(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn from_min_max(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        Self {
            x: x0,
            y: y0,
            w: (x1 - x0).max(0.0),
            h: (y1 - y0).max(0.0),
        }
    }

    pub fn from_center_size(cx: f32, cy: f32, w: f32, h: f32) -> Self {
        Self {
            x: cx - w / 2.0,
            y: cy - h / 2.0,
            w,
            h,
        }
    }

    pub const fn left(self) -> f32 {
        self.x
    }

    pub const fn top(self) -> f32 {
        self.y
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn center_x(self) -> f32 {
        self.x + self.w / 2.0
    }

    pub fn center_y(self) -> f32 {
        self.y + self.h / 2.0
    }

    pub fn width(self) -> f32 {
        self.w
    }

    pub fn height(self) -> f32 {
        self.h
    }

    /// Half-open containment, like `egui::Rect::contains`.
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    pub fn shrink(self, amount: f32) -> Self {
        self.shrink2(amount, amount)
    }

    pub fn shrink2(self, dx: f32, dy: f32) -> Self {
        let w = (self.w - 2.0 * dx).max(0.0);
        let h = (self.h - 2.0 * dy).max(0.0);
        Self {
            x: self.x + dx,
            y: self.y + dy,
            w,
            h,
        }
    }

    pub fn expand(self, amount: f32) -> Self {
        self.expand2(amount, amount)
    }

    pub fn expand2(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x - dx,
            y: self.y - dy,
            w: self.w + 2.0 * dx,
            h: self.h + 2.0 * dy,
        }
    }

    /// Intersection of two rectangles, or `None` when they do not overlap.
    pub fn intersect(self, other: Self) -> Option<Self> {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = self.right().min(other.right());
        let y1 = self.bottom().min(other.bottom());
        (x1 > x0 && y1 > y0).then(|| Self::from_min_max(x0, y0, x1, y1))
    }

    pub fn translate(self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            w: self.w,
            h: self.h,
        }
    }

    pub fn union(self, other: Self) -> Self {
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = self.right().max(other.right());
        let y1 = self.bottom().max(other.bottom());
        Self::from_min_max(x0, y0, x1, y1)
    }

    pub fn to_bounds(self) -> Bounds<Pixels> {
        Bounds::new(point(px(self.x), px(self.y)), size(px(self.w), px(self.h)))
    }
}

/// Cursor hint stored on a hit region.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorKind {
    #[default]
    Default,
    PointingHand,
    Text,
}

/// One interactive rectangle from the latest paint pass.
#[derive(Clone, Debug)]
pub struct HitRegion {
    pub rect: UiRect,
    pub click: Option<UiAction>,
    pub middle: Option<UiAction>,
    pub right: Option<UiAction>,
    pub double_click: Option<UiAction>,
    pub drag_window: bool,
    pub slider: Option<SliderKind>,
    pub cursor: CursorKind,
    pub tooltip: Option<String>,
    pub hover_status: Option<String>,
}

impl HitRegion {
    pub fn new(rect: UiRect) -> Self {
        Self {
            rect,
            click: None,
            middle: None,
            right: None,
            double_click: None,
            drag_window: false,
            slider: None,
            cursor: CursorKind::Default,
            tooltip: None,
            hover_status: None,
        }
    }

    pub fn click(mut self, action: UiAction) -> Self {
        self.click = Some(action);
        self
    }

    pub fn middle(mut self, action: UiAction) -> Self {
        self.middle = Some(action);
        self
    }

    pub fn right(mut self, action: UiAction) -> Self {
        self.right = Some(action);
        self
    }

    pub fn double_click(mut self, action: UiAction) -> Self {
        self.double_click = Some(action);
        self
    }

    pub fn tooltip(mut self, text: impl Into<String>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    pub fn hover_status(mut self, text: impl Into<String>) -> Self {
        self.hover_status = Some(text.into());
        self
    }

    pub fn cursor(mut self, cursor: CursorKind) -> Self {
        self.cursor = cursor;
        self
    }

    pub fn slider(mut self, kind: SliderKind) -> Self {
        self.slider = Some(kind);
        self
    }
}

/// Geometry and scroll results recorded by the latest paint pass for event
/// routing and for the native window-control overlay.
#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub screen: UiRect,
    pub content_rect: UiRect,
    pub sidebar_rect: UiRect,
    pub tab_list_rect: UiRect,
    pub tab_list_max_scroll: f32,
    pub panel_rect: Option<UiRect>,
    pub panel_scroll_max: f32,
    pub popup_rect: Option<UiRect>,
    pub modal_rect: Option<UiRect>,
    pub command_bar_rect: Option<UiRect>,
    pub select_rect: Option<UiRect>,
    pub menu_rect: Option<UiRect>,
    /// Sidebar header Ellipsis button rect (toggles the panel itself).
    pub header_menu_rect: UiRect,
    pub footer_rect: UiRect,
    pub window_controls: WindowControlRects,
    /// Native drag strips in areas without custom hit regions.
    pub drag_strips: Vec<UiRect>,
}

/// Everything the paint pass records: hit regions (in paint order, topmost
/// last) plus the layout snapshot.
#[derive(Clone, Debug, Default)]
pub struct HitState {
    pub regions: Vec<HitRegion>,
    pub layout: Layout,
}

/// Window-control button rectangles, mirrored as native Windows NC hitboxes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindowControlRects {
    pub minimize: Option<UiRect>,
    pub maximize: Option<UiRect>,
    pub close: Option<UiRect>,
}

impl WindowControlRects {
    pub fn all(&self) -> impl Iterator<Item = (UiRect, WindowControlAreaKind)> {
        [
            (self.minimize, WindowControlAreaKind::Min),
            (self.maximize, WindowControlAreaKind::Max),
            (self.close, WindowControlAreaKind::Close),
        ]
        .into_iter()
        .filter_map(|(rect, area)| rect.map(|rect| (rect, area)))
    }
}

/// Local mirror of `gpui::WindowControlArea` for tests and layout code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowControlAreaKind {
    Min,
    Max,
    Close,
}

impl HitState {
    /// Topmost region containing `point`, matching GPUI's reverse paint order.
    pub fn hit_at(&self, point: (f32, f32)) -> Option<&HitRegion> {
        self.regions
            .iter()
            .rev()
            .find(|region| region.rect.contains(point.0, point.1))
    }
}

/// Paints into the window and records hit regions for the current frame.
pub struct Painter<'a> {
    pub window: &'a mut Window,
    pub cx: &'a mut App,
    pub palette: Palette,
    /// Real pointer position for hit-region hover lookup / tooltips.
    pub pointer: Option<(f32, f32)>,
    /// Pointer used for paint-time hover styling (None while a modal-ish
    /// overlay blocks hover, mirroring egui's layer occlusion).
    pub hover_pointer: Option<(f32, f32)>,
    pub regions: Vec<HitRegion>,
    /// Rectangles from overlays that were open on the previous frame; hover
    /// styling underneath them is suppressed.
    pub blockers: Vec<UiRect>,
}

impl<'a> Painter<'a> {
    pub fn new(
        window: &'a mut Window,
        cx: &'a mut App,
        palette: Palette,
        pointer: Option<(f32, f32)>,
    ) -> Self {
        Self {
            window,
            cx,
            palette,
            pointer,
            hover_pointer: pointer,
            regions: Vec::new(),
            blockers: Vec::new(),
        }
    }

    /// True when the hover-styling pointer is inside `rect` and not covered by
    /// an overlay that was open on the previous frame.
    pub fn hovered(&self, rect: UiRect) -> bool {
        self.hover_pointer.is_some_and(|(x, y)| {
            rect.contains(x, y)
                && !self
                    .blockers
                    .iter()
                    .any(|blocker| blocker.contains(x, y) && *blocker != rect)
        })
    }

    pub fn register(&mut self, region: HitRegion) {
        self.regions.push(region);
    }

    /// Records `region` intersected with `clip`, dropping it when fully clipped.
    pub fn register_clipped(&mut self, mut region: HitRegion, clip: UiRect) {
        if let Some(rect) = region.rect.intersect(clip) {
            region.rect = rect;
            self.regions.push(region);
        }
    }

    /// Runs `f` with painting and hit registration clipped to `rect`.
    pub fn with_clip<R>(
        &mut self,
        rect: UiRect,
        f: impl for<'b> FnOnce(&mut Painter<'b>) -> R,
    ) -> R {
        let palette = self.palette;
        let pointer = self.pointer;
        let hover_pointer = self.hover_pointer;
        let blockers = self.blockers.clone();
        let old_regions = std::mem::take(&mut self.regions);
        let mut inner_regions = Vec::new();
        let window = &mut *self.window;
        let cx = &mut *self.cx;
        let out = window.with_content_mask(
            Some(ContentMask {
                bounds: rect.to_bounds(),
            }),
            |window| {
                let mut inner = Painter {
                    window,
                    cx,
                    palette,
                    pointer,
                    hover_pointer,
                    regions: Vec::new(),
                    blockers,
                };
                let out = f(&mut inner);
                inner_regions = inner.regions;
                out
            },
        );
        self.regions = old_regions;
        self.regions.extend(inner_regions);
        out
    }

    /// Paints a rounded solid rectangle.
    pub fn rect(&mut self, rect: UiRect, radius: f32, color: Color32) {
        if rect.w <= 0.0 || rect.h <= 0.0 || color.a == 0 {
            return;
        }
        self.window
            .paint_quad(fill(rect.to_bounds(), color).corner_radii(px(radius.max(0.0))));
    }

    /// Paints a rounded inside stroke (Ren's `StrokeKind::Inside`).
    pub fn stroke(&mut self, rect: UiRect, radius: f32, width: f32, color: Color32) {
        if rect.w <= 0.0 || rect.h <= 0.0 || color.a == 0 || width <= 0.0 {
            return;
        }
        self.window.paint_quad(
            outline(rect.to_bounds(), color, BorderStyle::Solid)
                .corner_radii(px(radius.max(0.0)))
                .border_widths(px(width)),
        );
    }

    /// Filled circle using a fully rounded quad.
    pub fn circle(&mut self, cx: f32, cy: f32, radius: f32, color: Color32) {
        if radius <= 0.0 {
            return;
        }
        self.rect(
            UiRect::from_center_size(cx, cy, radius * 2.0, radius * 2.0),
            radius,
            color,
        );
    }

    /// A straight line (separators, carets).
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: Color32) {
        if color.a == 0 || width <= 0.0 {
            return;
        }
        let mut builder = gpui::PathBuilder::stroke(px(width));
        builder.move_to(point(px(x0), px(y0)));
        builder.line_to(point(px(x1), px(y1)));
        if let Ok(path) = builder.build() {
            self.window.paint_path(path, color);
        }
    }

    /// Approximates Ren's soft drop shadow with three translucent rounded
    /// quads behind the element (GPUI's shadow API is not used to keep this
    /// drawing self-contained).
    pub fn shadow(&mut self, rect: UiRect, radius: f32, strength: u8) {
        if strength == 0 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let layers: [(f32, f32, u8); 3] = [(6.0, 5.0, 10), (4.0, 3.0, 16), (2.0, 2.0, 22)];
        for (expand, dy, weight) in layers {
            let alpha = ((u32::from(strength) * u32::from(weight)) / 64) as u8;
            self.rect(
                rect.expand(expand).translate(0.0, dy),
                radius + expand,
                Color32::from_black_alpha(alpha),
            );
        }
    }

    pub fn paint_icon(&mut self, rect: UiRect, icon: Icon, color: Color32) {
        icons::paint_icon(self.window, rect.to_bounds(), icon, color);
    }

    pub fn paint_spinner(&mut self, rect: UiRect, color: Color32, time: f64) {
        icons::spinner(self.window, rect.to_bounds(), color, time);
    }

    fn make_run(text: &str, color: Color32, bold: bool, family: &str) -> TextRun {
        let mut font = gpui::font(family.to_owned());
        if bold {
            font = font.bold();
        }
        TextRun {
            len: text.len(),
            font,
            color: color.into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        }
    }

    /// Width of one unwrapped line of text in logical pixels.
    pub fn text_width(&self, text: &str, size: f32, bold: bool) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let run = Self::make_run(text, Color32::WHITE, bold, FONT_FAMILY);
        let line = self.window.text_system().shape_line(
            text.to_owned().into(),
            px(size),
            std::slice::from_ref(&run),
            None,
        );
        line.width().as_f32()
    }

    /// Paints one unwrapped line with its top-left at `(x, top)`, returning
    /// the painted width.
    pub fn text(
        &mut self,
        x: f32,
        top: f32,
        text: &str,
        size: f32,
        color: Color32,
        bold: bool,
    ) -> f32 {
        if text.is_empty() || color.a == 0 {
            return 0.0;
        }
        let line_h = size * 1.3;
        let run = Self::make_run(text, color, bold, FONT_FAMILY);
        let line = self.window.text_system().shape_line(
            text.to_owned().into(),
            px(size),
            std::slice::from_ref(&run),
            None,
        );
        let width = line.width().as_f32();
        let _ = line.paint(
            point(px(x), px(top)),
            px(line_h),
            TextAlign::Left,
            None,
            self.window,
            self.cx,
        );
        width
    }

    /// Left-aligned text vertically centred on `cy`.
    pub fn text_lc(
        &mut self,
        x: f32,
        cy: f32,
        text: &str,
        size: f32,
        color: Color32,
        bold: bool,
    ) -> f32 {
        self.text(x, cy - (size * 1.3) / 2.0, text, size, color, bold)
    }

    /// Right-aligned text ending at `x_right`, vertically centred on `cy`.
    pub fn text_rc(
        &mut self,
        x_right: f32,
        cy: f32,
        text: &str,
        size: f32,
        color: Color32,
        bold: bool,
    ) -> f32 {
        let width = self.text_width(text, size, bold);
        self.text_lc(x_right - width, cy, text, size, color, bold)
    }

    /// Centred text inside a rect.
    pub fn text_cc(
        &mut self,
        cx: f32,
        cy: f32,
        text: &str,
        size: f32,
        color: Color32,
        bold: bool,
    ) -> f32 {
        let width = self.text_width(text, size, bold);
        self.text_lc(cx - width / 2.0, cy, text, size, color, bold)
    }

    fn make_run_weighted(text: &str, color: Color32, family: &str, weight: FontWeight) -> TextRun {
        let mut font = gpui::font(family.to_owned());
        font.weight = weight;
        TextRun {
            len: text.len(),
            font,
            color: color.into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        }
    }

    /// Width of one unwrapped line with an explicit family and weight.
    pub fn text_width_font(&self, text: &str, size: f32, family: &str, weight: FontWeight) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let run = Self::make_run_weighted(text, Color32::WHITE, family, weight);
        let line = self.window.text_system().shape_line(
            text.to_owned().into(),
            px(size),
            std::slice::from_ref(&run),
            None,
        );
        line.width().as_f32()
    }

    /// Paints one unwrapped line with an explicit family and weight, its
    /// top-left at `(x, top)`, returning the painted width.
    #[allow(clippy::too_many_arguments)]
    pub fn text_font(
        &mut self,
        x: f32,
        top: f32,
        text: &str,
        size: f32,
        color: Color32,
        family: &str,
        weight: FontWeight,
    ) -> f32 {
        if text.is_empty() || color.a == 0 {
            return 0.0;
        }
        let line_h = size * 1.3;
        let run = Self::make_run_weighted(text, color, family, weight);
        let line = self.window.text_system().shape_line(
            text.to_owned().into(),
            px(size),
            std::slice::from_ref(&run),
            None,
        );
        let width = line.width().as_f32();
        let _ = line.paint(
            point(px(x), px(top)),
            px(line_h),
            TextAlign::Left,
            None,
            self.window,
            self.cx,
        );
        width
    }

    /// Left-aligned text with an explicit family and weight, vertically
    /// centred on `cy`.
    #[allow(clippy::too_many_arguments)]
    pub fn text_lc_font(
        &mut self,
        x: f32,
        cy: f32,
        text: &str,
        size: f32,
        color: Color32,
        family: &str,
        weight: FontWeight,
    ) -> f32 {
        self.text_font(
            x,
            cy - (size * 1.3) / 2.0,
            text,
            size,
            color,
            family,
            weight,
        )
    }

    /// Centred text with an explicit family and weight.
    #[allow(clippy::too_many_arguments)]
    pub fn text_cc_font(
        &mut self,
        cx: f32,
        cy: f32,
        text: &str,
        size: f32,
        color: Color32,
        family: &str,
        weight: FontWeight,
    ) -> f32 {
        let width = self.text_width_font(text, size, family, weight);
        self.text_lc_font(cx - width / 2.0, cy, text, size, color, family, weight)
    }

    /// Truncates `text` with a trailing ellipsis for an explicit family and
    /// weight so it fits `max_width`.
    pub fn truncate_font(
        &self,
        text: &str,
        size: f32,
        family: &str,
        weight: FontWeight,
        max_width: f32,
    ) -> String {
        if max_width <= 0.0 {
            return String::new();
        }
        if self.text_width_font(text, size, family, weight) <= max_width {
            return text.to_owned();
        }
        let ellipsis = "…";
        if self.text_width_font(ellipsis, size, family, weight) > max_width {
            return String::new();
        }
        let indices: Vec<usize> = text
            .char_indices()
            .map(|(i, _)| i)
            .chain(std::iter::once(text.len()))
            .collect();
        let mut low = 0usize;
        let mut high = indices.len().saturating_sub(1);
        let mut best = 0usize;
        while low <= high {
            let mid = (low + high) / 2;
            let end = indices[mid];
            let candidate = format!("{}{}", &text[..end], ellipsis);
            if self.text_width_font(&candidate, size, family, weight) <= max_width {
                best = mid;
                low = mid + 1;
            } else if mid == 0 {
                break;
            } else {
                high = mid - 1;
            }
        }
        let end = indices[best];
        format!("{}{}", &text[..end], ellipsis)
    }

    /// Paints `text` with an explicit family and weight clipped to `rect` by
    /// truncation, starting at `x` and vertically centred on `cy`.
    #[allow(clippy::too_many_arguments)]
    pub fn text_clipped_font(
        &mut self,
        rect: UiRect,
        x: f32,
        cy: f32,
        text: &str,
        size: f32,
        color: Color32,
        family: &str,
        weight: FontWeight,
    ) -> f32 {
        let max_width = (rect.right() - x).max(0.0);
        let fitted = self.truncate_font(text, size, family, weight, max_width);
        if fitted.is_empty() {
            return x;
        }
        x + self.text_lc_font(x, cy, &fitted, size, color, family, weight)
    }

    /// Centred glyph in the symbol font (workspace icons).
    pub fn symbol_cc(&mut self, cx: f32, cy: f32, glyph: &str, size: f32, color: Color32) {
        if glyph.is_empty() || color.a == 0 {
            return;
        }
        let line_h = size * 1.3;
        let run = Self::make_run(glyph, color, false, SYMBOL_FONT);
        let line = self.window.text_system().shape_line(
            glyph.to_owned().into(),
            px(size),
            std::slice::from_ref(&run),
            None,
        );
        let width = line.width().as_f32();
        let _ = line.paint(
            point(px(cx - width / 2.0), px(cy - line_h / 2.0)),
            px(line_h),
            TextAlign::Left,
            None,
            self.window,
            self.cx,
        );
    }

    /// Truncates `text` with a trailing ellipsis so it fits `max_width`.
    pub fn truncate(&self, text: &str, size: f32, bold: bool, max_width: f32) -> String {
        if max_width <= 0.0 {
            return String::new();
        }
        if self.text_width(text, size, bold) <= max_width {
            return text.to_owned();
        }
        let ellipsis = "…";
        if self.text_width(ellipsis, size, bold) > max_width {
            return String::new();
        }
        let indices: Vec<usize> = text
            .char_indices()
            .map(|(i, _)| i)
            .chain(std::iter::once(text.len()))
            .collect();
        let mut low = 0usize;
        let mut high = indices.len().saturating_sub(1);
        let mut best = 0usize;
        while low <= high {
            let mid = (low + high) / 2;
            let end = indices[mid];
            let candidate = format!("{}{}", &text[..end], ellipsis);
            if self.text_width(&candidate, size, bold) <= max_width {
                best = mid;
                low = mid + 1;
            } else if mid == 0 {
                break;
            } else {
                high = mid - 1;
            }
        }
        let end = indices[best];
        format!("{}{}", &text[..end], ellipsis)
    }

    /// Paints `text` clipped to `rect` by truncation, starting at `x` and
    /// vertically centred on `cy`. Returns the painted text end x.
    #[allow(clippy::too_many_arguments)]
    pub fn text_clipped(
        &mut self,
        rect: UiRect,
        x: f32,
        cy: f32,
        text: &str,
        size: f32,
        color: Color32,
        bold: bool,
    ) -> f32 {
        let max_width = (rect.right() - x).max(0.0);
        let fitted = self.truncate(text, size, bold, max_width);
        if fitted.is_empty() {
            return x;
        }
        x + self.text_lc(x, cy, &fitted, size, color, bold)
    }

    /// Shape wrapped text, returning `(max line width, total height)`.
    pub fn measure_wrapped(&self, text: &str, size: f32, bold: bool, max_width: f32) -> (f32, f32) {
        if text.is_empty() || max_width <= 0.0 {
            return (0.0, 0.0);
        }
        let line_h = size * 1.3;
        let run = Self::make_run(text, Color32::WHITE, bold, FONT_FAMILY);
        match self.window.text_system().shape_text(
            text.to_owned().into(),
            px(size),
            std::slice::from_ref(&run),
            Some(px(max_width)),
            None,
        ) {
            Ok(lines) => {
                let width = self.text_width(text, size, bold).min(max_width);
                (width, lines.len() as f32 * line_h)
            }
            Err(_) => (self.text_width(text, size, bold).min(max_width), line_h),
        }
    }

    /// Paints wrapped text with its top-left at `(x, top)`; returns the height
    /// used.
    #[allow(clippy::too_many_arguments)]
    pub fn wrapped(
        &mut self,
        x: f32,
        top: f32,
        text: &str,
        size: f32,
        color: Color32,
        bold: bool,
        max_width: f32,
    ) -> f32 {
        if text.is_empty() || color.a == 0 || max_width <= 0.0 {
            return 0.0;
        }
        let line_h = size * 1.3;
        let run = Self::make_run(text, color, bold, FONT_FAMILY);
        let shaped = self.window.text_system().shape_text(
            text.to_owned().into(),
            px(size),
            std::slice::from_ref(&run),
            Some(px(max_width)),
            None,
        );
        match shaped {
            Ok(lines) => {
                let count = lines.len() as f32;
                for (i, line) in lines.iter().enumerate() {
                    let y = top + i as f32 * line_h;
                    let _ = line.paint(
                        point(px(x), px(y)),
                        px(line_h),
                        TextAlign::Left,
                        None,
                        self.window,
                        self.cx,
                    );
                }
                count * line_h
            }
            Err(_) => {
                let fitted = self.truncate(text, size, bold, max_width);
                self.text(x, top, &fitted, size, color, bold);
                line_h
            }
        }
    }
}

/// Computes the fade alpha of a toast with the given `age` in seconds:
/// fades in over 0.15 s and out over the last 0.4 s of [`super::TOAST_LIFETIME`].
pub fn toast_alpha(age: f64) -> f32 {
    if !age.is_finite() {
        return 0.0;
    }
    let fade_out = ((super::TOAST_LIFETIME - age) / 0.4).clamp(0.0, 1.0);
    let fade_in = (age / 0.15).clamp(0.0, 1.0);
    (fade_out * fade_in) as f32
}

/// Rounds a slider fraction into Ren's integer ranges.
pub fn slider_fraction(rect: UiRect, x: f32) -> f32 {
    if rect.w <= 0.0 {
        return 0.0;
    }
    ((x - rect.x) / rect.w).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-4, "expected {b}, got {a}");
    }

    #[test]
    fn rect_geometry_and_containment() {
        let rect = UiRect::from_min_size(10.0, 20.0, 100.0, 40.0);
        assert_eq!(rect.right(), 110.0);
        assert_eq!(rect.bottom(), 60.0);
        assert_eq!(rect.center_x(), 60.0);
        assert_eq!(rect.center_y(), 40.0);
        assert!(rect.contains(10.0, 20.0));
        assert!(rect.contains(109.9, 59.9));
        assert!(!rect.contains(110.0, 59.9));
        assert!(!rect.contains(9.9, 20.0));
    }

    #[test]
    fn rect_shrink_expand_and_center_roundtrip() {
        let rect = UiRect::from_center_size(50.0, 60.0, 20.0, 10.0);
        assert_eq!(rect.x, 40.0);
        assert_eq!(rect.y, 55.0);
        let inner = UiRect::new(50.0, 40.0, 100.0, 80.0).shrink(8.0);
        assert_eq!(inner, UiRect::new(58.0, 48.0, 84.0, 64.0));
        assert_eq!(inner.expand(8.0), UiRect::new(50.0, 40.0, 100.0, 80.0));
        let thin = UiRect::new(0.0, 0.0, 5.0, 5.0).shrink(10.0);
        assert_eq!((thin.w, thin.h), (0.0, 0.0));
    }

    #[test]
    fn rect_min_max_and_union() {
        let rect = UiRect::from_min_max(10.0, 20.0, 30.0, 40.0);
        assert_eq!(rect, UiRect::new(10.0, 20.0, 20.0, 20.0));
        let degenerate = UiRect::from_min_max(30.0, 40.0, 10.0, 20.0);
        assert_eq!((degenerate.w, degenerate.h), (0.0, 0.0));
        let a = UiRect::new(0.0, 0.0, 10.0, 10.0);
        let b = UiRect::new(20.0, 5.0, 5.0, 20.0);
        assert_eq!(a.union(b), UiRect::from_min_max(0.0, 0.0, 25.0, 25.0));
        assert_eq!(a.translate(3.0, -2.0), UiRect::new(3.0, -2.0, 10.0, 10.0));
    }

    #[test]
    fn toast_fade_window() {
        close(toast_alpha(-1.0), 0.0);
        close(toast_alpha(0.0), 0.0);
        close(toast_alpha(0.075), 0.5);
        close(toast_alpha(1.0), 1.0);
        close(toast_alpha(4.1), 1.0);
        let late = toast_alpha(4.3);
        assert!(late > 0.0 && late < 1.0);
        close(toast_alpha(super::super::TOAST_LIFETIME), 0.0);
        close(toast_alpha(10.0), 0.0);
        close(toast_alpha(f64::NAN), 0.0);
    }

    #[test]
    fn slider_fraction_clamps() {
        let rect = UiRect::new(10.0, 0.0, 100.0, 10.0);
        close(slider_fraction(rect, 10.0), 0.0);
        close(slider_fraction(rect, 60.0), 0.5);
        close(slider_fraction(rect, 110.0), 1.0);
        close(slider_fraction(rect, -50.0), 0.0);
        close(slider_fraction(rect, 500.0), 1.0);
        close(slider_fraction(UiRect::ZERO, 5.0), 0.0);
    }

    #[test]
    fn hit_state_prefers_topmost_region() {
        let mut hits = HitState::default();
        let mut base = HitRegion::new(UiRect::new(0.0, 0.0, 100.0, 100.0));
        base.click = Some(UiAction::Reload);
        let mut top = HitRegion::new(UiRect::new(20.0, 20.0, 30.0, 30.0));
        top.click = Some(UiAction::Back);
        hits.regions.push(base);
        hits.regions.push(top);
        assert_eq!(
            hits.hit_at((25.0, 25.0)).and_then(|r| r.click.clone()),
            Some(UiAction::Back)
        );
        assert_eq!(
            hits.hit_at((80.0, 80.0)).and_then(|r| r.click.clone()),
            Some(UiAction::Reload)
        );
        assert!(hits.hit_at((200.0, 200.0)).is_none());
    }

    #[test]
    fn control_rect_iteration_skips_missing() {
        let rects = WindowControlRects {
            minimize: Some(UiRect::new(1.0, 2.0, 3.0, 4.0)),
            maximize: None,
            close: Some(UiRect::new(5.0, 6.0, 7.0, 8.0)),
        };
        let areas: Vec<WindowControlAreaKind> = rects.all().map(|(_, a)| a).collect();
        assert_eq!(
            areas,
            vec![WindowControlAreaKind::Min, WindowControlAreaKind::Close]
        );
    }
}
