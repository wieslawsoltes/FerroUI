//! Properties of runs that stand in elements the model keeps as they are, as in equations.

use super::read::Context;
use super::write::{Names, PartWriter};
use crate::props::RunProps;
use crate::Document;
use ferroui_openxml::xml::Reader;
use ferroui_openxml::{Element, Package};

impl RunProps {
    /// The properties in `w:rPr`. What can not be read is left out.
    pub fn read(element: &Element) -> Self {
        let text = element.to_xml();
        let mut reader = Reader::new(&text);
        let package = Package::default();
        let mut read = || {
            reader.root()?;
            Context::new(&package).run_props(&mut reader)
        };
        read().unwrap_or_default()
    }

    /// The properties as `w:rPr`.
    pub fn to_element(&self, document: &Document) -> Option<Element> {
        let mut names = Names::default();
        let mut writer = PartWriter::new(document, &mut names, "", Default::default());
        writer.run_props_element(self, &[]);
        Element::parse_bytes(&writer.out.finish()).ok()
    }
}
