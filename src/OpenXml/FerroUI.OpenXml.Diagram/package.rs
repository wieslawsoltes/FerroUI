//! Diagrams in packages: the parts that a drawing object names with its `dgm:relIds`.

use crate::drawing;
use crate::model::{ColorsDefinition, DataModel, LayoutDefinition, StyleDefinition};
use crate::{Diagram, DiagramLayout};
use ferroui_drawingml::diagram::drawing_part;
use ferroui_openxml::{ct, rel, Element, Error, Ns, Package, Result, SmallStr};
use std::sync::Arc;

/// The attribute of `dgm:relIds`, the relationship and the content type of a part, and how its name
/// starts.
struct Role {
    attribute: &'static str,
    relationship: &'static str,
    content_type: &'static str,
    name: &'static str,
}

const ROLES: [Role; 4] = [
    Role {
        attribute: "dm",
        relationship: rel::DIAGRAM_DATA,
        content_type: ct::DIAGRAM_DATA,
        name: "data",
    },
    Role {
        attribute: "lo",
        relationship: rel::DIAGRAM_LAYOUT_DEFINITION,
        content_type: ct::DIAGRAM_LAYOUT_DEFINITION,
        name: "layout",
    },
    Role {
        attribute: "qs",
        relationship: rel::DIAGRAM_STYLE,
        content_type: ct::DIAGRAM_STYLE,
        name: "quickStyle",
    },
    Role {
        attribute: "cs",
        relationship: rel::DIAGRAM_COLORS,
        content_type: ct::DIAGRAM_COLORS,
        name: "colors",
    },
];

/// The pictures of the data are named in the drawing by the same relationships.
fn copy_pictures(package: &mut Package, data: &str, drawing: &str) {
    let pictures: Vec<_> = package
        .rels(data)
        .iter()
        .filter(|link| link.rel_type == rel::IMAGE)
        .cloned()
        .collect();
    let links = package.rels_mut(drawing);
    links.retain(|link| link.rel_type != rel::IMAGE);
    for picture in pictures {
        links.insert(picture);
    }
}

impl Diagram {
    /// Reads the parts that `dgm:relIds` names in the part `source`, such as the document or a
    /// slide.
    pub fn read(package: &Package, source: &str, ids: &Element) -> Result<Self> {
        let part = |role: &Role| -> Result<Element> {
            let missing = || Error::MissingPart(format!("{source}: dgm:relIds {}", role.attribute));
            let id = ids.attr_ns(Ns::R, role.attribute).ok_or_else(missing)?;
            let uri = package.resolve(source, id).ok_or_else(missing)?;
            package.part(&uri).ok_or_else(missing)?.element()
        };
        let [data, layout, style, colors] = &ROLES;
        Ok(Self {
            data: DataModel::read(&part(data)?)?,
            layout: LayoutDefinition::read(part(layout)?)?,
            style: StyleDefinition::read(part(style)?)?,
            colors: ColorsDefinition::read(part(colors)?)?,
        })
    }

    fn elements(&self) -> [Element; 4] {
        [
            self.data.write(),
            Element::clone(self.layout.element()),
            Element::clone(self.style.element()),
            Element::clone(self.colors.element()),
        ]
    }

    /// Adds the parts of the diagram to a package, with the shapes that other programs show, and
    /// gives the `dgm:relIds` for the graphic object in the part `source`. `folder` is where the
    /// diagrams of the document are, such as `/word/diagrams`.
    pub fn add_to(
        &mut self,
        package: &mut Package,
        source: &str,
        folder: &str,
        shapes: &DiagramLayout,
    ) -> Element {
        let uri = package.free_uri(&format!("{folder}/drawing"), "xml");
        let drawing = drawing::write(&shapes.shapes).to_part();
        let id = package.add_related(
            source,
            rel::DIAGRAM_PERSIST_LAYOUT,
            &uri,
            ct::DIAGRAM_PERSIST_LAYOUT,
            drawing,
        );
        self.data.set_drawing_relationship(Some(&id));
        let mut ids = Element::new(Ns::DGM, "relIds")
            .with_declaration(Ns::DGM)
            .with_declaration(Ns::R);
        for (role, element) in ROLES.iter().zip(self.elements()) {
            let uri = package.free_uri(&format!("{folder}/{}", role.name), "xml");
            let part = element.to_part();
            let id = package.add_related(source, role.relationship, &uri, role.content_type, part);
            ids.set_attr(Ns::R, role.attribute, id);
        }
        ids
    }

    /// Adds the bytes of a picture, such as those of a PNG file, to the parts of a diagram of the
    /// package, and gives the relationship for [`Diagram::set_picture`].
    pub fn add_picture(
        &self,
        package: &mut Package,
        source: &str,
        ids: &Element,
        extension: &str,
        bytes: impl Into<Arc<[u8]>>,
    ) -> Option<SmallStr> {
        let content_type = match extension {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "gif" => "image/gif",
            "bmp" => "image/bmp",
            "tif" | "tiff" => "image/tiff",
            "svg" => "image/svg+xml",
            "emf" => "image/x-emf",
            "wmf" => "image/x-wmf",
            _ => return None,
        };
        let data = package.resolve(source, ids.attr_ns(Ns::R, ROLES[0].attribute)?)?;
        // The pictures of a document are beside its diagrams.
        let folder = data.rsplit_once('/')?.0;
        let folder = folder.rsplit_once('/').map_or("", |(folder, _)| folder);
        let uri = package.free_uri(&format!("{folder}/media/image"), extension);
        Some(package.add_related(&data, rel::IMAGE, &uri, content_type, bytes))
    }

    /// Writes a diagram that was changed back into its parts, with the shapes that other programs
    /// show.
    pub fn update(
        &mut self,
        package: &mut Package,
        source: &str,
        ids: &Element,
        shapes: &DiagramLayout,
    ) -> Result<()> {
        let missing =
            |role: &Role| Error::MissingPart(format!("{source}: dgm:relIds {}", role.attribute));
        let data = ids.attr_ns(Ns::R, ROLES[0].attribute);
        let data = data.and_then(|id| package.resolve(source, id));
        let data = data.ok_or_else(|| missing(&ROLES[0]))?;
        let drawing = drawing::write(&shapes.shapes).to_part();
        let saved = drawing_part(package, source, ids).filter(|uri| package.part(uri).is_some());
        let uri = match saved {
            Some(uri) => {
                if let Some(part) = package.part_mut(&uri) {
                    part.set_data(drawing);
                }
                uri
            }
            None => {
                let folder = data.rsplit_once('/').map_or("", |(folder, _)| folder);
                let uri = package.free_uri(&format!("{folder}/drawing"), "xml");
                let id = package.add_related(
                    source,
                    rel::DIAGRAM_PERSIST_LAYOUT,
                    &uri,
                    ct::DIAGRAM_PERSIST_LAYOUT,
                    drawing,
                );
                self.data.set_drawing_relationship(Some(&id));
                uri
            }
        };
        copy_pictures(package, &data, &uri);
        for (role, element) in ROLES.iter().zip(self.elements()) {
            let id = ids
                .attr_ns(Ns::R, role.attribute)
                .ok_or_else(|| missing(role))?;
            let uri = package.resolve(source, id).ok_or_else(|| missing(role))?;
            package
                .part_mut(&uri)
                .ok_or_else(|| missing(role))?
                .set_data(element.to_part());
        }
        Ok(())
    }
}
