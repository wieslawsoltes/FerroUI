//! Text in shapes (ECMA-376 Part 1, 21.1.2): the body with its paragraphs and runs, what they
//! inherit, and their layout.
//!
//! Offsets in a paragraph count UTF-16 units: a line break and an equation are one unit, a field is
//! as long as its text.

mod body;
mod bullet;
mod character;
mod draw;
mod edit;
mod layout;
mod object;
mod paragraph;
#[cfg(test)]
mod tests;
mod warp;

pub use body::{Autofit, BodyProperties, TextAnchor, TextBody, TextOverflow, TextWrap, VerticalText, WarpReference};
pub use bullet::{AutoNumber, Bullet, BulletColor, BulletFont, BulletSize};
pub use character::{
    CharacterProperties, Hyperlink, StrikeKind, TextCaps, TextFont, UnderlineFill, UnderlineKind, UnderlineLine,
};
pub use edit::{TextPosition, TextRange};
pub use layout::{FitStep, LaidBullet, LaidLine, LaidObject, LaidParagraph, TextInput, TextLayout};
pub use object::{ObjectInput, TextObject, TextObjects};
pub use paragraph::{
    Field, FontAlignment, Level, ListStyle, Paragraph, ParagraphProperties, Run, RunContent, TabAlignment, TabStop,
    TextAlignment, TextSpacing,
};

/// Takes from `$base` the fields that `$own` does not have.
macro_rules! inherit_fields {
    ($own:expr, $base:expr; $($field:ident),+ $(,)?) => {
        $(if $own.$field.is_none() {
            $own.$field.clone_from(&$base.$field);
        })+
    };
}
use inherit_fields;

/// Keeps of the fields of a struct those that are the same in another one.
macro_rules! common_fields {
    ($own:expr, $other:expr; $($field:ident),+ $(,)?) => {
        $(if $own.$field != $other.$field {
            $own.$field = None;
        })+
    };
}
use common_fields;
