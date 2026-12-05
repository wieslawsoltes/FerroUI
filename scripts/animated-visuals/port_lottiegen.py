#!/usr/bin/env python3
"""Ports the output of LottieGen (C++/WinRT or C#) to Rust for ferroui-animated-visuals.

LottieGen compiles a Lottie document into code that builds a tree of
Microsoft.UI.Composition objects once (visuals, shapes, geometries, brushes) and
binds their properties to key frame and expression animations driven by the
`Progress` property of the root visual. WinUI ships its animated icons
(`AnimatedBackVisualSource`, ...) and the visuals of `ProgressRing` as such code,
and the WinUI Gallery its `LottieLogo1`.

This script runs that code symbolically: it starts at `Root()`, follows the calls
in their order, and writes every composition call it makes as one line of Rust
against the composition API of FerroUI (`ferroui_base::rendering::composition`)
and the helpers of `ferroui_animated_visuals::codegen`. The result builds the
same tree, with the same animations, once per visual; nothing is redrawn per
frame.

Usage:
    port_lottiegen.py <source.cpp|source.cs> [--header <source.h>] --out <file.rs>
                      [--crate-path crate|ferroui_animated_visuals] [--attribution TEXT]

Differences from WinUI handled here, each named where it is written:
- A reference parameter of an expression is named by a letter first (`_` is
  `root`, `_theme` is `theme`): the expression parser of the port starts an
  identifier with a letter.
- `IsVisible` is the property `Visible` of a FerroUI visual.
- `RotationAngleInDegrees` is not an animation target in FerroUI: the animation
  animates `RotationAngle`, in radians.
- A `Vector2` animation of a shape, geometry or visual property animates a
  `Vector` (FerroUI's two-dimensional value); of a property set, a `Vector2`.
- `TransformMatrix._11` / `._22` animations of a shape whose matrix starts as
  zero (the scale layers of LottieGen's C# output) animate `Scale.X` / `Scale.Y`.

Python 3, standard library only.
"""

import argparse
import math
import re
import sys

# --- lexing --------------------------------------------------------------------------------

TOKEN = re.compile(
    r"""
    (?P<ws>\s+)
  | (?P<str>L?"(?:[^"\\]|\\.)*")
  | (?P<num>0[xX][0-9A-Fa-f]+|(?:\d+\.\d*|\.\d+|\d+)(?:[eE][+-]?\d+)?[fFlLdDmM]?)
  | (?P<id>[A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*)*)
  | (?P<op>->|::|==|!=|<=|>=|&&|\|\||[{}()\[\],.;=*/+\-<>?:!&|])
    """,
    re.VERBOSE,
)


def tokenize(text):
    out = []
    pos = 0
    while pos < len(text):
        m = TOKEN.match(text, pos)
        if not m:
            raise SyntaxError(f"cannot read {text[pos:pos + 40]!r}")
        pos = m.end()
        kind = m.lastgroup
        if kind == "ws":
            continue
        out.append((kind, m.group(kind)))
    return out


def strip_comments(text):
    out = []
    i = 0
    n = len(text)
    while i < n:
        c = text[i]
        if c == '"':
            j = i + 1
            while j < n and text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            out.append(text[i:j + 1])
            i = j + 1
        elif text.startswith("//", i):
            j = text.find("\n", i)
            i = n if j < 0 else j
        elif text.startswith("/*", i):
            j = text.find("*/", i)
            i = n if j < 0 else j + 2
        else:
            out.append(c)
            i += 1
    return "".join(out)


def balanced(text, start):
    """The index after the brace that closes the one at `start`."""
    depth = 0
    i = start
    while i < len(text):
        c = text[i]
        if c == '"':
            i += 1
            while text[i] != '"':
                i += 2 if text[i] == "\\" else 1
        elif c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                return i + 1
        i += 1
    raise SyntaxError("unbalanced braces")


# --- the model of the run ------------------------------------------------------------------

class Obj:
    """A value of the symbolic run: a composition object (with its Rust local), or a
    collection or helper the code reaches through one."""

    def __init__(self, kind, var=None, **extra):
        self.kind = kind
        self.var = var
        self.__dict__.update(extra)

    def __repr__(self):
        return f"Obj({self.kind}, {self.var})"


VISUAL_KINDS = {"container_visual", "shape_visual"}
SHAPE_KINDS = {"container_shape", "sprite_shape"}
GEOMETRY_KINDS = {"path_geometry", "ellipse_geometry", "rounded_rectangle_geometry", "rectangle_geometry"}
ANIMATION_KINDS = {"scalar_animation", "vector2_animation", "vector3_animation", "boolean_animation", "color_animation"}


def fmt(value):
    """A Rust float literal of a number."""
    value = float(value)
    if value == 0:
        return "0.0"
    text = repr(value)
    if "e" in text or "E" in text:
        mantissa, exponent = text.lower().split("e")
        if "." not in mantissa:
            mantissa += ".0"
        return f"{mantissa}e{int(exponent)}"
    if "." not in text:
        text += ".0"
    return text


def rust_str(text):
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"') + '"'


def letter_initial(name):
    """A reference parameter name the expression parser of the port accepts: an identifier there
    starts with a letter (WinUI's also takes `_`). LottieGen names the root's property set `_` and
    the theme property set `_theme`: they become `root` and `theme`."""
    return "root" if name == "_" else name.lstrip("_")


def letter_initial_expression(text):
    """`letter_initial` for every identifier of an expression that starts with `_`."""
    return re.sub(r"(?<![\w.])_(\w*)", lambda m: letter_initial("_" + m.group(1)), text)


class Emitter:
    def __init__(self):
        self.lines = []
        self.counter = 0

    def new_var(self, prefix="v"):
        self.counter += 1
        return f"{prefix}{self.counter}"

    def line(self, text):
        self.lines.append("    " + text)


def anim_target(obj):
    """A Rust expression of `obj` as `&dyn ICompositionObjectAnimations`."""
    if obj.kind in ("container_visual", "property_set", "controller"):
        return f"&*{obj.var}"
    return f"&**{obj.var}"


def object_rc(obj):
    """A Rust expression of `obj` as `Rc<dyn AsCompositionObject>`."""
    if obj.kind in ("container_visual", "property_set"):
        return f"{obj.var}.clone()"
    return f"(*{obj.var}).clone()"


def visual_rc(obj):
    if obj.kind == "container_visual":
        return f"{obj.var}.clone()"
    if obj.kind == "shape_visual":
        return f"(*{obj.var}).clone()"
    raise TypeError(f"not a visual: {obj}")


class Run:
    def __init__(self, methods, emitter, csharp):
        self.methods = methods
        self.e = emitter
        self.csharp = csharp
        self.fields = {}
        self.expression_cache = {}
        self.compositor = Obj("compositor", "c")
        self.theme = Obj("property_set", "theme")
        self.reusable = None
        self.zero_matrix_shapes = set()
        self.matrix_shapes = set()
        # The property set of each object, and the names inserted into it (FerroUI reads the
        # entries of `Properties` through the property set, not as members of the object).
        self.property_sets = {}
        self.custom = {}
        self.fields["_c"] = self.compositor
        self.fields["_themeProperties"] = self.theme
        self.fields["_reusableExpressionAnimation"] = Obj("expression", None, expression="", params=[])

    # --- statements --------------------------------------------------------------------

    def call_method(self, name, args):
        if name in HELPERS:
            return HELPERS[name](self, *args)
        method = self.methods.get(name)
        if method is None:
            raise NameError(f"no method {name}")
        params, body = method
        if params and not args:
            raise TypeError(f"{name} takes arguments")
        if "CreateGeometryGroup" in body or "CanvasGeometry.CreateGroup" in body:
            # A group of geometries: their figures in one path, with the fill mode of the group.
            fill = "F1" if ("WINDING" in body or "Winding" in body) else "F0"
            figures = []
            for part in re.findall(r"(Geometry_\w+)\(\)", body):
                if part == name:
                    continue
                figures.append(self.call_method(part, []).data.split(" ", 1)[1])
            return Obj("canvas_geometry", None, data=fill + " " + " ".join(figures))
        if method_is_geometry(body):
            return geometry_from_body(body, self.csharp)
        scope = dict(zip(params, args))
        return self.exec_block(body, scope)

    def exec_block(self, body, scope):
        tokens = tokenize(body)
        p = Parser(tokens, self, scope)
        return p.block()

    # --- objects -----------------------------------------------------------------------

    def create(self, kind, rust, var_prefix="v", **extra):
        var = self.e.new_var(var_prefix)
        self.e.line(f"let {var} = {rust};")
        return Obj(kind, var, **extra)

    def compositor_call(self, name, args):
        c = "c"
        if name == "CreateContainerVisual":
            return self.create("container_visual", f"{c}.create_container_visual()")
        if name == "CreateShapeVisual":
            return self.create("shape_visual", f"{c}.create_shape_visual()")
        if name == "CreateContainerShape":
            return self.create("container_shape", f"{c}.create_container_shape()")
        if name == "CreateSpriteShape":
            if args and args[0] is not None:
                return self.create(
                    "sprite_shape",
                    f"{c}.create_sprite_shape_with_geometry(Some((*{args[0].var}).clone()))",
                )
            return self.create("sprite_shape", f"{c}.create_sprite_shape()")
        if name == "CreatePathGeometry":
            if args:
                return self.create("path_geometry", f"{c}.create_path_geometry_with_path(Some({args[0].var}.clone()))")
            return self.create("path_geometry", f"{c}.create_path_geometry()")
        if name == "CreateEllipseGeometry":
            return self.create("ellipse_geometry", f"{c}.create_ellipse_geometry()")
        if name == "CreateRoundedRectangleGeometry":
            return self.create("rounded_rectangle_geometry", f"{c}.create_rounded_rectangle_geometry()")
        if name == "CreateRectangleGeometry":
            return self.create("rectangle_geometry", f"{c}.create_rectangle_geometry()")
        if name == "CreateColorBrush":
            if args:
                return self.create("color_brush", f"{c}.create_color_brush_with_color({color(args[0])})")
            return self.create("color_brush", f"{c}.create_color_brush()")
        if name == "CreateInsetClip":
            return self.create("inset_clip", f"{c}.create_inset_clip()")
        if name == "CreateCubicBezierEasingFunction":
            (x1, y1), (x2, y2) = args
            return self.create(
                "easing",
                f"cubic_bezier({fmt(x1)}, {fmt(y1)}, {fmt(x2)}, {fmt(y2)})",
            )
        if name == "CreateStepEasingFunction":
            return self.create("step_easing", "step_easing()")
        if name == "CreateLinearEasingFunction":
            return self.create("easing", "linear_easing()")
        if name == "CreateExpressionAnimation":
            return Obj("expression", None, expression=letter_initial_expression(args[0]) if args else "", params=[])
        if name == "CreatePropertySet":
            return self.create("property_set", f"{c}.create_property_set()")
        m = re.fullmatch(r"Create(Scalar|Vector2|Vector3|Boolean|Color)KeyFrameAnimation", name)
        if m:
            kind = m.group(1).lower() + "_animation"
            return Obj(kind, None, frames=[], duration=None, params=[], emitted={})
        raise NameError(f"compositor call {name}")

    # --- animations --------------------------------------------------------------------

    def emit_animation(self, anim, target, prop):
        """Writes the animation for its use on `prop` of `target` (once per conversion)."""
        if anim.kind == "expression":
            anim = Obj("expression", None, expression=anim.expression, params=self.bind_params(anim.expression, anim.params))
            key = (anim.expression, tuple((n, o.var) for n, o in anim.params))
            if key in self.expression_cache:
                return self.expression_cache[key]
            var = self.e.new_var("x")
            self.e.line(f"let {var} = c.create_expression_animation_with({rust_str(anim.expression)});")
            for name, obj in anim.params:
                self.e.line(f"{var}.set_reference_parameter({rust_str(name)}, {object_rc(obj)});")
            self.expression_cache[key] = var
            return var
        degrees = prop == "RotationAngle" and getattr(anim, "degrees", False)
        on_property_set = target.kind == "property_set"
        key = (degrees, on_property_set)
        if key in anim.emitted:
            return anim.emitted[key]
        var = self.e.new_var("a")
        kind = anim.kind
        if kind == "scalar_animation":
            factory = "create_scalar_key_frame_animation"
        elif kind == "vector2_animation":
            factory = "create_vector2_key_frame_animation" if on_property_set else "create_vector_key_frame_animation"
        elif kind == "vector3_animation":
            factory = "create_vector3_key_frame_animation" if on_property_set else "create_vector3d_key_frame_animation"
        elif kind == "boolean_animation":
            factory = "create_boolean_key_frame_animation"
        else:
            factory = "create_color_key_frame_animation"
        self.e.line(f"let {var} = c.{factory}();")
        texts = " ".join(f[3] for f in anim.frames if f[3] is not None)
        params = self.bind_params(texts, anim.params)
        if anim.duration is not None:
            self.e.line(f"{var}.set_duration(ticks({anim.duration}));")
        for name, obj in params:
            self.e.line(f"{var}.set_reference_parameter({rust_str(name)}, {object_rc(obj)});")
        for progress, value, easing, expression in anim.frames:
            easing_arg = None
            if easing is not None:
                easing_arg = f"{easing.var}.clone()"
            if expression is not None:
                text = expression
                if degrees:
                    text = f"({text}) * {fmt(math.pi / 180.0)}"
                ease = f"Some(easing({easing_arg}))" if easing_arg else "None"
                self.e.line(f"{var}.insert_expression_key_frame({fmt(progress)}, {rust_str(text)}, {ease});")
                continue
            if kind == "scalar_animation":
                v = float(value) * (math.pi / 180.0) if degrees else value
                rv = fmt(v)
            elif kind == "vector2_animation":
                rv = (
                    f"Vector2::new({fmt(value[0])}, {fmt(value[1])})"
                    if on_property_set
                    else f"Vector::new({fmt(value[0])}, {fmt(value[1])})"
                )
            elif kind == "vector3_animation":
                ctor = "Vector3::new" if on_property_set else "Vector3D::new"
                rv = f"{ctor}({fmt(value[0])}, {fmt(value[1])}, {fmt(value[2])})"
            elif kind == "boolean_animation":
                rv = "true" if value else "false"
            else:
                rv = color(value)
            if easing_arg:
                self.e.line(f"{var}.insert_key_frame_with_easing({fmt(progress)}, {rv}, {easing_arg});")
            else:
                self.e.line(f"{var}.insert_key_frame({fmt(progress)}, {rv});")
        anim.emitted[key] = var
        return var

    def redirect(self, target, prop):
        if prop in self.custom.get(target.var, ()):
            return self.property_sets[target.var]
        return target

    def bind_params(self, expression, params):
        out = []
        for name, obj in params:
            custom = self.custom.get(obj.var, set())
            used = set(re.findall(r"\b" + re.escape(name) + r"\.(\w+)", expression))
            if used and used <= custom:
                obj = self.property_sets[obj.var]
            elif used & custom:
                raise NotImplementedError(f"{expression}: members and entries of one object")
            out.append((name, obj))
        return out

    def start_animation(self, target, prop, anim):
        target = self.redirect(target, prop)
        prop = self.map_property(target, prop, anim)
        var = self.emit_animation(anim, target, prop)
        self.e.line(f"{target.var}.start_animation({rust_str(prop)}, &*{var});")
        return target, prop

    def map_property(self, target, prop, anim=None):
        if prop == "IsVisible":
            return "Visible"
        if prop == "RotationAngleInDegrees":
            if anim is not None:
                anim.degrees = True
            return "RotationAngle"
        if prop in ("TransformMatrix._11", "TransformMatrix._22"):
            if target.var in self.matrix_shapes:
                raise NotImplementedError(f"{prop} of a shape with a matrix that is not zero")
            return "Scale.X" if prop.endswith("_11") else "Scale.Y"
        return prop

    def map_expression(self, text):
        return text.replace("TransformMatrix._11", "Scale.X").replace("TransformMatrix._22", "Scale.Y")

    def controller(self, target, prop):
        target = self.redirect(target, prop)
        prop = self.map_property(target, prop)
        var = self.e.new_var("k")
        self.e.line(f"let {var} = {target.var}.try_get_animation_controller({rust_str(prop)}).expect(\"the animation was started\");")
        return Obj("controller", var)

    # --- members -----------------------------------------------------------------------

    def member_get(self, obj, name):
        if obj.kind in ("container_visual", "shape_visual") and name == "Children":
            return Obj("children", None, owner=obj)
        if name == "Shapes":
            return Obj("shapes", None, owner=obj)
        if name == "Properties":
            if obj.kind == "property_set":
                return obj
            existing = self.property_sets.get(obj.var)
            if existing is not None:
                return existing
            ps = self.create("property_set", f"properties({anim_target(obj)})", "p", owner=obj)
            self.property_sets[obj.var] = ps
            return ps
        raise NameError(f"{obj.kind}.{name}")

    def member_set(self, obj, name, value):
        v = obj.var
        k = obj.kind
        if k in ANIMATION_KINDS:
            if name == "Duration":
                obj.duration = value
                return
            if name in ("IterationBehavior", "IterationCount", "StopBehavior"):
                raise NotImplementedError(f"{k}.{name}")
        if k == "expression":
            if name == "Expression":
                obj.expression = value
                return
        if k in ("step_easing",):
            if name == "IsFinalStepSingleFrame":
                self.e.line(f"{v}.set_is_final_step_single_frame({'true' if value else 'false'});")
                return
            if name == "IsInitialStepSingleFrame":
                self.e.line(f"{v}.set_is_initial_step_single_frame({'true' if value else 'false'});")
                return
        if k in VISUAL_KINDS:
            if name == "Clip":
                self.e.line(f"{v}.set_composition_clip(Some((*{value.var}).clone()));")
                return
            if name == "IsVisible":
                self.e.line(f"{v}.set_visible({'true' if value else 'false'});")
                return
            if name == "Size":
                self.e.line(f"{v}.set_size(Vector::new({fmt(value[0])}, {fmt(value[1])}));")
                return
            if name == "Opacity":
                self.e.line(f"{v}.set_opacity({fmt(value)});")
                return
            if name == "TransformMatrix":
                m = [float(x) for x in value]
                if len(m) != 16:
                    raise TypeError("a visual matrix has 16 elements")
                self.e.line(
                    f"{v}.set_transform_matrix(Matrix::new({fmt(m[0])}, {fmt(m[1])}, {fmt(m[4])}, {fmt(m[5])}, {fmt(m[12])}, {fmt(m[13])}));"
                )
                return
            if name in ("Offset", "Scale", "CenterPoint"):
                x, y = value[0], value[1]
                z = value[2] if len(value) > 2 else (1.0 if name == "Scale" else 0.0)
                setter = {"Offset": "set_offset", "Scale": "set_scale", "CenterPoint": "set_center_point"}[name]
                self.e.line(f"{v}.{setter}(Vector3D::new({fmt(x)}, {fmt(y)}, {fmt(z)}));")
                return
            if name == "Comment":
                return
        if k in SHAPE_KINDS:
            if name == "TransformMatrix":
                m = [float(x) for x in value]
                if all(x == 0 for x in m):
                    # A zero matrix whose scale elements are animated (see the module comment).
                    self.zero_matrix_shapes.add(v)
                    self.e.line(f"{v}.set_scale(Vector::new(0.0, 0.0));")
                    return
                self.matrix_shapes.add(v)
                self.e.line(
                    f"{v}.set_transform_matrix(Matrix::new({fmt(m[0])}, {fmt(m[1])}, {fmt(m[2])}, {fmt(m[3])}, {fmt(m[4])}, {fmt(m[5])}));"
                )
                return
            if name in ("CenterPoint", "Offset", "Scale"):
                setter = {"Offset": "set_offset", "Scale": "set_scale", "CenterPoint": "set_center_point"}[name]
                self.e.line(f"{v}.{setter}(Vector::new({fmt(value[0])}, {fmt(value[1])}));")
                return
            if name == "RotationAngleInDegrees":
                self.e.line(f"{v}.set_rotation_angle_in_degrees({fmt(value)});")
                return
            if name == "RotationAngle":
                self.e.line(f"{v}.set_rotation_angle({fmt(value)});")
                return
            if name in ("FillBrush", "StrokeBrush"):
                setter = "set_fill_brush" if name == "FillBrush" else "set_stroke_brush"
                self.e.line(f"{v}.{setter}(Some((*{value.var}).clone()));")
                return
            if name == "Geometry":
                self.e.line(f"{v}.set_geometry(Some((*{value.var}).clone()));")
                return
            if name in ("StrokeThickness", "StrokeMiterLimit", "StrokeDashOffset"):
                setter = "set_" + snake(name)
                self.e.line(f"{v}.{setter}({fmt(value)});")
                return
            if name in ("StrokeDashCap", "StrokeStartCap", "StrokeEndCap"):
                self.e.line(f"{v}.set_{snake(name)}(CompositionStrokeCap::{value});")
                return
            if name == "StrokeLineJoin":
                self.e.line(f"{v}.set_stroke_line_join(CompositionStrokeLineJoin::{value});")
                return
            if name == "IsStrokeNonScaling":
                self.e.line(f"{v}.set_is_stroke_non_scaling({'true' if value else 'false'});")
                return
            if name == "Comment":
                return
        if k in GEOMETRY_KINDS:
            if name in ("TrimStart", "TrimEnd", "TrimOffset"):
                self.e.line(f"{v}.set_{snake(name)}({fmt(value)});")
                return
            if name in ("Radius", "Center", "Size", "Offset", "CornerRadius"):
                self.e.line(f"{v}.set_{snake(name)}(Vector::new({fmt(value[0])}, {fmt(value[1])}));")
                return
        if k == "color_brush" and name == "Color":
            self.e.line(f"{v}.set_color({color(value)});")
            return
        raise NameError(f"set {k}.{name}")

    def method(self, obj, name, args):
        k = obj.kind
        if k == "compositor":
            return self.compositor_call(name, args)
        if name == "StartAnimation":
            prop, anim = args[0], args[1]
            if anim.kind == "expression":
                anim = Obj("expression", None, expression=self.map_expression(anim.expression), params=list(anim.params))
            self.start_animation(obj, prop, anim)
            return None
        if name == "TryGetAnimationController":
            return self.controller(obj, args[0])
        if k == "controller" and name == "Pause":
            self.e.line(f"{obj.var}.pause();")
            return None
        if k == "children":
            if name == "InsertAtTop":
                self.e.line(f"{obj.owner.var}.children().insert_at_top({visual_rc(args[0])});")
                return None
        if k == "shapes":
            if name in ("Append", "Add"):
                self.e.line(f"{obj.owner.var}.shapes().append((*{args[0].var}).clone());")
                return None
        if k == "property_set" and name.startswith("Insert") and getattr(obj, "owner", None) is not None:
            self.custom.setdefault(obj.owner.var, set()).add(args[0])
        if k == "property_set":
            if name == "InsertScalar":
                self.e.line(f"{obj.var}.insert_scalar({rust_str(args[0])}, {fmt(args[1])});")
                return None
            if name == "InsertVector2":
                self.e.line(f"{obj.var}.insert_vector2({rust_str(args[0])}, Vector2::new({fmt(args[1][0])}, {fmt(args[1][1])}));")
                return None
            if name == "InsertBoolean":
                self.e.line(f"{obj.var}.insert_boolean({rust_str(args[0])}, {'true' if args[1] else 'false'});")
                return None
        if k in ANIMATION_KINDS:
            if name == "InsertKeyFrame":
                easing = args[2] if len(args) > 2 else None
                obj.frames.append((args[0], args[1], easing, None))
                return None
            if name == "InsertExpressionKeyFrame":
                easing = args[2] if len(args) > 2 else None
                obj.frames.append((args[0], None, easing, letter_initial_expression(args[1])))
                return None
            if name == "SetReferenceParameter":
                obj.params.append((letter_initial(args[0]), args[1]))
                return None
        if k == "expression":
            if name == "SetReferenceParameter":
                obj.params.append((letter_initial(args[0]), args[1]))
                return None
            if name == "ClearAllParameters":
                obj.params = []
                return None
            if name == "Expression":
                obj.expression = letter_initial_expression(args[0])
                return None
        # C++ property setters are calls with one argument; getters calls without.
        if len(args) == 1:
            self.member_set(obj, name, args[0])
            return None
        if not args:
            return self.member_get(obj, name)
        raise NameError(f"{k}.{name}({len(args)} arguments)")


def snake(name):
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()


def color(value):
    if isinstance(value, Obj) and value.kind == "color":
        a, r, g, b = value.argb
    else:
        a, r, g, b = value
    return f"Color::from_argb({int(a)}, {int(r)}, {int(g)}, {int(b)})"


# --- helpers of the generated classes (written natively) ---------------------------------

def h_start_progress_bound(run, target, prop, anim, progress):
    target, mapped = run.start_animation(target, prop, anim)
    controller = run.controller_for_mapped(target, mapped)
    var = run.emit_animation(progress, controller, "Progress")
    run.e.line(f"{controller.var}.start_animation(\"Progress\", &*{var});")


def controller_for_mapped(self, target, prop):
    var = self.e.new_var("k")
    self.e.line(f"let {var} = {target.var}.try_get_animation_controller({rust_str(prop)}).expect(\"the animation was started\");")
    self.e.line(f"{var}.pause();")
    return Obj("controller", var)


Run.controller_for_mapped = controller_for_mapped


def h_bind(run, target, prop, expression, *pairs):
    anim = Obj("expression", None, expression=expression, params=[])
    for i in range(0, len(pairs), 2):
        anim.params.append((pairs[i], pairs[i + 1]))
    run.start_animation(target, prop, anim)


def h_create_kf(kind):
    def make(run, progress, value, easing=None):
        anim = Obj(kind, None, frames=[], duration="DURATION_TICKS", params=[], emitted={})
        anim.frames.append((progress, value, easing, None))
        return anim
    return make


def h_create_boolean(run, progress, value):
    anim = Obj("boolean_animation", None, frames=[], duration="DURATION_TICKS", params=[], emitted={})
    anim.frames.append((progress, value, None, None))
    return anim


def h_create_sprite_shape(run, geometry, matrix, fill=None):
    shape = run.compositor_call("CreateSpriteShape", [geometry])
    run.member_set(shape, "TransformMatrix", matrix)
    if fill is not None:
        run.member_set(shape, "FillBrush", fill)
    return shape


def h_identity(run, value):
    return value


HELPERS = {
    "StartProgressBoundAnimation": h_start_progress_bound,
    "BindProperty": h_bind,
    "BindProperty2": h_bind,
    "CreateScalarKeyFrameAnimation": h_create_kf("scalar_animation"),
    "CreateVector2KeyFrameAnimation": h_create_kf("vector2_animation"),
    "CreateVector3KeyFrameAnimation": h_create_kf("vector3_animation"),
    "CreateColorKeyFrameAnimation": h_create_kf("color_animation"),
    "CreateBooleanKeyFrameAnimation": h_create_boolean,
    "CreateSpriteShape": h_create_sprite_shape,
    "CanvasGeometryToIGeometrySource2D": h_identity,
}


# --- geometry ------------------------------------------------------------------------------

def method_is_geometry(body):
    return "sink->" in body or "CanvasPathBuilder" in body


NUM = r"-?(?:\d+\.\d*|\.\d+|\d+)(?:[eE][+-]?\d+)?[fF]?"


def nums(text):
    return [float(x.rstrip("fF")) for x in re.findall(NUM, text)]


def path_point(x, y):
    return f"{fmt(x)},{fmt(y)}"


def geometry_from_body(body, csharp):
    fill = "F0"
    parts = []
    for statement in body.split(";"):
        s = statement.strip()
        if "SetFillMode" in s or "SetFilledRegionDetermination" in s:
            fill = "F1" if ("WINDING" in s or "Winding" in s) else "F0"
        elif "BeginFigure" in s:
            x, y = nums(s.split("(", 1)[1])[:2]
            parts.append("M " + path_point(x, y))
        elif "AddBezier" in s or "AddCubicBezier" in s:
            v = nums(s.split("(", 1)[1])[:6]
            parts.append("C " + " ".join(path_point(v[i], v[i + 1]) for i in range(0, 6, 2)))
        elif "AddLine" in s:
            x, y = nums(s.split("(", 1)[1])[:2]
            parts.append("L " + path_point(x, y))
        elif "EndFigure" in s:
            if "CLOSED" in s or "Closed" in s:
                parts.append("Z")
        elif re.search(r"Add(Arc|QuadraticBezier|Geometry)", s):
            raise NotImplementedError(s)
    return Obj("canvas_geometry", None, data=fill + " " + " ".join(parts))


# --- expressions and statements -----------------------------------------------------------

class Parser:
    def __init__(self, tokens, run, scope):
        self.t = tokens
        self.i = 0
        self.run = run
        self.scope = scope

    def peek(self, offset=0):
        j = self.i + offset
        return self.t[j] if j < len(self.t) else (None, None)

    def take(self, value=None):
        tok = self.t[self.i]
        if value is not None and tok[1] != value:
            raise SyntaxError(f"expected {value!r}, got {tok[1]!r} near {self.context()}")
        self.i += 1
        return tok

    def context(self):
        return " ".join(v for _, v in self.t[max(0, self.i - 6): self.i + 6])

    def at_end(self):
        return self.i >= len(self.t)

    def block(self):
        result = None
        while not self.at_end():
            r = self.statement()
            if isinstance(r, Return):
                return r.value
        return result

    def skip_statement(self):
        depth = 0
        while not self.at_end():
            k, v = self.take()
            if v in "({":
                depth += 1
            elif v in ")}":
                depth -= 1
            elif v == ";" and depth == 0:
                return

    def statement(self):
        k, v = self.peek()
        if v == ";":
            self.take()
            return None
        if v == "return":
            self.take()
            if self.peek()[1] == ";":
                self.take()
                return Return(None)
            value = self.expression(assign=True)
            self.take(";")
            return Return(value)
        if v == "using" and self.peek(1)[1] == "(":
            # C#: using (var builder = new CanvasPathBuilder(null)) { ... } is read by the
            # geometry reader; elsewhere it is not expected.
            raise NotImplementedError("using block outside a geometry")
        # Declarations: `const auto x = ...`, `auto x = ...`, `var x = ...`, `Type x = ...`, `Type x;`.
        decl = self.declaration()
        if decl:
            return None
        value = self.expression(assign=True)
        self.take(";")
        return None

    def declaration(self):
        start = self.i
        j = self.i
        words = []
        while j < len(self.t) and self.t[j][0] == "id" and self.t[j][1] not in ("return", "new"):
            words.append(self.t[j][1])
            j += 1
        # Generic types such as winrt::com_ptr<...> are not declarations the run needs.
        if len(words) >= 2 and j < len(self.t) and self.t[j][1] in ("=", ";"):
            name = words[-1]
            self.i = j
            if self.t[j][1] == ";":
                self.take(";")
                self.scope[name] = None
                return True
            self.take("=")
            value = self.expression(assign=True)
            self.take(";")
            self.scope[name] = value
            return True
        self.i = start
        return False

    def expression(self, assign=False):
        left_start = self.i
        value = self.ternary()
        if assign and self.peek()[1] == "=":
            # An assignment: a field, a local or a member (C# property setter).
            target = self.lvalue_at(left_start)
            self.take("=")
            value = self.expression(assign=True)
            self.assign(target, value)
            return value
        return value

    def lvalue_at(self, start):
        # Re-read the left side as a path of names.
        tokens = self.t[start:self.i]
        names = [v for k, v in tokens if k == "id"]
        dots = [v for k, v in tokens if v in (".", "->")]
        if len(names) == 1 and not dots:
            return ("name", names[0])
        if len(names) == 2 and dots:
            return ("member", names[0], names[1])
        raise SyntaxError(f"assignment to {' '.join(v for _, v in tokens)}")

    def assign(self, target, value):
        if target[0] == "name":
            name = target[1]
            if name in self.scope:
                self.scope[name] = value
            else:
                self.run.fields[name] = value
        else:
            obj = self.lookup(target[1])
            self.run.member_set(obj, target[2], value)

    def lookup(self, name):
        if name in self.scope:
            return self.scope[name]
        if name in self.run.fields:
            return self.run.fields[name]
        raise NameError(f"unknown name {name}")

    def ternary(self):
        return self.additive()

    def additive(self):
        value = self.multiplicative()
        while self.peek()[1] in ("+", "-") and isinstance(value, (int, float)):
            op = self.take()[1]
            right = self.multiplicative()
            value = value + right if op == "+" else value - right
        return value

    def multiplicative(self):
        value = self.unary()
        while self.peek()[1] in ("*", "/") and isinstance(value, (int, float)):
            op = self.take()[1]
            right = self.unary()
            value = value * right if op == "*" else value / right
        return value

    def unary(self):
        if self.peek()[1] == "-":
            self.take()
            return -self.unary()
        if self.peek()[1] == "(" and self.peek(1)[0] == "id" and self.peek(2)[1] == ")" and self.peek(3)[1] not in (";", ")", ",", "."):
            # A cast such as (Color)value or (float)x.
            self.take("(")
            self.take()
            self.take(")")
            return self.unary()
        return self.postfix()

    def args(self):
        self.take("(")
        out = []
        while self.peek()[1] != ")":
            out.append(self.expression())
            if self.peek()[1] == ",":
                self.take(",")
        self.take(")")
        return out

    def postfix(self):
        k, v = self.peek()
        if k == "num":
            self.take()
            text = v.rstrip("fFlLdDmM") if not v.lower().startswith("0x") else v
            if text.lower().startswith("0x"):
                return int(text, 16)
            return float(text) if any(c in text for c in ".eE") else int(text)
        if k == "str":
            self.take()
            text = v[1:] if v.startswith("L") else v
            return bytes(text[1:-1], "utf-8").decode("unicode_escape")
        if v == "{":
            self.take("{")
            items = []
            while self.peek()[1] != "}":
                items.append(self.expression())
                if self.peek()[1] == ",":
                    self.take(",")
            self.take("}")
            return tuple(items)
        if v == "new":
            self.take("new")
            type_name = self.take()[1].split("::")[-1].split(".")[-1]
            while self.peek()[1] == ".":
                self.take(".")
                type_name = self.take()[1]
            args = self.args() if self.peek()[1] == "(" else []
            if type_name == "CompositionPath":
                return self.make_path(args[0])
            return construct(type_name, args)
        if k == "id":
            return self.name_chain()
        raise SyntaxError(f"unexpected {v!r} near {self.context()}")

    def name_chain(self):
        k, name = self.take()
        short = name.split("::")[-1]
        # Enumerations and constants.
        if name in ("true", "false"):
            return name == "true"
        if name in ("nullptr", "null"):
            return None
        if "::" in name and re.match(r"(winrt::)?(CompositionStrokeCap|CompositionStrokeLineJoin)", name):
            return short
        if name in ("CompositionStrokeCap", "CompositionStrokeLineJoin") and self.peek()[1] == ".":
            self.take(".")
            return self.take()[1]
        if name == "TimeSpan":
            if self.peek()[1] == "{":
                self.take("{")
                value = self.expression()
                self.take("}")
                return value
            if self.peek()[1] == ".":
                self.take(".")
                member = self.take()[1]
                args = self.args()
                if member == "FromTicks":
                    return args[0]
                raise NotImplementedError(f"TimeSpan.{member}")
        if name == "c_durationTicks":
            return "DURATION_TICKS"
        if self.peek()[1] == "=" and name not in self.scope and name not in self.run.fields:
            # The left side of an assignment to a field not set yet.
            return None
        # Colour helpers.
        if name in ("Microsoft", "Windows", "Color", "ColorHelper") and self.peek()[1] == ".":
            path = [name]
            while self.peek()[1] == ".":
                self.take(".")
                path.append(self.take()[1])
            if path[-1] == "FromArgb":
                a = self.args()
                return Obj("color", None, argb=tuple(a))
            raise NotImplementedError(".".join(path))
        # Calls of the methods of the class.
        if self.peek()[1] == "(" and name not in self.scope and name not in self.run.fields:
            args = self.args()
            if name in ("CompositionPath",):
                return self.make_path(args[0])
            value = self.run.call_method(name, args)
        else:
            value = self.lookup(name)
        # Members.
        while self.peek()[1] in (".", "->"):
            self.take()
            member = self.take()[1]
            if self.peek()[1] == "(":
                args = self.args()
                value = self.run.method(value, member, args)
            else:
                if self.peek()[1] == "=":
                    # C# member assignment: handled by the caller (lvalue).
                    return value
                value = self.run.member_get(value, member)
        return value

    def make_path(self, geometry):
        if isinstance(geometry, Obj) and geometry.kind == "canvas_geometry":
            return self.run.create("path", f"path({rust_str(geometry.data)})", "g")
        raise TypeError(f"a path of {geometry}")


class Return:
    def __init__(self, value):
        self.value = value


def construct(type_name, args):
    if type_name in ("Vector2", "float2"):
        return tuple(args)
    if type_name in ("Vector3", "float3"):
        return tuple(args)
    if type_name in ("Matrix3x2", "float3x2", "Matrix4x4", "float4x4"):
        return tuple(args)
    if type_name == "CompositionPath":
        return ("path_of", args[0])
    raise NotImplementedError(f"new {type_name}")


# --- reading a file ------------------------------------------------------------------------

METHOD = re.compile(
    r"(?m)^[ \t]*(?:(?:static|private|internal|public|protected|const)\s+)*"
    r"(?P<type>[A-Za-z_][\w:]*(?:<[^>()]*>)?)\s+(?P<name>[A-Za-z_]\w*)\s*\((?P<params>[^)]*)\)\s*(?:const\s*)?\{"
)


def read_methods(body):
    methods = {}
    for m in METHOD.finditer(body):
        name = m.group("name")
        if m.group("type") in ("return", "new", "else", "if"):
            continue
        open_brace = m.end() - 1
        end = balanced(body, open_brace)
        params = [p.strip().split()[-1] for p in m.group("params").split(",") if p.strip()]
        methods.setdefault(name, (params, body[open_brace + 1:end - 1]))
    return methods


def class_body(text, csharp):
    if csharp:
        m = re.search(r"sealed\s+(?:partial\s+)?class\s+AnimatedVisual\b[^{]*\{", text)
    else:
        m = re.search(r"class\s+\w*AnimatedVisual\b\s*:[^{]*\{", text)
    if not m:
        raise SyntaxError("no AnimatedVisual class")
    end = balanced(text, m.end() - 1)
    return text[m.end():end - 1]


def facts(text, header, csharp):
    out = {}
    m = re.search(r"c_durationTicks\s*(?:\{\s*|=\s*)(\d+)", text)
    out["duration"] = int(m.group(1))
    m = re.search(r"Size\(\)\s*const\s*\{\s*return\s*\{\s*(" + NUM + r")\s*,\s*(" + NUM + r")", text) or re.search(
        r"IAnimatedVisual\.Size\s*=>\s*new\s+Vector2\(\s*(" + NUM + r")\s*,\s*(" + NUM + r")", text
    )
    out["size"] = (float(m.group(1).rstrip("fF")), float(m.group(2).rstrip("fF")))
    markers = re.findall(r'\{\s*L"(\w+)"\s*,\s*(' + NUM + r")\s*\}", text)
    out["markers"] = [(n, float(v.rstrip("fF"))) for n, v in markers]
    m = re.search(r"FrameCount\(\)\s*\{\s*return\s*(" + NUM + ")", text)
    out["frame_count"] = float(m.group(1).rstrip("fF")) if m else None
    m = re.search(r"Framerate\(\)\s*\{\s*return\s*(" + NUM + ")", text)
    out["frame_rate"] = float(m.group(1).rstrip("fF")) if m else None
    theme = []
    if header:
        for name, values in re.findall(r"c_theme(\w+)\s*\{\s*([^}]*)\}", header):
            argb = [int(x, 16) for x in re.findall(r"0x[0-9A-Fa-f]+", values)]
            theme.append((name, tuple(argb)))
    out["theme"] = theme
    return out


def port(source, header, crate_path, attribution, lead_doc):
    raw = open(source, encoding="utf-8-sig").read()
    csharp = source.endswith(".cs")
    head = open(header, encoding="utf-8-sig").read() if header else None
    info = facts(raw, head, csharp)
    text = strip_comments(raw)
    body = class_body(text, csharp)
    methods = read_methods(body)
    emitter = Emitter()
    run = Run(methods, emitter, csharp)
    root = run.call_method("Root", [])
    lines = []
    lines.append("// @generated by scripts/animated-visuals/port_lottiegen.py; do not edit.")
    for line in attribution.splitlines():
        lines.append("//! " + line if line else "//!")
    if lead_doc:
        lines.append("//!")
        for line in lead_doc.splitlines():
            lines.append("//! " + line if line else "//!")
    lines.append("")
    lines.append("#![allow(clippy::all, dead_code, unused_variables)]")
    lines.append("")
    lines.append(f"use {crate_path}::codegen::*;")
    lines.append("")
    w, h = info["size"]
    lines.append("/// The size of the visual, in device independent pixels.")
    lines.append(f"pub(crate) const SIZE: (f64, f64) = ({fmt(w)}, {fmt(h)});")
    lines.append("/// The length of the animation, in ticks of 100 nanoseconds.")
    lines.append(f"pub(crate) const DURATION_TICKS: i64 = {info['duration']};")
    lines.append("/// The number of frames of the source document (0 when the port does not state it).")
    lines.append(f"pub(crate) const FRAME_COUNT: f64 = {fmt(info['frame_count'] or 0)};")
    lines.append("/// The frame rate of the source document (0 when the port does not state it).")
    lines.append(f"pub(crate) const FRAME_RATE: f64 = {fmt(info['frame_rate'] or 0)};")
    lines.append("/// The markers of the visual, each at its progress.")
    lines.append("pub(crate) const MARKERS: &[(&str, f64)] = &[")
    for name, value in info["markers"]:
        lines.append(f"    ({rust_str(name)}, {fmt(value)}),")
    lines.append("];")
    lines.append("/// The theme colours of the visual (`Foreground`, ...), as A, R, G, B.")
    lines.append("pub(crate) const THEME: &[(&str, [u8; 4])] = &[")
    for name, argb in info["theme"]:
        lines.append(f"    ({rust_str(name)}, [{', '.join(str(x) for x in argb)}]),")
    lines.append("];")
    lines.append("")
    lines.append("/// Builds the composition tree of the visual once: the root visual, whose `Progress`")
    lines.append("/// property drives every animation of the tree. `theme` holds the theme colours as")
    lines.append("/// `Vector4` values (R, G, B, A from 0 to 255).")
    lines.append("pub(crate) fn root(c: &Rc<Compositor>, theme: &Rc<CompositionPropertySet>) -> Rc<CompositionVisual> {")
    lines.extend(emitter.lines)
    lines.append(f"    {root.var}")
    lines.append("}")
    return "\n".join(lines) + "\n"


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("source")
    ap.add_argument("--header")
    ap.add_argument("--out", required=True)
    ap.add_argument("--crate-path", default="crate")
    ap.add_argument("--attribution", default="")
    ap.add_argument("--doc", default="")
    a = ap.parse_args()
    out = port(a.source, a.header, a.crate_path, a.attribution, a.doc)
    with open(a.out, "w", encoding="utf-8") as f:
        f.write(out)


if __name__ == "__main__":
    sys.exit(main())
