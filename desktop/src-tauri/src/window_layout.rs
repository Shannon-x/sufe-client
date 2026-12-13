//! The main window has two faces: a compact one for the sign-in screens and
//! a roomy one for the workspace. One fixed size served neither well — the
//! sign-in card floated in a nearly screen-filling window.
//!
//! The frontend reports which face is on screen; this module resizes the
//! window to match and keeps it where the user left it. The decision about
//! *what* to show stays in the frontend (router + auth store); only the
//! geometry lives here.

use parking_lot::Mutex;
use serde::Deserialize;
use tauri::{Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

/// Which screen family the window currently frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowLayout {
    /// Sign in, register, reset password.
    SignIn,
    /// Everything behind the sign-in screen.
    Workspace,
}

/// Content sizes in logical pixels (what CSS sees).
///
/// `SIGN_IN` and `MINIMUM` mirror `width`/`height` and `minWidth`/`minHeight`
/// of the main window in `tauri.conf.json`; change them together.
const SIGN_IN: Extent = Extent::new(520.0, 720.0);
const WORKSPACE: Extent = Extent::new(1100.0, 740.0);
const MINIMUM: Extent = Extent::new(390.0, 600.0);
/// Breathing room kept between the window and the edges of the usable
/// screen area when the preferred size has to shrink to fit.
const SCREEN_MARGIN: f64 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Extent {
    width: f64,
    height: f64,
}

impl Extent {
    const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }

    fn scaled(self, factor: f64) -> Self {
        Self::new(self.width * factor, self.height * factor)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Placement {
    /// Content size.
    inner: Extent,
    /// Top-left corner of the whole window, title bar included.
    x: f64,
    y: f64,
}

/// Managed state: which layout is applied, and the workspace size the user
/// last had so signing out and back in does not undo their resizing.
#[derive(Default)]
pub struct WindowLayoutState(Mutex<Applied>);

#[derive(Default)]
struct Applied {
    current: Option<WindowLayout>,
    workspace: Option<Extent>,
}

/// Fit `preferred` into `screen` and position it around `anchor` (the centre
/// of the window as it is now), or in the middle of the screen without one.
/// Everything is in the same unit; `frame` is what the title bar and borders
/// add around the content.
fn place(
    preferred: Extent,
    minimum: Extent,
    frame: Extent,
    anchor: Option<(f64, f64)>,
    screen: Area,
    margin: f64,
) -> Placement {
    // The minimum wins over the screen: a window the OS would refuse to
    // make smaller is better partly off-screen than unusable.
    let fit = |want: f64, least: f64, room: f64| want.min(room).max(least);
    let inner = Extent::new(
        fit(
            preferred.width,
            minimum.width,
            screen.width - frame.width - 2.0 * margin,
        ),
        fit(
            preferred.height,
            minimum.height,
            screen.height - frame.height - 2.0 * margin,
        ),
    );
    let outer = Extent::new(inner.width + frame.width, inner.height + frame.height);
    let (centre_x, centre_y) = anchor.unwrap_or((
        screen.x + screen.width / 2.0,
        screen.y + screen.height / 2.0,
    ));
    // Keep the title bar reachable: `max` last so the top-left corner stays
    // on screen even when the window is larger than the screen.
    let keep =
        |start: f64, length: f64, from: f64, room: f64| start.min(from + room - length).max(from);
    Placement {
        inner,
        x: keep(
            centre_x - outer.width / 2.0,
            outer.width,
            screen.x,
            screen.width,
        ),
        y: keep(
            centre_y - outer.height / 2.0,
            outer.height,
            screen.y,
            screen.height,
        ),
    }
}

/// Resize the window for `layout`. Does nothing when that layout is already
/// applied, so the frontend can report it as often as it likes.
pub fn apply(window: &WebviewWindow, layout: WindowLayout) -> tauri::Result<()> {
    let state = window.state::<WindowLayoutState>();
    let mut applied = state.0.lock();
    if applied.current == Some(layout) {
        return Ok(());
    }
    let previous = applied.current.replace(layout);

    // Maximised or full screen is the user's explicit choice; keep it.
    if window.is_fullscreen().unwrap_or(false) || window.is_maximized().unwrap_or(false) {
        return Ok(());
    }

    let scale = window.scale_factor()?;
    let inner_now = window.inner_size()?;
    let outer_now = window.outer_size()?;
    if previous == Some(WindowLayout::Workspace) {
        applied.workspace = Some(Extent::new(
            f64::from(inner_now.width) / scale,
            f64::from(inner_now.height) / scale,
        ));
    }
    let preferred = match layout {
        WindowLayout::SignIn => SIGN_IN,
        WindowLayout::Workspace => applied.workspace.unwrap_or(WORKSPACE),
    };

    let monitor = match window.current_monitor()? {
        Some(monitor) => Some(monitor),
        None => window.primary_monitor()?,
    };
    let Some(monitor) = monitor else {
        // No screen information (headless session): size it and let the
        // window manager centre it.
        window.set_size(tauri::LogicalSize::new(preferred.width, preferred.height))?;
        return window.center();
    };

    // From here on everything is in physical pixels, the one unit window
    // and monitor geometry share on every platform.
    let work = monitor.work_area();
    let frame = Extent::new(
        f64::from(outer_now.width.saturating_sub(inner_now.width)),
        f64::from(outer_now.height.saturating_sub(inner_now.height)),
    );
    // The very first placement happens before the window is shown, when its
    // position is not meaningful yet: centre it on the screen instead.
    let anchor = match previous {
        None => None,
        Some(_) => window.outer_position().ok().map(|corner| {
            (
                f64::from(corner.x) + f64::from(outer_now.width) / 2.0,
                f64::from(corner.y) + f64::from(outer_now.height) / 2.0,
            )
        }),
    };
    let placement = place(
        preferred.scaled(scale),
        MINIMUM.scaled(scale),
        frame,
        anchor,
        Area {
            x: f64::from(work.position.x),
            y: f64::from(work.position.y),
            width: f64::from(work.size.width),
            height: f64::from(work.size.height),
        },
        SCREEN_MARGIN * scale,
    );
    window.set_size(PhysicalSize::new(
        placement.inner.width.round() as u32,
        placement.inner.height.round() as u32,
    ))?;
    window.set_position(PhysicalPosition::new(
        placement.x.round() as i32,
        placement.y.round() as i32,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO_FRAME: Extent = Extent::new(0.0, 0.0);
    const TITLE_BAR: Extent = Extent::new(0.0, 28.0);
    // 1440×900 MacBook screen minus menu bar and Dock.
    const LAPTOP: Area = Area {
        x: 0.0,
        y: 25.0,
        width: 1440.0,
        height: 805.0,
    };

    #[test]
    fn preferred_size_is_centred_when_it_fits() {
        let placed = place(WORKSPACE, MINIMUM, TITLE_BAR, None, LAPTOP, SCREEN_MARGIN);
        assert_eq!(placed.inner, WORKSPACE);
        assert_eq!(placed.x, 170.0);
        // (805 − 768) / 2 below the menu bar.
        assert_eq!(placed.y, 25.0 + 18.5);
    }

    #[test]
    fn sign_in_window_fits_a_laptop_screen_untouched() {
        let placed = place(SIGN_IN, MINIMUM, TITLE_BAR, None, LAPTOP, SCREEN_MARGIN);
        assert_eq!(placed.inner, SIGN_IN);
    }

    #[test]
    fn oversized_request_shrinks_to_the_screen_with_a_margin() {
        // The size this window used to open at.
        let placed = place(
            Extent::new(1280.0, 850.0),
            MINIMUM,
            TITLE_BAR,
            None,
            LAPTOP,
            SCREEN_MARGIN,
        );
        assert_eq!(placed.inner, Extent::new(1280.0, 805.0 - 28.0 - 32.0));
        assert_eq!(placed.y, 25.0 + 16.0);
    }

    #[test]
    fn minimum_size_wins_over_a_tiny_screen() {
        let tiny = Area {
            x: 0.0,
            y: 0.0,
            width: 320.0,
            height: 480.0,
        };
        let placed = place(SIGN_IN, MINIMUM, NO_FRAME, None, tiny, SCREEN_MARGIN);
        assert_eq!(placed.inner, MINIMUM);
        // Top-left corner stays reachable.
        assert_eq!((placed.x, placed.y), (0.0, 0.0));
    }

    #[test]
    fn growing_keeps_the_window_centre_where_the_user_left_it() {
        // Sign-in window parked left of centre, then the workspace opens.
        let anchor = (600.0, 420.0);
        let placed = place(
            WORKSPACE,
            MINIMUM,
            TITLE_BAR,
            Some(anchor),
            LAPTOP,
            SCREEN_MARGIN,
        );
        assert_eq!(placed.x + WORKSPACE.width / 2.0, 600.0);
        assert_eq!(placed.y + (WORKSPACE.height + 28.0) / 2.0, 420.0);
    }

    #[test]
    fn growing_near_an_edge_is_pulled_back_on_screen() {
        // Sign-in window dragged into the bottom-right corner.
        let placed = place(
            WORKSPACE,
            MINIMUM,
            TITLE_BAR,
            Some((1300.0, 700.0)),
            LAPTOP,
            SCREEN_MARGIN,
        );
        assert_eq!(placed.x, 1440.0 - 1100.0);
        assert_eq!(placed.y, 25.0 + 805.0 - 768.0);
        // …and into the top-left corner of a second screen left of the first.
        let second = Area {
            x: -1920.0,
            y: 0.0,
            width: 1920.0,
            height: 1040.0,
        };
        let placed = place(
            WORKSPACE,
            MINIMUM,
            TITLE_BAR,
            Some((-1900.0, 10.0)),
            second,
            SCREEN_MARGIN,
        );
        assert_eq!((placed.x, placed.y), (-1920.0, 0.0));
    }

    #[test]
    fn high_density_screens_scale_every_length() {
        // Same laptop at 2× in physical pixels.
        let retina = Area {
            x: 0.0,
            y: 50.0,
            width: 2880.0,
            height: 1610.0,
        };
        let placed = place(
            SIGN_IN.scaled(2.0),
            MINIMUM.scaled(2.0),
            TITLE_BAR.scaled(2.0),
            None,
            retina,
            SCREEN_MARGIN * 2.0,
        );
        assert_eq!(placed.inner, Extent::new(1040.0, 1440.0));
        assert_eq!(placed.x, (2880.0 - 1040.0) / 2.0);
    }
}
