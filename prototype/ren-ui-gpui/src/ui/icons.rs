/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! GPUI translation of Ren Browser's `src/ui/icons.rs` (MPL-2.0).
//!
//! Small line icons described as pure geometry and painted with GPUI's path
//! and quad APIs, so no icon font or image assets are needed. Coordinates are
//! in Ren's icon-local units: the drawing area's half-size is `s`, the centre
//! is `(0, 0)`, and `y` points down as in screen space.

use std::f32::consts::{PI, TAU};

use super::theme::Color32;

/// Line icon from Ren's built-in set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// Back-navigation arrow.
    Back,
    /// Forward-navigation arrow.
    Forward,
    /// Reload/reload-page arrow loop.
    Reload,
    /// Plus sign.
    Plus,
    /// Close cross.
    Close,
    /// Window minimize dash.
    Minimize,
    /// Window maximize square outline.
    Maximize,
    /// Window restore overlapping squares.
    Restore,
    /// Extensions puzzle piece.
    Puzzle,
    /// Settings gear.
    Gear,
    /// Globe.
    Globe,
    /// Padlock.
    Lock,
    /// Sidebar layout rectangle.
    Sidebar,
    /// Shield outline.
    Shield,
    /// Magnifying glass.
    Search,
    /// Three-dot overflow menu (Tessera sidebar).
    Ellipsis,
    /// Bookmark star outline (Tessera sidebar).
    Star,
    /// Pushpin for pinned tabs (Tessera sidebar).
    Pin,
    /// Download document with a downward arrow (Tessera sidebar footer).
    FileDown,
}

impl Icon {
    /// Every icon in the set, in rendering order.
    pub const ALL: [Icon; 19] = [
        Icon::Back,
        Icon::Forward,
        Icon::Reload,
        Icon::Plus,
        Icon::Close,
        Icon::Minimize,
        Icon::Maximize,
        Icon::Restore,
        Icon::Puzzle,
        Icon::Gear,
        Icon::Globe,
        Icon::Lock,
        Icon::Sidebar,
        Icon::Shield,
        Icon::Search,
        Icon::Ellipsis,
        Icon::Star,
        Icon::Pin,
        Icon::FileDown,
    ];
}

/// One painted primitive in icon-local units.
#[derive(Clone, Debug, PartialEq)]
pub enum IconShape {
    /// Open or closed stroked polyline.
    Polyline {
        /// Vertices in icon-local units.
        points: Vec<(f32, f32)>,
        /// Whether the last vertex is joined back to the first.
        closed: bool,
        /// Logical stroke width in pixels (not scaled by the icon size), e.g.
        /// `1.5`, `1.0`, `2.0`, `1.4`, or `1.8`.
        width: f32,
    },
    /// Filled rectangle with a logical-pixel corner radius.
    FilledRect {
        /// Top-left corner in icon-local units.
        min: (f32, f32),
        /// Bottom-right corner in icon-local units.
        max: (f32, f32),
        /// Logical corner radius in pixels; `2.0` for the Lock body.
        radius: f32,
    },
}

/// Stroke an arc from angle `from` to `to` in radians, clockwise from `+x`
/// in screen space (`y` down).
///
/// Uses `ceil(|to - from| / (PI / 16))` steps, at least 2, and includes both
/// endpoints.
pub fn arc_points(center: (f32, f32), radius: f32, from: f32, to: f32) -> Vec<(f32, f32)> {
    let steps = ((to - from).abs() / (PI / 16.0)).ceil().max(2.0) as usize;
    (0..=steps)
        .map(|i| {
            let t = from + (to - from) * i as f32 / steps as f32;
            (center.0 + t.cos() * radius, center.1 + t.sin() * radius)
        })
        .collect()
}

/// Closed ring approximation with 32 segments.
///
/// `arc_points(center, radius, 0.0, TAU)` yields 33 points whose last point
/// duplicates the first; the duplicate is dropped, so the returned 32 points
/// represent distinct vertices and a closed polyline reconnects the ring.
pub fn circle_points(center: (f32, f32), radius: f32) -> Vec<(f32, f32)> {
    let mut points = arc_points(center, radius, 0.0, TAU);
    points.truncate(points.len().saturating_sub(1));
    points
}

/// Rotating three-quarter arc for a loading spinner.
///
/// The start angle advances at 5 radians per second, wrapped into `0..TAU`,
/// and the arc spans `PI * 1.4`.
pub fn spinner_points(time: f64, center: (f32, f32), radius: f32) -> Vec<(f32, f32)> {
    let start = (time * 5.0) as f32 % TAU;
    arc_points(center, radius, start, start + PI * 1.4)
}

fn segment(from: (f32, f32), to: (f32, f32), width: f32) -> IconShape {
    IconShape::Polyline {
        points: vec![from, to],
        closed: false,
        width,
    }
}

fn rect_outline(center: (f32, f32), size: (f32, f32), stroke_width: f32) -> IconShape {
    let half_w = size.0 / 2.0;
    let half_h = size.1 / 2.0;
    IconShape::Polyline {
        points: vec![
            (center.0 - half_w, center.1 - half_h),
            (center.0 + half_w, center.1 - half_h),
            (center.0 + half_w, center.1 + half_h),
            (center.0 - half_w, center.1 + half_h),
        ],
        closed: true,
        width: stroke_width,
    }
}

fn circle(center: (f32, f32), radius: f32, width: f32) -> IconShape {
    IconShape::Polyline {
        points: circle_points(center, radius),
        closed: true,
        width,
    }
}

/// Returns the primitives that draw `icon`, reproducing Ren's `icons::paint`
/// geometry in logical stroke widths.
pub fn icon_shapes(icon: Icon) -> Vec<IconShape> {
    match icon {
        Icon::Back => vec![IconShape::Polyline {
            points: vec![(0.15, -0.75), (-0.6, 0.0), (0.15, 0.75)],
            closed: false,
            width: 1.5,
        }],
        Icon::Forward => vec![IconShape::Polyline {
            points: vec![(-0.15, -0.75), (0.6, 0.0), (-0.15, 0.75)],
            closed: false,
            width: 1.5,
        }],
        Icon::Reload => {
            const RADIUS: f32 = 0.75;
            let end_angle = -PI * 0.35;
            let end = (end_angle.cos() * RADIUS, end_angle.sin() * RADIUS);
            vec![
                IconShape::Polyline {
                    points: arc_points((0.0, 0.0), RADIUS, end_angle, PI * 1.45),
                    closed: false,
                    width: 1.5,
                },
                IconShape::Polyline {
                    points: vec![(end.0 - 0.55, end.1 - 0.05), end, (end.0, end.1 + 0.55)],
                    closed: false,
                    width: 1.5,
                },
            ]
        }
        Icon::Close => vec![
            segment((-0.6, -0.6), (0.6, 0.6), 1.5),
            segment((0.6, -0.6), (-0.6, 0.6), 1.5),
        ],
        Icon::Plus => vec![
            segment((0.0, -0.8), (0.0, 0.8), 1.5),
            segment((-0.8, 0.0), (0.8, 0.0), 1.5),
        ],
        Icon::Minimize => vec![segment((-0.7, 0.0), (0.7, 0.0), 1.0)],
        Icon::Maximize => vec![rect_outline((0.0, 0.0), (1.3, 1.3), 1.0)],
        Icon::Restore => vec![
            rect_outline((-0.12, 0.12), (1.1, 1.1), 1.0),
            IconShape::Polyline {
                points: vec![(-0.3, -0.55), (0.6, -0.55), (0.6, 0.35)],
                closed: false,
                width: 1.0,
            },
        ],
        Icon::Puzzle => {
            const CENTER: (f32, f32) = (-0.12, 0.12);
            const BODY: f32 = 1.25;
            let top_center = (CENTER.0, CENTER.1 - BODY / 2.0);
            let right_center = (CENTER.0 + BODY / 2.0, CENTER.1);
            vec![
                rect_outline(CENTER, (BODY, BODY), 1.5),
                circle(top_center, 0.26, 1.0),
                circle(right_center, 0.26, 1.0),
            ]
        }
        Icon::Gear => {
            // Settings-gear outline (alternating tooth/valley radius) with a
            // centre hole, approximating Tessera's Lucide settings glyph.
            let points: Vec<(f32, f32)> = (0..16)
                .map(|i| {
                    let angle = -PI / 2.0 + i as f32 * PI / 8.0;
                    let radius = if i % 2 == 0 { 0.82 } else { 0.64 };
                    (angle.cos() * radius, angle.sin() * radius)
                })
                .collect();
            vec![
                IconShape::Polyline {
                    points,
                    closed: true,
                    width: 1.4,
                },
                circle((0.0, 0.0), 0.32, 1.5),
            ]
        }
        Icon::Globe => {
            let outer = 0.8;
            let meridian: Vec<(f32, f32)> = (0..=16)
                .map(|i| {
                    let t = -PI / 2.0 + PI * i as f32 / 16.0;
                    (t.cos() * outer * 0.45, t.sin() * outer)
                })
                .collect();
            let mirrored: Vec<(f32, f32)> = meridian.iter().map(|&(x, y)| (-x, y)).collect();
            vec![
                circle((0.0, 0.0), outer, 1.2),
                segment((-outer, 0.0), (outer, 0.0), 1.0),
                IconShape::Polyline {
                    points: meridian,
                    closed: false,
                    width: 1.0,
                },
                IconShape::Polyline {
                    points: mirrored,
                    closed: false,
                    width: 1.0,
                },
            ]
        }
        Icon::Lock => vec![
            IconShape::FilledRect {
                min: (-0.6, -0.05),
                max: (0.6, 0.8),
                radius: 2.0,
            },
            IconShape::Polyline {
                points: arc_points((0.0, -0.1), 0.38, PI, TAU),
                closed: false,
                width: 1.4,
            },
            segment((-0.38, -0.1), (-0.38, 0.0), 1.4),
            segment((0.38, -0.1), (0.38, 0.0), 1.4),
        ],
        Icon::Sidebar => {
            let outer_width = 1.7;
            let outer_height = 1.4;
            let left = -outer_width / 2.0;
            let top = -outer_height / 2.0;
            let bottom = outer_height / 2.0;
            let divider_x = left + 0.55;
            vec![
                rect_outline((0.0, 0.0), (outer_width, outer_height), 1.5),
                segment((divider_x, top), (divider_x, bottom), 1.5),
            ]
        }
        Icon::Shield => vec![IconShape::Polyline {
            points: vec![
                (0.0, -0.85),
                (0.7, -0.55),
                (0.6, 0.25),
                (0.0, 0.85),
                (-0.6, 0.25),
                (-0.7, -0.55),
            ],
            closed: true,
            width: 1.5,
        }],
        Icon::Search => vec![
            circle((-0.15, -0.15), 0.5, 1.5),
            segment((0.22, 0.22), (0.75, 0.75), 1.8),
        ],
        Icon::Ellipsis => {
            const HALF: f32 = 0.11;
            [-0.55f32, 0.0, 0.55]
                .into_iter()
                .map(|cx| IconShape::FilledRect {
                    min: (cx - HALF, -HALF),
                    max: (cx + HALF, HALF),
                    radius: 1.2,
                })
                .collect()
        }
        Icon::Star => {
            let points: Vec<(f32, f32)> = (0..10)
                .map(|i| {
                    let angle = -PI / 2.0 + i as f32 * PI / 5.0;
                    let radius = if i % 2 == 0 { 0.85 } else { 0.36 };
                    (angle.cos() * radius, angle.sin() * radius)
                })
                .collect();
            vec![IconShape::Polyline {
                points,
                closed: true,
                width: 1.4,
            }]
        }
        Icon::Pin => vec![
            IconShape::Polyline {
                points: vec![(-0.55, -0.55), (0.55, -0.55), (0.26, 0.08), (-0.26, 0.08)],
                closed: true,
                width: 1.3,
            },
            segment((0.0, 0.08), (0.0, 0.65), 1.5),
        ],
        Icon::FileDown => vec![
            IconShape::Polyline {
                points: vec![
                    (-0.65, -0.8),
                    (0.3, -0.8),
                    (0.65, -0.45),
                    (0.65, 0.8),
                    (-0.65, 0.8),
                ],
                closed: true,
                width: 1.3,
            },
            IconShape::Polyline {
                points: vec![(0.3, -0.8), (0.65, -0.45), (0.3, -0.45)],
                closed: false,
                width: 1.2,
            },
            segment((0.0, -0.2), (0.0, 0.45), 1.3),
            IconShape::Polyline {
                points: vec![(-0.28, 0.18), (0.0, 0.45), (0.28, 0.18)],
                closed: false,
                width: 1.3,
            },
        ],
    }
}

fn stroke_polyline(
    window: &mut gpui::Window,
    points: &[(f32, f32)],
    closed: bool,
    width: f32,
    color: Color32,
) {
    let Some((&first, rest)) = points.split_first() else {
        return;
    };
    let mut builder = gpui::PathBuilder::stroke(gpui::px(width));
    builder.move_to(gpui::point(gpui::px(first.0), gpui::px(first.1)));
    for &(x, y) in rest {
        builder.line_to(gpui::point(gpui::px(x), gpui::px(y)));
    }
    if closed {
        builder.close();
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

/// Paints `icon` centred in `bounds`, sized to about 60% of the shorter side.
///
/// Stroke widths and corner radii are logical pixels, matching Ren.
pub fn paint_icon(
    window: &mut gpui::Window,
    bounds: gpui::Bounds<gpui::Pixels>,
    icon: Icon,
    color: Color32,
) {
    let center = bounds.center();
    let center_x = center.x.as_f32();
    let center_y = center.y.as_f32();
    let scale = bounds.size.width.as_f32().min(bounds.size.height.as_f32()) * 0.30;

    for shape in icon_shapes(icon) {
        match shape {
            IconShape::Polyline {
                points,
                closed,
                width,
            } => {
                let mapped: Vec<(f32, f32)> = points
                    .into_iter()
                    .map(|(x, y)| (center_x + x * scale, center_y + y * scale))
                    .collect();
                stroke_polyline(window, &mapped, closed, width, color);
            }
            IconShape::FilledRect { min, max, radius } => {
                let rect = gpui::Bounds::from_corners(
                    gpui::point(
                        gpui::px(center_x + min.0 * scale),
                        gpui::px(center_y + min.1 * scale),
                    ),
                    gpui::point(
                        gpui::px(center_x + max.0 * scale),
                        gpui::px(center_y + max.1 * scale),
                    ),
                );
                window.paint_quad(gpui::fill(rect, color).corner_radii(gpui::px(radius)));
            }
        }
    }
}

/// Paints a rotating spinner arc centred in `bounds`.
pub fn spinner(
    window: &mut gpui::Window,
    bounds: gpui::Bounds<gpui::Pixels>,
    color: Color32,
    time: f64,
) {
    const STROKE_WIDTH: f32 = 1.6;
    let center = bounds.center();
    let center = (center.x.as_f32(), center.y.as_f32());
    let radius = bounds.size.width.as_f32().min(bounds.size.height.as_f32()) * 0.36;
    let points = spinner_points(time, center, radius);
    stroke_polyline(window, &points, false, STROKE_WIDTH, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(actual: f32, expected: f32, tolerance: f32) {
        assert!(
            (actual - expected).abs() <= tolerance,
            "expected {expected} +/- {tolerance}, got {actual}"
        );
    }

    fn assert_point_close(actual: (f32, f32), expected: (f32, f32), tolerance: f32) {
        assert_close(actual.0, expected.0, tolerance);
        assert_close(actual.1, expected.1, tolerance);
    }

    fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
        let dx = a.0 - b.0;
        let dy = a.1 - b.1;
        (dx * dx + dy * dy).sqrt()
    }

    fn in_normalized_range(value: f32) -> bool {
        value.is_finite() && (-1.2..=1.2).contains(&value)
    }

    #[test]
    fn every_icon_has_at_least_one_shape() {
        assert_eq!(Icon::ALL.len(), 19);
        for icon in Icon::ALL {
            let shapes = icon_shapes(icon);
            assert!(!shapes.is_empty(), "{icon:?} produced no shapes");
        }
    }

    #[test]
    fn tessera_sidebar_glyphs_match_expected_structure() {
        let ellipsis = icon_shapes(Icon::Ellipsis);
        assert_eq!(ellipsis.len(), 3);
        assert!(ellipsis.iter().all(|shape| matches!(
            shape,
            IconShape::FilledRect { min, max, radius }
                if min.0 < max.0 && min.1 < max.1 && *radius > 0.0
        )));

        let star = icon_shapes(Icon::Star);
        assert_eq!(star.len(), 1);
        assert!(matches!(
            star.first(),
            Some(IconShape::Polyline {
                points,
                closed: true,
                ..
            }) if points.len() == 10
        ));

        let pin = icon_shapes(Icon::Pin);
        assert_eq!(pin.len(), 2);
        assert!(matches!(
            pin.first(),
            Some(IconShape::Polyline {
                points,
                closed: true,
                ..
            }) if points == &vec![(-0.55, -0.55), (0.55, -0.55), (0.26, 0.08), (-0.26, 0.08)]
        ));

        let file_down = icon_shapes(Icon::FileDown);
        assert_eq!(file_down.len(), 4);
        assert!(matches!(
            file_down.first(),
            Some(IconShape::Polyline {
                points,
                closed: true,
                ..
            }) if points.first() == Some(&(-0.65, -0.8)) && points.len() == 5
        ));

        let gear = icon_shapes(Icon::Gear);
        assert_eq!(gear.len(), 2);
        assert!(matches!(
            gear.first(),
            Some(IconShape::Polyline {
                points,
                closed: true,
                ..
            }) if points.len() >= 16
        ));
        assert!(matches!(
            gear.get(1),
            Some(IconShape::Polyline { closed: true, .. })
        ));
    }

    #[test]
    fn shapes_stay_finite_and_within_normalized_range() {
        for icon in Icon::ALL {
            for shape in icon_shapes(icon) {
                match shape {
                    IconShape::Polyline {
                        points,
                        closed,
                        width,
                    } => {
                        assert!(width > 0.0, "{icon:?} stroke width must be positive");
                        assert!(
                            points.len() >= 2,
                            "{icon:?} polyline needs at least two points"
                        );
                        if closed {
                            assert!(
                                points.len() >= 3,
                                "{icon:?} closed polyline needs at least three points"
                            );
                        }
                        for point in points {
                            assert!(
                                point.0.is_finite() && point.1.is_finite(),
                                "{icon:?} has a non-finite point {point:?}"
                            );
                            assert!(
                                in_normalized_range(point.0),
                                "{icon:?} x {} is outside the normalized range",
                                point.0
                            );
                            assert!(
                                in_normalized_range(point.1),
                                "{icon:?} y {} is outside the normalized range",
                                point.1
                            );
                        }
                    }
                    IconShape::FilledRect { min, max, radius } => {
                        assert!(
                            min.0.is_finite()
                                && min.1.is_finite()
                                && max.0.is_finite()
                                && max.1.is_finite(),
                            "{icon:?} has a non-finite rect"
                        );
                        assert!(
                            min.0 < max.0 && min.1 < max.1,
                            "{icon:?} rect min {min:?} must be above max {max:?}"
                        );
                        assert!(
                            in_normalized_range(min.0)
                                && in_normalized_range(min.1)
                                && in_normalized_range(max.0)
                                && in_normalized_range(max.1),
                            "{icon:?} rect {min:?}..{max:?} is outside the normalized range"
                        );
                        assert!(radius > 0.0, "{icon:?} rect radius must be positive");
                    }
                }
            }
        }
    }

    #[test]
    fn back_forward_are_chevrons_and_close_matches_ren() {
        assert_eq!(
            icon_shapes(Icon::Back),
            vec![IconShape::Polyline {
                points: vec![(0.15, -0.75), (-0.6, 0.0), (0.15, 0.75)],
                closed: false,
                width: 1.5,
            }]
        );
        assert_eq!(
            icon_shapes(Icon::Forward),
            vec![IconShape::Polyline {
                points: vec![(-0.15, -0.75), (0.6, 0.0), (-0.15, 0.75)],
                closed: false,
                width: 1.5,
            }]
        );
        assert_eq!(
            icon_shapes(Icon::Close),
            vec![
                IconShape::Polyline {
                    points: vec![(-0.6, -0.6), (0.6, 0.6)],
                    closed: false,
                    width: 1.5,
                },
                IconShape::Polyline {
                    points: vec![(0.6, -0.6), (-0.6, 0.6)],
                    closed: false,
                    width: 1.5,
                },
            ]
        );
    }

    #[test]
    fn lock_has_filled_body_and_upward_shackle() {
        let shapes = icon_shapes(Icon::Lock);
        assert_eq!(shapes.len(), 4);
        assert_eq!(
            shapes.first(),
            Some(&IconShape::FilledRect {
                min: (-0.6, -0.05),
                max: (0.6, 0.8),
                radius: 2.0,
            })
        );

        let Some(IconShape::Polyline {
            points: shackle,
            closed,
            width,
        }) = shapes.get(1)
        else {
            panic!("Lock shackle should be an open 1.4px polyline");
        };
        assert!(!*closed);
        assert_close(*width, 1.4, f32::EPSILON);
        assert_eq!(shackle.len(), 17);
        let Some(&first) = shackle.first() else {
            panic!("Lock shackle is empty");
        };
        let Some(&last) = shackle.last() else {
            panic!("Lock shackle is empty");
        };
        assert_point_close(first, (-0.38, -0.1), 1e-4);
        assert_point_close(last, (0.38, -0.1), 1e-4);
        for &(x, y) in shackle {
            let dx = x;
            let dy = y + 0.1;
            assert_close((dx * dx + dy * dy).sqrt(), 0.38, 1e-4);
            assert!(y <= 0.0, "shackle must bulge upward: y = {y}");
        }

        assert_eq!(
            shapes.get(2),
            Some(&IconShape::Polyline {
                points: vec![(-0.38, -0.1), (-0.38, 0.0)],
                closed: false,
                width: 1.4,
            })
        );
        assert_eq!(
            shapes.get(3),
            Some(&IconShape::Polyline {
                points: vec![(0.38, -0.1), (0.38, 0.0)],
                closed: false,
                width: 1.4,
            })
        );
    }

    #[test]
    fn shield_is_a_closed_six_point_outline() {
        assert_eq!(
            icon_shapes(Icon::Shield),
            vec![IconShape::Polyline {
                points: vec![
                    (0.0, -0.85),
                    (0.7, -0.55),
                    (0.6, 0.25),
                    (0.0, 0.85),
                    (-0.6, 0.25),
                    (-0.7, -0.55),
                ],
                closed: true,
                width: 1.5,
            }]
        );
    }

    #[test]
    fn puzzle_knobs_sit_on_body_top_and_right() {
        let shapes = icon_shapes(Icon::Puzzle);
        assert_eq!(shapes.len(), 3);
        let Some(IconShape::Polyline {
            points: top,
            closed: top_closed,
            width: top_width,
        }) = shapes.get(1)
        else {
            panic!("Puzzle top knob should be a closed 1.0px ring");
        };
        let Some(IconShape::Polyline {
            points: right,
            closed: right_closed,
            width: right_width,
        }) = shapes.get(2)
        else {
            panic!("Puzzle right knob should be a closed 1.0px ring");
        };
        assert!(*top_closed && *right_closed);
        assert_close(*top_width, 1.0, f32::EPSILON);
        assert_close(*right_width, 1.0, f32::EPSILON);
        for &(x, y) in top {
            assert_close(distance((x, y), (-0.12, -0.505)), 0.26, 1e-4);
        }
        for &(x, y) in right {
            assert_close(distance((x, y), (0.505, 0.12)), 0.26, 1e-4);
        }
    }

    #[test]
    fn arc_points_endpoints_and_step_count() {
        let arc = arc_points((1.0, 2.0), 3.0, 0.0, PI * 0.5);
        assert_eq!(arc.len(), 9);
        let Some(&first) = arc.first() else {
            panic!("arc is empty");
        };
        let Some(&last) = arc.last() else {
            panic!("arc is empty");
        };
        assert_point_close(first, (4.0, 2.0), 1e-4);
        assert_point_close(last, (1.0, 5.0), 1e-4);
        for &(x, y) in &arc {
            assert_close(distance((x, y), (1.0, 2.0)), 3.0, 1e-4);
        }

        let full = arc_points((0.0, 0.0), 1.0, 0.0, TAU);
        assert_eq!(full.len(), 33);
        let Some(&full_first) = full.first() else {
            panic!("full arc is empty");
        };
        let Some(&full_last) = full.last() else {
            panic!("full arc is empty");
        };
        assert_point_close(full_first, (1.0, 0.0), 1e-4);
        assert_point_close(full_last, full_first, 1e-4);

        let degenerate = arc_points((0.0, 0.0), 1.0, 1.0, 1.0);
        assert_eq!(degenerate.len(), 3);
    }

    #[test]
    fn circle_points_form_closed_ring() {
        let center = (0.25, -0.5);
        let radius = 0.4;
        let points = circle_points(center, radius);
        assert_eq!(points.len(), 32);
        let Some(&first) = points.first() else {
            panic!("circle is empty");
        };
        assert_point_close(first, (center.0 + radius, center.1), 1e-4);
        for &(x, y) in &points {
            assert_close(distance((x, y), center), radius, 1e-4);
            assert!((x - center.0).abs() <= radius + 1e-4);
            assert!((y - center.1).abs() <= radius + 1e-4);
        }
        let Some(&last) = points.last() else {
            panic!("circle is empty");
        };
        let segment_length = TAU * radius / 32.0;
        assert_close(distance(first, last), segment_length, 2e-3);
    }

    #[test]
    fn spinner_points_rotate_and_span_one_point_four_pi() {
        let center = (10.0, 20.0);
        let radius = 5.0;
        let at_zero = spinner_points(0.0, center, radius);
        let Some(&first) = at_zero.first() else {
            panic!("spinner is empty");
        };
        assert_point_close(first, (center.0 + radius, center.1), 1e-4);

        let expected_steps = ((PI * 1.4).abs() / (PI / 16.0)).ceil() as usize;
        assert_eq!(expected_steps, 23);
        assert_eq!(at_zero.len(), expected_steps + 1);
        let Some(&last) = at_zero.last() else {
            panic!("spinner is empty");
        };
        let end_angle = PI * 1.4;
        assert_point_close(
            last,
            (
                center.0 + radius * end_angle.cos(),
                center.1 + radius * end_angle.sin(),
            ),
            1e-3,
        );
        for &(x, y) in &at_zero {
            assert_close(distance((x, y), center), radius, 1e-4);
        }

        let quarter_turn_time = f64::from(PI * 0.5) / 5.0;
        let rotated = spinner_points(quarter_turn_time, center, radius);
        let Some(&rotated_first) = rotated.first() else {
            panic!("spinner is empty");
        };
        assert_point_close(rotated_first, (center.0, center.1 + radius), 1e-4);
        assert!(
            distance(rotated_first, first) > 1.0,
            "spinner should rotate with time"
        );

        let wrap_time = f64::from(TAU) / 5.0;
        let wrapped = spinner_points(wrap_time, center, radius);
        let Some(&wrapped_first) = wrapped.first() else {
            panic!("spinner is empty");
        };
        assert_point_close(wrapped_first, (center.0 + radius, center.1), 1e-4);

        let later = spinner_points(0.7, center, radius);
        let earlier = spinner_points(0.2, center, radius);
        let Some(&later_first) = later.first() else {
            panic!("spinner is empty");
        };
        let Some(&earlier_first) = earlier.first() else {
            panic!("spinner is empty");
        };
        assert!(
            distance(later_first, earlier_first) > 1e-3,
            "different times should rotate the spinner"
        );
        for &(x, y) in &later {
            assert_close(distance((x, y), center), radius, 1e-4);
        }
    }
}
