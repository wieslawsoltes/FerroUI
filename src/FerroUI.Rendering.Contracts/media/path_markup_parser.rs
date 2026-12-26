use crate::media::{FillRule, SweepDirection};
use crate::platform::IGeometryContext;
use crate::utilities::span_helpers::parse_double;
use crate::utilities::FormatError;
use crate::{Point, Size};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Command {
    None,
    FillRule,
    Move,
    Line,
    HorizontalLine,
    VerticalLine,
    CubicBezierCurve,
    QuadraticBezierCurve,
    SmoothCubicBezierCurve,
    SmoothQuadraticBezierCurve,
    Arc,
    Close,
}

fn command_from_char(c: char) -> Option<Command> {
    Some(match c {
        'F' => Command::FillRule,
        'M' => Command::Move,
        'L' => Command::Line,
        'H' => Command::HorizontalLine,
        'V' => Command::VerticalLine,
        'Q' => Command::QuadraticBezierCurve,
        'T' => Command::SmoothQuadraticBezierCurve,
        'C' => Command::CubicBezierCurve,
        'S' => Command::SmoothCubicBezierCurve,
        'A' => Command::Arc,
        'Z' => Command::Close,
        _ => return None,
    })
}

/// Parses a path markup string.
pub struct PathMarkupParser<'a> {
    geometry_context: Option<&'a mut dyn IGeometryContext>,
    current_point: Point,
    begin_figure_point: Option<Point>,
    previous_control_point: Option<Point>,
    is_open: bool,
    is_disposed: bool,
}

impl<'a> PathMarkupParser<'a> {
    /// Creates a parser that draws into `geometry_context`.
    pub fn new(geometry_context: &'a mut dyn IGeometryContext) -> Self {
        Self {
            geometry_context: Some(geometry_context),
            current_point: Point::default(),
            begin_figure_point: None,
            previous_control_point: None,
            is_open: false,
            is_disposed: false,
        }
    }

    /// Releases the geometry context. Using the parser afterwards panics.
    pub fn dispose(&mut self) {
        if self.is_disposed {
            return;
        }

        self.geometry_context = None;
        self.is_disposed = true;
    }

    fn context(&mut self) -> &mut dyn IGeometryContext {
        match self.geometry_context.as_deref_mut() {
            Some(context) if !self.is_disposed => context,
            _ => panic!("PathMarkupParser is disposed"),
        }
    }

    fn mirror_control_point(control_point: Point, center: Point) -> Point {
        let dir = control_point - center;
        center + -dir
    }

    /// Parses the specified path data and writes the result to the geometry
    /// context of this instance.
    pub fn parse(&mut self, path_data: &str) -> Result<(), FormatError> {
        let _ = self.context();

        let mut span = path_data;
        self.current_point = Point::default();
        let mut previous_command = Command::None;

        while !span.is_empty() {
            let Some((command, relative)) = read_command(&mut span)? else {
                break;
            };

            let mut initial_command = true;

            loop {
                if !initial_command {
                    span = read_separator(span);
                }

                let continues_curve = match command {
                    Command::SmoothCubicBezierCurve => matches!(
                        previous_command,
                        Command::CubicBezierCurve | Command::SmoothCubicBezierCurve
                    ),
                    Command::SmoothQuadraticBezierCurve => matches!(
                        previous_command,
                        Command::QuadraticBezierCurve | Command::SmoothQuadraticBezierCurve
                    ),
                    _ => false,
                };
                if !continues_curve {
                    self.previous_control_point = None;
                }
                match command {
                    Command::None => {}
                    Command::FillRule => self.set_fill_rule(&mut span)?,
                    Command::Move => self.add_move(&mut span, relative)?,
                    Command::Line => self.add_line(&mut span, relative)?,
                    Command::HorizontalLine => self.add_horizontal_line(&mut span, relative)?,
                    Command::VerticalLine => self.add_vertical_line(&mut span, relative)?,
                    Command::CubicBezierCurve => self.add_cubic_bezier_curve(&mut span, relative)?,
                    Command::QuadraticBezierCurve => self.add_quadratic_bezier_curve(&mut span, relative)?,
                    Command::SmoothCubicBezierCurve => self.add_smooth_cubic_bezier_curve(&mut span, relative)?,
                    Command::SmoothQuadraticBezierCurve => {
                        self.add_smooth_quadratic_bezier_curve(&mut span, relative)?
                    }
                    Command::Arc => self.add_arc(&mut span, relative)?,
                    Command::Close => self.close_figure(),
                }

                previous_command = command;
                initial_command = false;

                if command == Command::Close || !peek_argument(span) {
                    break;
                }
            }
        }

        if self.is_open {
            self.context().end_figure(false);
        }

        Ok(())
    }

    fn create_figure(&mut self) {
        if self.is_open {
            self.context().end_figure(false);
        }

        let current_point = self.current_point;
        self.context().begin_figure(current_point, true);

        self.begin_figure_point = Some(current_point);

        self.is_open = true;
    }

    fn set_fill_rule(&mut self, span: &mut &str) -> Result<(), FormatError> {
        let fill_rule = match read_argument(span) {
            Some(fill_rule) if fill_rule.len() == 1 => fill_rule,
            _ => return Err(FormatError::new("Invalid fill rule.")),
        };

        let rule = match fill_rule {
            "0" => FillRule::EvenOdd,
            "1" => FillRule::NonZero,
            _ => return Err(FormatError::new("Invalid fill rule")),
        };

        self.context().set_fill_rule(rule);
        Ok(())
    }

    fn close_figure(&mut self) {
        if self.is_open {
            self.context().end_figure(true);
            if let Some(begin_figure_point) = self.begin_figure_point.take() {
                self.current_point = begin_figure_point;
            }
        }

        self.is_open = false;
    }

    fn add_move(&mut self, span: &mut &str, relative: bool) -> Result<(), FormatError> {
        let current_point =
            if relative { read_relative_point(span, self.current_point)? } else { read_point(span)? };

        self.current_point = current_point;

        self.create_figure();

        while peek_argument(span) {
            *span = read_separator(span);

            self.add_line(span, relative)?;
        }

        Ok(())
    }

    fn add_line(&mut self, span: &mut &str, relative: bool) -> Result<(), FormatError> {
        let next = if relative { read_relative_point(span, self.current_point)? } else { read_point(span)? };

        if !self.is_open {
            self.create_figure();
        }

        self.context().line_to(next, true);

        self.current_point = next;
        Ok(())
    }

    fn add_horizontal_line(&mut self, span: &mut &str, relative: bool) -> Result<(), FormatError> {
        let value = read_double(span)?;
        let next = if relative {
            Point::new(self.current_point.x + value, self.current_point.y)
        } else {
            self.current_point.with_x(value)
        };

        if !self.is_open {
            self.create_figure();
        }

        self.context().line_to(next, true);

        self.current_point = next;
        Ok(())
    }

    fn add_vertical_line(&mut self, span: &mut &str, relative: bool) -> Result<(), FormatError> {
        let value = read_double(span)?;
        let next = if relative {
            Point::new(self.current_point.x, self.current_point.y + value)
        } else {
            self.current_point.with_y(value)
        };

        if !self.is_open {
            self.create_figure();
        }

        self.context().line_to(next, true);

        self.current_point = next;
        Ok(())
    }

    fn read_command_point(&self, span: &mut &str, relative: bool) -> Result<Point, FormatError> {
        if relative {
            read_relative_point(span, self.current_point)
        } else {
            read_point(span)
        }
    }

    fn add_cubic_bezier_curve(&mut self, span: &mut &str, relative: bool) -> Result<(), FormatError> {
        let point1 = self.read_command_point(span, relative)?;

        *span = read_separator(span);

        let point2 = self.read_command_point(span, relative)?;

        self.previous_control_point = Some(point2);

        *span = read_separator(span);

        let point3 = self.read_command_point(span, relative)?;

        if !self.is_open {
            self.create_figure();
        }

        self.context().cubic_bezier_to(point1, point2, point3, true);

        self.current_point = point3;
        Ok(())
    }

    fn add_quadratic_bezier_curve(&mut self, span: &mut &str, relative: bool) -> Result<(), FormatError> {
        let start = self.read_command_point(span, relative)?;

        self.previous_control_point = Some(start);

        *span = read_separator(span);

        let end = self.read_command_point(span, relative)?;

        if !self.is_open {
            self.create_figure();
        }

        self.context().quadratic_bezier_to(start, end, true);

        self.current_point = end;
        Ok(())
    }

    fn add_smooth_cubic_bezier_curve(&mut self, span: &mut &str, relative: bool) -> Result<(), FormatError> {
        let point2 = self.read_command_point(span, relative)?;

        *span = read_separator(span);

        let end = self.read_command_point(span, relative)?;

        if !self.is_open {
            self.create_figure();
        }

        let point1 = self
            .previous_control_point
            .map(|point| Self::mirror_control_point(point, self.current_point))
            .unwrap_or(self.current_point);
        self.context().cubic_bezier_to(point1, point2, end, true);

        self.previous_control_point = Some(point2);

        self.current_point = end;
        Ok(())
    }

    fn add_smooth_quadratic_bezier_curve(&mut self, span: &mut &str, relative: bool) -> Result<(), FormatError> {
        let end = self.read_command_point(span, relative)?;

        if !self.is_open {
            self.create_figure();
        }

        let control_point = self
            .previous_control_point
            .map(|point| Self::mirror_control_point(point, self.current_point))
            .unwrap_or(self.current_point);
        self.context().quadratic_bezier_to(control_point, end, true);

        self.previous_control_point = Some(control_point);
        self.current_point = end;
        Ok(())
    }

    fn add_arc(&mut self, span: &mut &str, relative: bool) -> Result<(), FormatError> {
        let size = read_size(span)?;

        *span = read_separator(span);

        let rotation_angle = read_double(span)?;
        *span = read_separator(span);
        let is_large_arc = read_bool(span)?;

        *span = read_separator(span);

        let sweep_direction =
            if read_bool(span)? { SweepDirection::Clockwise } else { SweepDirection::CounterClockwise };

        *span = read_separator(span);

        let end = self.read_command_point(span, relative)?;

        if !self.is_open {
            self.create_figure();
        }

        self.context().arc_to(end, size, rotation_angle, is_large_arc, sweep_direction, true);

        self.current_point = end;
        Ok(())
    }
}

fn peek_argument(span: &str) -> bool {
    let span = skip_whitespace(span);

    match span.chars().next() {
        Some(c) => matches!(c, ',' | '-' | '+' | '.') || c.is_ascii_digit(),
        None => false,
    }
}

/// Reads one numeric argument off the front of `remaining`. All inspected
/// characters are ASCII, so the byte offsets are character boundaries.
fn read_argument<'s>(remaining: &mut &'s str) -> Option<&'s str> {
    *remaining = skip_whitespace(remaining);
    if remaining.is_empty() {
        return None;
    }

    let bytes = remaining.as_bytes();
    let mut i = usize::from(matches!(bytes[0], b'-' | b'+'));
    let integer_start = i;
    while bytes.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    let mut has_digits = i != integer_start;

    if bytes.get(i) == Some(&b'.') {
        i += 1;
        let fraction_start = i;
        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        has_digits |= i != fraction_start;
    }
    if !has_digits {
        return None;
    }

    if matches!(bytes.get(i), Some(b'E' | b'e')) {
        i += 1;
        if matches!(bytes.get(i), Some(b'-' | b'+')) {
            i += 1;
        }
        let exponent_start = i;
        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        if i == exponent_start {
            return None;
        }
    }
    let (argument, rest) = remaining.split_at(i);
    *remaining = rest;
    Some(argument)
}

fn read_separator(span: &str) -> &str {
    let span = skip_whitespace(span);
    span.strip_prefix(',').unwrap_or(span)
}

fn skip_whitespace(span: &str) -> &str {
    span.trim_start_matches(char::is_whitespace)
}

fn read_bool(span: &mut &str) -> Result<bool, FormatError> {
    *span = skip_whitespace(span);

    let mut chars = span.chars();
    let Some(c) = chars.next() else {
        return Err(FormatError::new("Invalid bool rule."));
    };

    *span = chars.as_str();

    match c {
        '0' => Ok(false),
        '1' => Ok(true),
        _ => Err(FormatError::new("Invalid bool rule")),
    }
}

fn read_double(span: &mut &str) -> Result<f64, FormatError> {
    let Some(double_value) = read_argument(span) else {
        return Err(FormatError::new("Invalid double value"));
    };

    parse_double(double_value).ok_or_else(|| FormatError::invalid_input(double_value))
}

fn read_size(span: &mut &str) -> Result<Size, FormatError> {
    let width = read_double(span)?;
    *span = read_separator(span);
    let height = read_double(span)?;
    Ok(Size::new(width, height))
}

fn read_point(span: &mut &str) -> Result<Point, FormatError> {
    let x = read_double(span)?;
    *span = read_separator(span);
    let y = read_double(span)?;
    Ok(Point::new(x, y))
}

fn read_relative_point(span: &mut &str, origin: Point) -> Result<Point, FormatError> {
    let x = read_double(span)?;
    *span = read_separator(span);
    let y = read_double(span)?;
    Ok(Point::new(origin.x + x, origin.y + y))
}

fn read_command(span: &mut &str) -> Result<Option<(Command, bool)>, FormatError> {
    *span = skip_whitespace(span);
    let mut chars = span.chars();
    let Some(c) = chars.next() else {
        return Ok(None);
    };

    let Some(command) = c.to_uppercase().next().and_then(command_from_char) else {
        return Err(FormatError::from_string(format!("Unexpected path command '{c}'.")));
    };

    let relative = c.is_lowercase();
    *span = chars.as_str();
    Ok(Some((command, relative)))
}

