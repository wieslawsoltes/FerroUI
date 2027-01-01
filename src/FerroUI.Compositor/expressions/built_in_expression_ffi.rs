//! Built-in functions available from composition animation expressions.

use super::expression_evaluation_context::IExpressionForeignFunctionInterface;
use super::expression_variant::{ExpressionVariant, VariantType};
use crate::animations::ColorInterpolator;
use crate::media::{Color, HslColor};
use crate::numerics::{Matrix3x2, Matrix4x4, Quaternion, Vector2, Vector3, Vector4};
use crate::utilities::math_utilities::{max_f32, min_f32};
use crate::utilities::MathUtilities;
use crate::{RelativePoint, RelativeScalar, RelativeUnit, Vector, Vector3D};

/// Built-in functions for Foreign Function Interface available from composition animation expressions
///
/// The functions are those of the WinUI composition expression reference
/// (`ExpressionAnimation`, "Expression Functions per Type"), with the overloads
/// the reference does not list but the WinUI expression engine accepts (the
/// scalar `Length`, `Distance` and `Scale`, the vector `Mod`), a few
/// `System.Numerics` overloads of the matrix factories, and the functions of
/// the upstream framework (`SmoothStep`, the relative point and scalar
/// constructors). Function names are case-insensitive, as in WinUI.
///
/// Dispatched through a static `.rodata` overload table instead of registering
/// ~150 monomorphized `DelegateExpressionFfi` closures at runtime (zero heap
/// allocation, zero relocations, and ~85 kB smaller binary footprint).
pub struct BuiltInExpressionFfi;

static INSTANCE: BuiltInExpressionFfi = BuiltInExpressionFfi;

fn lerp(a: f32, b: f32, p: f32) -> f32 {
    (a * (1.0 - p)) + (b * p)
}

fn lerp_f64(a: f64, b: f64, p: f64) -> f64 {
    (a * (1.0 - p)) + (b * p)
}

fn color_hsl(hue_radians: f32, saturation: f32, lightness: f32) -> Color {
    HslColor::hsl_to_rgb((hue_radians as f64).to_degrees(), saturation as f64, lightness as f64, 1.0)
}

fn color_lerp_hsl(color1: Color, color2: Color, progress: f32) -> Color {
    ColorInterpolator::lerp_hsl(color1, color2, progress)
}

fn smooth_step(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = MathUtilities::clamp_f32((x - edge0) / (edge1 - edge0), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn smooth_step_f64(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = MathUtilities::clamp((x - edge0) / (edge1 - edge0), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn smooth_step_vector2(edge0: Vector2, edge1: Vector2, x: Vector2) -> Vector2 {
    Vector2::new(smooth_step(edge0.x, edge1.x, x.x), smooth_step(edge0.y, edge1.y, x.y))
}

fn smooth_step_vector(edge0: Vector, edge1: Vector, x: Vector) -> Vector {
    Vector::new(smooth_step_f64(edge0.x, edge1.x, x.x), smooth_step_f64(edge0.y, edge1.y, x.y))
}

fn smooth_step_vector3(edge0: Vector3, edge1: Vector3, x: Vector3) -> Vector3 {
    Vector3::new(
        smooth_step(edge0.x, edge1.x, x.x),
        smooth_step(edge0.y, edge1.y, x.y),
        smooth_step(edge0.z, edge1.z, x.z),
    )
}

fn smooth_step_vector3d(edge0: Vector3D, edge1: Vector3D, x: Vector3D) -> Vector3D {
    Vector3D::new(
        smooth_step_f64(edge0.x, edge1.x, x.x),
        smooth_step_f64(edge0.y, edge1.y, x.y),
        smooth_step_f64(edge0.z, edge1.z, x.z),
    )
}

fn smooth_step_vector4(edge0: Vector4, edge1: Vector4, x: Vector4) -> Vector4 {
    Vector4::new(
        smooth_step(edge0.x, edge1.x, x.x),
        smooth_step(edge0.y, edge1.y, x.y),
        smooth_step(edge0.z, edge1.z, x.z),
        smooth_step(edge0.w, edge1.w, x.w),
    )
}

#[inline]
fn via_f64(value: f32, function: fn(f64) -> f64) -> f32 {
    function(value as f64) as f32
}

#[derive(Clone, Copy)]
enum Op {
    AbsF32, AbsV2, AbsV, AbsV3, AbsV3D, AbsV4,
    ACos, ASin, ATan, Ceil,
    ClampF32, ClampV2, ClampV, ClampV3, ClampV3D, ClampV4,
    ConcatenateQuat, Cos,
    ColorHsl, ColorLerpRgb, ColorLerpHsl, ColorRgb,
    DistF32, DistV2, DistV, DistV3, DistV3D, DistV4,
    DistSqF32, DistSqV2, DistSqV, DistSqV3, DistSqV3D, DistSqV4,
    Floor, InvM3x2, InvM4x4,
    LenF32, LenV2, LenV, LenV3, LenV3D, LenV4, LenQuat,
    LenSqF32, LenSqV2, LenSqV, LenSqV3, LenSqV3D, LenSqV4, LenSqQuat,
    LerpF32, LerpV2, LerpV, LerpV3, LerpV3D, LerpV4, LerpM3x2, LerpM4x4,
    Ln, Log10,
    M3x2ScaleV2, M3x2ScaleF32, M3x2ScaleXy, M3x2ScaleAt,
    M3x2TransV2, M3x2TransXy, M3x2Rot, M3x2RotAt, M3x2Skew, M3x2SkewAt, M3x2New,
    M4x4AxisAngle, M4x4ScaleV3, M4x4ScaleF32, M4x4ScaleXyz, M4x4ScaleAt,
    M4x4TransV3, M4x4TransXyz,
    M4x4RotX, M4x4RotXAt, M4x4RotY, M4x4RotYAt, M4x4RotZ, M4x4RotZAt,
    M4x4FromM3x2, M4x4New,
    MaxF32, MaxV2, MaxV, MaxV3, MaxV3D, MaxV4,
    MinF32, MinV2, MinV, MinV3, MinV3D, MinV4,
    ModF32, ModV2, ModV, ModV3, ModV3D, ModV4,
    NormQuat, NormV2, NormV, NormV3, NormV3D, NormV4,
    Pow, QuatAxisV3, QuatAxisV3D, QuatNew, Round,
    ScaleF32, ScaleM3x2, ScaleM4x4, ScaleV2, ScaleV, ScaleV3, ScaleV3D, ScaleV4,
    Sin,
    SmoothF32, SmoothV2, SmoothV, SmoothV3, SmoothV3D, SmoothV4,
    SlerpF32, SlerpQuat,
    Sqrt, Square, Tan, ToRadians, ToDegrees,
    TransformV2, TransformV3, TransformV4,
    RelUnitAbs, RelUnitRel, RelPoint, RelScalar,
    Vec2New, Vec3New, Vec3FromV2, Vec3FromV, Vec4New, Vec4FromV2, Vec4FromV3,
}

struct Entry {
    name: &'static str,
    params: &'static [VariantType],
    op: Op,
}

use VariantType as T;

const P0: &[T] = &[];
const PF1: &[T] = &[T::Double];
const PF2: &[T] = &[T::Double, T::Double];
const PF3: &[T] = &[T::Double, T::Double, T::Double];
const PF4: &[T] = &[T::Double, T::Double, T::Double, T::Double];
const PF6: &[T] = &[T::Double; 6];
const PF16: &[T] = &[T::Double; 16];
const PV2_1: &[T] = &[T::Vector2];
const PV2_2: &[T] = &[T::Vector2, T::Vector2];
const PV2_3: &[T] = &[T::Vector2, T::Vector2, T::Vector2];
const PV_1: &[T] = &[T::Vector];
const PV_2: &[T] = &[T::Vector, T::Vector];
const PV_3: &[T] = &[T::Vector, T::Vector, T::Vector];
const PV3_1: &[T] = &[T::Vector3];
const PV3_2: &[T] = &[T::Vector3, T::Vector3];
const PV3_3: &[T] = &[T::Vector3, T::Vector3, T::Vector3];
const PV3D_1: &[T] = &[T::Vector3D];
const PV3D_2: &[T] = &[T::Vector3D, T::Vector3D];
const PV3D_3: &[T] = &[T::Vector3D, T::Vector3D, T::Vector3D];
const PV4_1: &[T] = &[T::Vector4];
const PV4_2: &[T] = &[T::Vector4, T::Vector4];
const PV4_3: &[T] = &[T::Vector4, T::Vector4, T::Vector4];
const PQ_1: &[T] = &[T::Quaternion];
const PQ_2: &[T] = &[T::Quaternion, T::Quaternion];
const PM3_1: &[T] = &[T::Matrix3x2];
const PM4_1: &[T] = &[T::Matrix4x4];

const ENTRIES: &[Entry] = &[
    Entry { name: "abs", params: PF1, op: Op::AbsF32 },
    Entry { name: "abs", params: PV2_1, op: Op::AbsV2 },
    Entry { name: "abs", params: PV_1, op: Op::AbsV },
    Entry { name: "abs", params: PV3_1, op: Op::AbsV3 },
    Entry { name: "abs", params: PV3D_1, op: Op::AbsV3D },
    Entry { name: "abs", params: PV4_1, op: Op::AbsV4 },
    Entry { name: "acos", params: PF1, op: Op::ACos },
    Entry { name: "asin", params: PF1, op: Op::ASin },
    Entry { name: "atan", params: PF1, op: Op::ATan },
    Entry { name: "ceil", params: PF1, op: Op::Ceil },
    Entry { name: "clamp", params: PF3, op: Op::ClampF32 },
    Entry { name: "clamp", params: PV2_3, op: Op::ClampV2 },
    Entry { name: "clamp", params: PV_3, op: Op::ClampV },
    Entry { name: "clamp", params: PV3_3, op: Op::ClampV3 },
    Entry { name: "clamp", params: PV3D_3, op: Op::ClampV3D },
    Entry { name: "clamp", params: PV4_3, op: Op::ClampV4 },
    Entry { name: "concatenate", params: PQ_2, op: Op::ConcatenateQuat },
    Entry { name: "cos", params: PF1, op: Op::Cos },
    Entry { name: "colorhsl", params: PF3, op: Op::ColorHsl },
    Entry { name: "colorlerp", params: &[T::Color, T::Color, T::Double], op: Op::ColorLerpRgb },
    Entry { name: "colorlerphsl", params: &[T::Color, T::Color, T::Double], op: Op::ColorLerpHsl },
    Entry { name: "colorhsllerp", params: &[T::Color, T::Color, T::Double], op: Op::ColorLerpHsl },
    Entry { name: "colorlerprgb", params: &[T::Color, T::Color, T::Double], op: Op::ColorLerpRgb },
    Entry { name: "colorrgblerp", params: &[T::Color, T::Color, T::Double], op: Op::ColorLerpRgb },
    Entry { name: "colorrgb", params: PF4, op: Op::ColorRgb },
    Entry { name: "distance", params: PF2, op: Op::DistF32 },
    Entry { name: "distance", params: PV2_2, op: Op::DistV2 },
    Entry { name: "distance", params: PV_2, op: Op::DistV },
    Entry { name: "distance", params: PV3_2, op: Op::DistV3 },
    Entry { name: "distance", params: PV3D_2, op: Op::DistV3D },
    Entry { name: "distance", params: PV4_2, op: Op::DistV4 },
    Entry { name: "distancesquared", params: PF2, op: Op::DistSqF32 },
    Entry { name: "distancesquared", params: PV2_2, op: Op::DistSqV2 },
    Entry { name: "distancesquared", params: PV_2, op: Op::DistSqV },
    Entry { name: "distancesquared", params: PV3_2, op: Op::DistSqV3 },
    Entry { name: "distancesquared", params: PV3D_2, op: Op::DistSqV3D },
    Entry { name: "distancesquared", params: PV4_2, op: Op::DistSqV4 },
    Entry { name: "floor", params: PF1, op: Op::Floor },
    Entry { name: "inverse", params: PM3_1, op: Op::InvM3x2 },
    Entry { name: "inverse", params: PM4_1, op: Op::InvM4x4 },
    Entry { name: "length", params: PF1, op: Op::LenF32 },
    Entry { name: "length", params: PV2_1, op: Op::LenV2 },
    Entry { name: "length", params: PV_1, op: Op::LenV },
    Entry { name: "length", params: PV3_1, op: Op::LenV3 },
    Entry { name: "length", params: PV3D_1, op: Op::LenV3D },
    Entry { name: "length", params: PV4_1, op: Op::LenV4 },
    Entry { name: "length", params: PQ_1, op: Op::LenQuat },
    Entry { name: "lengthsquared", params: PF1, op: Op::LenSqF32 },
    Entry { name: "lengthsquared", params: PV2_1, op: Op::LenSqV2 },
    Entry { name: "lengthsquared", params: PV_1, op: Op::LenSqV },
    Entry { name: "lengthsquared", params: PV3_1, op: Op::LenSqV3 },
    Entry { name: "lengthsquared", params: PV3D_1, op: Op::LenSqV3D },
    Entry { name: "lengthsquared", params: PV4_1, op: Op::LenSqV4 },
    Entry { name: "lengthsquared", params: PQ_1, op: Op::LenSqQuat },
    Entry { name: "lerp", params: PF3, op: Op::LerpF32 },
    Entry { name: "lerp", params: &[T::Vector2, T::Vector2, T::Double], op: Op::LerpV2 },
    Entry { name: "lerp", params: &[T::Vector, T::Vector, T::Double], op: Op::LerpV },
    Entry { name: "lerp", params: &[T::Vector3, T::Vector3, T::Double], op: Op::LerpV3 },
    Entry { name: "lerp", params: &[T::Vector3D, T::Vector3D, T::Double], op: Op::LerpV3D },
    Entry { name: "lerp", params: &[T::Vector4, T::Vector4, T::Double], op: Op::LerpV4 },
    Entry { name: "lerp", params: &[T::Matrix3x2, T::Matrix3x2, T::Double], op: Op::LerpM3x2 },
    Entry { name: "lerp", params: &[T::Matrix4x4, T::Matrix4x4, T::Double], op: Op::LerpM4x4 },
    Entry { name: "ln", params: PF1, op: Op::Ln },
    Entry { name: "log10", params: PF1, op: Op::Log10 },
    Entry { name: "matrix3x2.createfromscale", params: PV2_1, op: Op::M3x2ScaleV2 },
    Entry { name: "matrix3x2.createfromtranslation", params: PV2_1, op: Op::M3x2TransV2 },
    Entry { name: "matrix3x2.createrotation", params: PF1, op: Op::M3x2Rot },
    Entry { name: "matrix3x2.createrotation", params: &[T::Double, T::Vector2], op: Op::M3x2RotAt },
    Entry { name: "matrix3x2.createscale", params: PV2_1, op: Op::M3x2ScaleV2 },
    Entry { name: "matrix3x2.createscale", params: PF1, op: Op::M3x2ScaleF32 },
    Entry { name: "matrix3x2.createscale", params: PF2, op: Op::M3x2ScaleXy },
    Entry { name: "matrix3x2.createscale", params: PV2_2, op: Op::M3x2ScaleAt },
    Entry { name: "matrix3x2.createskew", params: PF2, op: Op::M3x2Skew },
    Entry { name: "matrix3x2.createskew", params: &[T::Double, T::Double, T::Vector2], op: Op::M3x2SkewAt },
    Entry { name: "matrix3x2.createtranslation", params: PV2_1, op: Op::M3x2TransV2 },
    Entry { name: "matrix3x2.createtranslation", params: PF2, op: Op::M3x2TransXy },
    Entry { name: "matrix3x2", params: PF6, op: Op::M3x2New },
    Entry { name: "matrix4x4.createfromaxisangle", params: &[T::Vector3, T::Double], op: Op::M4x4AxisAngle },
    Entry { name: "matrix4x4.createfromscale", params: PV3_1, op: Op::M4x4ScaleV3 },
    Entry { name: "matrix4x4.createfromtranslation", params: PV3_1, op: Op::M4x4TransV3 },
    Entry { name: "matrix4x4.createrotationx", params: PF1, op: Op::M4x4RotX },
    Entry { name: "matrix4x4.createrotationx", params: &[T::Double, T::Vector3], op: Op::M4x4RotXAt },
    Entry { name: "matrix4x4.createrotationy", params: PF1, op: Op::M4x4RotY },
    Entry { name: "matrix4x4.createrotationy", params: &[T::Double, T::Vector3], op: Op::M4x4RotYAt },
    Entry { name: "matrix4x4.createrotationz", params: PF1, op: Op::M4x4RotZ },
    Entry { name: "matrix4x4.createrotationz", params: &[T::Double, T::Vector3], op: Op::M4x4RotZAt },
    Entry { name: "matrix4x4.createscale", params: PV3_1, op: Op::M4x4ScaleV3 },
    Entry { name: "matrix4x4.createscale", params: PF1, op: Op::M4x4ScaleF32 },
    Entry { name: "matrix4x4.createscale", params: PF3, op: Op::M4x4ScaleXyz },
    Entry { name: "matrix4x4.createscale", params: PV3_2, op: Op::M4x4ScaleAt },
    Entry { name: "matrix4x4.createtranslation", params: PV3_1, op: Op::M4x4TransV3 },
    Entry { name: "matrix4x4.createtranslation", params: PF3, op: Op::M4x4TransXyz },
    Entry { name: "matrix4x4", params: PM3_1, op: Op::M4x4FromM3x2 },
    Entry { name: "matrix4x4", params: PF16, op: Op::M4x4New },
    Entry { name: "max", params: PF2, op: Op::MaxF32 },
    Entry { name: "max", params: PV2_2, op: Op::MaxV2 },
    Entry { name: "max", params: PV_2, op: Op::MaxV },
    Entry { name: "max", params: PV3_2, op: Op::MaxV3 },
    Entry { name: "max", params: PV3D_2, op: Op::MaxV3D },
    Entry { name: "max", params: PV4_2, op: Op::MaxV4 },
    Entry { name: "min", params: PF2, op: Op::MinF32 },
    Entry { name: "min", params: PV2_2, op: Op::MinV2 },
    Entry { name: "min", params: PV_2, op: Op::MinV },
    Entry { name: "min", params: PV3_2, op: Op::MinV3 },
    Entry { name: "min", params: PV3D_2, op: Op::MinV3D },
    Entry { name: "min", params: PV4_2, op: Op::MinV4 },
    Entry { name: "mod", params: PF2, op: Op::ModF32 },
    Entry { name: "mod", params: PV2_2, op: Op::ModV2 },
    Entry { name: "mod", params: PV_2, op: Op::ModV },
    Entry { name: "mod", params: PV3_2, op: Op::ModV3 },
    Entry { name: "mod", params: PV3D_2, op: Op::ModV3D },
    Entry { name: "mod", params: PV4_2, op: Op::ModV4 },
    Entry { name: "normalize", params: PQ_1, op: Op::NormQuat },
    Entry { name: "normalize", params: PV2_1, op: Op::NormV2 },
    Entry { name: "normalize", params: PV_1, op: Op::NormV },
    Entry { name: "normalize", params: PV3_1, op: Op::NormV3 },
    Entry { name: "normalize", params: PV3D_1, op: Op::NormV3D },
    Entry { name: "normalize", params: PV4_1, op: Op::NormV4 },
    Entry { name: "pow", params: PF2, op: Op::Pow },
    Entry { name: "quaternion.createfromaxisangle", params: &[T::Vector3, T::Double], op: Op::QuatAxisV3 },
    Entry { name: "quaternion.createfromaxisangle", params: &[T::Vector3D, T::Double], op: Op::QuatAxisV3D },
    Entry { name: "quaternion", params: PF4, op: Op::QuatNew },
    Entry { name: "round", params: PF1, op: Op::Round },
    Entry { name: "scale", params: PF2, op: Op::ScaleF32 },
    Entry { name: "scale", params: &[T::Matrix3x2, T::Double], op: Op::ScaleM3x2 },
    Entry { name: "scale", params: &[T::Matrix4x4, T::Double], op: Op::ScaleM4x4 },
    Entry { name: "scale", params: &[T::Vector2, T::Double], op: Op::ScaleV2 },
    Entry { name: "scale", params: &[T::Vector, T::Double], op: Op::ScaleV },
    Entry { name: "scale", params: &[T::Vector3, T::Double], op: Op::ScaleV3 },
    Entry { name: "scale", params: &[T::Vector3D, T::Double], op: Op::ScaleV3D },
    Entry { name: "scale", params: &[T::Vector4, T::Double], op: Op::ScaleV4 },
    Entry { name: "sin", params: PF1, op: Op::Sin },
    Entry { name: "smoothstep", params: PF3, op: Op::SmoothF32 },
    Entry { name: "smoothstep", params: PV2_3, op: Op::SmoothV2 },
    Entry { name: "smoothstep", params: PV_3, op: Op::SmoothV },
    Entry { name: "smoothstep", params: PV3_3, op: Op::SmoothV3 },
    Entry { name: "smoothstep", params: PV3D_3, op: Op::SmoothV3D },
    Entry { name: "smoothstep", params: PV4_3, op: Op::SmoothV4 },
    Entry { name: "slerp", params: PF3, op: Op::SlerpF32 },
    Entry { name: "slerp", params: &[T::Quaternion, T::Quaternion, T::Double], op: Op::SlerpQuat },
    Entry { name: "sqrt", params: PF1, op: Op::Sqrt },
    Entry { name: "square", params: PF1, op: Op::Square },
    Entry { name: "tan", params: PF1, op: Op::Tan },
    Entry { name: "toradians", params: PF1, op: Op::ToRadians },
    Entry { name: "todegrees", params: PF1, op: Op::ToDegrees },
    Entry { name: "transform", params: &[T::Vector2, T::Matrix3x2], op: Op::TransformV2 },
    Entry { name: "transform", params: &[T::Vector3, T::Matrix4x4], op: Op::TransformV3 },
    Entry { name: "transform", params: &[T::Vector4, T::Matrix4x4], op: Op::TransformV4 },
    Entry { name: "relativeunit.absolute", params: P0, op: Op::RelUnitAbs },
    Entry { name: "relativeunit.relative", params: P0, op: Op::RelUnitRel },
    Entry { name: "relativepoint", params: &[T::Double, T::Double, T::RelativeUnit], op: Op::RelPoint },
    Entry { name: "relativescalar", params: &[T::Double, T::RelativeUnit], op: Op::RelScalar },
    Entry { name: "vector2", params: PF2, op: Op::Vec2New },
    Entry { name: "vector3", params: PF3, op: Op::Vec3New },
    Entry { name: "vector3", params: &[T::Vector2, T::Double], op: Op::Vec3FromV2 },
    Entry { name: "vector3", params: &[T::Vector, T::Double], op: Op::Vec3FromV },
    Entry { name: "vector4", params: PF4, op: Op::Vec4New },
    Entry { name: "vector4", params: &[T::Vector2, T::Double, T::Double], op: Op::Vec4FromV2 },
    Entry { name: "vector4", params: &[T::Vector3, T::Double], op: Op::Vec4FromV3 },
];

#[inline]
fn f32_arg(args: &[ExpressionVariant], i: usize) -> f32 {
    args[i].cast_or_default::<f32>()
}
#[inline]
fn v2_arg(args: &[ExpressionVariant], i: usize) -> Vector2 {
    args[i].cast_or_default::<Vector2>()
}
#[inline]
fn v_arg(args: &[ExpressionVariant], i: usize) -> Vector {
    args[i].cast_or_default::<Vector>()
}
#[inline]
fn v3_arg(args: &[ExpressionVariant], i: usize) -> Vector3 {
    args[i].cast_or_default::<Vector3>()
}
#[inline]
fn v3d_arg(args: &[ExpressionVariant], i: usize) -> Vector3D {
    args[i].cast_or_default::<Vector3D>()
}
#[inline]
fn v4_arg(args: &[ExpressionVariant], i: usize) -> Vector4 {
    args[i].cast_or_default::<Vector4>()
}
#[inline]
fn q_arg(args: &[ExpressionVariant], i: usize) -> Quaternion {
    args[i].cast_or_default::<Quaternion>()
}
#[inline]
fn m3_arg(args: &[ExpressionVariant], i: usize) -> Matrix3x2 {
    args[i].cast_or_default::<Matrix3x2>()
}
#[inline]
fn m4_arg(args: &[ExpressionVariant], i: usize) -> Matrix4x4 {
    args[i].cast_or_default::<Matrix4x4>()
}
#[inline]
fn c_arg(args: &[ExpressionVariant], i: usize) -> Color {
    args[i].cast_or_default::<Color>()
}

#[cold]
#[optimize(size)]
fn eval_op(op: Op, a: &[ExpressionVariant]) -> ExpressionVariant {
    match op {
        Op::AbsF32 => f32_arg(a, 0).abs().into(),
        Op::AbsV2 => Vector2::abs(v2_arg(a, 0)).into(),
        Op::AbsV => v_arg(a, 0).abs().into(),
        Op::AbsV3 => Vector3::abs(v3_arg(a, 0)).into(),
        Op::AbsV3D => v3d_arg(a, 0).abs().into(),
        Op::AbsV4 => Vector4::abs(v4_arg(a, 0)).into(),
        Op::ACos => via_f64(f32_arg(a, 0), f64::acos).into(),
        Op::ASin => via_f64(f32_arg(a, 0), f64::asin).into(),
        Op::ATan => via_f64(f32_arg(a, 0), f64::atan).into(),
        Op::Ceil => via_f64(f32_arg(a, 0), f64::ceil).into(),
        Op::ClampF32 => MathUtilities::clamp_f32(f32_arg(a, 0), f32_arg(a, 1), f32_arg(a, 2)).into(),
        Op::ClampV2 => Vector2::clamp(v2_arg(a, 0), v2_arg(a, 1), v2_arg(a, 2)).into(),
        Op::ClampV => Vector::clamp(v_arg(a, 0), v_arg(a, 1), v_arg(a, 2)).into(),
        Op::ClampV3 => Vector3::clamp(v3_arg(a, 0), v3_arg(a, 1), v3_arg(a, 2)).into(),
        Op::ClampV3D => Vector3D::clamp(v3d_arg(a, 0), v3d_arg(a, 1), v3d_arg(a, 2)).into(),
        Op::ClampV4 => Vector4::clamp(v4_arg(a, 0), v4_arg(a, 1), v4_arg(a, 2)).into(),
        Op::ConcatenateQuat => Quaternion::concatenate(q_arg(a, 0), q_arg(a, 1)).into(),
        Op::Cos => via_f64(f32_arg(a, 0), f64::cos).into(),
        Op::ColorHsl => color_hsl(f32_arg(a, 0), f32_arg(a, 1), f32_arg(a, 2)).into(),
        Op::ColorLerpRgb => ColorInterpolator::lerp_rgb(c_arg(a, 0), c_arg(a, 1), f32_arg(a, 2)).into(),
        Op::ColorLerpHsl => color_lerp_hsl(c_arg(a, 0), c_arg(a, 1), f32_arg(a, 2)).into(),
        Op::ColorRgb => Color::from_argb(
            MathUtilities::clamp_f32(f32_arg(a, 0), 0.0, 255.0) as u8,
            MathUtilities::clamp_f32(f32_arg(a, 1), 0.0, 255.0) as u8,
            MathUtilities::clamp_f32(f32_arg(a, 2), 0.0, 255.0) as u8,
            MathUtilities::clamp_f32(f32_arg(a, 3), 0.0, 255.0) as u8,
        )
        .into(),
        Op::DistF32 => (f32_arg(a, 0) - f32_arg(a, 1)).abs().into(),
        Op::DistV2 => Vector2::distance(v2_arg(a, 0), v2_arg(a, 1)).into(),
        Op::DistV => Vector::distance(v_arg(a, 0), v_arg(a, 1)).into(),
        Op::DistV3 => Vector3::distance(v3_arg(a, 0), v3_arg(a, 1)).into(),
        Op::DistV3D => Vector3D::distance(v3d_arg(a, 0), v3d_arg(a, 1)).into(),
        Op::DistV4 => Vector4::distance(v4_arg(a, 0), v4_arg(a, 1)).into(),
        Op::DistSqF32 => {
            let d = f32_arg(a, 0) - f32_arg(a, 1);
            (d * d).into()
        }
        Op::DistSqV2 => Vector2::distance_squared(v2_arg(a, 0), v2_arg(a, 1)).into(),
        Op::DistSqV => Vector::distance_squared(v_arg(a, 0), v_arg(a, 1)).into(),
        Op::DistSqV3 => Vector3::distance_squared(v3_arg(a, 0), v3_arg(a, 1)).into(),
        Op::DistSqV3D => Vector3D::distance_squared(v3d_arg(a, 0), v3d_arg(a, 1)).into(),
        Op::DistSqV4 => Vector4::distance_squared(v4_arg(a, 0), v4_arg(a, 1)).into(),
        Op::Floor => via_f64(f32_arg(a, 0), f64::floor).into(),
        Op::InvM3x2 => Matrix3x2::invert_or_nan(m3_arg(a, 0)).into(),
        Op::InvM4x4 => Matrix4x4::invert_or_nan(m4_arg(a, 0)).into(),
        Op::LenF32 => f32_arg(a, 0).abs().into(),
        Op::LenV2 => v2_arg(a, 0).length().into(),
        Op::LenV => v_arg(a, 0).length().into(),
        Op::LenV3 => v3_arg(a, 0).length().into(),
        Op::LenV3D => v3d_arg(a, 0).length().into(),
        Op::LenV4 => v4_arg(a, 0).length().into(),
        Op::LenQuat => q_arg(a, 0).length().into(),
        Op::LenSqF32 => {
            let x = f32_arg(a, 0);
            (x * x).into()
        }
        Op::LenSqV2 => v2_arg(a, 0).length_squared().into(),
        Op::LenSqV => {
            let v = v_arg(a, 0);
            (v * v).into()
        }
        Op::LenSqV3 => v3_arg(a, 0).length_squared().into(),
        Op::LenSqV3D => {
            let v = v3d_arg(a, 0);
            Vector3D::dot(v, v).into()
        }
        Op::LenSqV4 => v4_arg(a, 0).length_squared().into(),
        Op::LenSqQuat => q_arg(a, 0).length_squared().into(),
        Op::LerpF32 => lerp(f32_arg(a, 0), f32_arg(a, 1), f32_arg(a, 2)).into(),
        Op::LerpV2 => Vector2::lerp(v2_arg(a, 0), v2_arg(a, 1), f32_arg(a, 2)).into(),
        Op::LerpV => {
            let (v0, v1, p) = (v_arg(a, 0), v_arg(a, 1), f32_arg(a, 2) as f64);
            Vector::new(lerp_f64(v0.x, v1.x, p), lerp_f64(v0.y, v1.y, p)).into()
        }
        Op::LerpV3 => Vector3::lerp(v3_arg(a, 0), v3_arg(a, 1), f32_arg(a, 2)).into(),
        Op::LerpV3D => {
            let (v0, v1, p) = (v3d_arg(a, 0), v3d_arg(a, 1), f32_arg(a, 2) as f64);
            Vector3D::new(lerp_f64(v0.x, v1.x, p), lerp_f64(v0.y, v1.y, p), lerp_f64(v0.z, v1.z, p)).into()
        }
        Op::LerpV4 => Vector4::lerp(v4_arg(a, 0), v4_arg(a, 1), f32_arg(a, 2)).into(),
        Op::LerpM3x2 => Matrix3x2::lerp(m3_arg(a, 0), m3_arg(a, 1), f32_arg(a, 2)).into(),
        Op::LerpM4x4 => Matrix4x4::lerp(m4_arg(a, 0), m4_arg(a, 1), f32_arg(a, 2)).into(),
        Op::Ln => via_f64(f32_arg(a, 0), f64::ln).into(),
        Op::Log10 => via_f64(f32_arg(a, 0), f64::log10).into(),
        Op::M3x2ScaleV2 => Matrix3x2::create_scale(v2_arg(a, 0)).into(),
        Op::M3x2ScaleF32 => Matrix3x2::create_scale_uniform(f32_arg(a, 0)).into(),
        Op::M3x2ScaleXy => Matrix3x2::create_scale_xy(f32_arg(a, 0), f32_arg(a, 1)).into(),
        Op::M3x2ScaleAt => Matrix3x2::create_scale_at(v2_arg(a, 0), v2_arg(a, 1)).into(),
        Op::M3x2TransV2 => Matrix3x2::create_translation(v2_arg(a, 0)).into(),
        Op::M3x2TransXy => Matrix3x2::create_translation_xy(f32_arg(a, 0), f32_arg(a, 1)).into(),
        Op::M3x2Rot => Matrix3x2::create_rotation(f32_arg(a, 0)).into(),
        Op::M3x2RotAt => Matrix3x2::create_rotation_at(f32_arg(a, 0), v2_arg(a, 1)).into(),
        Op::M3x2Skew => Matrix3x2::create_skew(f32_arg(a, 0), f32_arg(a, 1)).into(),
        Op::M3x2SkewAt => Matrix3x2::create_skew_at(f32_arg(a, 0), f32_arg(a, 1), v2_arg(a, 2)).into(),
        Op::M3x2New => Matrix3x2::new(
            f32_arg(a, 0), f32_arg(a, 1), f32_arg(a, 2), f32_arg(a, 3), f32_arg(a, 4), f32_arg(a, 5),
        )
        .into(),
        Op::M4x4AxisAngle => Matrix4x4::create_from_axis_angle(v3_arg(a, 0), f32_arg(a, 1)).into(),
        Op::M4x4ScaleV3 => Matrix4x4::create_scale(v3_arg(a, 0)).into(),
        Op::M4x4ScaleF32 => Matrix4x4::create_scale_uniform(f32_arg(a, 0)).into(),
        Op::M4x4ScaleXyz => Matrix4x4::create_scale_xyz(f32_arg(a, 0), f32_arg(a, 1), f32_arg(a, 2)).into(),
        Op::M4x4ScaleAt => Matrix4x4::create_scale_at(v3_arg(a, 0), v3_arg(a, 1)).into(),
        Op::M4x4TransV3 => Matrix4x4::create_translation(v3_arg(a, 0)).into(),
        Op::M4x4TransXyz => Matrix4x4::create_translation_xyz(f32_arg(a, 0), f32_arg(a, 1), f32_arg(a, 2)).into(),
        Op::M4x4RotX => Matrix4x4::create_rotation_x(f32_arg(a, 0)).into(),
        Op::M4x4RotXAt => Matrix4x4::create_rotation_x_at(f32_arg(a, 0), v3_arg(a, 1)).into(),
        Op::M4x4RotY => Matrix4x4::create_rotation_y(f32_arg(a, 0)).into(),
        Op::M4x4RotYAt => Matrix4x4::create_rotation_y_at(f32_arg(a, 0), v3_arg(a, 1)).into(),
        Op::M4x4RotZ => Matrix4x4::create_rotation_z(f32_arg(a, 0)).into(),
        Op::M4x4RotZAt => Matrix4x4::create_rotation_z_at(f32_arg(a, 0), v3_arg(a, 1)).into(),
        Op::M4x4FromM3x2 => Matrix4x4::from_matrix3x2(m3_arg(a, 0)).into(),
        Op::M4x4New => Matrix4x4::new(
            f32_arg(a, 0), f32_arg(a, 1), f32_arg(a, 2), f32_arg(a, 3),
            f32_arg(a, 4), f32_arg(a, 5), f32_arg(a, 6), f32_arg(a, 7),
            f32_arg(a, 8), f32_arg(a, 9), f32_arg(a, 10), f32_arg(a, 11),
            f32_arg(a, 12), f32_arg(a, 13), f32_arg(a, 14), f32_arg(a, 15),
        )
        .into(),
        Op::MaxF32 => max_f32(f32_arg(a, 0), f32_arg(a, 1)).into(),
        Op::MaxV2 => Vector2::max(v2_arg(a, 0), v2_arg(a, 1)).into(),
        Op::MaxV => Vector::max(v_arg(a, 0), v_arg(a, 1)).into(),
        Op::MaxV3 => Vector3::max(v3_arg(a, 0), v3_arg(a, 1)).into(),
        Op::MaxV3D => Vector3D::max(v3d_arg(a, 0), v3d_arg(a, 1)).into(),
        Op::MaxV4 => Vector4::max(v4_arg(a, 0), v4_arg(a, 1)).into(),
        Op::MinF32 => min_f32(f32_arg(a, 0), f32_arg(a, 1)).into(),
        Op::MinV2 => Vector2::min(v2_arg(a, 0), v2_arg(a, 1)).into(),
        Op::MinV => Vector::min(v_arg(a, 0), v_arg(a, 1)).into(),
        Op::MinV3 => Vector3::min(v3_arg(a, 0), v3_arg(a, 1)).into(),
        Op::MinV3D => Vector3D::min(v3d_arg(a, 0), v3d_arg(a, 1)).into(),
        Op::MinV4 => Vector4::min(v4_arg(a, 0), v4_arg(a, 1)).into(),
        Op::ModF32 => (f32_arg(a, 0) % f32_arg(a, 1)).into(),
        Op::ModV2 => {
            let (x, y) = (v2_arg(a, 0), v2_arg(a, 1));
            Vector2::new(x.x % y.x, x.y % y.y).into()
        }
        Op::ModV => {
            let (x, y) = (v_arg(a, 0), v_arg(a, 1));
            Vector::new(x.x % y.x, x.y % y.y).into()
        }
        Op::ModV3 => {
            let (x, y) = (v3_arg(a, 0), v3_arg(a, 1));
            Vector3::new(x.x % y.x, x.y % y.y, x.z % y.z).into()
        }
        Op::ModV3D => {
            let (x, y) = (v3d_arg(a, 0), v3d_arg(a, 1));
            Vector3D::new(x.x % y.x, x.y % y.y, x.z % y.z).into()
        }
        Op::ModV4 => {
            let (x, y) = (v4_arg(a, 0), v4_arg(a, 1));
            Vector4::new(x.x % y.x, x.y % y.y, x.z % y.z, x.w % y.w).into()
        }
        Op::NormQuat => Quaternion::normalize(q_arg(a, 0)).into(),
        Op::NormV2 => Vector2::normalize(v2_arg(a, 0)).into(),
        Op::NormV => Vector::normalize_vector(v_arg(a, 0)).into(),
        Op::NormV3 => Vector3::normalize(v3_arg(a, 0)).into(),
        Op::NormV3D => {
            let v = v3d_arg(a, 0);
            Vector3D::divide_scalar(v, v.length()).into()
        }
        Op::NormV4 => Vector4::normalize(v4_arg(a, 0)).into(),
        Op::Pow => ((f32_arg(a, 0) as f64).powf(f32_arg(a, 1) as f64) as f32).into(),
        Op::QuatAxisV3 => Quaternion::create_from_axis_angle(v3_arg(a, 0), f32_arg(a, 1)).into(),
        Op::QuatAxisV3D => Quaternion::create_from_axis_angle(v3d_arg(a, 0).into(), f32_arg(a, 1)).into(),
        Op::QuatNew => Quaternion::new(f32_arg(a, 0), f32_arg(a, 1), f32_arg(a, 2), f32_arg(a, 3)).into(),
        Op::Round => via_f64(f32_arg(a, 0), f64::round_ties_even).into(),
        Op::ScaleF32 => (f32_arg(a, 0) * f32_arg(a, 1)).into(),
        Op::ScaleM3x2 => (m3_arg(a, 0) * f32_arg(a, 1)).into(),
        Op::ScaleM4x4 => (m4_arg(a, 0) * f32_arg(a, 1)).into(),
        Op::ScaleV2 => (v2_arg(a, 0) * f32_arg(a, 1)).into(),
        Op::ScaleV => (v_arg(a, 0) * (f32_arg(a, 1) as f64)).into(),
        Op::ScaleV3 => (v3_arg(a, 0) * f32_arg(a, 1)).into(),
        Op::ScaleV3D => Vector3D::multiply_scalar(v3d_arg(a, 0), f32_arg(a, 1) as f64).into(),
        Op::ScaleV4 => (v4_arg(a, 0) * f32_arg(a, 1)).into(),
        Op::Sin => via_f64(f32_arg(a, 0), f64::sin).into(),
        Op::SmoothF32 => smooth_step(f32_arg(a, 0), f32_arg(a, 1), f32_arg(a, 2)).into(),
        Op::SmoothV2 => smooth_step_vector2(v2_arg(a, 0), v2_arg(a, 1), v2_arg(a, 2)).into(),
        Op::SmoothV => smooth_step_vector(v_arg(a, 0), v_arg(a, 1), v_arg(a, 2)).into(),
        Op::SmoothV3 => smooth_step_vector3(v3_arg(a, 0), v3_arg(a, 1), v3_arg(a, 2)).into(),
        Op::SmoothV3D => smooth_step_vector3d(v3d_arg(a, 0), v3d_arg(a, 1), v3d_arg(a, 2)).into(),
        Op::SmoothV4 => smooth_step_vector4(v4_arg(a, 0), v4_arg(a, 1), v4_arg(a, 2)).into(),
        Op::SlerpF32 => lerp(f32_arg(a, 0), f32_arg(a, 1), f32_arg(a, 2)).into(),
        Op::SlerpQuat => Quaternion::slerp(q_arg(a, 0), q_arg(a, 1), f32_arg(a, 2)).into(),
        Op::Sqrt => via_f64(f32_arg(a, 0), f64::sqrt).into(),
        Op::Square => {
            let x = f32_arg(a, 0);
            (x * x).into()
        }
        Op::Tan => via_f64(f32_arg(a, 0), f64::tan).into(),
        Op::ToRadians => (((f32_arg(a, 0) as f64) * std::f64::consts::PI / 180.0) as f32).into(),
        Op::ToDegrees => (((f32_arg(a, 0) as f64) * 180.0 / std::f64::consts::PI) as f32).into(),
        Op::TransformV2 => Vector2::transform(v2_arg(a, 0), m3_arg(a, 1)).into(),
        Op::TransformV3 => Vector3::transform(v3_arg(a, 0), m4_arg(a, 1)).into(),
        Op::TransformV4 => Vector4::transform(v4_arg(a, 0), m4_arg(a, 1)).into(),
        Op::RelUnitAbs => RelativeUnit::Absolute.into(),
        Op::RelUnitRel => RelativeUnit::Relative.into(),
        Op::RelPoint => RelativePoint::new(
            f32_arg(a, 0) as f64,
            f32_arg(a, 1) as f64,
            a[2].cast_or_default::<RelativeUnit>(),
        )
        .into(),
        Op::RelScalar => {
            RelativeScalar::new(f32_arg(a, 0) as f64, a[1].cast_or_default::<RelativeUnit>()).into()
        }
        Op::Vec2New => Vector::new(f32_arg(a, 0) as f64, f32_arg(a, 1) as f64).into(),
        Op::Vec3New => Vector3D::new(f32_arg(a, 0) as f64, f32_arg(a, 1) as f64, f32_arg(a, 2) as f64).into(),
        Op::Vec3FromV2 => Vector3::from_vector2(v2_arg(a, 0), f32_arg(a, 1)).into(),
        Op::Vec3FromV => {
            let v = v_arg(a, 0);
            Vector3D::new(v.x, v.y, f32_arg(a, 1) as f64).into()
        }
        Op::Vec4New => Vector4::new(f32_arg(a, 0), f32_arg(a, 1), f32_arg(a, 2), f32_arg(a, 3)).into(),
        Op::Vec4FromV2 => Vector4::from_vector2(v2_arg(a, 0), f32_arg(a, 1), f32_arg(a, 2)).into(),
        Op::Vec4FromV3 => Vector4::from_vector3(v3_arg(a, 0), f32_arg(a, 1)).into(),
    }
}

impl BuiltInExpressionFfi {
    /// The shared instance.
    #[inline]
    pub fn instance() -> &'static BuiltInExpressionFfi {
        &INSTANCE
    }
}

#[cold]
#[optimize(size)]
fn match_pass(name: &str, arguments: &[ExpressionVariant], mode: u8) -> Option<ExpressionVariant> {
    'entries: for entry in ENTRIES {
        if entry.params.len() != arguments.len() || !name.eq_ignore_ascii_case(entry.name) {
            continue;
        }
        for (&parameter, argument) in entry.params.iter().zip(arguments) {
            let arg = argument.variant_type();
            if parameter == arg {
                continue;
            }
            let ok = match mode {
                0 => false,
                1 => {
                    (parameter == T::Vector3D && arg == T::Vector3)
                        || (parameter == T::Vector && arg == T::Vector2)
                }
                _ => {
                    (parameter == T::Vector3D && arg == T::Vector3)
                        || (parameter == T::Vector && arg == T::Vector2)
                        || (arg == T::Vector3D && parameter == T::Vector3)
                        || (arg == T::Vector && parameter == T::Vector2)
                }
            };
            if !ok {
                continue 'entries;
            }
        }
        return Some(eval_op(entry.op, arguments));
    }
    None
}

impl IExpressionForeignFunctionInterface for BuiltInExpressionFfi {
    fn call(&self, name: &str, arguments: &[ExpressionVariant]) -> Option<ExpressionVariant> {
        match_pass(name, arguments, 0)
            .or_else(|| match_pass(name, arguments, 1))
            .or_else(|| match_pass(name, arguments, 2))
    }
}
