use crate::animation::Animatable;
use crate::media::effects::{
    CustomEffectClass, CustomEffectRegistry, IEffect, IEffectInputHandler, ImmutableBlurEffect,
    ImmutableCustomEffect, ImmutableDropShadowEffect,
};
use crate::media::{Color, Colors};
use crate::reactive::{Disposable, Subscription};
use crate::utilities::{FormatError, HandlerList};
use crate::{ferro_class, ferro_impl_classes, FerroObject, FerroObjectImpl, FerroProperty, ObjectType, Upcast};
use std::rc::Rc;

/// Makes the snapshot of a mutable custom effect class (#455).
type CustomSnapshotFn = fn(&FerroObject) -> Option<ImmutableCustomEffect>;

/// Views an interactive custom effect class as its input handler (#455, E7).
type InputHandlerFn = for<'a> fn(&'a FerroObject) -> Option<&'a dyn IEffectInputHandler>;

/// Converts a concrete [`Effect`] handle into its [`IEffect`] adapter without a monolithic
/// blanket adapter referencing every built-in effect subclass.
pub(crate) type EffectAdapterFn = fn(crate::Ref<Effect>) -> Rc<dyn IEffect>;

/// Base class of the mutable effects.
#[repr(C)]
pub struct Effect {
    base: Animatable,
    pub(crate) invalidated: HandlerList<dyn Fn()>,
    /// For a custom effect class, how its snapshot is made (#455).
    custom: Option<CustomSnapshotFn>,
    /// For an interactive custom effect class, how its input handler is
    /// found (#455, E7).
    input: Option<InputHandlerFn>,
    /// Concrete `IEffect` adapter factory installed by each subclass constructor.
    pub(crate) adapter: EffectAdapterFn,
}

/// The snapshot of the object as the custom effect class `T`.
fn custom_snapshot_of<T: CustomEffectClass>(object: &FerroObject) -> Option<ImmutableCustomEffect> {
    object.downcast_ref::<T>().map(<T as CustomEffectClass>::to_custom_effect)
}

/// The object as the input handler of the interactive effect class `T`.
fn input_handler_of<T: CustomEffectClass + IEffectInputHandler>(object: &FerroObject) -> Option<&dyn IEffectInputHandler> {
    object.downcast_ref::<T>().map(|effect| effect as &dyn IEffectInputHandler)
}

ferro_class!(Effect: Animatable);
crate::ferro_class_info!(Effect { interfaces: [std::rc::Rc<dyn crate::media::effects::IEffect>] });
ferro_impl_classes!(Effect: FerroObjectImpl);

impl Effect {
    /// Creates the class data; see [`FerroObject::construct`].
    pub fn construct() -> Self {
        Self::construct_with_adapter(crate::media::effects::i_effect::base_effect_adapter)
    }

    /// Creates the class data with a concrete subclass [`IEffect`] adapter factory.
    pub(crate) fn construct_with_adapter(adapter: EffectAdapterFn) -> Self {
        Self { base: Animatable::construct(), invalidated: HandlerList::new(), custom: None, input: None, adapter }
    }

    /// Creates the class data of a custom effect class `T` (#455, not from
    /// upstream): its handle converts to `Rc<dyn IEffect>` as the built-in
    /// effects do, and what crosses to the render thread is its snapshot,
    /// [`CustomEffectClass::to_custom_effect`]. A property of `T` that
    /// affects the effect is declared with [`affects_render`](Self::affects_render)
    /// (or `T` calls [`raise_invalidated`](Self::raise_invalidated) when a
    /// value changes), so that a new snapshot is taken.
    pub fn construct_custom<T: CustomEffectClass>() -> Self {
        ferroui_compositor::ensure_compositor_hooks();
        crate::rendering::composition::effects::install_effect_graph_prewarm_hook();
        Self { custom: Some(custom_snapshot_of::<T>), ..Self::construct() }
    }

    /// Creates the class data of an interactive custom effect class `T`
    /// (#455, E7, not from upstream): a custom effect class
    /// ([`construct_custom`](Self::construct_custom)) that receives the
    /// pointer input of the element it is the effect of, through
    /// [`IEffectInputHandler`]. When it is set as the `Effect` of an input
    /// element, the element routes its pointer events to it with an
    /// [`EffectHostContext`](crate::media::effects::EffectHostContext); when
    /// it is replaced or cleared, the routing ends. The state the input
    /// changes lives in `T`, which raises
    /// [`invalidated`](Self::invalidated) so that the next snapshot carries it
    /// to the render thread.
    pub fn construct_interactive<T: CustomEffectClass + IEffectInputHandler>() -> Self {
        Self { input: Some(input_handler_of::<T>), ..Self::construct_custom::<T>() }
    }

    /// Whether the effect is a custom effect class
    /// ([`construct_custom`](Self::construct_custom)).
    pub fn is_custom(&self) -> bool {
        self.custom.is_some()
    }

    /// Whether the effect is an interactive custom effect class
    /// ([`construct_interactive`](Self::construct_interactive)).
    pub fn is_interactive(&self) -> bool {
        self.input.is_some()
    }

    /// The input handler of an interactive custom effect class; `None` for
    /// the other effects.
    pub fn input_handler(&self) -> Option<&dyn IEffectInputHandler> {
        let input = self.input?;
        let object: &FerroObject = self.upcast();
        input(object)
    }

    /// The snapshot of a custom effect class; `None` for the built-in
    /// effect classes.
    pub fn custom_snapshot(&self) -> Option<ImmutableCustomEffect> {
        let snapshot = self.custom?;
        let object: &FerroObject = self.upcast();
        snapshot(object)
    }

    /// Marks a property on a class deriving from [`Effect`] as affecting the
    /// effect's visual appearance: a change raises
    /// [`invalidated`](Self::invalidated).
    pub fn affects_render<T: ObjectType + Upcast<Effect>>(properties: &[&'static FerroProperty]) {
        for property in properties {
            property.changed().subscribe(|e| {
                if let Some(sender) = e.sender().downcast_ref::<T>() {
                    let effect: &Effect = sender.upcast();
                    effect.raise_invalidated();
                }
            }).detach();
        }
    }

    /// Raises the invalidated notification.
    pub fn raise_invalidated(&self) {
        if self.invalidated.is_empty() {
            return;
        }
        for (_, handler) in self.invalidated.snapshot().iter() {
            handler();
        }
    }

    /// Subscribes to invalidation of the effect: raised when a change
    /// requires the affected content to be redrawn. Dropping the returned
    /// guard removes the handler; [`Subscription::detach`] keeps it for the
    /// life of the effect.
    pub fn invalidated(&self, handler: impl Fn() + 'static) -> Subscription {
        let token = self.invalidated.add(Rc::new(handler));
        let object: &FerroObject = self.upcast();
        let weak = object.to_weak();
        Subscription::new(Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                if let Some(this) = this.downcast_ref::<Effect>() {
                    this.invalidated.remove(token);
                }
            }
        }))
    }

    fn parse_error(s: &str) -> FormatError {
        FormatError::from_string(format!("Unable to parse effect: {s}"))
    }

    /// Parses an effect: `blur(<radius>)`,
    /// `drop-shadow(<offset-x> <offset-y> [<blur-radius> [<color>]])`, or a
    /// registered custom effect, `<name>(<parameter>=<value>, ...)`
    /// ([`CustomEffectRegistry::parse`], #455).
    pub fn parse(s: &str) -> Result<Rc<dyn IEffect>, FormatError> {
        if let Some(custom) = CustomEffectRegistry::parse(s) {
            return custom.map(|effect| Rc::new(effect) as Rc<dyn IEffect>);
        }
        Self::parse_blur_or_drop_shadow(s)
    }

    /// Parses one of the two effects a binding for another language has a class for; any other text fails, that of a registered effect too. A
    /// program that names only this one is linked without the registered effects and their shaders.
    #[cfg(feature = "language-binding")]
    #[doc(hidden)]
    pub fn parse_described(s: &str) -> Result<Rc<dyn IEffect>, FormatError> {
        Self::parse_blur_or_drop_shadow(s)
    }

    fn parse_blur_or_drop_shadow(s: &str) -> Result<Rc<dyn IEffect>, FormatError> {
        let mut r = TokenParser::new(s);
        if r.try_consume_str("blur") {
            let radius = match (r.try_consume('('), r.try_parse_double()) {
                (true, Some(radius)) if r.try_consume(')') && r.is_eof_with_whitespace() => radius,
                _ => return Err(Self::parse_error(s)),
            };
            return Ok(Rc::new(ImmutableBlurEffect::new(radius)));
        }

        if r.try_consume_str("drop-shadow") {
            if !r.try_consume('(') {
                return Err(Self::parse_error(s));
            }
            let Some(offset_x) = r.try_parse_double() else { return Err(Self::parse_error(s)) };
            let Some(offset_y) = r.try_parse_double() else { return Err(Self::parse_error(s)) };
            let mut blur_radius = 0.0;
            let color = Colors::BLACK;
            if !r.try_consume(')') {
                match r.try_parse_double() {
                    Some(value) if value >= 0.0 => blur_radius = value,
                    _ => return Err(Self::parse_error(s)),
                }

                if !r.try_consume(')') {
                    let Some(end_of_expression) = s.rfind(')') else { return Err(Self::parse_error(s)) };

                    if !TokenParser::new(&s[end_of_expression + 1..]).is_eof_with_whitespace() {
                        return Err(Self::parse_error(s));
                    }

                    if end_of_expression < r.position() {
                        return Err(Self::parse_error(s));
                    }
                    let Some(color) = Color::try_parse(s[r.position()..end_of_expression].trim_end()) else {
                        return Err(Self::parse_error(s));
                    };

                    return Ok(Rc::new(ImmutableDropShadowEffect::new(offset_x, offset_y, blur_radius, color, 1.0)));
                }
            }
            if !r.is_eof_with_whitespace() {
                return Err(Self::parse_error(s));
            }
            return Ok(Rc::new(ImmutableDropShadowEffect::new(offset_x, offset_y, blur_radius, color, 1.0)));
        }

        Err(Self::parse_error(s))
    }
}

/// The subset of the composition expression token parser that effect parsing
/// uses.
struct TokenParser<'a> {
    s: &'a str,
    position: usize,
}

impl<'a> TokenParser<'a> {
    fn new(s: &'a str) -> Self {
        Self { s, position: 0 }
    }

    /// The offset of the next unread byte in the parsed string.
    fn position(&self) -> usize {
        self.position
    }

    fn skip_whitespace(&mut self) {
        let trimmed = self.s.trim_start_matches(char::is_whitespace);
        self.advance(self.s.len() - trimmed.len());
    }

    fn try_consume(&mut self, c: char) -> bool {
        self.skip_whitespace();
        if !self.s.starts_with(c) {
            return false;
        }
        self.advance(c.len_utf8());
        true
    }

    fn try_consume_str(&mut self, s: &str) -> bool {
        self.skip_whitespace();
        if !self.s.starts_with(s) {
            return false;
        }
        self.advance(s.len());
        true
    }

    fn advance(&mut self, c: usize) {
        self.s = &self.s[c..];
        self.position += c;
    }

    fn try_parse_double(&mut self) -> Option<f64> {
        self.skip_whitespace();
        if self.s.is_empty() {
            return None;
        }
        let mut len = 0;
        let mut dot_count = 0;
        for (c, ch) in self.s.bytes().enumerate() {
            if ch.is_ascii_digit() {
                len = c + 1;
            } else if ch == b'.' && dot_count == 0 {
                len = c + 1;
                dot_count += 1;
            } else if ch == b'-' {
                if len != 0 {
                    return None;
                }
                len = c + 1;
            } else {
                break;
            }
        }

        let span = &self.s[..len];
        // A lone sign or decimal point is not a number.
        if !span.bytes().any(|b| b.is_ascii_digit()) {
            return None;
        }
        let res = span.parse::<f64>().ok()?;
        self.advance(len);
        Some(res)
    }

    fn is_eof_with_whitespace(&mut self) -> bool {
        self.skip_whitespace();
        self.s.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::effects::EffectExtensions;

    #[test]
    fn parse_parses_blur() {
        let effect = Effect::parse("blur(123.34)").unwrap();
        let effect = effect.as_any().downcast_ref::<ImmutableBlurEffect>().unwrap();
        assert_eq!(123.34, effect.radius());
    }

    const BLACK: u32 = 0xff000000;

    #[test]
    fn parse_parses_drop_shadow() {
        for (s, x, y, r, color) in [
            ("drop-shadow(10 20)", 10.0, 20.0, 0.0, BLACK),
            ("drop-shadow( 10  20 ) ", 10.0, 20.0, 0.0, BLACK),
            ("drop-shadow( 10  20 30 ) ", 10.0, 20.0, 30.0, BLACK),
            ("drop-shadow(10  20 30)", 10.0, 20.0, 30.0, BLACK),
            ("drop-shadow(-10  -20 30)", -10.0, -20.0, 30.0, BLACK),
            ("drop-shadow(10 20 30 #ffff00ff)", 10.0, 20.0, 30.0, 0xffff00ff),
            ("drop-shadow ( 10 20 30 #ffff00ff ) ", 10.0, 20.0, 30.0, 0xffff00ff),
            ("drop-shadow(10 20 30 red)", 10.0, 20.0, 30.0, 0xffff0000),
            ("drop-shadow ( 10   20   30 red  ) ", 10.0, 20.0, 30.0, 0xffff0000),
            ("drop-shadow(10 20 30 rgba(100, 30, 45, 90%))", 10.0, 20.0, 30.0, 0xe6641e2d),
            ("drop-shadow(10 20 30  rgba(100, 30, 45, 90%) ) ", 10.0, 20.0, 30.0, 0xe6641e2d),
        ] {
            let effect = Effect::parse(s).unwrap_or_else(|e| panic!("{s}: {e}"));
            let effect = effect.as_any().downcast_ref::<ImmutableDropShadowEffect>().unwrap();
            assert_eq!(x, effect.offset_x(), "{s}");
            assert_eq!(y, effect.offset_y(), "{s}");
            assert_eq!(r, effect.blur_radius(), "{s}");
            assert_eq!(1.0, effect.opacity(), "{s}");
            assert_eq!(color, effect.color().to_uint32(), "{s}");
        }
    }

    #[test]
    fn invalid_effect_parse_fails() {
        for b in ["blur", "blur(", "blur()", "blur(123", "blur(aaab)", "drop-shadow(-10  -20 -30)"] {
            assert!(Effect::parse(b).is_err(), "{b}");
        }
    }

    #[cfg(feature = "language-binding")]
    #[test]
    fn what_a_binding_parses_is_what_it_can_describe() {
        let of = |effect: Result<Rc<dyn IEffect>, FormatError>| {
            let effect = effect.ok()?;
            let shadow = || effect.as_drop_shadow_effect().map(|one| vec![one.offset_x(), one.offset_y(), one.blur_radius(), one.color().to_uint32().into(), one.opacity()]);
            effect.as_blur_effect().map(|one| vec![one.radius()]).or_else(shadow)
        };
        for s in ["blur(2.5)", " blur ( 3 ) ", "blur", "drop-shadow(10 15)", "drop-shadow(10 20 30 red)", "drop-shadow(1 2 -3)", "", "none", "tint()"] {
            assert_eq!(of(Effect::parse(s)), of(Effect::parse_described(s)), "{s}");
        }
        assert!(Effect::parse("grayscale(amount=1)").is_ok(), "a registered effect that has a text");
        assert_eq!(Effect::parse_described("grayscale(amount=1)").unwrap_err().to_string(), "Unable to parse effect: grayscale(amount=1)");
    }

    #[test]
    fn padding_is_correctly_calculated() {
        for (effect, left, top, right, bottom) in [
            ("blur(2.5)", 4.0, 4.0, 4.0, 4.0),
            ("blur(0)", 0.0, 0.0, 0.0, 0.0),
            ("drop-shadow(10 15)", 0.0, 0.0, 10.0, 15.0),
            ("drop-shadow(10 15 5)", 0.0, 0.0, 16.0, 21.0),
            ("drop-shadow(0 0 5)", 6.0, 6.0, 6.0, 6.0),
            ("drop-shadow(3 3 5)", 3.0, 3.0, 9.0, 9.0),
        ] {
            let parsed = Effect::parse(effect).unwrap();
            let padding = EffectExtensions::get_effect_output_padding(Some(&*parsed));
            assert_eq!(left, padding.left, "{effect}");
            assert_eq!(top, padding.top, "{effect}");
            assert_eq!(right, padding.right, "{effect}");
            assert_eq!(bottom, padding.bottom, "{effect}");
        }
    }

    // --- not from upstream ---

    #[test]
    fn parse_rejects_lone_sign_and_trailing_garbage() {
        for s in ["blur(-)", "blur(.)", "blur(1) x", "drop-shadow(1 2 3 red) x", "drop-shadow(1 2 3 nocolor)", ""] {
            assert!(Effect::parse(s).is_err(), "{s}");
        }
    }
}
