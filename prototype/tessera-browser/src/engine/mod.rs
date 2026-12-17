//! Engine seam for the browser shell.
//!
//! Tessera's rendering engine is Servo (ADR-0001). The Phase 2 shell does not
//! attach Servo yet; it only defines the boundary and an honest placeholder
//! backend. No other web engine exists in this crate or its dependency tree.

/// Planned Servo release for the first integration spike.
pub const TARGET_SERVO_VERSION: &str = "0.9.0";

/// Result of asking the engine to load a web URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineOutcome {
    /// No web engine is attached. The shell must show a clearly labelled
    /// pending page instead of attempting to render or fetch anything.
    NotAttached { requested_url: String },
}

/// Narrow interface the shell uses to talk to its web engine.
///
/// The future `tessera-engine` crate implements this with Servo and keeps all
/// Servo types private behind it. Input events, view handles and frame-ready
/// callbacks will be added alongside the Stage 1/4 embedding work.
pub trait EngineBackend {
    fn display_name(&self) -> &'static str;
    fn web_rendering_available(&self) -> bool;
    fn request_web_navigation(&mut self, url: &str) -> EngineOutcome;
}

/// Placeholder backend used until the Servo embedding spike lands.
#[derive(Debug, Clone, Copy, Default)]
pub struct ServoNotAttached;

impl EngineBackend for ServoNotAttached {
    fn display_name(&self) -> &'static str {
        "Servo"
    }

    fn web_rendering_available(&self) -> bool {
        false
    }

    fn request_web_navigation(&mut self, url: &str) -> EngineOutcome {
        EngineOutcome::NotAttached {
            requested_url: url.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_reports_no_web_rendering() {
        let engine = ServoNotAttached;
        assert_eq!(engine.display_name(), "Servo");
        assert!(!engine.web_rendering_available());
    }

    #[test]
    fn navigation_requests_are_reported_as_not_attached() {
        let mut engine = ServoNotAttached;
        let outcome = engine.request_web_navigation("https://servo.org/");
        assert_eq!(
            outcome,
            EngineOutcome::NotAttached {
                requested_url: "https://servo.org/".to_owned()
            }
        );
    }
}
