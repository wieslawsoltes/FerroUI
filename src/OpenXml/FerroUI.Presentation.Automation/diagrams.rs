//! Diagrams (SmartArt) of slides.

use crate::powerpoint::{failed, only_for};
use crate::range;
use crate::shapes::{Shape, ShapeOf};
use ferroui_openxml_diagram::Diagram;
use ferroui_presentation::model::ShapeContent;
use ferroui_visualbasic_host::drawing::{layout_of_object, DrawnDiagram, DrawnObject, SmartArt};
use ferroui_visualbasic_runtime::{Object, Outcome};
use std::rc::Rc;
use std::sync::Arc;

/// The frame of a diagram.
struct Frame(Shape);

/// `Shape.SmartArt`
pub(crate) fn object(shape: &Shape) -> Outcome<Object> {
    if !matches!(shape.get()?.content, ShapeContent::Diagram(_)) {
        return Err(only_for("a SmartArt graphic"));
    }
    Ok(Object::new(SmartArt(Rc::new(Frame(shape.clone())))))
}

/// `ConvertTextToSmartArt`: the shape is a diagram then.
pub(crate) fn from_text(shape: &Shape, layout: &Object) -> Outcome<()> {
    let (id, kind) = (shape.id()?, layout_of_object(layout)?);
    let new = shape.place.with_selected(&[id], |editor| editor.text_to_diagram(kind))?;
    new.map(drop).ok_or_else(|| failed("Shape.ConvertTextToSmartArt : Invalid request.  The shape has no text."))
}

impl DrawnDiagram for Frame {
    fn frame(&self) -> Rc<dyn DrawnObject> {
        Rc::new(self.0.clone())
    }

    fn diagram(&self) -> Outcome<Arc<Diagram>> {
        let diagram = self.0.place.with_selected(&[self.0.id()?], |editor| editor.diagram())?;
        diagram.ok_or_else(|| only_for("a SmartArt graphic"))
    }

    fn change(&self, change: &mut dyn FnMut(&mut Diagram) -> bool) -> Outcome<()> {
        self.0.place.with_selected(&[self.0.id()?], |editor| editor.change_diagram("SmartArt", change)).map(drop)
    }

    fn shapes(&self, node: &str) -> Outcome {
        let shape = self.0.place.with_selected(&[self.0.id()?], |editor| {
            editor.select_diagram_node(node).then(|| editor.selection().single()).flatten()
        })?;
        Ok(range::of_shapes(&self.0.place, shape.into_iter().map(ShapeOf::Shape).collect()).into())
    }
}
