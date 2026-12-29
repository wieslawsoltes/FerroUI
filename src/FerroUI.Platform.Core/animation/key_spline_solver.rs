// Ported from WPF open-source code.
// https://github.com/dotnet/wpf/blob/ae1790531c3b993b56eba8b1f0dd395a3ed7de75/src/Microsoft.DotNet.Wpf/src/PresentationCore/System/Windows/Media/Animation/KeySpline.cs

/// 1/3 the desired accuracy in X.
const ACCURACY: f64 = 0.001;
/// Computational zero.
const FUZZ: f64 = 0.000001;

/// The curve of a cubic Bezier key spline with fixed control points, as a plain value.
///
/// A key spline is an object of the UI thread; a spline easing that a key
/// frame animation of the compositor uses is evaluated on the render thread
/// with this solver. It is the same algorithm, with the same search state
/// (the parameter of the most recent progress is the next first guess).
#[derive(Clone, Copy, Debug)]
pub struct KeySplineSolver {
    is_specified: bool,
    parameter: f64,
    bx: f64,
    cx: f64,
    cx_bx: f64,
    three_cx: f64,
    by: f64,
    cy: f64,
}

impl KeySplineSolver {
    /// Creates the solver of the curve with the given control points.
    #[inline]
    pub fn new(x1: f64, y1: f64, x2: f64, y2: f64) -> Self {
        let bx = 3.0 * x1;
        let cx = 3.0 * x2;
        Self {
            // This curve would have no effect on the progress.
            is_specified: !(x1 == 0.0 && y1 == 0.0 && x2 == 1.0 && y2 == 1.0),
            parameter: 0.0,
            bx,
            cx,
            cx_bx: 2.0 * (cx - bx),
            three_cx: 3.0 - cx,
            by: 3.0 * y1,
            cy: 3.0 * y2,
        }
    }

    /// Evaluates a 1D cubic Bezier polynomial `b*t*(1-t)^2 + c*t^2*(1-t) + t^3`.
    #[inline]
    pub fn get_bezier_value(b: f64, c: f64, t: f64) -> f64 {
        let s = 1.0 - t;
        let t2 = t * t;
        b * t * s * s + c * t2 * s + t2 * t
    }

    /// Calculates the spline progress from a linear progress.
    #[inline]
    pub fn get_spline_progress(&mut self, linear_progress: f64) -> f64 {
        if !self.is_specified {
            linear_progress
        } else {
            self.set_parameter_from_x(linear_progress);
            Self::get_bezier_value(self.by, self.cy, self.parameter)
        }
    }

    #[inline]
    fn get_x_and_dx(&self, t: f64) -> (f64, f64) {
        let s = 1.0 - t;
        let t2 = t * t;
        let s2 = s * s;

        let x = self.bx * t * s2 + self.cx * t2 * s + t2 * t;
        let dx = self.bx * s2 + self.cx_bx * s * t + self.three_cx * t2;
        (x, dx)
    }

    fn set_parameter_from_x(&mut self, time: f64) {
        let mut bottom = 0.0;
        let mut top = 1.0;

        if time == 0.0 {
            self.parameter = 0.0;
        } else if time == 1.0 {
            self.parameter = 1.0;
        } else {
            let mut parameter = self.parameter;

            while top - bottom > FUZZ {
                let (x, dx) = self.get_x_and_dx(parameter);
                let absdx = dx.abs();

                if x > time {
                    top = parameter;
                } else {
                    bottom = parameter;
                }

                if (x - time).abs() < ACCURACY * absdx {
                    break;
                }

                if absdx > FUZZ {
                    let next = parameter - (x - time) / dx;

                    if next >= top {
                        parameter = (parameter + top) / 2.0;
                    } else if next <= bottom {
                        parameter = (parameter + bottom) / 2.0;
                    } else {
                        parameter = next;
                    }
                } else {
                    parameter = (bottom + top) / 2.0;
                }
            }

            self.parameter = parameter;
        }
    }
}
