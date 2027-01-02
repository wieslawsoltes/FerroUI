//! The properties of a file: title and author (`docProps/core.xml`), statistics
//! (`docProps/app.xml`) and the ones its users define (`docProps/custom.xml`).

use crate::{ct, rel, Element, Ns, Package, Result, SmallStr};

/// The core properties. Times are W3CDTF text (`2027-01-31T12:00:00Z`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CoreProperties {
    pub title: Option<String>,
    pub subject: Option<String>,
    pub creator: Option<String>,
    pub keywords: Option<String>,
    pub description: Option<String>,
    pub last_modified_by: Option<String>,
    pub revision: Option<String>,
    pub last_printed: Option<String>,
    pub created: Option<String>,
    pub modified: Option<String>,
    pub category: Option<String>,
    pub content_status: Option<String>,
    pub identifier: Option<String>,
    pub language: Option<String>,
    pub version: Option<String>,
    pub content_type: Option<String>,
}

impl CoreProperties {
    fn fields(&mut self) -> [(Ns, &'static str, &mut Option<String>); 16] {
        [
            (Ns::DC, "title", &mut self.title),
            (Ns::DC, "subject", &mut self.subject),
            (Ns::DC, "creator", &mut self.creator),
            (Ns::CP, "keywords", &mut self.keywords),
            (Ns::DC, "description", &mut self.description),
            (Ns::CP, "lastModifiedBy", &mut self.last_modified_by),
            (Ns::CP, "revision", &mut self.revision),
            (Ns::CP, "lastPrinted", &mut self.last_printed),
            (Ns::DCTERMS, "created", &mut self.created),
            (Ns::DCTERMS, "modified", &mut self.modified),
            (Ns::CP, "category", &mut self.category),
            (Ns::CP, "contentStatus", &mut self.content_status),
            (Ns::DC, "identifier", &mut self.identifier),
            (Ns::DC, "language", &mut self.language),
            (Ns::CP, "version", &mut self.version),
            (Ns::CP, "contentType", &mut self.content_type),
        ]
    }

    /// The property that an element of the file stands for, by its local name.
    pub fn get(&self, name: &str) -> Option<String> {
        let mut own = self.clone();
        let field = own.fields().into_iter().find(|(_, local, _)| *local == name);
        field.and_then(|(_, _, value)| value.take())
    }

    /// Sets the property with the local name of its element, and returns whether there is one.
    pub fn set(&mut self, name: &str, value: Option<String>) -> bool {
        let field = self.fields().into_iter().find(|(_, local, _)| *local == name);
        match field {
            Some((_, _, slot)) => {
                *slot = value;
                true
            }
            None => false,
        }
    }

    pub fn from_element(root: &Element) -> Self {
        let mut properties = Self::default();
        for (ns, local, field) in properties.fields() {
            *field = root.child(ns, local).map(Element::text);
        }
        properties
    }

    pub fn to_element(&self) -> Element {
        let mut root = Element::new(Ns::CP, "coreProperties");
        for ns in [Ns::CP, Ns::DC, Ns::DCTERMS, Ns::DCMITYPE, Ns::XSI] {
            root.declarations.push((ns.prefix(), ns));
        }
        for (ns, local, field) in self.clone().fields() {
            let Some(text) = field.take() else { continue };
            let mut element = Element::new(ns, local);
            if ns == Ns::DCTERMS {
                element.set_attr(Ns::XSI, "type", "dcterms:W3CDTF");
            }
            root.push(element.with_text(text));
        }
        root
    }

    pub fn read(package: &Package) -> Result<Self> {
        match package
            .related("/", rel::CORE_FILE_PROPERTIES)
            .and_then(|uri| package.part(&uri))
        {
            Some(part) => Ok(Self::from_element(&part.element()?)),
            None => Ok(Self::default()),
        }
    }

    pub fn write(&self, package: &mut Package) {
        let data = self.to_element().to_part();
        write(
            package,
            rel::CORE_FILE_PROPERTIES,
            "/docProps/core.xml",
            ct::CORE_FILE_PROPERTIES,
            data,
        );
    }
}

fn write(package: &mut Package, rel_type: &str, uri: &str, content_type: &str, data: Vec<u8>) {
    match package
        .related("/", rel_type)
        .and_then(|uri| package.part_mut(&uri))
    {
        Some(part) => part.set_data(data),
        None => {
            package.add_related("/", rel_type, uri, content_type, data);
        }
    }
}

/// The extended properties, as the elements of the file: a program keeps the ones of the others.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtendedProperties {
    root: Element,
}

impl ExtendedProperties {
    pub fn get(&self, name: &str) -> Option<String> {
        self.root.child(Ns::AP, name).map(Element::text)
    }

    pub fn set(&mut self, name: &str, value: impl Into<SmallStr>) {
        if self.root.local.is_empty() {
            self.root = Element::new(Ns::AP, "Properties");
            self.root.declarations = vec![(SmallStr::EMPTY, Ns::AP), (Ns::VT.prefix(), Ns::VT)];
        }
        let element = Element::new(Ns::AP, name).with_text(value);
        match self.root.child_mut(Ns::AP, name) {
            Some(known) => *known = element,
            None => self.root.push(element),
        }
    }

    pub fn read(package: &Package) -> Result<Self> {
        match package
            .related("/", rel::EXTENDED_FILE_PROPERTIES)
            .and_then(|uri| package.part(&uri))
        {
            Some(part) => Ok(Self {
                root: part.element()?,
            }),
            None => Ok(Self::default()),
        }
    }

    pub fn write(&self, package: &mut Package) {
        if !self.root.local.is_empty() {
            let data = self.root.to_part();
            write(
                package,
                rel::EXTENDED_FILE_PROPERTIES,
                "/docProps/app.xml",
                ct::EXTENDED_FILE_PROPERTIES,
                data,
            );
        }
    }
}

/// The value of a custom property.
#[derive(Clone, Debug, PartialEq)]
pub enum CustomValue {
    Text(String),
    Integer(i64),
    Number(f64),
    Boolean(bool),
    /// W3CDTF text.
    Date(String),
    /// A type without a variant here.
    Other(Element),
}

/// The custom properties, in their order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CustomProperties {
    pub items: Vec<(String, CustomValue)>,
}

/// The format identifier of user-defined properties.
const USER_DEFINED: &str = "{D5CDD505-2E9C-101B-9397-08002B2CF9AE}";

impl CustomProperties {
    pub fn get(&self, name: &str) -> Option<&CustomValue> {
        self.items
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(name))
            .map(|(_, value)| value)
    }

    pub fn read(package: &Package) -> Result<Self> {
        let Some(part) = package
            .related("/", rel::CUSTOM_FILE_PROPERTIES)
            .and_then(|uri| package.part(&uri))
        else {
            return Ok(Self::default());
        };
        let root = part.element()?;
        let items = root
            .children_named(Ns::OP, "property")
            .filter_map(|property| {
                let value = property.elements().next()?;
                let text = value.text();
                let value = match &*value.local {
                    "lpwstr" | "lpstr" | "bstr" => CustomValue::Text(text),
                    "i1" | "i2" | "i4" | "i8" | "int" | "ui1" | "ui2" | "ui4" | "uint" => {
                        CustomValue::Integer(text.trim().parse().ok()?)
                    }
                    "r4" | "r8" | "decimal" => CustomValue::Number(text.trim().parse().ok()?),
                    "bool" => CustomValue::Boolean(matches!(text.trim(), "1" | "true")),
                    "filetime" | "date" => CustomValue::Date(text),
                    _ => CustomValue::Other(value.clone()),
                };
                Some((property.attr("name")?.to_owned(), value))
            });
        Ok(Self {
            items: items.collect(),
        })
    }

    pub fn write(&self, package: &mut Package) {
        if self.items.is_empty() && package.related("/", rel::CUSTOM_FILE_PROPERTIES).is_none() {
            return;
        }
        let mut root = Element::new(Ns::OP, "Properties");
        root.declarations = vec![(SmallStr::EMPTY, Ns::OP), (Ns::VT.prefix(), Ns::VT)];
        for (index, (name, value)) in self.items.iter().enumerate() {
            let typed = |local: &str, text: String| Element::new(Ns::VT, local).with_text(text);
            let value = match value {
                CustomValue::Text(text) => typed("lpwstr", text.clone()),
                CustomValue::Integer(number) if i32::try_from(*number).is_ok() => {
                    typed("i4", number.to_string())
                }
                CustomValue::Integer(number) => typed("i8", number.to_string()),
                CustomValue::Number(number) => typed("r8", number.to_string()),
                CustomValue::Boolean(flag) => typed("bool", flag.to_string()),
                CustomValue::Date(text) => typed("filetime", text.clone()),
                CustomValue::Other(element) => element.clone(),
            };
            root.push(
                Element::new(Ns::OP, "property")
                    .with_attr("fmtid", USER_DEFINED)
                    // The numbers below two are reserved.
                    .with_attr("pid", (index + 2).to_string())
                    .with_attr("name", name.as_str())
                    .with_child(value),
            );
        }
        write(
            package,
            rel::CUSTOM_FILE_PROPERTIES,
            "/docProps/custom.xml",
            ct::CUSTOM_FILE_PROPERTIES,
            root.to_part(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn properties_read_back_as_they_were_written() {
        let core = CoreProperties {
            title: Some("A & B".into()),
            creator: Some("Ż".into()),
            created: Some("2027-01-01T00:00:00Z".into()),
            ..CoreProperties::default()
        };
        let mut extended = ExtendedProperties::default();
        extended.set("Pages", "3");
        extended.set("Pages", "4");
        let custom = CustomProperties {
            items: vec![
                ("Text".into(), CustomValue::Text("value".into())),
                ("Count".into(), CustomValue::Integer(-5)),
                ("Ratio".into(), CustomValue::Number(1.5)),
                ("Done".into(), CustomValue::Boolean(true)),
            ],
        };
        let mut package = Package::new();
        core.write(&mut package);
        extended.write(&mut package);
        custom.write(&mut package);
        let package = Package::open(package.save().unwrap()).unwrap();
        assert_eq!(CoreProperties::read(&package).unwrap(), core);
        assert_eq!(
            ExtendedProperties::read(&package)
                .unwrap()
                .get("Pages")
                .unwrap(),
            "4"
        );
        assert_eq!(CustomProperties::read(&package).unwrap(), custom);
    }
}
