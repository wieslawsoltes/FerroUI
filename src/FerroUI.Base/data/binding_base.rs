use crate::data::BindingExpressionBase;
use crate::{FerroObject, FerroProperty, Ref};
use std::rc::Rc;

/// Where a binding of a resource found it last (`BindingBase::resolve_resource`), as the expression of the original keeps
/// it: the host to ask first when the theme variant changes, where no nearer host has theme dictionaries, and whether
/// the resource is the same for every theme variant there. A change of the resources forgets it.
#[derive(Clone, Default)]
pub struct ResourceFound<'a> {
    pub host: Option<crate::controls::WeakResourceHost>,
    pub theme_invariant: bool,
    /// The theme variant of the element, where who asks for a resource knows it: that of several resources of one element is read once.
    pub theme: Option<&'a crate::styling::ThemeVariant>,
}

/// The base of bindings: a description from which binding expressions are
/// instantiated on targets.
pub trait BindingBase {
    /// Creates a binding expression from the binding.
    ///
    /// `anchor` provides, if `target` is not an element, an object from which
    /// to locate a data context or other elements.
    ///
    /// This is a low-level method which returns a binding expression that is
    /// not yet connected to a binding sink, and so is inactive.
    fn create_instance(
        &self,
        target: &FerroObject,
        target_property: Option<&'static FerroProperty>,
        anchor: Option<&Ref<FerroObject>>,
    ) -> Rc<dyn BindingExpressionBase>;

    /// The implementing value, for casting to its concrete type
    /// (`as_any()?.downcast_ref::<T>()`): the equivalent of `is`/`as` on the
    /// contract. `None` for an implementation that does not expose itself.
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        None
    }

    /// Whether the binding refers to a resource, and runs no code of an application when it runs: a style engine may
    /// keep its expression running for an element while the setter does not give the value, instead of stopping it and
    /// looking the resource up again when it does.
    fn is_resource_reference(&self) -> bool {
        false
    }

    /// For a binding that only looks up a resource of the element it is applied to: what its expression would publish for `target` and `property` now, without one being made. A style
    /// engine then keeps the value itself and looks it up again when the resources or the theme variant of the element
    /// change. `None` for any other binding.
    fn resolve_resource(
        &self,
        _target: &crate::StyledElement,
        _property: &'static crate::FerroProperty,
        _found: &mut ResourceFound,
    ) -> Option<Option<crate::BoxedValue>> {
        None
    }

    /// The identity of the binding, used for reference equality.
    #[doc(hidden)]
    fn reference_id(&self) -> *const () {
        self as *const Self as *const ()
    }
}

/// Handles compare by identity (reference equality), so that they can be
/// held in property and untyped values.
impl PartialEq for dyn BindingBase {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.reference_id() == other.reference_id()
    }
}

/// A shared handle of a binding is itself usable where a binding is expected
/// (`target.bind_binding(property, &binding)` with `binding: Rc<Binding>`).
/// It has the identity of the binding it refers to.
impl<T: BindingBase + ?Sized> BindingBase for Rc<T> {
    fn create_instance(
        &self,
        target: &FerroObject,
        target_property: Option<&'static FerroProperty>,
        anchor: Option<&Ref<FerroObject>>,
    ) -> Rc<dyn BindingExpressionBase> {
        (**self).create_instance(target, target_property, anchor)
    }

    fn as_any(&self) -> Option<&dyn std::any::Any> {
        (**self).as_any()
    }

    fn reference_id(&self) -> *const () {
        (**self).reference_id()
    }

    fn is_resource_reference(&self) -> bool {
        (**self).is_resource_reference()
    }

    fn resolve_resource(
        &self,
        target: &crate::StyledElement,
        property: &'static FerroProperty,
        found: &mut ResourceFound,
    ) -> Option<Option<crate::BoxedValue>> {
        (**self).resolve_resource(target, property, found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{CompiledBinding, CompiledBindingPath, ReflectionBinding};

    #[test]
    fn a_binding_is_cast_to_its_concrete_class_through_any_handle() {
        let reflection = ReflectionBinding::new("Name");
        let contract: Rc<dyn BindingBase> = reflection.clone();
        assert!(contract.as_any().is_some_and(|any| any.is::<ReflectionBinding>()));
        // The handle of the concrete class, used as a binding itself.
        let handle: &dyn BindingBase = &reflection;
        let concrete = handle.as_any().and_then(|any| any.downcast_ref::<ReflectionBinding>());
        assert!(concrete.is_some_and(|binding| std::ptr::eq(binding, &*reflection)));
        // And the handle of the contract.
        let handle: &dyn BindingBase = &contract;
        assert!(handle.as_any().is_some_and(|any| any.is::<ReflectionBinding>()));

        let compiled: Rc<dyn BindingBase> = CompiledBinding::new(CompiledBindingPath::new());
        assert!(compiled.as_any().is_some_and(|any| any.is::<CompiledBinding>()));
        assert!(!compiled.as_any().is_some_and(|any| any.is::<ReflectionBinding>()));
    }
}
