use super::IServerObject;
use crate::rendering::composition::expressions::{ExpressionVariant, ExpressionVariantValue};
use crate::utilities::OptionCell;
use std::any::{Any, TypeId};
use std::cell::Cell;
use std::sync::atomic::{AtomicI32, Ordering};

static NEXT_ID: AtomicI32 = AtomicI32::new(1);

/// The identity of a property of a server-side composition object: what
/// animations, expressions and change notifications refer to.
///
/// A property is a static with plain data: its names, the block of fields that
/// has it and its place in that block, and what reads and writes a field of
/// its type. So a property costs its description and no code of its own
/// (docs/binary-size.md, section 4.40), and the UI thread and the render
/// thread share it.
pub struct CompositionProperty {
    /// 0 until somebody asks for it.
    id: AtomicI32,
    name: &'static str,
    owner: fn() -> TypeId,
    owner_name: &'static str,
    /// Where the accessors work: the bytes from the start of the block.
    at: usize,
    read: Option<unsafe fn(*const ()) -> ExpressionVariant>,
    write: Option<unsafe fn(*const (), ExpressionVariant)>,
}

impl CompositionProperty {
    /// The number of the property, which no other one has.
    #[inline]
    pub fn id(&self) -> i32 {
        match self.id.load(Ordering::Relaxed) {
            0 => self.give_id(),
            id => id,
        }
    }

    #[cold]
    #[inline(never)]
    fn give_id(&self) -> i32 {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        // Another thread may have been first: its number stays.
        self.id.compare_exchange(0, id, Ordering::Relaxed, Ordering::Relaxed).err().unwrap_or(id)
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    /// The property of a name among those of a class.
    #[inline(never)]
    pub(crate) fn named(properties: &[&'static CompositionProperty], name: &str) -> Option<&'static CompositionProperty> {
        properties.iter().find(|property| property.name == name).copied()
    }

    /// The type that declares the property: the generated property block
    /// of the server class.
    pub fn owner(&self) -> TypeId {
        (self.owner)()
    }

    /// The name of the server class that declares the property.
    pub fn owner_name(&self) -> &'static str {
        self.owner_name
    }

    /// Whether the type of the property has a form as an expression variant.
    #[cfg(test)]
    pub(crate) fn is_readable(&self) -> bool {
        self.read.is_some()
    }

    /// Whether an animation can write the property.
    #[cfg(test)]
    pub(crate) fn is_writeable(&self) -> bool {
        self.write.is_some()
    }

    /// Reads the property of an object as an expression variant; `None` for
    /// a property whose type has no variant form.
    pub(crate) fn read(&self, obj: &dyn IServerObject) -> Option<ExpressionVariant> {
        // SAFETY: the place is that of the property.
        self.read.map(|read| unsafe { read(self.place(obj)) })
    }

    /// Stores an expression variant into the field of the property, without
    /// any notification; nothing for a property that cannot be animated.
    ///
    /// This is the type-erased form of `set_field` an animation uses to
    /// write the value it evaluated.
    pub(crate) fn write(&self, obj: &dyn IServerObject, value: ExpressionVariant) {
        if let Some(write) = self.write {
            // SAFETY: the place is that of the property.
            unsafe { write(self.place(obj), value) }
        }
    }

    /// Where the accessors of the property work in an object.
    ///
    /// Panics if the object does not embed the block: properties are only used with
    /// objects of the class that declares them.
    fn place(&self, obj: &dyn IServerObject) -> *const () {
        // SAFETY: the bytes are those from the start of a block of the owner to one of its fields.
        unsafe { block_of(obj, self.owner(), self.owner_name).byte_add(self.at) }
    }
}

/// The block of fields of a type that an object embeds.
fn block_of(obj: &dyn IServerObject, type_: TypeId, name: &str) -> *const () {
    match obj.get_props(type_) {
        Some(props) if (*props).type_id() == type_ => std::ptr::from_ref(props).cast(),
        _ => panic!("the server object does not have the properties of {name}"),
    }
}

/// A field of a server object.
pub(crate) trait PropertyCell {
    type Value;

    fn read(&self) -> Self::Value;

    fn write(&self, value: Self::Value);
}

impl<T: Copy> PropertyCell for Cell<T> {
    type Value = T;

    #[inline(always)]
    fn read(&self) -> T {
        self.get()
    }

    #[inline(always)]
    fn write(&self, value: T) {
        self.set(value);
    }
}

impl<T: Clone> PropertyCell for OptionCell<T> {
    type Value = Option<T>;

    #[inline(always)]
    fn read(&self) -> Option<T> {
        self.get()
    }

    #[inline(always)]
    fn write(&self, value: Option<T>) {
        self.set(value);
    }
}

/// # Safety
/// `at` is the place of a `C`.
unsafe fn read_field<C: PropertyCell>(at: *const ()) -> C::Value {
    // SAFETY: the caller's.
    unsafe { (*at.cast::<C>()).read() }
}

/// # Safety
/// `at` is the place of a `C`.
unsafe fn write_field<C: PropertyCell>(at: *const (), value: C::Value) {
    // SAFETY: the caller's.
    unsafe { (*at.cast::<C>()).write(value) }
}

/// # Safety
/// `at` is the place of a `Cell<T>`.
unsafe fn read_variant<T: ExpressionVariantValue>(at: *const ()) -> ExpressionVariant {
    // SAFETY: the caller's.
    ExpressionVariant::create(unsafe { read_field::<Cell<T>>(at) })
}

/// # Safety
/// `at` is the place of a `Cell<T>`.
unsafe fn write_variant<T: ExpressionVariantValue>(at: *const (), value: ExpressionVariant) {
    // SAFETY: the caller's.
    unsafe { write_field::<Cell<T>>(at, value.cast_or_default::<T>()) }
}

/// The dynamic properties by name (see [`CompositionProperty::dynamic`]).
static DYNAMIC_PROPERTIES: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, &'static CompositionProperty>>,
> = std::sync::OnceLock::new();

impl CompositionProperty {
    /// The property of a property set named `name`: the entries of a `CompositionPropertySet`
    /// are animatable properties that are not declared by a class. They are registered once per
    /// process and name, like the declared properties, so that the animations of the server and
    /// the subscriptions of expressions can refer to them by identity.
    ///
    /// A dynamic property has no field (`read` and `write` do
    /// nothing): the object that holds it reads and writes it through
    /// [`IAnimatedServerObject::read_property_variant`](super::IAnimatedServerObject::read_property_variant)
    /// and [`write_property_variant`](super::IAnimatedServerObject::write_property_variant).
    ///
    /// Not from upstream, whose property sets live on the UI thread only (see
    /// `docs/porting/winui-composition.md`). Each distinct name stays registered for the life of
    /// the process; the names come from the keys of property sets and from expressions.
    pub fn dynamic(name: &str) -> &'static CompositionProperty {
        let mut properties = DYNAMIC_PROPERTIES
            .get_or_init(Default::default)
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(property) = properties.get(name) {
            return property;
        }
        let property: &'static CompositionProperty = Box::leak(Box::new(CompositionProperty {
            id: AtomicI32::new(0),
            name: Box::leak(name.to_owned().into_boxed_str()),
            owner: TypeId::of::<DynamicPropertyOwner>,
            owner_name: "CompositionPropertySet",
            at: 0,
            read: None,
            write: None,
        }));
        properties.insert(name.to_owned(), property);
        property
    }

    /// Whether the property is an entry of a property set
    /// ([`dynamic`](Self::dynamic)).
    pub fn is_dynamic(&self) -> bool {
        self.owner() == TypeId::of::<DynamicPropertyOwner>()
    }
}

/// The owner type of the dynamic properties.
struct DynamicPropertyOwner;

impl PartialEq for CompositionProperty {
    fn eq(&self, other: &Self) -> bool {
        self.id() == other.id()
    }
}

impl Eq for CompositionProperty {}

impl std::hash::Hash for CompositionProperty {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.id().hash(state);
    }
}

impl std::fmt::Debug for CompositionProperty {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}#{}", self.owner_name, self.name, self.id())
    }
}

/// A [`CompositionProperty`] with typed access to its field (upstream
/// `CompositionProperty<T>`). `server_property!` makes one.
pub struct CompositionPropertyOf<T> {
    base: CompositionProperty,
    get_field: unsafe fn(*const ()) -> T,
    set_field: unsafe fn(*const (), T),
}

impl<T> CompositionPropertyOf<T> {
    /// A property of the block `owner` that `get_field` and `set_field` read and write.
    ///
    /// # Safety
    /// The functions can be called with the place that is `at` bytes from the start of an `owner`.
    pub(crate) const unsafe fn new(
        name: &'static str,
        owner_name: &'static str,
        owner: fn() -> TypeId,
        at: usize,
        get_field: unsafe fn(*const ()) -> T,
        set_field: unsafe fn(*const (), T),
    ) -> Self {
        let base = CompositionProperty { id: AtomicI32::new(0), name, owner, owner_name, at, read: None, write: None };
        Self { base, get_field, set_field }
    }

    /// The property of a field.
    ///
    /// # Safety
    /// A `C` is `at` bytes from the start of an `owner`.
    pub(crate) const unsafe fn of_field<C: PropertyCell<Value = T>>(
        name: &'static str,
        owner_name: &'static str,
        owner: fn() -> TypeId,
        at: usize,
    ) -> Self {
        // SAFETY: the caller's.
        unsafe { Self::new(name, owner_name, owner, at, read_field::<C>, write_field::<C>) }
    }

    /// The property with what reads it as a variant.
    ///
    /// # Safety
    /// As for [`new`](Self::new).
    pub(crate) const unsafe fn readable_by(mut self, read: unsafe fn(*const ()) -> ExpressionVariant) -> Self {
        self.base.read = Some(read);
        self
    }

    /// The property with what writes a variant to it.
    ///
    /// # Safety
    /// As for [`new`](Self::new).
    pub(crate) const unsafe fn animated_by(mut self, write: unsafe fn(*const (), ExpressionVariant)) -> Self {
        self.base.write = Some(write);
        self
    }

    /// The untyped property.
    pub const fn base(&self) -> &CompositionProperty {
        &self.base
    }

    /// Reads the field of the property.
    pub fn get_field(&self, obj: &dyn IServerObject) -> T {
        // SAFETY: the place is that of the property.
        unsafe { (self.get_field)(self.base.place(obj)) }
    }

    /// Writes the field of the property, without any notification.
    pub fn set_field(&self, obj: &dyn IServerObject, value: T) {
        // SAFETY: the place is that of the property.
        unsafe { (self.set_field)(self.base.place(obj), value) }
    }
}

impl<T: ExpressionVariantValue> CompositionPropertyOf<T> {
    /// The property with a form as an expression variant.
    ///
    /// # Safety
    /// The property is a field that is a `Cell<T>`.
    pub(crate) const unsafe fn readable(self) -> Self {
        // SAFETY: the caller's.
        unsafe { self.readable_by(read_variant::<T>) }
    }

    /// The property for animations to write.
    ///
    /// # Safety
    /// The property is a field that is a `Cell<T>`.
    pub(crate) const unsafe fn animated(self) -> Self {
        // SAFETY: the caller's.
        unsafe { self.animated_by(write_variant::<T>) }
    }
}

/// A property of a block of fields, as `&'static CompositionPropertyOf<_>`: that of
/// a field, or that of two methods which read and write it.
///
/// ```ignore
/// server_property!(ServerRectangleClipProps.left: Cell<f32>, "Left" of "ServerRectangleClip", readable, animated)
/// server_property!(ServerCompositionVisualProps.rare_scale()/store_rare_scale(): Vector3D, "Scale" of "ServerCompositionVisual", readable, animated)
/// ```
macro_rules! server_property {
    ($props:ident.$field:ident: $cell:ty, $name:literal of $owner:literal $(, $with:ident)*) => {{
        type Value = <$cell as $crate::rendering::composition::server::PropertyCell>::Value;
        static PROPERTY: $crate::rendering::composition::server::CompositionPropertyOf<Value> = {
            // The field is of the type that is read at its place.
            let _: fn(&$props) -> &$cell = |props| &props.$field;
            // SAFETY: as the line above says.
            unsafe {
                $crate::rendering::composition::server::CompositionPropertyOf::of_field::<$cell>(
                    $name,
                    $owner,
                    ::std::any::TypeId::of::<$props>,
                    ::std::mem::offset_of!($props, $field),
                )
                $(.$with())*
            }
        };
        &PROPERTY
    }};
    ($props:ident.$get:ident()/$set:ident(): $value:ty, $name:literal of $owner:literal $(, $with:ident)*) => {{
        static PROPERTY: $crate::rendering::composition::server::CompositionPropertyOf<$value> = {
            // SAFETY: the place is the start of the block.
            unsafe {
                let property = $crate::rendering::composition::server::CompositionPropertyOf::<$value>::new(
                    $name,
                    $owner,
                    ::std::any::TypeId::of::<$props>,
                    0,
                    |block: *const ()| (*block.cast::<$props>()).$get(),
                    |block: *const (), value: $value| (*block.cast::<$props>()).$set(value),
                );
                $(let property = server_property!(@$with property, $props.$get/$set: $value);)*
                property
            }
        };
        &PROPERTY
    }};
    (@readable $property:ident, $props:ident.$get:ident/$set:ident: $value:ty) => {
        $property.readable_by(|block: *const ()| {
            $crate::rendering::composition::expressions::ExpressionVariant::create((*block.cast::<$props>()).$get())
        })
    };
    (@animated $property:ident, $props:ident.$get:ident/$set:ident: $value:ty) => {
        $property.animated_by(|block: *const (), value: $crate::rendering::composition::expressions::ExpressionVariant| {
            (*block.cast::<$props>()).$set(value.cast_or_default::<$value>())
        })
    };
}
pub(crate) use server_property;

impl<T> std::ops::Deref for CompositionPropertyOf<T> {
    type Target = CompositionProperty;

    fn deref(&self) -> &CompositionProperty {
        &self.base
    }
}

/// The generated property block `P` embedded in a server object.
///
/// Panics if the object does not embed one: properties are only used with
/// objects of the class that declares them.
pub fn props_of<P: Any>(obj: &dyn IServerObject) -> &P {
    // SAFETY: the block is a `P`, and the object has it as long as it is borrowed.
    unsafe { &*block_of(obj, TypeId::of::<P>(), std::any::type_name::<P>()).cast::<P>() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rendering::composition::generated::{ServerCompositionVisualProps, ServerRectangleClipProps};

    #[test]
    fn a_property_has_one_number_and_no_other_property_has_it() {
        let ask = || {
            [
                ServerRectangleClipProps::id_of_left_property().id(),
                ServerRectangleClipProps::id_of_top_property().id(),
                CompositionProperty::dynamic("a property of the test").id(),
            ]
        };
        let threads: Vec<_> = (0..8).map(|_| std::thread::spawn(ask)).collect();
        let first = ask();
        assert!(first[0] != first[1] && first[1] != first[2] && first[0] != first[2] && first.iter().all(|&id| id > 0));
        for thread in threads {
            assert_eq!(thread.join().unwrap(), first);
        }
    }

    #[test]
    fn a_property_is_the_field_of_its_name() {
        let block = ServerRectangleClipProps::new();
        let start = std::ptr::from_ref(&block).cast::<()>();
        for (at, property) in [
            ServerRectangleClipProps::id_of_left_property(),
            ServerRectangleClipProps::id_of_top_property(),
            ServerRectangleClipProps::id_of_right_property(),
            ServerRectangleClipProps::id_of_bottom_property(),
        ]
        .into_iter()
        .enumerate()
        {
            // SAFETY: the block is there, and the property is one of its fields.
            unsafe { (property.set_field)(start.byte_add(property.at), at as f32 + 1.0) };
        }
        assert_eq!((block.left(), block.top(), block.right(), block.bottom()), (1.0, 2.0, 3.0, 4.0));
        let left = ServerRectangleClipProps::id_of_left_property();
        // SAFETY: as above.
        unsafe { left.write.unwrap()(start.byte_add(left.at), ExpressionVariant::create(5.0_f32)) };
        assert_eq!(block.left(), 5.0);
        // SAFETY: as above.
        assert_eq!(unsafe { left.read.unwrap()(start.byte_add(left.at)) }.cast_or_default::<f32>(), 5.0);
    }

    #[test]
    fn a_property_nearly_no_object_has_is_read_and_written_by_methods() {
        let block = ServerCompositionVisualProps::new();
        let start = std::ptr::from_ref(&block).cast::<()>();
        let angle = ServerCompositionVisualProps::id_of_rotation_angle_property();
        assert_eq!(angle.at, 0);
        // SAFETY: the block is there, and the property is one of it.
        unsafe { angle.write.unwrap()(start, ExpressionVariant::create(0.5_f32)) };
        assert_eq!(block.rotation_angle(), 0.5);
    }
}
