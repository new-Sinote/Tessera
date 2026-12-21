//! Phase 6C: letterboxing viewport helper (pure geometry).
//!
//! Tor/Mullvad-style opt-in viewport snapping into uniform buckets
//! reduces fingerprintable window-size entropy. This module is
//! math only — no settings field, no engine wiring yet (wiring is
//! a later opt-in slice; default OFF, Privacy-First preset only
//! per the master prompt).

/// Returns `(offset_x, offset_y, inner_w, inner_h)` in physical
/// pixels: the largest step-aligned rect fitting inside
/// `(avail_w, avail_h)`, centered. Steps clamp to at least 1;
/// an axis smaller than its step keeps its full size (offset 0).
pub fn letterbox_rect(
    avail_w: u32,
    avail_h: u32,
    step_w: u32,
    step_h: u32,
) -> (u32, u32, u32, u32) {
    let step_w = step_w.max(1);
    let step_h = step_h.max(1);
    let inner_w = if avail_w >= step_w {
        (avail_w / step_w) * step_w
    } else {
        avail_w
    };
    let inner_h = if avail_h >= step_h {
        (avail_h / step_h) * step_h
    } else {
        avail_h
    };
    let ox = avail_w.saturating_sub(inner_w) / 2;
    let oy = avail_h.saturating_sub(inner_h) / 2;
    (ox, oy, inner_w, inner_h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snaps_down_to_step_multiple_and_centers() {
        // 1920 = 9*200 + 120 -> inner 1800, offset 60.
        assert_eq!(letterbox_rect(1920, 1080, 200, 200), (60, 40, 1800, 1000));
        // Exact multiples: no change.
        assert_eq!(letterbox_rect(1600, 900, 200, 300), (0, 0, 1600, 900));
        // Asymmetric steps: 768 -> 600 inner, offset (768-600)/2 = 84.
        assert_eq!(letterbox_rect(1024, 768, 256, 200), (0, 84, 1024, 600));
    }

    #[test]
    fn tiny_and_zero_edges_never_panic_or_invert() {
        assert_eq!(letterbox_rect(0, 0, 200, 200), (0, 0, 0, 0));
        assert_eq!(letterbox_rect(50, 50, 200, 200), (0, 0, 50, 50));
        // Step 0 clamps to 1 (identity).
        assert_eq!(letterbox_rect(123, 45, 0, 0), (0, 0, 123, 45));
        // 1px remainder centers to offset 0 (integer division).
        assert_eq!(letterbox_rect(201, 201, 200, 200), (0, 0, 200, 200));
    }

    #[test]
    fn inner_never_exceeds_available_and_stays_aligned() {
        for (aw, ah, sw, sh) in [
            (2560, 1440, 200, 200),
            (1366, 768, 100, 100),
            (800, 600, 1, 1),
            (u32::MAX, 10, 200, 200),
        ] {
            let (ox, oy, iw, ih) = letterbox_rect(aw, ah, sw, sh);
            assert!(iw <= aw && ih <= ah, "inner fits {aw}x{ah}");
            assert!(
                u64::from(ox) * 2 + u64::from(iw) <= u64::from(aw) + 1,
                "centered within 1px"
            );
            assert!(u64::from(oy) * 2 + u64::from(ih) <= u64::from(ah) + 1);
            if sw > 1 && aw >= sw {
                assert_eq!(iw % sw, 0, "width step-aligned");
            }
            if sh > 1 && ah >= sh {
                assert_eq!(ih % sh, 0, "height step-aligned");
            }
        }
    }
}
