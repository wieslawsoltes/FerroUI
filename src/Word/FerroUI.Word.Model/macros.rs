//! The declarations of property sets and of enumerations with names.

/// Declares a set of properties: a structure of optional fields that can be laid over each other.
macro_rules! properties {
    (
        $(#[$meta:meta])*
        pub struct $name:ident {
            $( $(#[$field_meta:meta])* $field:ident: $type:ty, )*
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
        pub struct $name {
            $( $(#[$field_meta])* pub $field: Option<$type>, )*
            /// Elements this model does not know, kept for the file.
            pub extra: Vec<std::sync::Arc<ferroui_openxml::Element>>,
        }

        impl $name {
            pub fn is_empty(&self) -> bool {
                $( self.$field.is_none() && )* self.extra.is_empty()
            }

            /// Lays `over` on these properties: what it states wins.
            pub fn apply(&mut self, over: &Self) {
                $( if over.$field.is_some() { self.$field.clone_from(&over.$field); } )*
                for element in &over.extra {
                    self.extra.retain(|known| (known.ns, &known.local) != (element.ns, &element.local));
                    self.extra.push(element.clone());
                }
            }

            /// Takes away what `base` states in the same way.
            pub fn without(&self, base: &Self) -> Self {
                let mut left = self.clone();
                $( if left.$field == base.$field { left.$field = None; } )*
                left
            }

            /// Takes away every property that `mask` states, whatever its value.
            pub fn clear(&mut self, mask: &Self) {
                $( if mask.$field.is_some() { self.$field = None; } )*
            }

            /// What all of the properties have in common: a field that differs is absent.
            pub fn common(&self, other: &Self) -> Self {
                let mut same = self.clone();
                $( if same.$field != other.$field { same.$field = None; } )*
                same
            }
        }
    };
}

/// Declares an enumeration with the names of its values in the file; the first name is written.
macro_rules! named {
    (
        $(#[$meta:meta])*
        pub enum $name:ident { $( $(#[$value_meta:meta])* $value:ident = $first:literal $(| $other:literal)*, )* }
    ) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name { $( $(#[$value_meta])* $value, )* }

        impl $name {
            pub const ALL: &'static [Self] = &[$( Self::$value, )*];

            pub fn parse(text: &str) -> Option<Self> {
                match text {
                    $( $first $(| $other)* => Some(Self::$value), )*
                    _ => None,
                }
            }

            pub fn name(self) -> &'static str {
                match self { $( Self::$value => $first, )* }
            }
        }
    };
}
