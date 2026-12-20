//! Explicit keyboard/IME ownership between the egui chrome (`Chrome`) and the
//! active CEF page (`Page`).
//!
//! A page only receives keyboard and IME input when all three conditions hold:
//! the window has OS focus, the user's last deliberate owner is `Page`, and no
//! egui widget currently owns keyboard focus.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusOwner {
    Chrome,
    Page,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FocusState {
    owner: FocusOwner,
    window_focused: bool,
    egui_focus: bool,
}

impl FocusState {
    pub const fn new() -> Self {
        Self {
            owner: FocusOwner::Chrome,
            window_focused: false,
            egui_focus: false,
        }
    }

    #[cfg(test)]
    pub const fn owner(&self) -> FocusOwner {
        self.owner
    }

    pub const fn effective_owner(&self) -> FocusOwner {
        if self.window_focused && !self.egui_focus && matches!(self.owner, FocusOwner::Page) {
            FocusOwner::Page
        } else {
            FocusOwner::Chrome
        }
    }

    pub const fn page_has_keyboard(&self) -> bool {
        matches!(self.effective_owner(), FocusOwner::Page)
    }

    pub const fn egui_has_focus(&self) -> bool {
        self.egui_focus
    }

    pub fn on_window_focus(&mut self, focused: bool) {
        self.window_focused = focused;
    }

    /// A press inside the page content area explicitly hands keyboard ownership
    /// to the page and surrenders any egui widget focus.
    pub fn on_page_click(&mut self) {
        self.owner = FocusOwner::Page;
        self.egui_focus = false;
    }

    /// Any egui widget focus (address bar or any other focusable chrome widget)
    /// takes ownership away from the page while it lasts. Losing egui focus does
    /// not by itself hand ownership back; a page click, tab switch, or submitted
    /// address bar entry does that explicitly.
    pub fn on_egui_focus(&mut self, focused: bool) {
        self.egui_focus = focused;
        if focused {
            self.owner = FocusOwner::Chrome;
        }
    }

    /// Host-focus seam for shells without winit/egui focus events
    /// (the GPUI spike): feed the effective window focus and
    /// whether chrome holds keyboard focus in one call. Mirrors
    /// the egui host's paired `on_window_focus` (winit event,
    /// foreground-adjusted) and `on_egui_focus` (egui memory)
    /// updates; the caller decides both values.
    pub fn apply_host_focus(&mut self, window_focused: bool, chrome_focused: bool) {
        self.on_window_focus(window_focused);
        self.on_egui_focus(chrome_focused);
    }

    #[cfg(test)]
    pub fn on_address_bar_focus(&mut self) {
        self.on_egui_focus(true);
    }

    /// Pressing Enter in the address bar surrenders egui focus and returns the
    /// keyboard to the page.
    pub fn on_address_submitted(&mut self) {
        self.owner = FocusOwner::Page;
        self.egui_focus = false;
    }

    /// A shell JS dialog (prompt) that took egui focus was dismissed:
    /// hand keyboard ownership explicitly back to the page, mirroring an
    /// address-bar submit. Without this, typing after a `prompt()` goes
    /// nowhere until the user clicks the page.
    pub fn on_dialog_dismissed(&mut self) {
        self.owner = FocusOwner::Page;
        self.egui_focus = false;
    }

    /// Switching tabs hides/unfocuses the old page and focuses the new one.
    pub fn on_tab_switch(&mut self) {
        self.owner = FocusOwner::Page;
        self.egui_focus = false;
    }
}

impl Default for FocusState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_needs_window_focus_and_page_ownership() {
        let mut focus = FocusState::new();
        assert_eq!(focus.effective_owner(), FocusOwner::Chrome);
        focus.on_tab_switch();
        assert_eq!(focus.owner(), FocusOwner::Page);
        assert!(!focus.page_has_keyboard(), "window not focused yet");

        focus.on_window_focus(true);
        assert!(focus.page_has_keyboard());
        assert_eq!(focus.effective_owner(), FocusOwner::Page);

        focus.on_window_focus(false);
        assert!(!focus.page_has_keyboard());
        assert_eq!(focus.effective_owner(), FocusOwner::Chrome);
    }

    #[test]
    fn address_bar_focus_clears_page_keyboard() {
        let mut focus = FocusState::new();
        focus.on_tab_switch();
        focus.on_window_focus(true);
        assert!(focus.page_has_keyboard());

        focus.on_address_bar_focus();
        assert_eq!(focus.owner(), FocusOwner::Chrome);
        assert!(focus.egui_has_focus());
        assert!(!focus.page_has_keyboard());

        focus.on_egui_focus(false);
        assert!(
            !focus.page_has_keyboard(),
            "owner must be handed back explicitly"
        );
    }

    #[test]
    fn page_click_restores_keyboard_after_address_bar() {
        let mut focus = FocusState::new();
        focus.on_window_focus(true);
        focus.on_address_bar_focus();
        assert!(!focus.page_has_keyboard());

        focus.on_page_click();
        assert_eq!(focus.owner(), FocusOwner::Page);
        assert!(!focus.egui_has_focus());
        assert!(focus.page_has_keyboard());
    }

    #[test]
    fn submitted_address_returns_keyboard_to_page() {
        let mut focus = FocusState::new();
        focus.on_window_focus(true);
        focus.on_address_bar_focus();
        focus.on_address_submitted();
        assert_eq!(focus.owner(), FocusOwner::Page);
        assert!(!focus.egui_has_focus());
        assert!(focus.page_has_keyboard());
    }

    #[test]
    fn tab_switch_clears_egui_focus_and_focuses_new_page() {
        let mut focus = FocusState::new();
        focus.on_window_focus(true);
        focus.on_address_bar_focus();
        assert!(!focus.page_has_keyboard());

        focus.on_tab_switch();
        assert_eq!(focus.owner(), FocusOwner::Page);
        assert!(!focus.egui_has_focus());
        assert!(focus.page_has_keyboard());
    }

    #[test]
    fn dialog_dismissed_restores_page_keyboard_after_prompt() {
        let mut focus = FocusState::new();
        focus.on_window_focus(true);
        focus.on_page_click();
        // prompt() takes egui focus...
        focus.on_egui_focus(true);
        assert!(!focus.page_has_keyboard());
        // ...and dismissing it hands the keyboard back explicitly.
        focus.on_dialog_dismissed();
        assert_eq!(focus.owner(), FocusOwner::Page);
        assert!(focus.page_has_keyboard());
    }

    #[test]
    fn host_focus_seam_enables_page_keyboard_after_tab_switch() {
        // Regression (GPUI spike final review, Important 1): under the
        // GPUI host neither egui sync nor winit events feed this state,
        // so `window_focused` stayed false and the page never got the
        // keyboard. The host-focus seam must make the tab-switched
        // page keyboard-eligible when the window is effectively
        // focused and no chrome widget holds focus.
        let mut focus = FocusState::new();
        focus.on_tab_switch();
        assert!(!focus.page_has_keyboard(), "window focus not yet fed in");

        focus.apply_host_focus(true, false);
        assert!(
            focus.page_has_keyboard(),
            "seam(true, false) after tab switch enables the page keyboard"
        );

        focus.apply_host_focus(true, true);
        assert!(
            !focus.page_has_keyboard(),
            "chrome focus through the seam blocks the page keyboard"
        );

        focus.apply_host_focus(false, false);
        assert!(
            !focus.page_has_keyboard(),
            "an unfocused window through the seam blocks the page keyboard"
        );
    }

    #[test]
    fn any_egui_focus_blocks_page_keyboard_until_explicit_return() {
        let mut focus = FocusState::new();
        focus.on_window_focus(true);
        focus.on_page_click();
        focus.on_egui_focus(true);
        assert!(!focus.page_has_keyboard());
        assert_eq!(focus.owner(), FocusOwner::Chrome);

        focus.on_egui_focus(false);
        assert!(!focus.page_has_keyboard());
        assert_eq!(focus.effective_owner(), FocusOwner::Chrome);
    }
}
