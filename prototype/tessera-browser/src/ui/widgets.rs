//! Custom-painted widgets and icon mapping for the Pure Black shell.
//!
//! Icons are Lucide icons delivered through the `egui-lucide` crate (ISC
//! licence; <https://lucide.dev>) and rasterised from inline SVG data through
//! `egui_extras`' SVG loader. One family, one stroke weight, monochrome only.
//! Icon colours come from discrete palette tokens (never a per-frame
//! interpolated colour) so the Lucide texture cache stays bounded.

use crate::theme::{self, alpha, mix, Palette};
use egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Margin, Pos2, Rect, Response, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};
use egui_lucide::{Lucide, LucideIcon};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Back,
    Forward,
    Reload,
    Sidebar,
    Plus,
    Close,
    Search,
    Shield,
    Sliders,
    Grid,
    Bookmark,
    History,
    Download,
    Bolt,
    Palette,
    Cpu,
    Info,
    ChevronRight,
    Globe,
    Lock,
    Unlock,
    AlertTriangle,
    Mic,
    Video,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
}

pub fn ellipsize(painter: &egui::Painter, text: &str, font: FontId, max_width: f32) -> String {
    if max_width <= 0.0 {
        return String::new();
    }
    let full = painter.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE);
    if full.size().x <= max_width {
        return text.to_owned();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let mut candidate = out.clone();
        candidate.push(ch);
        candidate.push('…');
        let width = painter
            .layout_no_wrap(candidate, font.clone(), Color32::WHITE)
            .size()
            .x;
        if width > max_width {
            break;
        }
        out.push(ch);
    }
    let trimmed = out.trim_end();
    if trimmed.is_empty() {
        String::new()
    } else {
        format!("{trimmed}…")
    }
}

/// Lays out wrapped text and allocates exactly its height.
pub fn paragraph(ui: &mut Ui, text: &str, font: FontId, color: Color32, width: f32) -> Response {
    let width = width.max(1.0);
    let galley = ui.painter().layout(text.to_owned(), font, color, width);
    let size = galley.size();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, size.y), Sense::hover());
    ui.painter().galley(rect.min, galley, color);
    response
}

/// Like [`paragraph`], but wraps at `width` and centers each line.
pub fn paragraph_centered(
    ui: &mut Ui,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
) -> Response {
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color, width.max(1.0));
    job.halign = egui::Align::Center;
    let galley = ui.painter().layout_job(job);
    let size = galley.size();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, size.y), Sense::hover());
    let pos = Pos2::new(rect.center().x, rect.top() - galley.rect.min.y);
    ui.painter().galley(pos, galley, color);
    response
}

/// Monochrome brand mark: a 2x2 mosaic of neutral tiles, brightest top-left.
pub fn brand_glyph(
    painter: &egui::Painter,
    top_left: Pos2,
    size: f32,
    strong: Color32,
    medium: Color32,
    soft: Color32,
    edge: Color32,
) {
    let gap = (size * 0.14).max(1.5);
    let tile = ((size - gap) / 2.0).max(1.0);
    let radius = CornerRadius::same((size * 0.16).round().clamp(1.0, 8.0) as u8);
    let positions = [
        (0.0, 0.0, strong),
        (tile + gap, 0.0, medium),
        (0.0, tile + gap, soft),
        (tile + gap, tile + gap, edge),
    ];
    for (dx, dy, color) in positions {
        let rect = Rect::from_min_size(top_left + Vec2::new(dx, dy), Vec2::splat(tile));
        painter.rect_filled(rect, radius, color);
    }
}

/// Semantic icon name to Lucide glyph.
pub fn lucide(icon: Icon) -> Lucide {
    match icon {
        Icon::Back => Lucide::ArrowLeft,
        Icon::Forward => Lucide::ArrowRight,
        Icon::Reload => Lucide::RotateCw,
        Icon::Sidebar => Lucide::PanelLeft,
        Icon::Plus => Lucide::Plus,
        Icon::Close => Lucide::X,
        Icon::Search => Lucide::Search,
        Icon::Shield => Lucide::ShieldCheck,
        Icon::Sliders => Lucide::SlidersHorizontal,
        Icon::Grid => Lucide::LayoutGrid,
        Icon::Bookmark => Lucide::Bookmark,
        Icon::History => Lucide::Clock,
        Icon::Download => Lucide::Download,
        Icon::Bolt => Lucide::Zap,
        Icon::Palette => Lucide::Palette,
        Icon::Cpu => Lucide::Cpu,
        Icon::Info => Lucide::Info,
        Icon::ChevronRight => Lucide::ChevronRight,
        Icon::Globe => Lucide::Globe,
        Icon::Lock => Lucide::Lock,
        Icon::Unlock => Lucide::LockOpen,
        Icon::AlertTriangle => Lucide::TriangleAlert,
        Icon::Mic => Lucide::Mic,
        Icon::Video => Lucide::Video,
    }
}

/// Paints a Lucide glyph centered at `center` in a `size`-point square.
///
/// `stroke_px` is the stroke weight in screen pixels; Lucide expresses stroke
/// width in 24-unit viewBox terms, so it is converted for the requested size.
/// `color` must be a discrete palette token so the SVG texture cache stays
/// bounded (never pass a per-frame interpolated colour).
pub fn paint_lucide(
    ui: &Ui,
    icon: Lucide,
    center: Pos2,
    size: f32,
    color: Color32,
    stroke_px: f32,
) {
    let size = size.max(4.0);
    let stroke_units = (stroke_px * 24.0 / size).clamp(0.5, 5.0);
    let image = LucideIcon::new(icon)
        .size(size)
        .color(color)
        .stroke_width(stroke_units)
        .image();
    let rect = Rect::from_center_size(center, Vec2::splat(size));
    image.paint_at(ui, rect);
}

/// Paints a semantic icon with Lucide.
pub fn paint_icon(ui: &Ui, icon: Icon, center: Pos2, size: f32, color: Color32, stroke_px: f32) {
    paint_lucide(ui, lucide(icon), center, size, color, stroke_px);
}

/// F5: visible keyboard-focus ring (2px text_primary stroke just
/// outside `rect`). Instant — never animated, so reduce-motion safe.
/// Callers invoke only when `response.has_focus()`.
pub fn focus_ring(ui: &Ui, palette: &Palette, rect: Rect, radius: u8) {
    ui.painter().rect_stroke(
        rect.expand(1.5),
        CornerRadius::same(radius),
        Stroke::new(2.0, palette.text_primary),
        StrokeKind::Outside,
    );
}

/// Ghost icon button used across the title bar, toolbar and sidebar.
/// Interface icons share one size (18 px) and one stroke (1.6 px).
pub fn icon_button(
    ui: &mut Ui,
    palette: &Palette,
    rect: Rect,
    icon: Icon,
    tooltip: &str,
    enabled: bool,
    active: bool,
) -> Response {
    // F5: id must not embed rect coords — layout changes (density,
    // zoom) would silently move focus/hover state to a new widget.
    let id = ui.scope_id().with(("icon_button", tooltip));
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    let hover_t = ui
        .ctx()
        .animate_bool(id.with("hover"), enabled && response.hovered());

    let inner = rect.shrink(2.0);
    if active {
        ui.painter()
            .rect_filled(inner, CornerRadius::same(7), palette.elevated);
    } else if hover_t > 0.01 {
        ui.painter().rect_filled(
            inner,
            CornerRadius::same(7),
            alpha(palette.hover, (hover_t * 255.0) as u8),
        );
    }

    let color = if !enabled {
        palette.text_disabled
    } else if active || response.hovered() {
        palette.text_primary
    } else {
        palette.text_secondary
    };
    paint_icon(ui, icon, rect.center(), 18.0, color, 1.6);
    if enabled && response.has_focus() {
        focus_ring(ui, palette, inner, 7);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, tooltip));
    let response = response.on_hover_text(tooltip);
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Paints a text button. Returns its clickable response.
pub fn button(
    ui: &mut Ui,
    palette: &Palette,
    label: &str,
    icon: Option<Icon>,
    kind: ButtonKind,
) -> Response {
    let font = theme::medium(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), palette.text_primary);
    let icon_space = if icon.is_some() { 23.0 } else { 0.0 };
    let width = galley.size().x + 30.0 + icon_space;
    let height = 34.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let id = response.id;
    let hover_t = ui.ctx().animate_bool(id.with("hover"), response.hovered());

    let (base_fill, hover_fill, stroke, base_text, hover_text) = match kind {
        ButtonKind::Primary => (
            palette.text_primary,
            Color32::WHITE,
            Color32::TRANSPARENT,
            palette.bg,
            palette.bg,
        ),
        ButtonKind::Secondary => (
            palette.surface,
            palette.hover,
            palette.border,
            palette.text_primary,
            palette.text_primary,
        ),
        ButtonKind::Ghost => (
            Color32::TRANSPARENT,
            palette.hover,
            Color32::TRANSPARENT,
            palette.text_secondary,
            palette.text_primary,
        ),
    };

    let fill = mix(base_fill, hover_fill, hover_t);
    let text_color = mix(base_text, hover_text, hover_t);
    if fill.a() > 0 {
        ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
    }
    if stroke.a() > 0 {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(1.0, stroke),
            StrokeKind::Inside,
        );
    }

    let content_w = galley.size().x + icon_space;
    let start_x = rect.center().x - content_w / 2.0;
    if let Some(icon) = icon {
        let icon_color = match kind {
            ButtonKind::Primary => palette.bg,
            _ => {
                if response.hovered() {
                    palette.text_primary
                } else {
                    palette.text_secondary
                }
            }
        };
        paint_icon(
            ui,
            icon,
            Pos2::new(start_x + 8.0, rect.center().y),
            18.0,
            icon_color,
            1.6,
        );
    }
    ui.painter().text(
        Pos2::new(start_x + icon_space, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        text_color,
    );
    if response.has_focus() {
        focus_ring(ui, palette, rect, 8);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));

    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Animated On/Off switch. `label` names the control for AT.
/// Returns the clickable response.
pub fn toggle(
    ui: &mut Ui,
    palette: &Palette,
    value: &mut bool,
    enabled: bool,
    label: &str,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(38.0, 22.0), sense);
    let id = response.id;
    if enabled && response.clicked() {
        *value = !*value;
    }
    let knob_t = ui.ctx().animate_bool(id.with("toggle"), *value);
    let dim = if enabled { 1.0 } else { 0.45 };
    let off_track = palette.elevated;
    let track = mix(off_track, palette.text_primary, knob_t);
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(11),
        alpha(track, (255.0 * dim) as u8),
    );
    let off_edge = mix(palette.border, palette.border_strong, 0.0);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(11),
        Stroke::new(1.0, alpha(off_edge, (255.0 * dim) as u8)),
        StrokeKind::Inside,
    );
    let knob_x = rect.left() + 11.0 + knob_t * 16.0;
    let knob_color = mix(palette.text_secondary, palette.bg, knob_t);
    ui.painter().circle_filled(
        Pos2::new(knob_x, rect.center().y),
        7.5,
        alpha(knob_color, (255.0 * dim) as u8),
    );
    if enabled && response.has_focus() {
        focus_ring(ui, palette, rect, 11);
    }
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, *value, label));

    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Segmented control. Returns true when the selection changed.
pub fn segmented<T: PartialEq + Copy>(
    ui: &mut Ui,
    palette: &Palette,
    options: &[(T, &str)],
    selected: &mut T,
    enabled: bool,
) -> bool {
    let font = theme::medium(12.0);
    let text_widths: Vec<f32> = options
        .iter()
        .map(|(_, label)| {
            ui.painter()
                .layout_no_wrap((*label).to_owned(), font.clone(), palette.text_primary)
                .size()
                .x
        })
        .collect();
    let seg_widths: Vec<f32> = text_widths.iter().map(|w| (w + 26.0).max(58.0)).collect();
    let total: f32 =
        seg_widths.iter().sum::<f32>() + 6.0 + (options.len().saturating_sub(1)) as f32 * 2.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(total, 30.0), Sense::hover());

    ui.painter()
        .rect_filled(rect, CornerRadius::same(8), palette.surface);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, palette.border),
        StrokeKind::Inside,
    );

    let mut changed = false;
    let mut x = rect.left() + 3.0;
    for ((option, label), width) in options.iter().zip(seg_widths.iter()) {
        let seg_rect = Rect::from_min_size(
            Pos2::new(x, rect.top() + 3.0),
            Vec2::new(*width, rect.height() - 6.0),
        );
        let id = ui
            .scope_id()
            .with(("segmented", rect.min.x as i32, rect.min.y as i32, label));
        let response = ui.interact(
            seg_rect,
            id,
            if enabled {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        let is_selected = *option == *selected;
        let hover_t = ui
            .ctx()
            .animate_bool(id.with("hover"), enabled && response.hovered());
        if enabled && response.clicked() && !is_selected {
            *selected = *option;
            changed = true;
        }
        if is_selected {
            ui.painter()
                .rect_filled(seg_rect, CornerRadius::same(6), palette.elevated);
            ui.painter().rect_stroke(
                seg_rect,
                CornerRadius::same(6),
                Stroke::new(1.0, palette.border_strong),
                StrokeKind::Inside,
            );
        } else if hover_t > 0.01 {
            ui.painter().rect_filled(
                seg_rect,
                CornerRadius::same(6),
                alpha(palette.hover, (hover_t * 255.0) as u8),
            );
        }
        let text_color = if !enabled {
            palette.text_disabled
        } else if is_selected {
            palette.text_primary
        } else {
            mix(palette.text_secondary, palette.text_primary, hover_t)
        };
        let galley = ui
            .painter()
            .layout_no_wrap((*label).to_owned(), font.clone(), text_color);
        ui.painter().galley(
            Pos2::new(
                seg_rect.center().x - galley.size().x / 2.0,
                seg_rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            text_color,
        );
        if enabled && response.has_focus() {
            focus_ring(ui, palette, seg_rect, 6);
        }
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::RadioButton, enabled, is_selected, label)
        });
        if enabled && response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        x += *width + 2.0;
    }
    changed
}

/// Flat rounded surface used for settings groups and explanatory panels.
pub fn group<R>(ui: &mut Ui, palette: &Palette, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let frame = egui::Frame::NONE
        .fill(palette.surface)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(16, 14));
    frame
        .show(ui, |ui| {
            let width = ui.available_width();
            ui.set_width(width);
            add_contents(ui)
        })
        .inner
}

/// Quiet sentence-case label used for sidebar groups.
pub fn section_label(ui: &mut Ui, palette: &Palette, text: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.0), Sense::hover());
    ui.painter().text(
        Pos2::new(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        text,
        theme::medium(11.0),
        palette.text_disabled,
    );
}

/// Width of a text button, used to center button rows.
pub fn button_width(painter: &egui::Painter, label: &str, icon: Option<Icon>) -> f32 {
    let galley = painter.layout_no_wrap(label.to_owned(), theme::medium(12.5), Color32::WHITE);
    galley.size().x + 30.0 + if icon.is_some() { 23.0 } else { 0.0 }
}
