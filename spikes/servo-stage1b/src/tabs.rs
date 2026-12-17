//! Pure tab index transitions, kept separate from Servo handles so they can be
//! unit-tested.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseOutcome {
    /// The tab at this index is active after the close.
    Active(usize),
    /// No tabs remain; the caller creates a fresh new-tab page.
    Empty,
}

/// Compute which tab becomes active after removing `closing` from `len` tabs
/// while `active` is selected.
pub fn close_outcome(active: usize, closing: usize, len: usize) -> CloseOutcome {
    if len == 0 || active >= len || closing >= len {
        return CloseOutcome::Empty;
    }
    if len == 1 {
        return CloseOutcome::Empty;
    }
    let remaining = len - 1;
    let new_active = if closing < active {
        active - 1
    } else if closing > active {
        active
    } else {
        closing.min(remaining - 1)
    };
    CloseOutcome::Active(new_active)
}

/// Shorten a page title for a tab label without splitting UTF-8 characters.
pub fn truncated_label(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_owned();
    }
    let keep = max_chars.saturating_sub(1);
    let mut label: String = text.chars().take(keep).collect();
    label.push('…');
    label
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_inactive_tab_before_active_shifts_active_left() {
        assert_eq!(close_outcome(2, 0, 3), CloseOutcome::Active(1));
    }

    #[test]
    fn closing_inactive_tab_after_active_keeps_active() {
        assert_eq!(close_outcome(0, 2, 3), CloseOutcome::Active(0));
    }

    #[test]
    fn closing_active_middle_tab_selects_tab_at_same_index() {
        assert_eq!(close_outcome(1, 1, 3), CloseOutcome::Active(1));
    }

    #[test]
    fn closing_active_last_tab_selects_previous_tab() {
        assert_eq!(close_outcome(2, 2, 3), CloseOutcome::Active(1));
    }

    #[test]
    fn closing_active_first_tab_selects_new_first_tab() {
        assert_eq!(close_outcome(0, 0, 2), CloseOutcome::Active(0));
    }

    #[test]
    fn closing_the_only_tab_requests_a_fresh_tab() {
        assert_eq!(close_outcome(0, 0, 1), CloseOutcome::Empty);
    }

    #[test]
    fn tab_labels_truncate_on_character_boundaries() {
        assert_eq!(truncated_label("short", 10), "short");
        assert_eq!(truncated_label("abcdef", 4), "abc…");
        assert_eq!(truncated_label("日本語ページ", 3), "日本…");
    }
}
