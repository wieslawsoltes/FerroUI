//! The Lottie (Bodymovin JSON) document model: the composition, its layers, the shape items, the
//! transforms and the animated values with their keyframes.
//!
//! The document is read from `serde_json::Value`, field by field, so that an unknown or newer
//! field is ignored rather than failing the document; a field of the wrong shape is an error
//! that names it. Frames are composition frames (`fr` frames a second).

use crate::LottieError;
use serde_json::Value;
use std::collections::HashMap;

/// A point of a cubic easing curve (`i` and `o` of a keyframe): one value per dimension, or one
/// for all.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EasePoint {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
}

/// A keyframe: the value from its time to the next keyframe, the easing towards the next value,
/// and whether the value holds until the next keyframe (`h`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Keyframe<T> {
    pub time: f64,
    pub start: T,
    /// The end value of the segment in the old format (`e`); the next keyframe's start otherwise.
    pub end: Option<T>,
    pub hold: bool,
    pub ease_out: Option<EasePoint>,
    pub ease_in: Option<EasePoint>,
}

/// A value that is constant or animated by keyframes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Animated<T> {
    Static(T),
    Keyframes(Vec<Keyframe<T>>),
}

/// A numeric value of one or more dimensions (a scalar, a point, a colour, a gradient).
pub(crate) type AnimatedVector = Animated<Vec<f64>>;

/// A cubic Bézier path of a shape (`ks` of a path item): its vertices and the tangents of each,
/// relative to the vertex.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct BezierShape {
    pub closed: bool,
    pub vertices: Vec<[f64; 2]>,
    pub in_tangents: Vec<[f64; 2]>,
    pub out_tangents: Vec<[f64; 2]>,
}

/// The transform of a layer or a shape group.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Transform {
    pub anchor: AnimatedVector,
    pub position: Position,
    pub scale: AnimatedVector,
    pub rotation: AnimatedVector,
    pub opacity: AnimatedVector,
    pub skew: AnimatedVector,
    pub skew_axis: AnimatedVector,
}

/// A position as one animated point, or as separate dimensions (`s: true`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Position {
    Joined(AnimatedVector),
    Split {
        x: AnimatedVector,
        y: AnimatedVector,
    },
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            anchor: Animated::Static(vec![0.0, 0.0]),
            position: Position::Joined(Animated::Static(vec![0.0, 0.0])),
            scale: Animated::Static(vec![100.0, 100.0]),
            rotation: Animated::Static(vec![0.0]),
            opacity: Animated::Static(vec![100.0]),
            skew: Animated::Static(vec![0.0]),
            skew_axis: Animated::Static(vec![0.0]),
        }
    }
}

/// A gradient: its type, its end points and its stops (`p` colour stops, then opacity stops).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Gradient {
    pub radial: bool,
    pub start: AnimatedVector,
    pub end: AnimatedVector,
    pub highlight_length: AnimatedVector,
    pub highlight_angle: AnimatedVector,
    pub color_stops: usize,
    pub stops: AnimatedVector,
}

/// A dash of a stroke (`d`): a dash, a gap or the offset.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Dash {
    Dash(AnimatedVector),
    Gap(AnimatedVector),
    Offset(AnimatedVector),
}

/// What a stroke shares between its solid and gradient forms.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StrokeStyle {
    pub width: AnimatedVector,
    pub opacity: AnimatedVector,
    /// `lc`: 1 butt, 2 round, 3 square.
    pub cap: u8,
    /// `lj`: 1 miter, 2 round, 3 bevel.
    pub join: u8,
    pub miter_limit: f64,
    pub dashes: Vec<Dash>,
}

/// An item of a shape list.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ShapeItem {
    Group {
        items: Vec<ShapeItem>,
        transform: Transform,
    },
    Rectangle {
        position: AnimatedVector,
        size: AnimatedVector,
        roundness: AnimatedVector,
        reversed: bool,
    },
    Ellipse {
        position: AnimatedVector,
        size: AnimatedVector,
        reversed: bool,
    },
    Path {
        shape: Animated<BezierShape>,
        reversed: bool,
    },
    Star {
        star: bool,
        position: AnimatedVector,
        points: AnimatedVector,
        rotation: AnimatedVector,
        outer_radius: AnimatedVector,
        inner_radius: AnimatedVector,
    },
    Fill {
        color: AnimatedVector,
        opacity: AnimatedVector,
        even_odd: bool,
    },
    Stroke {
        color: AnimatedVector,
        style: StrokeStyle,
    },
    GradientFill {
        gradient: Gradient,
        opacity: AnimatedVector,
        even_odd: bool,
    },
    GradientStroke {
        gradient: Gradient,
        style: StrokeStyle,
    },
    Trim {
        start: AnimatedVector,
        end: AnimatedVector,
        offset: AnimatedVector,
        individually: bool,
    },
    Repeater {
        copies: AnimatedVector,
        offset: AnimatedVector,
        transform: Transform,
        start_opacity: AnimatedVector,
        end_opacity: AnimatedVector,
    },
    Merge,
    Transform(Transform),
}

/// A mask of a layer (`masksProperties`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Mask {
    /// `mode`: `a` add, `s` subtract, `i` intersect, `n` none (and the rarer modes, read as add).
    pub mode: char,
    pub inverted: bool,
    pub shape: Animated<BezierShape>,
    pub opacity: AnimatedVector,
}

/// What a layer draws.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum LayerKind {
    Precomposition {
        reference: String,
        time_remap: Option<AnimatedVector>,
    },
    Solid {
        color: [f64; 4],
        width: f64,
        height: f64,
    },
    Image {
        reference: String,
    },
    Null,
    Shape {
        items: Vec<ShapeItem>,
    },
    /// Text, audio and the other kinds: drawn as nothing.
    Unsupported,
}

/// A layer of a composition.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Layer {
    pub index: Option<i64>,
    pub parent: Option<i64>,
    pub kind: LayerKind,
    pub transform: Transform,
    pub in_point: f64,
    pub out_point: f64,
    pub start_time: f64,
    pub time_stretch: f64,
    pub masks: Vec<Mask>,
    /// `tt`: the matte this layer takes from the layer above it (1 alpha, 2 inverted alpha,
    /// 3 luma, 4 inverted luma).
    pub matte_mode: Option<u8>,
    /// `td`: the layer is the matte of the layer below it and is not drawn itself.
    pub is_matte: bool,
    pub hidden: bool,
}

/// A named range of frames of the composition (`markers`).
#[derive(Clone, Debug, PartialEq)]
pub struct LottieMarker {
    pub name: String,
    /// The first frame of the marker.
    pub start_frame: f64,
    /// Its length in frames (zero for a point in time).
    pub duration_frames: f64,
}

/// An embedded raster image of the document (`assets` with `p` a `data:` URL).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ImageAsset {
    pub width: f64,
    pub height: f64,
    pub data: Option<Vec<u8>>,
}

/// A Lottie composition.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Composition {
    pub width: f64,
    pub height: f64,
    pub frame_rate: f64,
    pub in_point: f64,
    pub out_point: f64,
    pub layers: Vec<Layer>,
    pub precompositions: HashMap<String, Vec<Layer>>,
    pub images: HashMap<String, ImageAsset>,
    pub markers: Vec<LottieMarker>,
}

fn invalid(what: impl Into<String>) -> LottieError {
    LottieError::Invalid(what.into())
}

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        Value::Array(items) => items.first().and_then(number),
        _ => None,
    }
}

fn numbers(value: &Value) -> Option<Vec<f64>> {
    match value {
        Value::Number(n) => n.as_f64().map(|v| vec![v]),
        Value::Array(items) => items.iter().map(number).collect(),
        _ => None,
    }
}

fn field_f64(object: &Value, name: &str, default: f64) -> f64 {
    object
        .get(name)
        .and_then(number)
        .filter(|v| v.is_finite())
        .unwrap_or(default)
}

fn ease_point(value: Option<&Value>) -> Option<EasePoint> {
    let value = value?;
    Some(EasePoint {
        x: numbers(value.get("x")?)?,
        y: numbers(value.get("y")?)?,
    })
}

/// Reads an animated value with `read` for each value of it (`k` of `{"a": .., "k": ..}`).
fn animated<T: Clone>(
    value: Option<&Value>,
    default: T,
    read: impl Fn(&Value) -> Option<T>,
) -> Result<Animated<T>, LottieError> {
    let Some(value) = value else {
        return Ok(Animated::Static(default));
    };
    let k = value.get("k").unwrap_or(value);
    let is_animated = value.get("a").and_then(number).is_some_and(|a| a != 0.0)
        || matches!(k, Value::Array(items) if items.first().is_some_and(|f| f.get("t").is_some()));
    if !is_animated {
        return read(k)
            .map(Animated::Static)
            .ok_or_else(|| invalid("a value has the wrong shape"));
    }
    let Value::Array(frames) = k else {
        return Err(invalid("animated value without keyframes"));
    };
    let mut keyframes = Vec::with_capacity(frames.len());
    let mut previous_end: Option<T> = None;
    for frame in frames {
        let time = frame
            .get("t")
            .and_then(number)
            .ok_or_else(|| invalid("keyframe without a time"))?;
        // The last keyframe of the old format has no value: it ends the previous one.
        let start = match frame.get("s").and_then(&read) {
            Some(start) => start,
            None => match previous_end.take() {
                Some(end) => end,
                None => continue,
            },
        };
        let end = frame.get("e").and_then(&read);
        previous_end = end.clone();
        keyframes.push(Keyframe {
            time,
            start,
            end,
            hold: frame.get("h").and_then(number).is_some_and(|h| h != 0.0),
            ease_out: ease_point(frame.get("o")),
            ease_in: ease_point(frame.get("i")),
        });
    }
    if keyframes.is_empty() {
        return Ok(Animated::Static(default));
    }
    keyframes.sort_by(|a, b| a.time.total_cmp(&b.time));
    Ok(Animated::Keyframes(keyframes))
}

pub(crate) fn vector(
    value: Option<&Value>,
    default: &[f64],
) -> Result<AnimatedVector, LottieError> {
    animated(value, default.to_vec(), numbers)
}

fn bezier_shape(value: &Value) -> Option<BezierShape> {
    // Old documents wrap the shape in a one-element array.
    let value = match value {
        Value::Array(items) if items.len() == 1 && items[0].is_object() => &items[0],
        other => other,
    };
    let points = |name: &str| -> Option<Vec<[f64; 2]>> {
        let Value::Array(items) = value.get(name)? else {
            return None;
        };
        items
            .iter()
            .map(|p| {
                let p = numbers(p)?;
                Some([*p.first()?, *p.get(1)?])
            })
            .collect()
    };
    let vertices = points("v")?;
    let in_tangents = points("i").unwrap_or_else(|| vec![[0.0, 0.0]; vertices.len()]);
    let out_tangents = points("o").unwrap_or_else(|| vec![[0.0, 0.0]; vertices.len()]);
    if in_tangents.len() != vertices.len() || out_tangents.len() != vertices.len() {
        return None;
    }
    Some(BezierShape {
        closed: value.get("c").and_then(Value::as_bool).unwrap_or(false),
        vertices,
        in_tangents,
        out_tangents,
    })
}

fn animated_shape(value: Option<&Value>) -> Result<Animated<BezierShape>, LottieError> {
    animated(value, BezierShape::default(), bezier_shape)
}

fn transform(value: Option<&Value>) -> Result<Transform, LottieError> {
    let Some(value) = value else {
        return Ok(Transform::default());
    };
    let position = match value.get("p") {
        Some(p) if p.get("s").and_then(Value::as_bool) == Some(true) => Position::Split {
            x: vector(p.get("x"), &[0.0])?,
            y: vector(p.get("y"), &[0.0])?,
        },
        p => Position::Joined(vector(p, &[0.0, 0.0])?),
    };
    Ok(Transform {
        anchor: vector(value.get("a"), &[0.0, 0.0])?,
        position,
        scale: vector(value.get("s"), &[100.0, 100.0])?,
        rotation: vector(value.get("r").or_else(|| value.get("rz")), &[0.0])?,
        opacity: vector(value.get("o"), &[100.0])?,
        skew: vector(value.get("sk"), &[0.0])?,
        skew_axis: vector(value.get("sa"), &[0.0])?,
    })
}

fn gradient(value: &Value) -> Result<Gradient, LottieError> {
    let stops = value
        .get("g")
        .ok_or_else(|| invalid("gradient without stops"))?;
    Ok(Gradient {
        radial: value.get("t").and_then(number) == Some(2.0),
        start: vector(value.get("s"), &[0.0, 0.0])?,
        end: vector(value.get("e"), &[0.0, 0.0])?,
        highlight_length: vector(value.get("h"), &[0.0])?,
        highlight_angle: vector(value.get("a"), &[0.0])?,
        color_stops: stops.get("p").and_then(number).unwrap_or(0.0).max(0.0) as usize,
        stops: vector(stops.get("k"), &[])?,
    })
}

fn stroke_style(value: &Value) -> Result<StrokeStyle, LottieError> {
    let mut dashes = Vec::new();
    if let Some(Value::Array(items)) = value.get("d") {
        for item in items {
            let length = vector(item.get("v"), &[0.0])?;
            match item.get("n").and_then(Value::as_str) {
                Some("g") => dashes.push(Dash::Gap(length)),
                Some("o") => dashes.push(Dash::Offset(length)),
                _ => dashes.push(Dash::Dash(length)),
            }
        }
    }
    Ok(StrokeStyle {
        width: vector(value.get("w"), &[1.0])?,
        opacity: vector(value.get("o"), &[100.0])?,
        cap: field_f64(value, "lc", 2.0) as u8,
        join: field_f64(value, "lj", 2.0) as u8,
        miter_limit: field_f64(value, "ml", 4.0),
        dashes,
    })
}

fn shape_items(value: Option<&Value>, depth: usize) -> Result<Vec<ShapeItem>, LottieError> {
    if depth > MAX_DEPTH {
        return Err(invalid("shape groups nest too deeply"));
    }
    let Some(Value::Array(items)) = value else {
        return Ok(Vec::new());
    };
    let mut result = Vec::with_capacity(items.len());
    for item in items {
        if item.get("hd").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let reversed = item.get("d").and_then(number) == Some(3.0);
        let shape = match item.get("ty").and_then(Value::as_str).unwrap_or_default() {
            "gr" => {
                let mut children = shape_items(item.get("it"), depth + 1)?;
                // The transform of a group is its last item.
                let transform = match children
                    .iter()
                    .rposition(|c| matches!(c, ShapeItem::Transform(_)))
                {
                    Some(index) => match children.remove(index) {
                        ShapeItem::Transform(transform) => transform,
                        _ => unreachable!(),
                    },
                    None => Transform::default(),
                };
                ShapeItem::Group {
                    items: children,
                    transform,
                }
            }
            "rc" => ShapeItem::Rectangle {
                position: vector(item.get("p"), &[0.0, 0.0])?,
                size: vector(item.get("s"), &[0.0, 0.0])?,
                roundness: vector(item.get("r"), &[0.0])?,
                reversed,
            },
            "el" => ShapeItem::Ellipse {
                position: vector(item.get("p"), &[0.0, 0.0])?,
                size: vector(item.get("s"), &[0.0, 0.0])?,
                reversed,
            },
            "sh" => ShapeItem::Path {
                shape: animated_shape(item.get("ks"))?,
                reversed,
            },
            "sr" => ShapeItem::Star {
                star: item.get("sy").and_then(number) != Some(2.0),
                position: vector(item.get("p"), &[0.0, 0.0])?,
                points: vector(item.get("pt"), &[5.0])?,
                rotation: vector(item.get("r"), &[0.0])?,
                outer_radius: vector(item.get("or"), &[0.0])?,
                inner_radius: vector(item.get("ir"), &[0.0])?,
            },
            "fl" => ShapeItem::Fill {
                color: vector(item.get("c"), &[0.0, 0.0, 0.0, 1.0])?,
                opacity: vector(item.get("o"), &[100.0])?,
                even_odd: item.get("r").and_then(number) == Some(2.0),
            },
            "st" => ShapeItem::Stroke {
                color: vector(item.get("c"), &[0.0, 0.0, 0.0, 1.0])?,
                style: stroke_style(item)?,
            },
            "gf" => ShapeItem::GradientFill {
                gradient: gradient(item)?,
                opacity: vector(item.get("o"), &[100.0])?,
                even_odd: item.get("r").and_then(number) == Some(2.0),
            },
            "gs" => ShapeItem::GradientStroke {
                gradient: gradient(item)?,
                style: stroke_style(item)?,
            },
            "tm" => ShapeItem::Trim {
                start: vector(item.get("s"), &[0.0])?,
                end: vector(item.get("e"), &[100.0])?,
                offset: vector(item.get("o"), &[0.0])?,
                individually: item.get("m").and_then(number) == Some(2.0),
            },
            "rp" => {
                let tr = item.get("tr");
                ShapeItem::Repeater {
                    copies: vector(item.get("c"), &[1.0])?,
                    offset: vector(item.get("o"), &[0.0])?,
                    transform: transform(tr)?,
                    start_opacity: vector(tr.and_then(|t| t.get("so")), &[100.0])?,
                    end_opacity: vector(tr.and_then(|t| t.get("eo")), &[100.0])?,
                }
            }
            "mm" => ShapeItem::Merge,
            "tr" => ShapeItem::Transform(transform(Some(item))?),
            _ => continue,
        };
        result.push(shape);
    }
    Ok(result)
}

/// The deepest nesting of groups and precompositions read.
pub(crate) const MAX_DEPTH: usize = 64;

fn masks(value: Option<&Value>) -> Result<Vec<Mask>, LottieError> {
    let Some(Value::Array(items)) = value else {
        return Ok(Vec::new());
    };
    items
        .iter()
        .map(|item| {
            Ok(Mask {
                mode: item
                    .get("mode")
                    .and_then(Value::as_str)
                    .and_then(|m| m.chars().next())
                    .unwrap_or('a'),
                inverted: item.get("inv").and_then(Value::as_bool).unwrap_or(false),
                shape: animated_shape(item.get("pt"))?,
                opacity: vector(item.get("o"), &[100.0])?,
            })
        })
        .collect()
}

fn color_of_hex(text: &str) -> [f64; 4] {
    let hex = text.trim_start_matches('#');
    let channel = |i: usize| {
        u8::from_str_radix(hex.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0) as f64 / 255.0
    };
    [channel(0), channel(2), channel(4), 1.0]
}

fn layers(value: Option<&Value>) -> Result<Vec<Layer>, LottieError> {
    let Some(Value::Array(items)) = value else {
        return Ok(Vec::new());
    };
    let mut result = Vec::with_capacity(items.len());
    for item in items {
        let kind = match item.get("ty").and_then(number).map(|t| t as i64) {
            Some(0) => LayerKind::Precomposition {
                reference: item
                    .get("refId")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                time_remap: match item.get("tm") {
                    Some(tm) => Some(vector(Some(tm), &[0.0])?),
                    None => None,
                },
            },
            Some(1) => LayerKind::Solid {
                color: color_of_hex(item.get("sc").and_then(Value::as_str).unwrap_or("#000000")),
                width: field_f64(item, "sw", 0.0),
                height: field_f64(item, "sh", 0.0),
            },
            Some(2) => LayerKind::Image {
                reference: item
                    .get("refId")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
            },
            Some(3) => LayerKind::Null,
            Some(4) => LayerKind::Shape {
                items: shape_items(item.get("shapes"), 0)?,
            },
            _ => LayerKind::Unsupported,
        };
        result.push(Layer {
            index: item.get("ind").and_then(number).map(|i| i as i64),
            parent: item.get("parent").and_then(number).map(|i| i as i64),
            kind,
            transform: transform(item.get("ks"))?,
            in_point: field_f64(item, "ip", 0.0),
            out_point: field_f64(item, "op", f64::MAX),
            start_time: field_f64(item, "st", 0.0),
            time_stretch: field_f64(item, "sr", 1.0),
            masks: if item.get("hasMask").and_then(Value::as_bool) == Some(false) {
                Vec::new()
            } else {
                masks(item.get("masksProperties"))?
            },
            matte_mode: item
                .get("tt")
                .and_then(number)
                .map(|t| t as u8)
                .filter(|t| *t > 0),
            is_matte: item.get("td").and_then(number).is_some_and(|t| t != 0.0),
            hidden: item.get("hd").and_then(Value::as_bool).unwrap_or(false),
        });
    }
    Ok(result)
}

/// Decodes the `data:` URL of an embedded image; an external reference is not read.
fn embedded_image(path: &str) -> Option<Vec<u8>> {
    let data = path.strip_prefix("data:")?;
    let (header, payload) = data.split_once(',')?;
    if !header.ends_with(";base64") {
        return None;
    }
    base64_decode(payload)
}

fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut output = Vec::with_capacity(text.len() * 3 / 4);
    let mut buffer = 0u32;
    let mut bits = 0u32;
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\n' | b'\r' | b' ' => continue,
            _ => return None,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            output.push((buffer >> bits) as u8);
        }
    }
    Some(output)
}

impl Composition {
    /// Reads a document.
    pub(crate) fn parse(text: &str) -> Result<Self, LottieError> {
        let root: Value = serde_json::from_str(text).map_err(|error| invalid(error.to_string()))?;
        if !root.is_object() {
            return Err(invalid("the document is not a JSON object"));
        }
        let width = field_f64(&root, "w", 0.0);
        let height = field_f64(&root, "h", 0.0);
        let frame_rate = field_f64(&root, "fr", 30.0);
        let in_point = field_f64(&root, "ip", 0.0);
        let out_point = field_f64(&root, "op", 0.0);
        if !(width > 0.0 && height > 0.0) {
            return Err(invalid("the composition has no size"));
        }
        if !(frame_rate > 0.0) || out_point <= in_point {
            return Err(invalid("the composition has no frames"));
        }
        let mut precompositions = HashMap::new();
        let mut images = HashMap::new();
        if let Some(Value::Array(assets)) = root.get("assets") {
            for asset in assets {
                let Some(id) = asset.get("id").and_then(Value::as_str) else {
                    continue;
                };
                if asset.get("layers").is_some() {
                    precompositions.insert(id.to_owned(), layers(asset.get("layers"))?);
                } else {
                    images.insert(
                        id.to_owned(),
                        ImageAsset {
                            width: field_f64(asset, "w", 0.0),
                            height: field_f64(asset, "h", 0.0),
                            data: asset
                                .get("p")
                                .and_then(Value::as_str)
                                .and_then(embedded_image),
                        },
                    );
                }
            }
        }
        let markers = match root.get("markers") {
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(|m| {
                    Some(LottieMarker {
                        name: m.get("cm").and_then(Value::as_str)?.to_owned(),
                        start_frame: field_f64(m, "tm", 0.0),
                        duration_frames: field_f64(m, "dr", 0.0).max(0.0),
                    })
                })
                .collect(),
            _ => Vec::new(),
        };
        Ok(Self {
            width,
            height,
            frame_rate,
            in_point,
            out_point,
            layers: layers(root.get("layers"))?,
            precompositions,
            images,
            markers,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_decodes_padded_and_unpadded_text() {
        assert_eq!(base64_decode("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(base64_decode("aGVsbG8").unwrap(), b"hello");
        assert!(base64_decode("a*b").is_none());
        assert_eq!(
            embedded_image("data:image/png;base64,AAE=").unwrap(),
            [0, 1]
        );
        assert!(embedded_image("images/img_0.png").is_none());
    }

    #[test]
    fn hex_colours_of_solid_layers() {
        assert_eq!(color_of_hex("#ff8000"), [1.0, 128.0 / 255.0, 0.0, 1.0]);
    }
}
