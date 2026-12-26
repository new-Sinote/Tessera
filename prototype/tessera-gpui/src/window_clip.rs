//! Maximized-window work-area clamp.
//!
//! Windows maximizes a borderless window to the monitor work area inflated
//! by its frame thickness. Upstream `gpui_platform_windows 0.3.0`
//! (`events.rs` `handle_calc_client_size`) adds that frame thickness to the
//! client `top` only and never clamps the maximized window to the work area,
//! so the outer window rect extends past the work area on all sides (measured
//! live at 150% DPI: `(-11,-11)-(2571,1451)` on a `2560x1440` monitor). The
//! shell clears the bleed by clamping content to the safe work area.
//!
//! Windows also keeps `rcWork` at the full monitor bounds while the taskbar
//! is auto-hidden, and the revealed taskbar slides up over the bottom of a
//! maximized window (its sidebar footer and page-card bottom edge). Measured
//! live at 150% DPI: hidden taskbar `(0,1438)-(2560,1510)` physical, revealed
//! `(0,1368)-(2560,1440)` physical, both 48 logical pixels thick; the taskbar
//! covered the whole sidebar footer in a desktop capture. The shell cannot
//! patch the pinned platform crate, so it applies the minimal shell-side
//! clamp while maximized: inset the root content by any overflow past the
//! monitor's taskbar-safe work area. Windowed windows are never inset.

/// Screen rectangle in logical pixels (left/top inclusive, right/bottom
/// exclusive). Matches GPUI's window `bounds()` and the shell content box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipRect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl ClipRect {
    pub const fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub fn width(self) -> f32 {
        self.right - self.left
    }

    pub fn height(self) -> f32 {
        self.bottom - self.top
    }
}

/// Insets applied to the shell root while maximized so content and the
/// sidebar footer stay inside the taskbar-safe work area.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WorkAreaInsets {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl WorkAreaInsets {
    pub fn is_zero(self) -> bool {
        self.left == 0.0 && self.top == 0.0 && self.right == 0.0 && self.bottom == 0.0
    }
}

/// Convert a physical-pixel screen rect to the window's logical coordinate
/// space (`physical / scale_factor`).
pub fn physical_rect_to_logical(rect: Option<ClipRect>, scale_factor: f64) -> Option<ClipRect> {
    let rect = rect?;
    if !(scale_factor.is_finite() && scale_factor > 0.0) {
        return None;
    }
    let scale = scale_factor as f32;
    Some(ClipRect::new(
        rect.left / scale,
        rect.top / scale,
        rect.right / scale,
        rect.bottom / scale,
    ))
}

/// Trim a docked taskbar band from the monitor work area.
///
/// Windows keeps `rcWork` at the full monitor bounds while the taskbar is
/// auto-hidden, and `Shell_TrayWnd` still reports its full thickness just
/// off-screen (or over the bottom edge while revealed). Subtracting that band
/// on the docked edge keeps maximized bottom chrome clear of the taskbar when
/// it slides in. A taskbar that already lies outside `work_area` (visible
/// taskbar, so `rcWork` excludes it) or belongs to another monitor is ignored.
pub fn work_area_without_taskbar(work_area: ClipRect, taskbar: Option<ClipRect>) -> ClipRect {
    let Some(taskbar) = taskbar else {
        return work_area;
    };
    let taskbar_w = taskbar.width();
    let taskbar_h = taskbar.height();
    if !(taskbar_w > 0.0 && taskbar_h > 0.0) {
        return work_area;
    }
    let horizontal_overlap = taskbar.left < work_area.right && taskbar.right > work_area.left;
    let vertical_overlap = taskbar.top < work_area.bottom && taskbar.bottom > work_area.top;

    // The docked edge is the work-area edge nearest the taskbar's centre.
    // An auto-hidden taskbar sits mostly outside that edge but still overlaps
    // the work area by a sliver (or lies flush with it while revealed). A
    // visible taskbar is already excluded from `rcWork`, so the work area ends
    // flush with its inner edge and nothing overlaps.
    let center_x = (taskbar.left + taskbar.right) * 0.5;
    let center_y = (taskbar.top + taskbar.bottom) * 0.5;
    let dist_left = (center_x - work_area.left).abs();
    let dist_right = (work_area.right - center_x).abs();
    let dist_top = (center_y - work_area.top).abs();
    let dist_bottom = (work_area.bottom - center_y).abs();
    let nearest = [
        (dist_left, Edge::Left),
        (dist_right, Edge::Right),
        (dist_top, Edge::Top),
        (dist_bottom, Edge::Bottom),
    ]
    .into_iter()
    .min_by(|a, b| a.0.total_cmp(&b.0))
    .map(|(_, edge)| edge);
    match nearest {
        Some(Edge::Bottom)
            if horizontal_overlap
                && taskbar.top < work_area.bottom
                && taskbar.bottom >= work_area.bottom =>
        {
            let bottom = (work_area.bottom - taskbar_h).max(work_area.top);
            ClipRect::new(work_area.left, work_area.top, work_area.right, bottom)
        }
        Some(Edge::Top)
            if horizontal_overlap
                && taskbar.bottom > work_area.top
                && taskbar.top <= work_area.top =>
        {
            let top = (work_area.top + taskbar_h).min(work_area.bottom);
            ClipRect::new(work_area.left, top, work_area.right, work_area.bottom)
        }
        Some(Edge::Left)
            if vertical_overlap
                && taskbar.right > work_area.left
                && taskbar.left <= work_area.left =>
        {
            let left = (work_area.left + taskbar_w).min(work_area.right);
            ClipRect::new(left, work_area.top, work_area.right, work_area.bottom)
        }
        Some(Edge::Right)
            if vertical_overlap
                && taskbar.left < work_area.right
                && taskbar.right >= work_area.right =>
        {
            let right = (work_area.right - taskbar_w).max(work_area.left);
            ClipRect::new(work_area.left, work_area.top, right, work_area.bottom)
        }
        _ => work_area,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

/// Overflow of `content` beyond `work_area` on each edge, in whole logical
/// pixels (rounded up so containment is strict). Only maximized windows are
/// clamped; windowed windows keep their layout even when they straddle the
/// taskbar or screen edges.
pub fn work_area_insets(
    is_maximized: bool,
    content: ClipRect,
    work_area: ClipRect,
) -> WorkAreaInsets {
    if !is_maximized {
        return WorkAreaInsets::default();
    }
    WorkAreaInsets {
        left: (work_area.left - content.left).max(0.0).ceil(),
        top: (work_area.top - content.top).max(0.0).ceil(),
        right: (content.right - work_area.right).max(0.0).ceil(),
        bottom: (content.bottom - work_area.bottom).max(0.0).ceil(),
    }
}

/// Compute logical-pixel insets from physical-pixel window, work-area and
/// taskbar rectangles. Scaling happens after trimming so mixed-DPI states
/// (per-window DPI override on a differently-scaled monitor) stay exact.
pub fn maximized_insets_from_physical(
    content: ClipRect,
    work_area: ClipRect,
    taskbar: Option<ClipRect>,
    scale_factor: f64,
) -> WorkAreaInsets {
    if !(scale_factor.is_finite() && scale_factor > 0.0) {
        return WorkAreaInsets::default();
    }
    let safe = work_area_without_taskbar(work_area, taskbar);
    let Some(content_logical) = physical_rect_to_logical(Some(content), scale_factor) else {
        return WorkAreaInsets::default();
    };
    let Some(safe_logical) = physical_rect_to_logical(Some(safe), scale_factor) else {
        return WorkAreaInsets::default();
    };
    work_area_insets(true, content_logical, safe_logical)
}

/// Logical insets that keep a maximized window's content clear of the
/// monitor work area and any docked taskbar. Returns zero for a null handle
/// or invalid scale factor.
pub fn maximized_insets_for_hwnd(hwnd: isize, scale_factor: f64) -> WorkAreaInsets {
    if hwnd == 0 || !(scale_factor.is_finite() && scale_factor > 0.0) {
        return WorkAreaInsets::default();
    }
    let Some(metrics) = physical_window_metrics(hwnd) else {
        return WorkAreaInsets::default();
    };
    maximized_insets_from_physical(
        metrics.content,
        metrics.work_area,
        metrics.taskbar,
        scale_factor,
    )
}

/// Physical-pixel metrics read from Win32 for one top-level window.
struct PhysicalMetrics {
    content: ClipRect,
    work_area: ClipRect,
    taskbar: Option<ClipRect>,
}

fn rect_to_clip(rect: windows_sys::Win32::Foundation::RECT) -> ClipRect {
    ClipRect::new(
        rect.left as f32,
        rect.top as f32,
        rect.right as f32,
        rect.bottom as f32,
    )
}

/// Read the client rect (in screen coordinates) and nearest monitor work
/// area for `hwnd`, both in real physical pixels.
#[allow(unsafe_code)] // Approved read-only Win32 queries; SAFETY comment on the block below.
fn physical_window_metrics(hwnd: isize) -> Option<PhysicalMetrics> {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        ClientToScreen, GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;

    let handle = hwnd as windows_sys::Win32::Foundation::HWND;
    if handle.is_null() {
        return None;
    }
    let mut client = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let mut origin = POINT { x: 0, y: 0 };
    let mut monitor_info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        rcMonitor: RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
        rcWork: RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
        dwFlags: 0,
    };
    // SAFETY: `GetClientRect` writes the out `RECT` for our live top-level
    // HWND; `ClientToScreen` converts the initialized client origin in place;
    // `MonitorFromWindow` reads no pointers and returns a monitor handle;
    // `GetMonitorInfoW` writes the out `MONITORINFO` whose `cbSize` is set.
    // All pointers are valid stack locals for the duration of each call.
    unsafe {
        if GetClientRect(handle, &mut client) == 0 {
            return None;
        }
        if ClientToScreen(handle, &mut origin) == 0 {
            return None;
        }
        let monitor = MonitorFromWindow(handle, MONITOR_DEFAULTTONEAREST);
        if monitor.is_null() {
            return None;
        }
        if GetMonitorInfoW(monitor, &mut monitor_info) == 0 {
            return None;
        }
    }
    let client_w = (client.right - client.left).max(0);
    let client_h = (client.bottom - client.top).max(0);
    let content = ClipRect::new(
        origin.x as f32,
        origin.y as f32,
        (origin.x + client_w) as f32,
        (origin.y + client_h) as f32,
    );
    Some(PhysicalMetrics {
        content,
        work_area: rect_to_clip(monitor_info.rcWork),
        taskbar: taskbar_physical_rect(),
    })
}

/// The content rectangle after applying the clamp insets.
pub fn clamped_content(content: ClipRect, insets: WorkAreaInsets) -> ClipRect {
    ClipRect::new(
        content.left + insets.left,
        content.top + insets.top,
        content.right - insets.right,
        content.bottom - insets.bottom,
    )
}

/// The sidebar footer occupies the bottom `footer_height` logical pixels of
/// the shell content at the left edge.
pub fn sidebar_footer_rect(content: ClipRect, sidebar_width: f32, footer_height: f32) -> ClipRect {
    ClipRect::new(
        content.left,
        content.bottom - footer_height,
        content.left + sidebar_width,
        content.bottom,
    )
}

/// Physical-pixel rectangle of the Windows shell taskbar, if present.
#[allow(unsafe_code)] // Approved read-only Win32 queries; SAFETY comment on the block below.
pub fn taskbar_physical_rect() -> Option<ClipRect> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowRect};

    // "Shell_TrayWnd" as a NUL-terminated UTF-16 class name.
    const SHELL_TRAY_WND: [u16; 14] = [
        b'S' as u16,
        b'h' as u16,
        b'e' as u16,
        b'l' as u16,
        b'l' as u16,
        b'_' as u16,
        b'T' as u16,
        b'r' as u16,
        b'a' as u16,
        b'y' as u16,
        b'W' as u16,
        b'n' as u16,
        b'd' as u16,
        0,
    ];
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: `SHELL_TRAY_WND` is a static NUL-terminated UTF-16 string and a
    // null window-title pointer is allowed; `GetWindowRect` only writes our
    // stack `RECT` when the returned handle is non-null and the call succeeds
    // (checked before reading the rect). Both calls read no other memory.
    unsafe {
        let hwnd = FindWindowW(SHELL_TRAY_WND.as_ptr(), std::ptr::null());
        if hwnd.is_null() {
            return None;
        }
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return None;
        }
    }
    Some(rect_to_clip(rect))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{FOOTER_HEIGHT, FOOTER_PAD_BOTTOM, SIDEBAR_WIDTH};

    const EPS: f32 = 0.01;

    /// 2560x1440 monitor at 150% DPI (window DPI 144, scale 1.5), logical px.
    fn work_area_150() -> ClipRect {
        physical_rect_to_logical(Some(ClipRect::new(0.0, 0.0, 2560.0, 1440.0)), 1.5)
            .expect("valid scale")
    }

    /// Live maximized client rect (0,0)-(2560,1440) physical at 150%.
    fn maximized_client_150() -> ClipRect {
        work_area_150()
    }

    /// Taskbar revealed over an auto-hidden full-screen work area:
    /// (0,1368)-(2560,1440) physical (48 logical px thick at 150%).
    fn taskbar_revealed_150() -> ClipRect {
        physical_rect_to_logical(Some(ClipRect::new(0.0, 1368.0, 2560.0, 1440.0)), 1.5)
            .expect("valid scale")
    }

    /// Hidden taskbar still reporting full thickness just off-screen:
    /// (0,1438)-(2560,1510) physical at 150%.
    fn taskbar_hidden_150() -> ClipRect {
        physical_rect_to_logical(Some(ClipRect::new(0.0, 1438.0, 2560.0, 1510.0)), 1.5)
            .expect("valid scale")
    }

    #[test]
    fn maximized_content_and_footer_stay_above_the_taskbar() {
        let work = work_area_150();
        let taskbar = taskbar_revealed_150();
        let hidden = taskbar_hidden_150();
        let safe = work_area_without_taskbar(work, Some(taskbar));
        let safe_from_hidden = work_area_without_taskbar(work, Some(hidden));
        assert!(
            (safe.bottom - 912.0).abs() <= EPS,
            "revealed taskbar band must be trimmed from the safe work area: {safe:?}"
        );
        assert!(
            (safe_from_hidden.bottom - 912.0).abs() <= EPS,
            "hidden taskbar band must trim to the same safe edge: {safe_from_hidden:?}"
        );

        let content = maximized_client_150();
        let insets = work_area_insets(true, content, safe);
        assert!(
            (insets.bottom - 48.0).abs() <= EPS,
            "maximized bottom inset must clear the 48 logical px taskbar: {insets:?}"
        );

        let clamped = clamped_content(content, insets);
        assert!(clamped.left >= work.left - EPS);
        assert!(clamped.top >= work.top - EPS);
        assert!(clamped.right <= work.right + EPS);
        assert!(clamped.bottom <= safe.bottom + EPS);
        assert!(clamped.bottom <= taskbar.top + EPS, "content above taskbar");

        let footer = sidebar_footer_rect(clamped, SIDEBAR_WIDTH, FOOTER_HEIGHT);
        assert!(
            footer.bottom <= safe.bottom + EPS,
            "footer inside work area"
        );
        assert!(
            footer.bottom <= taskbar.top + EPS,
            "footer must sit above the revealed taskbar: footer={footer:?} taskbar={taskbar:?}"
        );
        let buttons_bottom = footer.bottom - FOOTER_PAD_BOTTOM;
        assert!(
            buttons_bottom <= taskbar.top + EPS,
            "footer buttons (gear/dots/downloads) must stay clickable above taskbar"
        );
    }

    #[test]
    fn maximized_client_bleeding_past_work_area_is_clamped() {
        let work = work_area_150();
        let bleed =
            physical_rect_to_logical(Some(ClipRect::new(-11.0, -11.0, 2571.0, 1451.0)), 1.5)
                .expect("valid scale");
        let insets = work_area_insets(true, bleed, work);
        assert!((insets.left - 8.0).abs() <= EPS, "{insets:?}");
        assert!((insets.top - 8.0).abs() <= EPS, "{insets:?}");
        assert!((insets.right - 8.0).abs() <= EPS, "{insets:?}");
        assert!((insets.bottom - 8.0).abs() <= EPS, "{insets:?}");

        let clamped = clamped_content(bleed, insets);
        assert!(clamped.left >= work.left - EPS);
        assert!(clamped.top >= work.top - EPS);
        assert!(clamped.right <= work.right + EPS);
        assert!(clamped.bottom <= work.bottom + EPS);
    }

    #[test]
    fn windowed_window_is_never_inset() {
        let work = work_area_150();
        let taskbar = taskbar_revealed_150();
        let safe = work_area_without_taskbar(work, Some(taskbar));
        // Windowed window straddling the taskbar edge / partially off-screen.
        let content = ClipRect::new(-40.0, 200.0, 1200.0, 1000.0);
        let insets = work_area_insets(false, content, safe);
        assert!(insets.is_zero(), "windowed insets must be zero: {insets:?}");
        assert_eq!(clamped_content(content, insets), content);
    }

    #[test]
    fn visible_taskbar_outside_work_area_is_not_trimmed_twice() {
        // Taskbar visible: work area already ends above the taskbar.
        let work = physical_rect_to_logical(Some(ClipRect::new(0.0, 0.0, 2560.0, 1368.0)), 1.5)
            .expect("valid scale");
        let taskbar = taskbar_revealed_150();
        let safe = work_area_without_taskbar(work, Some(taskbar));
        assert_eq!(safe, work, "already-excluded taskbar must not shrink twice");
        assert!(work_area_insets(true, work, safe).is_zero());
    }

    #[test]
    fn taskbar_on_another_monitor_is_ignored() {
        let work = ClipRect::new(1920.0, 0.0, 3840.0, 1080.0);
        let taskbar = ClipRect::new(0.0, 1032.0, 1920.0, 1080.0);
        assert_eq!(work_area_without_taskbar(work, Some(taskbar)), work);
    }

    #[test]
    fn taskbar_on_top_left_right_edges_is_trimmed_symmetrically() {
        let full = ClipRect::new(0.0, 0.0, 960.0, 1706.667);
        let top = ClipRect::new(0.0, 0.0, 960.0, 48.0);
        assert!(
            (work_area_without_taskbar(full, Some(top)).top - 48.0).abs() <= EPS,
            "top-docked taskbar"
        );
        let left = ClipRect::new(0.0, 0.0, 48.0, 1706.667);
        assert!(
            (work_area_without_taskbar(full, Some(left)).left - 48.0).abs() <= EPS,
            "left-docked taskbar"
        );
        let right = ClipRect::new(912.0, 0.0, 960.0, 1706.667);
        assert!(
            (work_area_without_taskbar(full, Some(right)).right - 912.0).abs() <= EPS,
            "right-docked taskbar"
        );
    }

    #[test]
    fn maximized_without_taskbar_clamps_to_work_area() {
        let work = ClipRect::new(0.0, 0.0, 1706.667, 960.0);
        let content = ClipRect::new(-7.333, -7.333, 1714.0, 968.0);
        let insets = work_area_insets(true, content, work);
        let clamped = clamped_content(content, insets);
        assert!(clamped.left >= work.left - EPS);
        assert!(clamped.top >= work.top - EPS);
        assert!(clamped.right <= work.right + EPS);
        assert!(clamped.bottom <= work.bottom + EPS);
    }

    #[test]
    fn physical_metrics_convert_to_logical_insets_at_150_percent() {
        let content = ClipRect::new(0.0, 0.0, 2560.0, 1440.0);
        let work = ClipRect::new(0.0, 0.0, 2560.0, 1440.0);
        let taskbar = Some(ClipRect::new(0.0, 1368.0, 2560.0, 1440.0));
        let insets = maximized_insets_from_physical(content, work, taskbar, 1.5);
        assert!(!insets.is_zero());
        assert!((insets.bottom - 48.0).abs() <= EPS, "{insets:?}");
        assert!(
            (insets.left.abs() + insets.top.abs() + insets.right.abs()) <= EPS,
            "only the taskbar edge is inset: {insets:?}"
        );

        let bleed = ClipRect::new(-11.0, -11.0, 2571.0, 1451.0);
        let insets = maximized_insets_from_physical(bleed, work, None, 1.5);
        assert!((insets.left - 8.0).abs() <= EPS, "{insets:?}");
        assert!((insets.top - 8.0).abs() <= EPS, "{insets:?}");
        assert!((insets.right - 8.0).abs() <= EPS, "{insets:?}");
        assert!((insets.bottom - 8.0).abs() <= EPS, "{insets:?}");
    }

    #[test]
    fn invalid_scale_and_null_hwnd_return_no_insets() {
        let full = ClipRect::new(0.0, 0.0, 100.0, 100.0);
        assert!(maximized_insets_from_physical(full, full, None, 0.0).is_zero());
        assert!(maximized_insets_from_physical(full, full, None, f64::NAN).is_zero());
        assert!(maximized_insets_for_hwnd(0, 1.5).is_zero());
    }
}
