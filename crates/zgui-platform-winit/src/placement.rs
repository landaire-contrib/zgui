//! Where a window opens on the desktop, and where it says it is.
//!
//! A position crosses the contract in CSS pixels at the scale of the primary output. Winit converts
//! at the scale of the window, and that scale changes with the output the window is on. A position
//! read from a window on one output then opens a new window at a different place when the outputs
//! have different scales. One scale for the whole desktop makes a position that is read back open
//! the next window at the same place. macOS measures its desktop in points, which are these units
//! already.

use winit::dpi::{LogicalPosition, PhysicalPosition, Position};
use winit::monitor::MonitorHandle;
use zgui_geom::{Css, CssPx, Point, Rect, Size};

/// The height of the band at the top of a window that holds its title bar.
const TITLE_BAND: f32 = 32.0;
/// How much of the title band has to be on one output for the user to hold it.
const HELD_SPAN: f32 = 64.0;
/// The part of an output a window larger than the output is reduced to, which leaves space for
/// the window frame and a task bar.
const FIT: f32 = 0.9;

/// How the desktop's coordinates relate to CSS pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Desktop {
    /// Points, which macOS measures its desktop in.
    Points,
    /// Physical pixels at this scale.
    Scaled(f64),
}

impl Desktop {
    /// The desktop whose primary output is `primary`.
    pub(crate) fn new(primary: Option<&MonitorHandle>) -> Self {
        if cfg!(target_os = "macos") {
            return Self::Points;
        }
        // Reads and writes use the same scale, so a position read back is the same position for
        // any scale. One is the scale when there is no primary output to give one.
        Self::Scaled(
            primary
                .map(MonitorHandle::scale_factor)
                .filter(|scale| *scale > 0.0)
                .unwrap_or(1.0),
        )
    }

    /// `position` as winit takes it.
    pub(crate) fn to_winit(self, position: Point<CssPx, Css>) -> Position {
        match self {
            Self::Points => LogicalPosition::new(position.x.0, position.y.0).into(),
            Self::Scaled(scale) => PhysicalPosition::new(
                (f64::from(position.x.0) * scale).round() as i32,
                (f64::from(position.y.0) * scale).round() as i32,
            )
            .into(),
        }
    }

    /// The position winit reports for a window presented at `window_scale`.
    pub(crate) fn to_css(
        self,
        position: PhysicalPosition<i32>,
        window_scale: f64,
    ) -> Point<CssPx, Css> {
        // Winit reports points on macOS multiplied by the window's scale.
        let scale = match self {
            Self::Points => window_scale,
            Self::Scaled(scale) => scale,
        };
        let position: LogicalPosition<f64> = position.to_logical(scale);
        Point::new(CssPx(position.x as f32), CssPx(position.y as f32))
    }

    /// The output `monitor` is, measured in this desktop.
    pub(crate) fn output(self, monitor: &MonitorHandle) -> Output {
        let own = monitor.scale_factor();
        let own = if own > 0.0 { own } else { 1.0 };
        // Winit reports points on macOS multiplied by the output's own scale.
        let desktop = match self {
            Self::Points => own,
            Self::Scaled(scale) => scale,
        };
        let position = monitor.position();
        let extent = monitor.size();
        let css = |value: u32| CssPx((f64::from(value) / desktop) as f32);
        Output {
            area: Rect::new(
                Point::new(
                    CssPx((f64::from(position.x) / desktop) as f32),
                    CssPx((f64::from(position.y) / desktop) as f32),
                ),
                Size::new(css(extent.width), css(extent.height)),
            ),
            ratio: (own / desktop) as f32,
        }
    }
}

/// One output, as a window is placed on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Output {
    /// The area it covers, in the desktop's CSS pixels.
    pub(crate) area: Rect<CssPx, Css>,
    /// How many of the desktop's CSS pixels one CSS pixel of a window on this output covers.
    pub(crate) ratio: f32,
}

impl Output {
    /// Its extent in the CSS pixels a window on it is sized in.
    fn extent(self) -> Size<CssPx, Css> {
        Size::new(
            CssPx(self.area.width().0 / self.ratio),
            CssPx(self.area.height().0 / self.ratio),
        )
    }

    /// Whether enough of the title band of a window at `position` is on this output for the user
    /// to hold it.
    fn holds_title(self, position: Point<CssPx, Css>, size: Option<Size<CssPx, Css>>) -> bool {
        let width = size.map_or(HELD_SPAN, |size| size.width.0);
        let band = Rect::new(
            position,
            Size::new(CssPx(width * self.ratio), CssPx(TITLE_BAND * self.ratio)),
        );
        let held = HELD_SPAN.min(width) * self.ratio;
        band.intersection(self.area).is_some_and(|shown| {
            shown.width().0 >= held && shown.height().0 >= band.height().0 / 2.0
        })
    }
}

/// Where a window opens and how large.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placement {
    /// Where its top-left corner goes, when the application asked.
    pub(crate) position: Option<Point<CssPx, Css>>,
    /// Its content size, when the application asked.
    pub(crate) size: Option<Size<CssPx, Css>>,
}

impl Placement {
    /// The placement that keeps a window the user can reach on `outputs`.
    ///
    /// The desktop places a window whose title band is on no output, as when the output it was on
    /// is disconnected. A window larger than the output it opens on is made smaller, so the user
    /// can hold its edges. The desktop is expected to place a window on `primary`. With no primary
    /// output known, the desktop chooses the output and the size stays as asked.
    pub(crate) fn on(self, outputs: &[Output], primary: Option<Output>) -> Self {
        if outputs.is_empty() {
            return self;
        }
        let held = self.position.and_then(|position| {
            outputs
                .iter()
                .copied()
                .find(|output| output.holds_title(position, self.size))
        });
        let room = held.or(primary).map(Output::extent);
        Self {
            position: held.and(self.position),
            size: match (self.size, room) {
                (Some(size), Some(room)) => Some(fit(size, room)),
                (size, _) => size,
            },
        }
    }
}

/// `size`, with each side longer than that side of `room` reduced to a part of `room` that leaves
/// space for the window frame and a task bar.
fn fit(size: Size<CssPx, Css>, room: Size<CssPx, Css>) -> Size<CssPx, Css> {
    let side = |asked: CssPx, room: CssPx| {
        if asked.0 > room.0 {
            CssPx(room.0 * FIT)
        } else {
            asked
        }
    };
    Size::new(side(size.width, room.width), side(size.height, room.height))
}

#[cfg(test)]
mod tests {
    use super::{Desktop, Output, Placement};
    use winit::dpi::{PhysicalPosition, Position};
    use zgui_geom::{CssPx, Point, Rect, Size};

    fn output(x: f32, y: f32, width: f32, height: f32) -> Output {
        Output {
            area: Rect::new(
                Point::new(CssPx(x), CssPx(y)),
                Size::new(CssPx(width), CssPx(height)),
            ),
            ratio: 1.0,
        }
    }

    fn placement(x: f32, y: f32, width: f32, height: f32) -> Placement {
        Placement {
            position: Some(Point::new(CssPx(x), CssPx(y))),
            size: Some(Size::new(CssPx(width), CssPx(height))),
        }
    }

    #[test]
    fn a_window_on_an_output_opens_where_it_was() {
        let primary = output(0.0, 0.0, 1920.0, 1080.0);
        let second = output(1920.0, 0.0, 2560.0, 1440.0);
        let asked = placement(2100.0, 100.0, 1600.0, 900.0);

        assert_eq!(asked.on(&[primary, second], Some(primary)), asked);
    }

    #[test]
    fn the_title_band_is_measured_at_the_scale_of_each_output() {
        // The primary output is at scale 2 and the second at scale 1, so a window on the second
        // covers half as many of the desktop's CSS pixels as its own size. The band ends at 1900
        // there, before the second output starts.
        let primary = output(0.0, 0.0, 1920.0, 1080.0);
        let second = Output {
            ratio: 0.5,
            ..output(1920.0, 1080.0, 1920.0, 1080.0)
        };
        let asked = placement(1800.0, 1100.0, 200.0, 200.0);

        assert_eq!(asked.on(&[primary, second], Some(primary)).position, None);
    }

    #[test]
    fn a_window_larger_than_its_output_is_reduced_on_that_side() {
        let primary = output(0.0, 0.0, 1920.0, 1080.0);
        let asked = placement(100.0, 100.0, 1600.0, 1300.0);

        let placed = asked.on(&[primary], Some(primary));
        assert_eq!(placed.position, asked.position);
        assert_eq!(placed.size, Some(Size::new(CssPx(1600.0), CssPx(972.0))));
    }

    #[test]
    fn with_no_primary_output_the_desktop_chooses_and_the_size_stays() {
        let second = output(1920.0, 0.0, 1280.0, 720.0);
        let asked = Placement {
            position: None,
            size: Some(Size::new(CssPx(2400.0), CssPx(1300.0))),
        };

        assert_eq!(asked.on(&[second], None), asked);
    }

    #[test]
    fn a_window_on_a_disconnected_output_is_placed_by_the_desktop_at_a_size_that_fits() {
        let primary = output(0.0, 0.0, 1920.0, 1080.0);
        let asked = placement(2100.0, 100.0, 2400.0, 1300.0);

        let placed = asked.on(&[primary], Some(primary));
        assert_eq!(placed.position, None);
        assert_eq!(placed.size, Some(Size::new(CssPx(1728.0), CssPx(972.0))));
    }

    #[test]
    fn a_minimized_windows_position_is_placed_by_the_desktop() {
        // Windows reports a minimized window at -32000, -32000.
        let primary = output(0.0, 0.0, 1920.0, 1080.0);
        let asked = placement(-32000.0, -32000.0, 1200.0, 800.0);

        assert_eq!(asked.on(&[primary], Some(primary)).position, None);
    }

    #[test]
    fn a_window_whose_title_band_is_above_every_output_is_placed_by_the_desktop() {
        let primary = output(0.0, 0.0, 1920.0, 1080.0);
        let asked = placement(100.0, -40.0, 1200.0, 800.0);

        assert_eq!(asked.on(&[primary], Some(primary)).position, None);
    }

    #[test]
    fn a_window_with_its_title_band_at_the_edge_of_an_output_stays() {
        let primary = output(0.0, 0.0, 1920.0, 1080.0);
        let asked = placement(1800.0, 1050.0, 1200.0, 800.0);

        assert_eq!(asked.on(&[primary], Some(primary)).position, asked.position);
    }

    #[test]
    fn with_no_outputs_known_a_window_opens_as_asked() {
        let asked = placement(-32000.0, -32000.0, 1200.0, 800.0);
        assert_eq!(asked.on(&[], None), asked);
    }

    #[test]
    fn a_position_read_back_opens_the_next_window_at_the_same_pixel() {
        let desktop = Desktop::Scaled(1.5);
        let reported = PhysicalPosition::new(3001, -17);

        // The window's own scale differs from the primary output's, and is not used.
        let read = desktop.to_css(reported, 1.0);
        let Position::Physical(written) = desktop.to_winit(read) else {
            panic!("a scaled desktop takes physical positions");
        };
        assert_eq!(written, reported);
    }
}
