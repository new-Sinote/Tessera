/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Standalone GPUI translation of Ren Browser's egui interface.
//!
//! This crate is a **local UI prototype**: it renders an adapted version of
//! Ren Browser's interface with GPUI and drives a small in-memory tab model.
//! There is no web engine, no network access, and no extension runtime.

#![deny(unsafe_code)]

pub mod model;
pub mod ui;

use gpui::{point, px, size, Bounds, TitlebarOptions, WindowBounds, WindowOptions};
use gpui_kit::{AppContext, TaskExt};

/// Opens the prototype window and runs the GPUI application loop.
pub fn run() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            ui::theme::register_fonts(cx);

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: point(px(0.0), px(0.0)),
                    size: size(px(1280.0), px(820.0)),
                })),
                window_min_size: Some(size(px(860.0), px(560.0))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Ren UI prototype (GPUI)".into()),
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| ui::RenApp::new(window, cx))
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
