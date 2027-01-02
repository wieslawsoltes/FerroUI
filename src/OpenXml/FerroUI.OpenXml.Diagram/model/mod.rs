//! What the four parts of a diagram hold.

mod colors;
mod data;
mod layout;
mod style;
mod values;

pub use colors::{ColorList, ColorsDefinition, LabelColors};
pub use data::{Connection, DataModel, Point};
pub use layout::{
    Algorithm, AxisStep, Branch, Choose, Condition, Constraint, ForEach, LayoutDefinition,
    LayoutItem, LayoutNode, Rule, ShapeTemplate, Target, Variables,
};
pub(crate) use style::plain as plain_style;
pub use style::{LabelStyle, StyleDefinition};
pub use values::*;

use ferroui_openxml::{Element, Error, Ns, Result, SmallStr};

/// Where a definition is in the gallery of its kind (`dgm:cat`).
#[derive(Clone, Debug, PartialEq)]
pub struct Category {
    pub name: SmallStr,
    /// The smaller ones are first.
    pub priority: u32,
}

/// What the definitions have in common: their names and their categories.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Description {
    pub id: SmallStr,
    pub title: SmallStr,
    pub description: SmallStr,
    pub categories: Vec<Category>,
}

impl Description {
    fn read(element: &Element) -> Self {
        // The first one is that of the language of the author.
        let text = |name| {
            let found = element
                .child(Ns::DGM, name)
                .and_then(|text| text.attr("val"));
            SmallStr::from(found.unwrap_or_default())
        };
        let categories = element
            .child(Ns::DGM, "catLst")
            .into_iter()
            .flat_map(Element::elements);
        Self {
            id: element.attr("uniqueId").unwrap_or_default().into(),
            title: text("title"),
            description: text("desc"),
            categories: categories
                .filter_map(|category| {
                    Some(Category {
                        name: category.attr("type")?.into(),
                        priority: category.attr("pri")?.trim().parse().ok()?,
                    })
                })
                .collect(),
        }
    }
}

fn wrong(message: &str) -> Error {
    Error::Xml {
        offset: 0,
        message: message.to_owned(),
    }
}

fn expect(element: &Element, name: &str) -> Result<()> {
    if element.is(Ns::DGM, name) {
        return Ok(());
    }
    Err(wrong(&format!(
        "the element {} in the place of dgm:{name}",
        element.local
    )))
}
