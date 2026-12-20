//! Tarn icon set, copied from Tarn's `crates/ui/src/icon.rs`
//! (owner-directed code copy; Tarn top-level LICENSE authoritative
//! for the snapshot). Subset: only the generic glyphs this shell
//! draws — Tarn brand marks and service logos are excluded by
//! product rule. `icon()` and the path/bytes mapping are Tarn's.

use gpui::{px, svg, Rgba, Styled, Svg};

/// Glyph beside small text, the common one, beside a title, row-sized.
pub const ICON_SMALL: f32 = 12.;
pub const ICON: f32 = 14.;
pub const ICON_MEDIUM: f32 = 16.;
#[allow(dead_code)] // Tarn surface kept whole; shell uses SMALL..MEDIUM today.
pub const ICON_LARGE: f32 = 20.;

macro_rules! icons {
    ($($variant:ident => $file:literal),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Icon {
            $($variant),*
        }

        impl Icon {
            pub const ALL: &[Icon] = &[$(Icon::$variant),*];

            #[allow(dead_code)] // Tarn lookup kept whole for future glyph use.
            pub fn named(name: &str) -> Option<Icon> {
                match name {
                    $($file => Some(Icon::$variant),)*
                    _ => None,
                }
            }

            pub fn path(self) -> &'static str {
                match self {
                    $(Icon::$variant => concat!("icons/", $file, ".svg")),*
                }
            }
        }

        pub fn bytes(path: &str) -> Option<&'static [u8]> {
            match path {
                $(concat!("icons/", $file, ".svg") => Some(include_bytes!(concat!("../assets/icons/", $file, ".svg"))),)*
                _ => None,
            }
        }
    };
}

icons! {
    Sidebar => "sidebar",
    Back => "back",
    Forward => "forward",
    Reload => "reload",
    Folder => "folder",
    ChevronRight => "chevron-right",
    ChevronDown => "chevron-down",
    ChevronLeft => "chevron-left",
    ChevronUp => "chevron-up",
    Plus => "plus",
    Close => "close",
    Minus => "minus",
    Search => "search",
    Gear => "gear",
    Shield => "shield",
    ShieldCheck => "shield-check",
    History => "history",
    Bookmark => "bookmark",
    Star => "star",
    StarFill => "star-fill",
    Check => "check",
    Pin => "pin",
    FileDown => "file-down",
    Pause => "pause",
    Play => "play",
    ArrowDown => "arrow-down",
    ArrowUp => "arrow-up",
    ArrowUpRight => "arrow-up-right",
    TriangleAlert => "triangle-alert",
    CircleArrowDown => "circle-arrow-down",
    Copy => "copy",
    Ellipsis => "ellipsis",
    ExternalLink => "external-link",
    Volume2 => "volume-2",
    VolumeX => "volume-x",
    House => "house",
    Trash => "trash",
}

pub fn icon(icon: Icon, size: f32, color: Rgba) -> Svg {
    svg()
        .path(icon.path())
        .size(px(size))
        .flex_none()
        .text_color(color)
}
