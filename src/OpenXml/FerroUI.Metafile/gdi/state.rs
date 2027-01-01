//! The state of a device context that is saved and restored, and its coordinates.

use super::objects::{Brush, LogFont, Pen, BLACK, WHITE};
use crate::region::Region;
use ferroui_geometry::{Matrix, Point};
use ferroui_graphics_contracts::Color;
use std::rc::Rc;

/// The size of the device that the units of length are measured with.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DeviceSize {
    pub pixels: Point,
    pub millimeters: Point,
}

pub(crate) mod map_mode {
    pub const TEXT: u32 = 1;
    pub const LOW_METRIC: u32 = 2;
    pub const HIGH_METRIC: u32 = 3;
    pub const LOW_ENGLISH: u32 = 4;
    pub const HIGH_ENGLISH: u32 = 5;
    pub const TWIPS: u32 = 6;
    pub const ISOTROPIC: u32 = 7;
    pub const ANISOTROPIC: u32 = 8;
}

/// The units of a map mode in a millimeter.
pub(crate) fn units_per_millimeter(mode: u32) -> Option<f64> {
    Some(match mode {
        map_mode::LOW_METRIC => 10.0,
        map_mode::HIGH_METRIC => 100.0,
        map_mode::LOW_ENGLISH => 100.0 / 25.4,
        map_mode::HIGH_ENGLISH => 1000.0 / 25.4,
        map_mode::TWIPS => 1440.0 / 25.4,
        _ => return None,
    })
}

#[derive(Clone, Debug)]
pub(crate) struct State {
    pub map_mode: u32,
    pub window_origin: Point,
    pub window_size: Point,
    pub view_origin: Point,
    pub view_size: Point,
    pub world: Matrix,
    /// The current position, in logical coordinates.
    pub position: Point,
    pub pen: Rc<Pen>,
    pub brush: Brush,
    pub font: Rc<LogFont>,
    pub palette: Rc<Vec<Color>>,
    pub text_color: Color,
    pub back_color: Color,
    pub is_opaque: bool,
    pub mix: u32,
    pub winding: bool,
    pub text_align: u32,
    /// The room behind each character, and behind each space.
    pub char_extra: f64,
    pub space_extra: f64,
    pub miter_limit: f64,
    pub is_clockwise: bool,
    pub brush_origin: Point,
    /// In the coordinates of the picture.
    pub clip: Rc<Region>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            map_mode: map_mode::TEXT,
            window_origin: Point::default(),
            window_size: Point::new(1.0, 1.0),
            view_origin: Point::default(),
            view_size: Point::new(1.0, 1.0),
            world: Matrix::IDENTITY,
            position: Point::default(),
            pen: Rc::new(Pen::simple(Pen::SOLID, 0.0, BLACK)),
            brush: Brush::Solid(WHITE),
            font: Rc::default(),
            palette: Rc::default(),
            text_color: BLACK,
            back_color: WHITE,
            is_opaque: true,
            mix: super::COPY_PEN,
            winding: false,
            text_align: 0,
            char_extra: 0.0,
            space_extra: 0.0,
            miter_limit: 10.0,
            is_clockwise: false,
            brush_origin: Point::default(),
            clip: Rc::new(Region::All),
        }
    }
}

impl State {
    /// The sizes of a device unit for one on the page.
    fn page_scale(&self) -> Point {
        let part = |view: f64, window: f64| {
            let scale = view / window;
            if scale.is_finite() && scale != 0.0 {
                scale
            } else {
                1.0
            }
        };
        let (x, y) = (
            part(self.view_size.x, self.window_size.x),
            part(self.view_size.y, self.window_size.y),
        );
        if self.map_mode == map_mode::ISOTROPIC {
            let scale = x.abs().min(y.abs());
            return Point::new(scale.copysign(x), scale.copysign(y));
        }
        Point::new(x, y)
    }

    /// From the page to the device.
    pub fn page(&self) -> Matrix {
        let scale = self.page_scale();
        Matrix::new(
            scale.x,
            0.0,
            0.0,
            scale.y,
            self.view_origin.x - self.window_origin.x * scale.x,
            self.view_origin.y - self.window_origin.y * scale.y,
        )
    }

    /// From logical coordinates to the device.
    pub fn matrix(&self) -> Matrix {
        self.world * self.page()
    }

    /// The map mode with the sizes it begins with.
    pub fn set_map_mode(&mut self, mode: u32, device: DeviceSize) {
        let (pixels, size) = (device.pixels, device.millimeters);
        match mode {
            map_mode::TEXT => {
                self.window_size = Point::new(1.0, 1.0);
                self.view_size = Point::new(1.0, 1.0);
            }
            map_mode::ANISOTROPIC => {}
            _ => {
                let Some(units) = units_per_millimeter(if mode == map_mode::ISOTROPIC {
                    map_mode::LOW_METRIC
                } else {
                    mode
                }) else {
                    return;
                };
                self.window_size = Point::new(size.x * units, size.y * units);
                self.view_size = Point::new(pixels.x, -pixels.y);
            }
        }
        self.map_mode = mode;
    }

    fn has_free_sizes(&self) -> bool {
        matches!(self.map_mode, map_mode::ISOTROPIC | map_mode::ANISOTROPIC)
    }

    pub fn set_window_size(&mut self, x: f64, y: f64) {
        if self.has_free_sizes() && x != 0.0 && y != 0.0 {
            self.window_size = Point::new(x, y);
        }
    }

    pub fn set_view_size(&mut self, x: f64, y: f64) {
        if self.has_free_sizes() && x != 0.0 && y != 0.0 {
            self.view_size = Point::new(x, y);
        }
    }

    /// Multiplies a size with two fractions.
    pub fn scaled(size: Point, [xn, xd, yn, yd]: [f64; 4]) -> Option<Point> {
        let result = Point::new(size.x * xn / xd, size.y * yn / yd);
        (result.x.is_finite() && result.y.is_finite() && result.x != 0.0 && result.y != 0.0)
            .then_some(result)
    }
}
