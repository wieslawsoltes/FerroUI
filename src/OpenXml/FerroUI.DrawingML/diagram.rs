//! Diagrams (SmartArt), section 21.4. A document holds the data of a diagram and the rules of its
//! layout, and next to them the shapes that came out of both the last time.

use crate::properties::{ShapeProperties, ShapeStyle};
use crate::text::TextBody;
use crate::transform::Transform2D;
use ferroui_openxml::{rel, resolve_target, Element, Ns, Package, SmallStr};

/// A shape of a diagram, or a group of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiagramShape {
    /// The point of the data it stands for.
    pub model_id: SmallStr,
    pub name: SmallStr,
    /// The place is the one in the frame of the diagram, or in the group around it.
    pub properties: ShapeProperties,
    pub style: Option<ShapeStyle>,
    pub text: Option<TextBody>,
    /// The place of the text where it is not the one of the shape. It is in the same coordinates.
    pub text_transform: Option<Transform2D>,
    /// The shapes of a group.
    pub children: Vec<DiagramShape>,
}

impl DiagramShape {
    fn read(element: &Element) -> Option<Self> {
        let is_group = element.local == "grpSp";
        if !is_group && !matches!(&*element.local, "sp" | "cxnSp") {
            return None;
        }
        let name = element.elements().find(|child| child.local.starts_with("nv")).and_then(|all| {
            let name = all.child_local("cNvPr")?.attr("name")?;
            Some(SmallStr::from(name))
        });
        let properties = element.child_local(if is_group { "grpSpPr" } else { "spPr" });
        Some(Self {
            model_id: element.attr("modelId").unwrap_or_default().into(),
            name: name.unwrap_or_default(),
            properties: properties.map(ShapeProperties::read).unwrap_or_default(),
            style: element.child_local("style").map(ShapeStyle::read),
            text: element.child_local("txBody").map(TextBody::read),
            text_transform: element.child_local("txXfrm").map(Transform2D::read),
            children: element.elements().filter_map(Self::read).collect(),
        })
    }
}

/// The shapes that a diagram was saved with (`dsp:drawing`), from the back to the front.
pub fn read_drawing(drawing: &Element) -> Vec<DiagramShape> {
    let shapes = drawing.child_local("spTree").into_iter().flat_map(Element::elements);
    shapes.filter_map(DiagramShape::read).collect()
}

/// The part with the [drawing](read_drawing) of a diagram. `source` is the part the diagram is in,
/// and `ids` its `dgm:relIds`.
pub fn drawing_part(package: &Package, source: &str, ids: &Element) -> Option<String> {
    let target = |id: &str| {
        let relationship = package.rels(source).get(id).filter(|relationship| !relationship.external)?;
        Some(resolve_target(source, &relationship.target)).filter(|uri| package.part(uri).is_some())
    };
    let data = package.part(&target(ids.attr_ns(Ns::R, "dm")?)?)?.element().ok()?;
    let mut named = None;
    data.visit(&mut |element| {
        if element.local == "dataModelExt" {
            named = element.attr("relId").and_then(target);
        }
    });
    // Files that do not name it can have only one.
    named.or_else(|| {
        let relationships = package.rels(source);
        let mut all = relationships.iter().filter(|one| one.rel_type == rel::DIAGRAM_PERSIST_LAYOUT);
        let only = all.next().filter(|_| all.next().is_none())?;
        target(&only.id)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fill::Fill;
    use crate::transform::EmuRect;

    #[test]
    fn a_stored_drawing_is_read() {
        let drawing = Element::parse(
            r#"<dsp:drawing xmlns:dsp="http://schemas.microsoft.com/office/drawing/2008/diagram"
                xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><dsp:spTree>
                <dsp:nvGrpSpPr><dsp:cNvPr id="0" name=""/><dsp:cNvGrpSpPr/></dsp:nvGrpSpPr><dsp:grpSpPr/>
                <dsp:sp modelId="{1}"><dsp:nvSpPr><dsp:cNvPr id="0" name="One"/><dsp:cNvSpPr/></dsp:nvSpPr>
                <dsp:spPr><a:xfrm><a:off x="10" y="20"/><a:ext cx="300" cy="400"/></a:xfrm><a:noFill/></dsp:spPr>
                <dsp:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Text</a:t></a:r></a:p></dsp:txBody>
                <dsp:txXfrm><a:off x="11" y="21"/><a:ext cx="100" cy="200"/></dsp:txXfrm></dsp:sp>
                </dsp:spTree></dsp:drawing>"#,
        )
        .unwrap();
        let shapes = read_drawing(&drawing);
        let [shape] = &shapes[..] else { panic!("{shapes:?}") };
        assert_eq!((&*shape.model_id, &*shape.name), ("{1}", "One"));
        assert_eq!(shape.properties.transform.unwrap().bounds, EmuRect::new(10, 20, 300, 400));
        assert_eq!(shape.properties.fill, Some(Fill::None));
        assert_eq!(shape.text.as_ref().unwrap().text(), "Text");
        assert_eq!(shape.text_transform.unwrap().bounds, EmuRect::new(11, 21, 100, 200));
    }
}
