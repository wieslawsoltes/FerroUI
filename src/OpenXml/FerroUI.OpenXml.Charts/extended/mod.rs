//! The kinds of charts that came with Office 2016 ([MS-ODRAWXML] 2.24): treemaps, sunbursts,
//! histograms, box plots, waterfalls and funnels.
//!
//! Their part has a markup of its own, `cx:chartSpace`. Everything else here reads and changes the
//! markup of the other charts, so a part is turned into that, with groups that are only in memory,
//! such as `c:waterfallChart`, and back. Each element remembers what it was made from, so that
//! what is not understood stays in the file.

mod hidden;
mod lower;
mod raise;
mod style;
#[cfg(test)]
mod tests;

pub use hidden::with_all_series;
pub(crate) use lower::lower;

use crate::kind::ChartKind;
use crate::looks::{self, ChartColors};
use ferroui_openxml::xml::{Element, Node};
use ferroui_openxml::{Ns, SmallStr};
use std::ops::{Deref, DerefMut};

/// The attribute with the number of what an element was made from.
const KEY: &str = "original";

/// The names of the kinds in a file, and those of their groups in memory.
const LAYOUTS: [(&str, &str); 7] = [
    ("waterfall", "waterfallChart"),
    ("treemap", "treemapChart"),
    ("sunburst", "sunburstChart"),
    ("clusteredColumn", "histogramChart"),
    ("boxWhisker", "boxWhiskerChart"),
    ("funnel", "funnelChart"),
    ("regionMap", "regionMapChart"),
];

/// Whether a part has the markup of these kinds.
pub(crate) fn is_extended(part: &Element) -> bool {
    part.is(Ns::CX, "chartSpace")
}

fn is_group(element: &Element) -> bool {
    element.ns == Ns::C && LAYOUTS.iter().any(|(_, group)| element.local == **group)
}

/// Whether a chart in the markup of the other charts has to be written as one of these.
fn has_groups(space: &Element) -> bool {
    space.path(Ns::C, &["chart", "plotArea"]).is_some_and(|plot| plot.elements().any(is_group))
}

fn c(local: &str) -> Element {
    Element::new(Ns::C, local)
}

fn cx(local: &str) -> Element {
    Element::new(Ns::CX, local)
}

fn val(local: &str, value: impl Into<SmallStr>) -> Element {
    c(local).with_attr("val", value)
}

fn flag(local: &str, value: bool) -> Element {
    val(local, if value { "1" } else { "0" })
}

/// The element with another name.
fn renamed(element: &Element, ns: Ns, local: &str) -> Element {
    Element { ns, local: local.into(), ..element.clone() }
}

/// The element without some of its children.
fn without(element: &Element, names: &[&str]) -> Element {
    let is_left = |node: &&Node| !matches!(node, Node::Element(child) if names.contains(&&*child.local));
    Element {
        ns: element.ns,
        local: element.local.clone(),
        declarations: element.declarations.clone(),
        attributes: element.attributes.clone(),
        children: element.children.iter().filter(is_left).cloned().collect(),
    }
}

/// What an element was made from.
struct Original {
    /// As it is in the file.
    file: Element,
    /// As it was made, to see whether it changed.
    made: Element,
    /// Which one of its kind it is in the file.
    place: usize,
}

/// A chart part in the markup of the other charts while it is changed.
pub(crate) struct Opened<'e> {
    file: &'e mut Element,
    lowered: Option<(Element, Vec<Original>)>,
}

impl<'e> Opened<'e> {
    pub fn new(file: &'e mut Element) -> Self {
        let lowered = is_extended(file).then(|| lower::open(file));
        Self { file, lowered }
    }

    /// Writes the chart back in the markup of its kind.
    pub fn finish(&mut self) {
        let has_groups = has_groups(self);
        let Some((space, originals)) = &self.lowered else {
            if has_groups {
                let space = std::mem::take(self.file);
                *self.file = raise::raise(&space, &[]);
                self.lowered = Some((space, Vec::new()));
            }
            return;
        };
        let plot = space.path(Ns::C, &["chart", "plotArea"]);
        let is_plain = plot.is_some_and(|plot| plot.elements().any(|child| child.local.ends_with("Chart")));
        if has_groups || !is_plain {
            *self.file = raise::raise(space, originals);
        } else if let Some((mut space, _)) = self.lowered.take() {
            space.visit_mut(&mut |element| {
                element.remove_attr(Ns::NONE, KEY);
                element.remove_attr(Ns::NONE, lower::DIRECTION);
            });
            *self.file = space;
        }
    }

    /// Writes down how everything looks that only the file's kind of chart leaves out. It is for a
    /// chart that becomes one of the other kinds.
    pub fn complete(&mut self) {
        let Some((space, originals)) = &self.lowered else { return };
        let mut space = lower(&raise::raise(space, originals), None);
        let mut index = 0;
        space.visit_mut(&mut |element| {
            if !element.is(Ns::C, "ser") {
                return;
            }
            if element.child(Ns::C, "spPr").is_none() {
                let color = ChartColors::default().color(index, 1).write();
                element
                    .children
                    .extend(looks::series_format(ChartKind::Column(Default::default()), &color).into_iter().map(Node::Element));
            }
            index += 1;
        });
        self.lowered = Some((space, Vec::new()));
    }
}

impl Deref for Opened<'_> {
    type Target = Element;

    fn deref(&self) -> &Element {
        self.lowered.as_ref().map_or(self.file, |(space, _)| space)
    }
}

impl DerefMut for Opened<'_> {
    fn deref_mut(&mut self) -> &mut Element {
        match &mut self.lowered {
            Some((space, _)) => space,
            None => self.file,
        }
    }
}
