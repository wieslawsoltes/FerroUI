//! SmartArt in worksheets: a frame that names the four parts of a diagram, and the part with the
//! shapes that it was last drawn with.

use crate::drawings::{DrawingObject, EmbeddedPart, PartContent, RelatedPart, RelatedTarget};
use crate::objects::{frame_group, graphic_frame, remove_children};
use ferroui_openxml::{ct, rel, Element, Ns, SmallStr};
use ferroui_openxml_diagram::model::{ColorsDefinition, DataModel, LayoutDefinition, StyleDefinition};
use ferroui_openxml_diagram::{drawing, Diagram, DiagramLayout};
use std::sync::Arc;

/// The attributes of `dgm:relIds`, the relationships and the content types of the parts, and their
/// names.
const ROLES: [(&str, &str, &str, &str); 4] = [
    ("dm", rel::DIAGRAM_DATA, ct::DIAGRAM_DATA, "data"),
    ("lo", rel::DIAGRAM_LAYOUT_DEFINITION, ct::DIAGRAM_LAYOUT_DEFINITION, "layout"),
    ("qs", rel::DIAGRAM_STYLE, ct::DIAGRAM_STYLE, "quickStyle"),
    ("cs", rel::DIAGRAM_COLORS, ct::DIAGRAM_COLORS, "colors"),
];

fn part(name: &str, content_type: &str, element: &Element, related: Vec<RelatedPart>) -> RelatedTarget {
    RelatedTarget::Part(Arc::new(EmbeddedPart {
        uri: format!("/xl/diagrams/{name}1.xml").into(),
        content_type: content_type.into(),
        content: PartContent::Data(element.to_part().into()),
        related,
    }))
}

fn images(related: &[RelatedPart]) -> Vec<RelatedPart> {
    related.iter().filter(|related| related.rel_type == rel::IMAGE).cloned().collect()
}

impl DrawingObject {
    fn part_of(&self, rel_type: &str) -> Option<&Arc<EmbeddedPart>> {
        self.related.iter().filter(|related| related.rel_type == rel_type).find_map(|related| match &related.target {
            RelatedTarget::Part(part) => Some(part),
            RelatedTarget::External(_) => None,
        })
    }

    /// Whether the drawing is a SmartArt graphic.
    pub fn has_diagram(&self) -> bool {
        self.part_of(rel::DIAGRAM_DATA).is_some()
    }

    /// The diagram of a SmartArt graphic.
    pub fn diagram(&self) -> Option<Diagram> {
        let element = |rel_type| -> Option<Element> {
            match &self.part_of(rel_type)?.content {
                PartContent::Data(data) => Element::parse_bytes(data).ok(),
                PartContent::Markup(element) => Some(Element::clone(element)),
            }
        };
        Some(Diagram {
            data: DataModel::read(&element(rel::DIAGRAM_DATA)?).ok()?,
            layout: LayoutDefinition::read(element(rel::DIAGRAM_LAYOUT_DEFINITION)?).ok()?,
            style: StyleDefinition::read(element(rel::DIAGRAM_STYLE)?).ok()?,
            colors: ColorsDefinition::read(element(rel::DIAGRAM_COLORS)?).ok()?,
        })
    }

    /// The part with the shapes that a SmartArt graphic was last drawn with.
    pub fn diagram_shapes(&self) -> Option<&Arc<EmbeddedPart>> {
        self.part_of(rel::DIAGRAM_PERSIST_LAYOUT)
    }

    /// The images that the nodes of a diagram refer to.
    pub fn diagram_images(&self) -> Vec<RelatedPart> {
        self.part_of(rel::DIAGRAM_DATA).map(|data| images(&data.related)).unwrap_or_default()
    }

    /// A new SmartArt graphic.
    pub fn of_diagram(diagram: &Diagram) -> Self {
        let mut ids = Element::new(Ns::DGM, "relIds").with_declaration(Ns::DGM);
        for (index, (attribute, ..)) in ROLES.iter().enumerate() {
            ids.set_attr(Ns::R, attribute, format!("rId{}", index + 1));
        }
        let target = |name: &str| RelatedTarget::External(name.into());
        let related = ROLES.iter().enumerate().map(|(index, (_, rel_type, _, name))| RelatedPart {
            id: format!("rId{}", index + 1).as_str().into(),
            rel_type: (*rel_type).into(),
            target: target(name),
        });
        Self::new(graphic_frame(Ns::DGM, ids), related.collect()).with_diagram(diagram, None)
    }

    /// The same graphic with another diagram, and with the shapes that other programs show. Without
    /// them it is laid out anew where it is shown.
    pub fn with_diagram(&self, diagram: &Diagram, shapes: Option<&DiagramLayout>) -> Self {
        let pictures = self.diagram_images();
        let mut related: Vec<RelatedPart> =
            self.related.iter().filter(|related| related.rel_type != rel::DIAGRAM_PERSIST_LAYOUT).cloned().collect();
        let id = shapes.map(|shapes| {
            let id = free_id(&related);
            let element = drawing::write(&shapes.shapes);
            let target = part("drawing", ct::DIAGRAM_PERSIST_LAYOUT, &element, pictures.clone());
            related.push(RelatedPart { id: id.clone(), rel_type: rel::DIAGRAM_PERSIST_LAYOUT.into(), target });
            id
        });
        let mut data = diagram.data.clone();
        data.set_drawing_relationship(id.as_deref());
        let elements = [
            Arc::new(data.write()),
            Arc::clone(diagram.layout.element()),
            Arc::clone(diagram.style.element()),
            Arc::clone(diagram.colors.element()),
        ];
        for ((_, rel_type, content_type, name), element) in ROLES.iter().zip(&elements) {
            let pictures = if *rel_type == rel::DIAGRAM_DATA { pictures.clone() } else { Vec::new() };
            if let Some(known) = related.iter_mut().find(|known| known.rel_type == *rel_type) {
                known.target = part(name, content_type, element, pictures);
            }
        }
        Self { related: Arc::new(related), ..self.clone() }
    }

    /// The same graphic without the shapes that it was last drawn with, as they have another size.
    pub fn without_diagram_shapes(&self) -> Option<Self> {
        self.diagram_shapes()?;
        Some(self.with_diagram(&self.diagram()?, None))
    }

    /// The same graphic with an image for its nodes, and the relationship for
    /// [`Diagram::set_picture`].
    pub fn with_diagram_image(&self, data: &Arc<[u8]>, content_type: &str) -> Option<(Self, SmallStr)> {
        let mut related = Vec::clone(&self.related);
        let known = related.iter_mut().find(|related| related.rel_type == rel::DIAGRAM_DATA)?;
        let RelatedTarget::Part(part) = &mut known.target else { return None };
        let own = &mut Arc::make_mut(part).related;
        let id = free_id(own);
        own.push(RelatedPart::image(id.clone(), data, content_type));
        Some((Self { related: Arc::new(related), ..self.clone() }, id))
    }

    /// The shapes of a laid out diagram as a group of shapes, which is no diagram any more.
    pub fn of_diagram_shapes(&self, shapes: &DiagramLayout, width: i64, height: i64) -> Self {
        fn rename(element: &mut Element) {
            remove_children(element, &["txXfrm"]);
            element.elements_mut().filter(|child| child.ns == Ns::DSP).for_each(|child| {
                child.ns = Ns::XDR;
                rename(child);
            });
        }
        let mut tree = drawing::write(&shapes.shapes);
        let mut group = tree.child_mut(Ns::DSP, "spTree").map(std::mem::take).unwrap_or_default();
        (group.ns, group.local) = (Ns::XDR, "grpSp".into());
        rename(&mut group);
        frame_group(&mut group, width, height);
        Self::new(group, self.diagram_images())
    }
}

/// An identifier that no relationship has.
pub(crate) fn free_id(related: &[RelatedPart]) -> SmallStr {
    let is_free = |id: &str| related.iter().all(|known| known.id != *id);
    (1..).map(|number| format!("rId{number}")).find(|id| is_free(id)).unwrap_or_default().as_str().into()
}
