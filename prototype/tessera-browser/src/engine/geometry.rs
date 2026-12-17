//! Conversion between egui points, physical window pixels, and the active
//! Servo offscreen viewport.

/// Viewport of the active page in physical window pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewportGeometry {
    pub left_px: f64,
    pub top_px: f64,
    pub width_px: u32,
    pub height_px: u32,
    pub scale: f32,
}

impl ViewportGeometry {
    /// Build a physical-pixel viewport from an egui content rect in points.
    pub fn from_points(
        left_points: f32,
        top_points: f32,
        width_points: f32,
        height_points: f32,
        scale: f32,
    ) -> Option<Self> {
        if !(width_points > 0.0 && height_points > 0.0 && scale > 0.0) {
            return None;
        }
        let scale = f64::from(scale);
        let width_px = (f64::from(width_points) * scale).round().max(1.0) as u32;
        let height_px = (f64::from(height_points) * scale).round().max(1.0) as u32;
        Some(Self {
            left_px: f64::from(left_points) * scale,
            top_px: f64::from(top_points) * scale,
            width_px,
            height_px,
            scale: scale as f32,
        })
    }

    #[cfg(test)]
    pub fn size(&self) -> (u32, u32) {
        (self.width_px, self.height_px)
    }

    /// Convert a window cursor position in physical pixels into page-local
    /// physical pixels, or `None` when it is outside the page viewport.
    pub fn to_page_point(self, cursor_x_px: f64, cursor_y_px: f64) -> Option<(f32, f32)> {
        let x = cursor_x_px - self.left_px;
        let y = cursor_y_px - self.top_px;
        if (0.0..f64::from(self.width_px)).contains(&x)
            && (0.0..f64::from(self.height_px)).contains(&y)
        {
            Some((x as f32, y as f32))
        } else {
            None
        }
    }

    /// Clamp a window cursor position to the nearest page pixel. Used while a
    /// mouse button pressed on the page is still held, so drag and release
    /// events keep reaching the page even if the pointer leaves the viewport.
    pub fn to_page_point_clamped(self, cursor_x_px: f64, cursor_y_px: f64) -> (f32, f32) {
        let max_x = f64::from(self.width_px.saturating_sub(1));
        let max_y = f64::from(self.height_px.saturating_sub(1));
        let x = (cursor_x_px - self.left_px).clamp(0.0, max_x);
        let y = (cursor_y_px - self.top_px).clamp(0.0, max_y);
        (x as f32, y as f32)
    }
}

/// Rectangle passed to Servo's `render_to_parent` callback.
///
/// egui reports callback viewports with a bottom-left origin (`from_bottom_px`)
/// while GL expects that same bottom-left Y coordinate for the destination
/// rectangle. The top-left Y is intentionally not used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlitRect {
    pub x: i32,
    pub y_from_bottom: i32,
    pub width: i32,
    pub height: i32,
}

pub fn blit_rect(left_px: i32, from_bottom_px: i32, width_px: i32, height_px: i32) -> BlitRect {
    BlitRect {
        x: left_px,
        y_from_bottom: from_bottom_px,
        width: width_px,
        height: height_px,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewport_maps_points_to_physical_pixels() {
        let viewport = ViewportGeometry::from_points(0.0, 88.0, 1000.0, 600.0, 1.0).unwrap();
        assert_eq!(viewport.size(), (1000, 600));
        assert_eq!((viewport.left_px, viewport.top_px), (0.0, 88.0));
        assert_eq!(viewport.to_page_point(0.0, 88.0), Some((0.0, 0.0)));
        assert_eq!(viewport.to_page_point(10.0, 100.0), Some((10.0, 12.0)));
        assert_eq!(viewport.to_page_point(1000.0, 100.0), None);
        assert_eq!(viewport.to_page_point(999.9, 687.9), Some((999.9, 599.9)));
        assert_eq!(viewport.to_page_point(999.9, 688.0), None);
        assert_eq!(viewport.to_page_point(-0.1, 100.0), None);
    }

    #[test]
    fn viewport_at_150_percent_uses_physical_pixels() {
        let viewport = ViewportGeometry::from_points(0.0, 80.0, 1000.0, 600.0, 1.5).unwrap();
        assert_eq!(viewport.size(), (1500, 900));
        assert_eq!(viewport.top_px, 120.0);
        assert_eq!(viewport.scale, 1.5);
        assert_eq!(viewport.to_page_point(15.0, 150.0), Some((15.0, 30.0)));
        assert_eq!(viewport.to_page_point(1500.0, 500.0), None);
        assert_eq!(
            viewport.to_page_point(1499.0, 1019.0),
            Some((1499.0, 899.0))
        );
    }

    #[test]
    fn viewport_rounds_physical_size_and_rejects_empty_rects() {
        let rounded_down = ViewportGeometry::from_points(0.0, 0.0, 100.3, 50.3, 1.5).unwrap();
        assert_eq!(rounded_down.size(), (150, 75));

        let rounded_up = ViewportGeometry::from_points(0.0, 0.0, 100.4, 50.4, 1.5).unwrap();
        assert_eq!(rounded_up.size(), (151, 76));

        assert!(ViewportGeometry::from_points(0.0, 0.0, 0.0, 100.0, 1.0).is_none());
        assert!(ViewportGeometry::from_points(0.0, 0.0, 100.0, -1.0, 1.0).is_none());
        assert!(ViewportGeometry::from_points(0.0, 0.0, 100.0, 100.0, 0.0).is_none());
    }

    #[test]
    fn fractional_content_origin_is_subtracted_in_physical_pixels() {
        let viewport = ViewportGeometry::from_points(8.0, 64.5, 400.0, 300.0, 1.25).unwrap();
        assert_eq!(viewport.left_px, 10.0);
        assert_eq!(viewport.top_px, 80.625);
        assert_eq!(viewport.to_page_point(10.0, 80.625), Some((0.0, 0.0)));
        assert_eq!(viewport.to_page_point(110.0, 180.625), Some((100.0, 100.0)));
    }

    #[test]
    fn clamped_page_point_stays_inside_viewport() {
        let viewport = ViewportGeometry::from_points(0.0, 88.0, 100.0, 50.0, 1.0).unwrap();
        assert_eq!(viewport.to_page_point_clamped(10.0, 100.0), (10.0, 12.0));
        assert_eq!(viewport.to_page_point_clamped(-40.0, 0.0), (0.0, 0.0));
        assert_eq!(viewport.to_page_point_clamped(500.0, 500.0), (99.0, 49.0));
    }

    #[test]
    fn blit_rect_uses_bottom_origin_not_top() {
        // ViewportInPixels for a full 1000x700 window with a 112px callback at
        // the bottom: top_px is 588, from_bottom_px is 112.
        let rect = blit_rect(24, 112, 800, 96);
        assert_eq!(
            rect,
            BlitRect {
                x: 24,
                y_from_bottom: 112,
                width: 800,
                height: 96,
            }
        );
        assert_ne!(rect.y_from_bottom, 588);
    }
}
