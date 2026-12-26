use super::value_type::value_type_id;
use crate::{BoxedValue, DoNothingType, UnsetValueType};
use std::any::TypeId;

/// What a value is to a binding, which its type says. The type is asked for once, not for each of the markers a value may be
/// and for the type of the target again: every value of every binding comes here, and nearly none is a marker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ValueKind {
    Null,
    /// The unset marker.
    Unset,
    /// The marker that tells a binding to do nothing.
    DoNothing,
    /// A value of this type.
    Of(TypeId),
}

impl ValueKind {
    pub(crate) fn of(value: Option<&BoxedValue>) -> Self {
        let Some(value) = value else { return Self::Null };
        let id = value_type_id(&**value);
        if id == TypeId::of::<UnsetValueType>() {
            Self::Unset
        } else if id == TypeId::of::<DoNothingType>() {
            Self::DoNothing
        } else {
            Self::Of(id)
        }
    }
}
