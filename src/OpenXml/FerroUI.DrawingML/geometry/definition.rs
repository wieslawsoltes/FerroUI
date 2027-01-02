//! Shape geometry as the standard defines it: guides (named formulas), adjust handles,
//! connection sites, a text rectangle and paths whose numbers are guides
//! (ECMA-376 Part 1, 20.1.9).
//!
//! A [`GeometryDefinition`] is what a preset shape and a custom geometry have in common. It is
//! independent of a size; [`GeometryDefinition::evaluate`] gives the outlines for one.

use super::{AdjustHandle, ConnectionSite, HandleAxis, PathCommand, PathFill, ShapeGeometry, ShapePath};
use ferroui_geometry::{Point, Rect};
use std::f64::consts::PI;
use std::fmt;

/// A degree is 60,000 units of an angle.
const ANGLE_TO_RADIANS: f64 = PI / (180.0 * 60_000.0);

/// The operations of a guide formula (20.1.9.11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum FormulaOp {
    /// `val x`
    Value,
    /// `*/ x y z` = x · y / z
    MultiplyDivide,
    /// `+- x y z` = x + y − z
    AddSubtract,
    /// `+/ x y z` = (x + y) / z
    AddDivide,
    /// `?: x y z` = y when x > 0, else z
    IfElse,
    /// `abs x`
    Absolute,
    /// `at2 x y`: the angle of the vector (x, y)
    ArcTangent,
    /// `cat2 x y z` = x · cos(at2(y, z))
    CosineArcTangent,
    /// `cos x y` = x · cos(y)
    Cosine,
    /// `max x y`
    Maximum,
    /// `min x y`
    Minimum,
    /// `mod x y z` = √(x² + y² + z²)
    Modulus,
    /// `pin x y z`: y limited to x ..= z
    Pin,
    /// `sat2 x y z` = x · sin(at2(y, z))
    SineArcTangent,
    /// `sin x y` = x · sin(y)
    Sine,
    /// `sqrt x`
    SquareRoot,
    /// `tan x y` = x · tan(y)
    Tangent,
}

impl FormulaOp {
    const ALL: [(FormulaOp, &'static str, usize); 17] = [
        (FormulaOp::Value, "val", 1),
        (FormulaOp::MultiplyDivide, "*/", 3),
        (FormulaOp::AddSubtract, "+-", 3),
        (FormulaOp::AddDivide, "+/", 3),
        (FormulaOp::IfElse, "?:", 3),
        (FormulaOp::Absolute, "abs", 1),
        (FormulaOp::ArcTangent, "at2", 2),
        (FormulaOp::CosineArcTangent, "cat2", 3),
        (FormulaOp::Cosine, "cos", 2),
        (FormulaOp::Maximum, "max", 2),
        (FormulaOp::Minimum, "min", 2),
        (FormulaOp::Modulus, "mod", 3),
        (FormulaOp::Pin, "pin", 3),
        (FormulaOp::SineArcTangent, "sat2", 3),
        (FormulaOp::Sine, "sin", 2),
        (FormulaOp::SquareRoot, "sqrt", 1),
        (FormulaOp::Tangent, "tan", 2),
    ];

    /// The name of the operation in a formula.
    pub fn name(self) -> &'static str {
        Self::ALL[self as usize].1
    }

    /// How many arguments the operation reads.
    pub fn argument_count(self) -> usize {
        Self::ALL[self as usize].2
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().find(|(_, known, _)| *known == name).map(|(op, _, _)| *op)
    }

    fn apply(self, x: f64, y: f64, z: f64) -> f64 {
        // The definitions divide by guides that are zero for a shape without an extent: such a
        // part of the shape is empty, not infinite.
        let divide = |a: f64, b: f64| if b == 0.0 { 0.0 } else { a / b };
        match self {
            FormulaOp::Value => x,
            FormulaOp::MultiplyDivide => divide(x * y, z),
            FormulaOp::AddSubtract => x + y - z,
            FormulaOp::AddDivide => divide(x + y, z),
            FormulaOp::IfElse => {
                if x > 0.0 {
                    y
                } else {
                    z
                }
            }
            FormulaOp::Absolute => x.abs(),
            FormulaOp::ArcTangent => y.atan2(x) / ANGLE_TO_RADIANS,
            FormulaOp::CosineArcTangent => x * z.atan2(y).cos(),
            FormulaOp::Cosine => x * (y * ANGLE_TO_RADIANS).cos(),
            FormulaOp::Maximum => x.max(y),
            FormulaOp::Minimum => x.min(y),
            FormulaOp::Modulus => (x * x + y * y + z * z).sqrt(),
            // Not `clamp`: the limits of a very flat shape can cross, and the lower one wins.
            FormulaOp::Pin => {
                if y < x {
                    x
                } else if y > z {
                    z
                } else {
                    y
                }
            }
            FormulaOp::SineArcTangent => x * z.atan2(y).sin(),
            FormulaOp::Sine => x * (y * ANGLE_TO_RADIANS).sin(),
            FormulaOp::SquareRoot => x.max(0.0).sqrt(),
            FormulaOp::Tangent => x * (y * ANGLE_TO_RADIANS).tan(),
        }
    }
}

/// The names of the values every formula can use (20.1.10.56, `ST_ShapeType` guides), in the
/// order of their encoding.
const BUILTINS: [&str; 44] = [
    "l", "t", "r", "b", "w", "h", "hc", "vc", "ls", "ss", "wd2", "wd3", "wd4", "wd5", "wd6", "wd8", "wd10", "wd12",
    "wd16", "wd32", "hd2", "hd3", "hd4", "hd5", "hd6", "hd8", "hd10", "hd12", "hd16", "hd32", "ssd2", "ssd4", "ssd6",
    "ssd8", "ssd16", "ssd32", "cd2", "cd3", "cd4", "cd8", "3cd4", "3cd8", "5cd8", "7cd8",
];

fn builtin_value(index: u8, width: f64, height: f64) -> f64 {
    const CIRCLE: f64 = 21_600_000.0;
    let short = width.min(height);
    match BUILTINS[usize::from(index)] {
        "l" | "t" => 0.0,
        "r" | "w" => width,
        "b" | "h" => height,
        "hc" => width / 2.0,
        "vc" => height / 2.0,
        "ls" => width.max(height),
        "ss" => short,
        "cd2" => CIRCLE / 2.0,
        "cd3" => CIRCLE / 3.0,
        "cd4" => CIRCLE / 4.0,
        "cd8" => CIRCLE / 8.0,
        "3cd4" => CIRCLE * 3.0 / 4.0,
        "3cd8" => CIRCLE * 3.0 / 8.0,
        "5cd8" => CIRCLE * 5.0 / 8.0,
        "7cd8" => CIRCLE * 7.0 / 8.0,
        // What is left is a side divided by the number after the `d`.
        name => {
            let (side, divisor) = name.split_once('d').unwrap_or((name, "1"));
            let divisor: f64 = divisor.parse().unwrap_or(1.0);
            match side {
                "w" => width / divisor,
                "h" => height / divisor,
                _ => short / divisor,
            }
        }
    }
}

/// A number of a definition: a literal, one of the built-in values, or a guide before it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Operand {
    Number(f64),
    Builtin(u8),
    Guide(u16),
}

impl Operand {
    const ZERO: Operand = Operand::Number(0.0);

    #[inline]
    fn value(self, scope: &Scope<'_>) -> f64 {
        match self {
            Operand::Number(number) => number,
            Operand::Builtin(index) => builtin_value(index, scope.width, scope.height),
            Operand::Guide(index) => scope.values.get(usize::from(index)).copied().unwrap_or(0.0),
        }
    }
}

struct Scope<'a> {
    width: f64,
    height: f64,
    values: &'a [f64],
}

/// A named formula.
#[derive(Clone, Debug, PartialEq)]
pub struct Guide {
    pub name: Box<str>,
    pub op: FormulaOp,
    pub arguments: [Operand; 3],
}

/// The limits of one direction in which a handle moves an adjust value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HandleRange {
    /// The index of the adjust value.
    pub adjust: u16,
    pub minimum: Operand,
    pub maximum: Operand,
}

/// An adjust handle (20.1.9.1 and 20.1.9.2).
#[derive(Clone, Debug, PartialEq)]
pub struct HandleDefinition {
    /// Whether the handle moves by radius and angle, not by x and y.
    pub is_polar: bool,
    /// The x direction, or the radius.
    pub first: Option<HandleRange>,
    /// The y direction, or the angle.
    pub second: Option<HandleRange>,
    pub position: (Operand, Operand),
}

/// A point of a path.
pub type PointDefinition = (Operand, Operand);

/// A command of a path (20.1.9.14 and the elements under it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CommandDefinition {
    MoveTo(PointDefinition),
    LineTo(PointDefinition),
    ArcTo { width_radius: Operand, height_radius: Operand, start: Operand, sweep: Operand },
    QuadraticTo([PointDefinition; 2]),
    CubicTo([PointDefinition; 3]),
    Close,
}

/// A path of a shape (20.1.9.15).
#[derive(Clone, Debug, PartialEq)]
pub struct PathDefinition {
    pub fill: PathFill,
    pub is_stroked: bool,
    pub is_extrusion_allowed: bool,
    /// The size of the coordinate space of the path; zero takes the size of the shape.
    pub width: f64,
    pub height: f64,
    pub commands: Vec<CommandDefinition>,
}

/// The geometry of a shape before it has a size.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GeometryDefinition {
    /// The adjust values first, then the other guides, in the order they are calculated.
    pub guides: Vec<Guide>,
    pub adjust_count: usize,
    pub handles: Vec<HandleDefinition>,
    /// The angle and the place of each connection site.
    pub connections: Vec<(Operand, PointDefinition)>,
    /// Left, top, right, bottom; the whole shape when there is none.
    pub text_rectangle: Option<[Operand; 4]>,
    pub paths: Vec<PathDefinition>,
}

/// Why a formula or a number of a custom geometry cannot be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeometryError(String);

impl fmt::Display for GeometryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid shape geometry: {}", self.0)
    }
}

impl std::error::Error for GeometryError {}

impl GeometryDefinition {
    /// The adjust values of the definition, by name, as the shape has them without changes.
    pub fn adjusts(&self) -> impl Iterator<Item = &Guide> {
        self.guides[..self.adjust_count].iter()
    }

    /// Adds an adjust value or a guide. Adjust values come before all other guides.
    pub fn add_guide(&mut self, name: &str, formula: &str, is_adjust: bool) -> Result<(), GeometryError> {
        let mut tokens = formula.split_ascii_whitespace();
        let op = tokens
            .next()
            .and_then(FormulaOp::from_name)
            .ok_or_else(|| GeometryError(format!("the formula `{formula}` of the guide `{name}`")))?;
        let mut arguments = [Operand::ZERO; 3];
        // A missing argument is zero and one too many is not read: files have both, the
        // definitions of the standard themselves the second.
        for argument in &mut arguments[..op.argument_count()] {
            if let Some(token) = tokens.next() {
                *argument = self.operand(token);
            }
        }
        if self.guides.len() >= usize::from(u16::MAX) {
            return Err(GeometryError("too many guides".into()));
        }
        self.guides.push(Guide { name: name.into(), op, arguments });
        if is_adjust {
            self.adjust_count = self.guides.len();
        }
        Ok(())
    }

    /// What `token` stands for after the guides added so far: the latest guide of the name, a
    /// built-in value or a number. A name nothing defines is zero.
    pub fn operand(&self, token: &str) -> Operand {
        if let Some(index) = self.guides.iter().rposition(|guide| &*guide.name == token) {
            return Operand::Guide(index as u16);
        }
        if let Some(index) = BUILTINS.iter().position(|name| *name == token) {
            return Operand::Builtin(index as u8);
        }
        Operand::Number(token.parse().ok().filter(|number: &f64| number.is_finite()).unwrap_or(0.0))
    }

    /// How an operand is written in a formula or a path.
    pub(super) fn operand_name(&self, operand: Operand) -> String {
        match operand {
            Operand::Number(number) => (number.round() as i64).to_string(),
            Operand::Builtin(index) => BUILTINS[usize::from(index)].to_owned(),
            Operand::Guide(index) => {
                self.guides.get(usize::from(index)).map_or("0".into(), |guide| guide.name.to_string())
            }
        }
    }

    /// The index of the adjust value `name`, for the range of a handle.
    pub fn adjust_index(&self, name: &str) -> Option<u16> {
        self.adjusts().position(|guide| &*guide.name == name).map(|index| index as u16)
    }

    /// Calculates every guide for a size. `adjusts` replaces the adjust values of the same name.
    fn guide_values(&self, width: f64, height: f64, adjusts: &[(&str, f64)]) -> Vec<f64> {
        let mut values = Vec::with_capacity(self.guides.len());
        for (index, guide) in self.guides.iter().enumerate() {
            let replaced = (index < self.adjust_count)
                .then(|| adjusts.iter().find(|(name, _)| *name == &*guide.name))
                .flatten()
                .map(|(_, value)| *value);
            let value = replaced.unwrap_or_else(|| {
                let scope = Scope { width, height, values: &values };
                let [x, y, z] = guide.arguments.map(|argument| argument.value(&scope));
                guide.op.apply(x, y, z)
            });
            values.push(if value.is_finite() { value } else { 0.0 });
        }
        values
    }

    /// The outlines, the text rectangle, the connection sites and the handles of the shape at a
    /// size, in the units of the size. `adjusts` are the adjust values the shape changes.
    pub fn evaluate(&self, width: f64, height: f64, adjusts: &[(&str, f64)]) -> ShapeGeometry {
        let values = self.guide_values(width, height, adjusts);
        let scope = Scope { width, height, values: &values };
        let point = |(x, y): PointDefinition| Point::new(x.value(&scope), y.value(&scope));

        let text_rectangle = match self.text_rectangle {
            Some(sides) => {
                let [left, top, right, bottom] = sides.map(|side| side.value(&scope));
                Rect::new(left, top, (right - left).max(0.0), (bottom - top).max(0.0))
            }
            None => Rect::new(0.0, 0.0, width, height),
        };
        let axis = |range: HandleRange| HandleAxis {
            adjust: self.guides[usize::from(range.adjust)].name.to_string(),
            value: values[usize::from(range.adjust)],
            minimum: range.minimum.value(&scope),
            maximum: range.maximum.value(&scope),
        };
        ShapeGeometry {
            paths: self.paths.iter().map(|path| path.evaluate(&scope)).collect(),
            text_rectangle,
            connections: self
                .connections
                .iter()
                .map(|(angle, position)| ConnectionSite {
                    angle: angle.value(&scope) / 60_000.0,
                    position: point(*position),
                })
                .collect(),
            handles: self
                .handles
                .iter()
                .map(|handle| AdjustHandle {
                    is_polar: handle.is_polar,
                    first: handle.first.map(axis),
                    second: handle.second.map(axis),
                    position: point(handle.position),
                })
                .collect(),
        }
    }

    /// Reads a definition in the encoding of `scripts/openxml/generate_preset_geometry.py`.
    pub(super) fn decode(data: &[u8]) -> Self {
        let mut reader = BlobReader { data, position: 0 };
        let mut definition = GeometryDefinition::default();
        for is_adjust in [true, false] {
            for _ in 0..reader.varint() {
                let guide = reader.guide();
                definition.guides.push(guide);
            }
            if is_adjust {
                definition.adjust_count = definition.guides.len();
            }
        }
        for _ in 0..reader.varint() {
            let is_polar = reader.byte() == 1;
            let first = reader.range();
            let second = reader.range();
            definition.handles.push(HandleDefinition { is_polar, first, second, position: reader.point() });
        }
        for _ in 0..reader.varint() {
            let angle = reader.operand();
            definition.connections.push((angle, reader.point()));
        }
        if reader.byte() == 1 {
            definition.text_rectangle = Some(std::array::from_fn(|_| reader.operand()));
        }
        for _ in 0..reader.varint() {
            let path = reader.path();
            definition.paths.push(path);
        }
        definition
    }
}

impl PathDefinition {
    fn evaluate(&self, scope: &Scope<'_>) -> ShapePath {
        // A path with a size of its own is stretched over the shape.
        let scale_x = if self.width > 0.0 { scope.width / self.width } else { 1.0 };
        let scale_y = if self.height > 0.0 { scope.height / self.height } else { 1.0 };
        let point = |(x, y): PointDefinition| Point::new(x.value(scope) * scale_x, y.value(scope) * scale_y);
        let mut path = ShapePath {
            commands: Vec::with_capacity(self.commands.len()),
            fill: self.fill,
            is_stroked: self.is_stroked,
            is_extrusion_allowed: self.is_extrusion_allowed,
        };
        let mut current = Point::new(0.0, 0.0);
        let mut start = current;
        for command in &self.commands {
            match *command {
                CommandDefinition::MoveTo(to) => {
                    current = point(to);
                    start = current;
                    path.commands.push(PathCommand::MoveTo(current));
                }
                CommandDefinition::LineTo(to) => {
                    current = point(to);
                    path.commands.push(PathCommand::LineTo(current));
                }
                CommandDefinition::QuadraticTo(points) => {
                    let [control, end] = points.map(point);
                    // One kind of curve is enough for everything that reads a path.
                    let first = Point::new(
                        current.x + (control.x - current.x) * 2.0 / 3.0,
                        current.y + (control.y - current.y) * 2.0 / 3.0,
                    );
                    let second =
                        Point::new(end.x + (control.x - end.x) * 2.0 / 3.0, end.y + (control.y - end.y) * 2.0 / 3.0);
                    current = end;
                    path.commands.push(PathCommand::CubicTo(first, second, end));
                }
                CommandDefinition::CubicTo(points) => {
                    let [first, second, end] = points.map(point);
                    current = end;
                    path.commands.push(PathCommand::CubicTo(first, second, end));
                }
                CommandDefinition::ArcTo { width_radius, height_radius, start: from, sweep } => {
                    current = append_arc(
                        &mut path.commands,
                        current,
                        (width_radius.value(scope), height_radius.value(scope)),
                        from.value(scope) * ANGLE_TO_RADIANS,
                        sweep.value(scope) * ANGLE_TO_RADIANS,
                        (scale_x, scale_y),
                    );
                }
                CommandDefinition::Close => {
                    current = start;
                    path.commands.push(PathCommand::Close);
                }
            }
        }
        path
    }
}

/// Adds an arc of an ellipse that begins at `current` as cubic curves, and returns its end.
///
/// The angles of `arcTo` are those of the ray from the centre to the point, not the parameter of
/// the ellipse: the guides of the presets calculate the end points that way.
fn append_arc(
    commands: &mut Vec<PathCommand>,
    current: Point,
    (radius_x, radius_y): (f64, f64),
    start: f64,
    sweep: f64,
    (scale_x, scale_y): (f64, f64),
) -> Point {
    let (radius_x, radius_y) = (radius_x.abs(), radius_y.abs());
    if sweep == 0.0 || (radius_x == 0.0 && radius_y == 0.0) {
        return current;
    }
    let sweep = sweep.clamp(-2.0 * PI, 2.0 * PI);
    // The parameter of the ellipse at the angle of a ray, in the same turn as the angle.
    let parameter = |angle: f64| {
        let turns = (angle / (2.0 * PI)).floor();
        let within = angle - turns * 2.0 * PI;
        let value = (radius_x * within.sin()).atan2(radius_y * within.cos());
        turns * 2.0 * PI + if value < 0.0 { value + 2.0 * PI } else { value }
    };
    let from = parameter(start);
    let total = if sweep.abs() >= 2.0 * PI - 1.0e-9 {
        sweep
    } else {
        let mut total = parameter(start + sweep) - from;
        // At the start of a turn rounding can put an end one turn away.
        if sweep > 0.0 && total < 0.0 {
            total += 2.0 * PI;
        } else if sweep < 0.0 && total > 0.0 {
            total -= 2.0 * PI;
        }
        total
    };
    let (radius_x, radius_y) = (radius_x * scale_x, radius_y * scale_y);
    let center = Point::new(current.x - radius_x * from.cos(), current.y - radius_y * from.sin());
    let segments = ((total.abs() / (PI / 2.0)) - 1.0e-9).ceil().max(1.0);
    let step = total / segments;
    let handle = 4.0 / 3.0 * (step / 4.0).tan();
    let mut end = current;
    for index in 0..segments as usize {
        let a = from + step * index as f64;
        let b = a + step;
        let ((sin_a, cos_a), (sin_b, cos_b)) = (a.sin_cos(), b.sin_cos());
        let first =
            Point::new(center.x + radius_x * (cos_a - handle * sin_a), center.y + radius_y * (sin_a + handle * cos_a));
        let second =
            Point::new(center.x + radius_x * (cos_b + handle * sin_b), center.y + radius_y * (sin_b - handle * cos_b));
        end = Point::new(center.x + radius_x * cos_b, center.y + radius_y * sin_b);
        commands.push(PathCommand::CubicTo(first, second, end));
    }
    end
}

/// Reads the generated definitions. They are part of the crate and its tests decode all of them,
/// so there is no error to report: what is cut off reads as zero.
struct BlobReader<'a> {
    data: &'a [u8],
    position: usize,
}

impl BlobReader<'_> {
    fn byte(&mut self) -> u8 {
        let byte = self.data.get(self.position).copied().unwrap_or(0);
        self.position += 1;
        byte
    }

    fn varint(&mut self) -> u64 {
        let mut value = 0;
        for shift in (0..64).step_by(7) {
            let byte = self.byte();
            value |= u64::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                break;
            }
        }
        value
    }

    fn operand(&mut self) -> Operand {
        match self.varint() as usize {
            0 => {
                let value = self.varint();
                Operand::Number(((value >> 1) as i64 ^ -((value & 1) as i64)) as f64)
            }
            index if index <= BUILTINS.len() => Operand::Builtin((index - 1) as u8),
            index => Operand::Guide((index - 1 - BUILTINS.len()) as u16),
        }
    }

    fn point(&mut self) -> PointDefinition {
        let x = self.operand();
        (x, self.operand())
    }

    fn guide(&mut self) -> Guide {
        let length = self.varint() as usize;
        let name = self.data.get(self.position..self.position + length).unwrap_or_default();
        self.position += length;
        let op = FormulaOp::ALL[usize::from(self.byte()).min(FormulaOp::ALL.len() - 1)].0;
        let mut arguments = [Operand::ZERO; 3];
        for argument in &mut arguments[..op.argument_count()] {
            *argument = self.operand();
        }
        Guide { name: String::from_utf8_lossy(name).into(), op, arguments }
    }

    fn range(&mut self) -> Option<HandleRange> {
        let index = self.varint();
        (index > 0).then(|| {
            let minimum = self.operand();
            HandleRange { adjust: (index - 1) as u16, minimum, maximum: self.operand() }
        })
    }

    fn path(&mut self) -> PathDefinition {
        let flags = self.byte();
        let fill = match flags & 7 {
            0 => PathFill::None,
            2 => PathFill::Lighten,
            3 => PathFill::LightenLess,
            4 => PathFill::Darken,
            5 => PathFill::DarkenLess,
            _ => PathFill::Normal,
        };
        let width = self.varint() as f64;
        let height = self.varint() as f64;
        let commands = (0..self.varint())
            .map(|_| match self.byte() {
                0 => CommandDefinition::MoveTo(self.point()),
                1 => CommandDefinition::LineTo(self.point()),
                2 => {
                    let [width_radius, height_radius, start, sweep] = std::array::from_fn(|_| self.operand());
                    CommandDefinition::ArcTo { width_radius, height_radius, start, sweep }
                }
                3 => CommandDefinition::QuadraticTo(std::array::from_fn(|_| self.point())),
                4 => CommandDefinition::CubicTo(std::array::from_fn(|_| self.point())),
                _ => CommandDefinition::Close,
            })
            .collect();
        PathDefinition {
            fill,
            is_stroked: flags & 8 != 0,
            is_extrusion_allowed: flags & 16 != 0,
            width,
            height,
            commands,
        }
    }
}
