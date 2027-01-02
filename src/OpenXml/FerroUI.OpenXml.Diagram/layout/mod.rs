//! Makes the shapes of a diagram from its four parts and the size of its frame.

mod connector;
mod cycle;
mod graph;
mod hierarchy;
mod linear;
mod look;
mod output;
mod pyramid;
mod solve;
mod text;
mod tree;

pub(crate) use graph::Graph;
pub(crate) use output::label_places;
pub(crate) use tree::{PresentationNode, Tree};

use crate::Diagram;
use ferroui_document_text::TextContext;
use ferroui_drawingml::diagram::DiagramShape;
use ferroui_drawingml::properties::ThemeContext;
use ferroui_openxml::SmallStr;
use solve::Solver;

/// EMU for a millimetre.
const EMU: f64 = 36_000.0;
/// The sizes of a frame that are laid out, in EMU.
const FRAME: std::ops::RangeInclusive<i64> = 36_000..=36_000 * 20_000;

/// Where a shape of a [`DiagramLayout`] comes from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShapeSource {
    /// The node or the transition of the data that the shape stands for.
    pub point: SmallStr,
    /// The presentation point of the file for the shape, which keeps what a user changes of it.
    pub presentation: Option<SmallStr>,
    /// The name of the layout node.
    pub name: SmallStr,
    /// Whether the shape shows the text of `point`, and not only its box or its picture.
    pub has_text: bool,
    /// The shape is for a picture of the node.
    pub is_picture_placeholder: bool,
}

/// The shapes of a diagram.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiagramLayout {
    /// From the back to the front, in the frame in EMU. The place of a text is the one it is drawn
    /// at, with its own rotation.
    pub shapes: Vec<DiagramShape>,
    /// For each shape, where it comes from.
    pub sources: Vec<ShapeSource>,
}

impl Diagram {
    /// Lays out the diagram in a frame, whose size is in EMU.
    pub fn layout(
        &self,
        width: i64,
        height: i64,
        theme: ThemeContext<'_>,
        context: &TextContext,
    ) -> DiagramLayout {
        let clamp = |length: i64| length.clamp(*FRAME.start(), *FRAME.end()) as f64 / EMU;
        let graph = Graph::new(&self.data);
        let tree = Tree::new(&self.data, &graph, &self.layout);
        if tree.nodes.is_empty() {
            return DiagramLayout::default();
        }
        let mut solver = Solver::new(&self.data, &graph, &tree, context, &theme.theme.fonts);
        let frame = (clamp(width), clamp(height));
        solver.solve(frame.0, frame.1);
        if !solver.widened.is_empty() {
            // Wider shapes are only worth it when their texts are bigger.
            let mut narrow = Solver::new(&self.data, &graph, &tree, context, &theme.theme.fonts);
            narrow.never_widens = true;
            narrow.solve(frame.0, frame.1);
            let is_bigger =
                |&node: &usize| solver.font_sizes(node).primary > narrow.font_sizes(node).primary;
            if !solver.widened.iter().any(is_bigger) {
                solver = narrow;
            }
        }
        output::shapes(self, &mut solver, theme, frame)
    }
}
