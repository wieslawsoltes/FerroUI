//! The data that content controls are bound to: custom XML parts and the properties of the
//! document.

use crate::content::{Control, ControlDate, ControlKind};
use crate::{DataPart, Document, Str};
use ferroui_openxml::xml::Node;
use ferroui_openxml::{Element, Ns};
use std::sync::Arc;

/// Names the properties that every kind of file has, such as the title.
const CORE: &str = "{6C3C8BC8-F283-45AE-878A-BAB7291924A1}";
/// Names the properties that only documents of an office have, such as the company.
const EXTENDED: &str = "{6668398D-A668-4E3E-A5EB-62B293D839F1}";
/// Names the part with what cover pages show.
const COVER: &str = "{55AF091B-3C7A-41E3-B477-F2FDAA23CFDA}";

/// What the part for cover pages has, in this order.
const COVER_NAMES: [&str; 6] = [
    "PublishDate",
    "Abstract",
    "CompanyAddress",
    "CompanyPhone",
    "CompanyFax",
    "CompanyEmail",
];

/// Says where the value of a content control is kept: in an element or an attribute of a custom XML
/// part, or in a property of the document.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct DataBinding {
    /// The identifier of the part. Without one it is the first part that has the place.
    pub store: Option<Str>,
    /// The place as a path of names: `/order[1]/customer[1]/@name`.
    pub path: Str,
    /// The prefixes of the names, as they are declared in markup.
    pub prefixes: Str,
    /// The data is a whole document in one text, so that it keeps its formatting.
    pub is_rich: bool,
}

impl DataBinding {
    /// The names of the namespaces by their prefixes.
    fn namespace(&self, prefix: &str) -> Option<Ns> {
        if prefix.is_empty() {
            return Some(Ns::NONE);
        }
        let mut rest = &*self.prefixes;
        while let Some(start) = rest.find("xmlns:") {
            rest = &rest[start + 6..];
            let (name, value) = rest.split_once('=')?;
            let quote = value
                .chars()
                .next()
                .filter(|sign| matches!(sign, '\'' | '"'))?;
            let (uri, behind) = value[1..].split_once(quote)?;
            if name.trim() == prefix {
                return Some(Ns::intern(uri, prefix));
            }
            rest = behind;
        }
        None
    }

    fn is_for(&self, store: &str) -> bool {
        let own = self.store.as_deref();
        own.is_some_and(|own| own.eq_ignore_ascii_case(store))
    }
}

/// One step of a path.
struct Step {
    /// The step can be at any depth.
    anywhere: bool,
    is_attribute: bool,
    /// Nothing stands for every name.
    name: Option<(Ns, String)>,
    /// Counted from 1, among those of the same name.
    index: Option<usize>,
    /// An attribute that the element has with this value.
    with: Option<(Ns, String, String)>,
}

impl Step {
    fn fits(&self, element: &Element) -> bool {
        self.name
            .as_ref()
            .is_none_or(|(ns, name)| element.is(*ns, name))
            && self
                .with
                .as_ref()
                .is_none_or(|(ns, name, value)| element.attr_ns(*ns, name) == Some(value.as_str()))
    }
}

/// Reads the paths that documents have. Others, with functions in them, are not read.
fn steps(binding: &DataBinding) -> Option<Vec<Step>> {
    let name_of = |text: &str| {
        let (prefix, local) = text.split_once(':').unwrap_or(("", text));
        let fits = |sign: char| sign.is_alphanumeric() || matches!(sign, '_' | '-' | '.');
        let is_name = !local.is_empty() && local.chars().all(fits);
        is_name.then(|| Some((binding.namespace(prefix)?, local.to_owned())))?
    };
    let mut rest = binding.path.trim();
    let mut steps = Vec::new();
    while !rest.is_empty() {
        let anywhere = rest.starts_with("//");
        rest = match rest.strip_prefix("//").or_else(|| rest.strip_prefix('/')) {
            Some(rest) => rest,
            // From the document itself.
            None if steps.is_empty() => rest,
            None => return None,
        };
        // A value in quotes can have slashes.
        let mut quote = None;
        let end = rest.find(|sign: char| {
            match quote {
                Some(open) if open == sign => quote = None,
                None if matches!(sign, '\'' | '"') => quote = Some(sign),
                _ => {}
            }
            quote.is_none() && sign == '/'
        });
        let (step, behind) = rest.split_at(end.unwrap_or(rest.len()));
        rest = behind;
        if step == "text()" && rest.is_empty() && !steps.is_empty() {
            break;
        }
        let (name, mut conditions) = match step.find('[') {
            Some(at) => step.split_at(at),
            None => (step, ""),
        };
        let (is_attribute, name) = match name.trim().strip_prefix('@') {
            Some(name) => (true, name),
            None => (false, name.trim()),
        };
        let name = match name {
            "*" => None,
            name => Some(name_of(name)?),
        };
        let mut step = Step {
            anywhere,
            is_attribute,
            name,
            index: None,
            with: None,
        };
        while let Some(open) = conditions.strip_prefix('[') {
            let (condition, behind) = open.split_once(']')?;
            conditions = behind;
            if let Ok(index) = condition.trim().parse() {
                step.index = Some(index);
                continue;
            }
            let (name, value) = condition.trim().strip_prefix('@')?.split_once('=')?;
            let value = value.trim();
            let value = value
                .strip_prefix(['\'', '"'])
                .and_then(|value| value.strip_suffix(['\'', '"']))?;
            let (ns, name) = name_of(name.trim())?;
            step.with = Some((ns, name, value.to_owned()));
        }
        steps.push(step);
    }
    (!steps.is_empty()).then_some(steps)
}

/// A place in a part: the children on the way to an element, and perhaps an attribute of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DataNode {
    /// The places among the children, without the root.
    pub trail: Vec<usize>,
    attribute: Option<(Ns, String)>,
}

impl DataNode {
    fn element<'e>(&self, root: &'e Element) -> Option<&'e Element> {
        self.trail
            .iter()
            .try_fold(root, |element, at| match element.children.get(*at)? {
                Node::Element(child) => Some(child),
                Node::Text(_) => None,
            })
    }

    fn element_mut<'e>(&self, root: &'e mut Element) -> Option<&'e mut Element> {
        self.trail
            .iter()
            .try_fold(root, |element, at| match element.children.get_mut(*at)? {
                Node::Element(child) => Some(child),
                Node::Text(_) => None,
            })
    }
}

/// The elements in another one, with their places among its children.
fn inside(element: &Element) -> Vec<(usize, &Element)> {
    let nodes = element.children.iter().enumerate();
    let elements = nodes.filter_map(|(at, node)| match node {
        Node::Element(child) => Some((at, child)),
        Node::Text(_) => None,
    });
    elements.collect()
}

/// Finds the places that steps lead to, among elements with their places.
fn follow(
    among: &[(usize, &Element)],
    steps: &[Step],
    trail: &mut Vec<usize>,
    found: &mut Vec<DataNode>,
) {
    let Some((step, rest)) = steps.split_first() else {
        return;
    };
    let mut count = 0;
    for &(at, element) in among {
        trail.push(at);
        if step.fits(element) {
            count += 1;
            if step.index.is_none_or(|index| index == count) {
                match rest {
                    [] => found.push(DataNode {
                        trail: trail.clone(),
                        attribute: None,
                    }),
                    [last] if last.is_attribute => {
                        let attribute = last.name.clone();
                        let has = |(ns, name): &(Ns, String)| element.attr_ns(*ns, name).is_some();
                        if attribute.as_ref().is_some_and(has) {
                            found.push(DataNode {
                                trail: trail.clone(),
                                attribute,
                            });
                        }
                    }
                    _ => follow(&inside(element), rest, trail, found),
                }
            }
        }
        if step.anywhere {
            follow(&inside(element), steps, trail, found);
        }
        trail.pop();
    }
}

/// Every place in a part that a path leads to.
fn nodes(root: &Element, steps: &[Step]) -> Vec<DataNode> {
    let mut found = Vec::new();
    follow(&[(0, root)], steps, &mut Vec::new(), &mut found);
    for node in &mut found {
        node.trail.remove(0);
    }
    found
}

/// Where a value is in a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DataPlace {
    Core(String),
    Extended(String),
    Part(usize, DataNode),
}

impl Document {
    /// The place that a control is bound to, when the document has it.
    pub(crate) fn data_place(&self, binding: &DataBinding) -> Option<DataPlace> {
        let steps = steps(binding)?;
        let last = steps.last()?.name.as_ref();
        if binding.is_for(CORE) {
            return last.map(|(_, name)| DataPlace::Core(name.clone()));
        }
        if binding.is_for(EXTENDED) {
            return last.map(|(_, name)| DataPlace::Extended(name.clone()));
        }
        let parts = self.data.iter().enumerate();
        let mut named = parts.clone().filter(|(_, part)| {
            let id = part.id.as_deref();
            id.is_some_and(|id| binding.is_for(id))
        });
        let first = |(at, part): (usize, &DataPart)| {
            let node = nodes(&part.element, &steps).into_iter().next()?;
            Some(DataPlace::Part(at, node))
        };
        match named.next() {
            Some(part) => first(part),
            None if binding.is_for(COVER) => None,
            // The part has another name, or the document does not say which it is.
            None => parts.into_iter().find_map(first),
        }
    }

    pub(crate) fn data_at(&self, place: &DataPlace) -> Option<String> {
        match place {
            DataPlace::Core(name) => self.core.get(name),
            DataPlace::Extended(name) => self.extended.get(name),
            DataPlace::Part(at, node) => {
                let element = node.element(&self.data.get(*at)?.element)?;
                match &node.attribute {
                    Some((ns, name)) => element.attr_ns(*ns, name).map(str::to_owned),
                    None => Some(element.text()),
                }
            }
        }
    }

    pub(crate) fn set_data_at(&mut self, place: &DataPlace, value: &str) {
        match place {
            DataPlace::Core(name) => {
                self.core.set(name, Some(value.to_owned()));
            }
            DataPlace::Extended(name) => self.extended.set(name, value),
            DataPlace::Part(at, node) => {
                let Some(part) = Arc::make_mut(&mut self.data).get_mut(*at) else {
                    return;
                };
                let Some(element) = node.element_mut(Arc::make_mut(&mut part.element)) else {
                    return;
                };
                match &node.attribute {
                    Some((ns, name)) => element.set_attr(*ns, name, value),
                    None if value.is_empty() => element.children.clear(),
                    None => element.children = vec![Node::Text(value.into())],
                }
            }
        }
    }

    /// The value that a binding leads to.
    pub fn bound_value(&self, binding: &DataBinding) -> Option<String> {
        self.data_at(&self.data_place(binding)?)
    }

    /// The part that a binding leads into, and every element of it that it leads to.
    pub(crate) fn data_items(&self, binding: &DataBinding) -> Option<(usize, Vec<DataNode>)> {
        let Some(DataPlace::Part(at, _)) = self.data_place(binding) else {
            return None;
        };
        Some((at, nodes(&self.data[at].element, &steps(binding)?)))
    }

    /// Puts elements with the same parent into another order, in which some can be twice and
    /// others not at all.
    pub(crate) fn arrange_data(&mut self, part: usize, nodes: &[DataNode], order: &[usize]) {
        let parent = |node: &DataNode| {
            let (last, trail) = node.trail.split_last()?;
            Some((*last, trail.to_vec()))
        };
        let places: Option<Vec<(usize, Vec<usize>)>> = nodes.iter().map(parent).collect();
        let Some(places) = places.filter(|places| places.iter().all(|one| one.1 == places[0].1))
        else {
            return;
        };
        let (Some((first, trail)), Some(part)) =
            (places.first(), Arc::make_mut(&mut self.data).get_mut(part))
        else {
            return;
        };
        let parent = DataNode {
            trail: trail.clone(),
            attribute: None,
        };
        let Some(element) = parent.element_mut(Arc::make_mut(&mut part.element)) else {
            return;
        };
        let old = |at: &usize| element.children.get(places.get(*at)?.0).cloned();
        let new: Vec<Node> = order.iter().filter_map(old).collect();
        for (at, _) in places.iter().rev() {
            element.children.remove(*at);
        }
        element.children.splice(first..first, new);
    }

    /// Makes the place for a property of the cover page, which a document has only when it is used.
    pub(crate) fn need_cover(&mut self, property: DocumentProperty) {
        let binding = property.binding();
        if !binding.is_for(COVER) || self.data_place(&binding).is_some() {
            return;
        }
        let parts = Arc::make_mut(&mut self.data);
        let known = parts.iter_mut().find(|part| {
            let id = part.id.as_deref();
            id.is_some_and(|id| id.eq_ignore_ascii_case(COVER))
        });
        let name = property.place().1;
        match known {
            Some(part) => {
                let element = Arc::make_mut(&mut part.element);
                element.push(Element::new(element.ns, name));
            }
            None => {
                let children = COVER_NAMES.map(|name| Element::new(Ns::CPPR, name));
                let mut element =
                    Element::new(Ns::CPPR, "CoverPageProperties").with_children(children);
                element.declarations = vec![(Str::default(), Ns::CPPR)];
                parts.push(DataPart {
                    uri: Str::default(),
                    id: Some(COVER.into()),
                    element: Arc::new(element),
                });
            }
        }
    }
}

impl Control {
    /// Where the value of the control is kept, when it is bound to data.
    pub fn binding(&self) -> Option<DataBinding> {
        let element = self.extra.iter().find(|element| is_binding(element))?;
        let text = |name: &str| element.attr(name).filter(|text| !text.is_empty());
        Some(DataBinding {
            store: text("storeItemID").map(Str::from),
            path: text("xpath")?.into(),
            prefixes: text("prefixMappings").unwrap_or_default().into(),
            is_rich: element.ns == Ns::W15
                && !matches!(self.kind, ControlKind::RepeatingSection(_)),
        })
    }

    /// Binds the control to data, or to nothing.
    pub fn set_binding(&mut self, binding: Option<&DataBinding>) {
        self.extra.retain(|element| !is_binding(element));
        let Some(binding) = binding else { return };
        let is_new = binding.is_rich || matches!(self.kind, ControlKind::RepeatingSection(_));
        let ns = if is_new { Ns::W15 } else { Ns::W };
        let mut element = Element::new(ns, "dataBinding");
        if !binding.prefixes.is_empty() {
            element.set_attr(Ns::W, "prefixMappings", binding.prefixes.clone());
        }
        element.set_attr(Ns::W, "xpath", binding.path.clone());
        // The attribute has to be there.
        element.set_attr(
            Ns::W,
            "storeItemID",
            binding.store.clone().unwrap_or_default(),
        );
        self.extra.insert(0, Arc::new(element));
    }

    /// The property of the document that the control shows.
    pub fn property(&self) -> Option<DocumentProperty> {
        let binding = self.binding()?;
        let steps = steps(&binding)?;
        let (_, name) = steps.last()?.name.as_ref()?;
        let is_for = |property: &DocumentProperty| {
            let (store, own) = property.place();
            own == name && binding.is_for(store)
        };
        DocumentProperty::ALL.into_iter().find(is_for)
    }
}

fn is_binding(element: &Element) -> bool {
    matches!(element.ns, Ns::W | Ns::W15) && element.local == *"dataBinding"
}

/// A property of a document that a content control can show. All controls of the same property have
/// the same text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DocumentProperty {
    Abstract,
    Author,
    Category,
    Comments,
    Company,
    CompanyAddress,
    CompanyEmail,
    CompanyFax,
    CompanyPhone,
    Keywords,
    Manager,
    PublishDate,
    Status,
    Subject,
    Title,
}

impl DocumentProperty {
    /// All of them, by their titles.
    pub const ALL: [Self; 15] = [
        Self::Abstract,
        Self::Author,
        Self::Category,
        Self::Comments,
        Self::Company,
        Self::CompanyAddress,
        Self::CompanyEmail,
        Self::CompanyFax,
        Self::CompanyPhone,
        Self::Keywords,
        Self::Manager,
        Self::PublishDate,
        Self::Status,
        Self::Subject,
        Self::Title,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Abstract => "Abstract",
            Self::Author => "Author",
            Self::Category => "Category",
            Self::Comments => "Comments",
            Self::Company => "Company",
            Self::CompanyAddress => "Company Address",
            Self::CompanyEmail => "Company E-mail",
            Self::CompanyFax => "Company Fax",
            Self::CompanyPhone => "Company Phone",
            Self::Keywords => "Keywords",
            Self::Manager => "Manager",
            Self::PublishDate => "Publish Date",
            Self::Status => "Status",
            Self::Subject => "Subject",
            Self::Title => "Title",
        }
    }

    /// The data it is in, and the name of its element there.
    fn place(self) -> (&'static str, &'static str) {
        match self {
            Self::Abstract => (COVER, "Abstract"),
            Self::Author => (CORE, "creator"),
            Self::Category => (CORE, "category"),
            Self::Comments => (CORE, "description"),
            Self::Company => (EXTENDED, "Company"),
            Self::CompanyAddress => (COVER, "CompanyAddress"),
            Self::CompanyEmail => (COVER, "CompanyEmail"),
            Self::CompanyFax => (COVER, "CompanyFax"),
            Self::CompanyPhone => (COVER, "CompanyPhone"),
            Self::Keywords => (CORE, "keywords"),
            Self::Manager => (EXTENDED, "Manager"),
            Self::PublishDate => (COVER, "PublishDate"),
            Self::Status => (CORE, "contentStatus"),
            Self::Subject => (CORE, "subject"),
            Self::Title => (CORE, "title"),
        }
    }

    /// Where the property is kept, as documents say it.
    pub fn binding(self) -> DataBinding {
        let (store, name) = self.place();
        let (root, ns) = match store {
            CORE => ("coreProperties", Ns::CP),
            EXTENDED => ("Properties", Ns::AP),
            _ => ("CoverPageProperties", Ns::CPPR),
        };
        let is_plain = matches!(
            self,
            Self::Author | Self::Comments | Self::Subject | Self::Title
        );
        let (own, prefixes) = if is_plain {
            let prefixes = format!("xmlns:ns0='{}' xmlns:ns1='{}' ", ns.uri(), Ns::DC.uri());
            ("ns1", prefixes)
        } else {
            ("ns0", format!("xmlns:ns0='{}' ", ns.uri()))
        };
        DataBinding {
            store: Some(store.into()),
            path: format!("/ns0:{root}[1]/{own}:{name}[1]").into(),
            prefixes: prefixes.into(),
            is_rich: false,
        }
    }

    /// The kind of control that shows it.
    pub fn kind(self) -> ControlKind {
        match self {
            Self::PublishDate => ControlKind::Date(ControlDate {
                format: Some("M/d/yyyy".into()),
                language: Some("en-US".into()),
                store_as: Some("dateTime".into()),
                calendar: Some("gregorian".into()),
                ..ControlDate::default()
            }),
            Self::Abstract | Self::Comments | Self::CompanyAddress => {
                ControlKind::Text { multi_line: true }
            }
            _ => ControlKind::Text { multi_line: false },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(xml: &str) -> Document {
        let mut document = Document::blank();
        document.set_data_part(Element::parse(xml).unwrap());
        document
    }

    fn binding(path: &str, prefixes: &str) -> DataBinding {
        DataBinding {
            path: path.into(),
            prefixes: prefixes.into(),
            ..DataBinding::default()
        }
    }

    #[test]
    fn paths_lead_to_elements_and_attributes() {
        let mut document = document(
            "<order xmlns=\"urn:o\" xmlns:x=\"urn:x\"><item id=\"a/b\">One</item>\
             <item id=\"2\" x:at=\"here\"><name>Two</name></item><deep><name>Three</name></deep></order>",
        );
        let prefixes = "xmlns:o='urn:o' xmlns:y=\"urn:x\"";
        let value =
            |document: &Document, path: &str| document.bound_value(&binding(path, prefixes));
        for (path, text) in [
            ("/o:order[1]/o:item[1]", Some("One")),
            ("/o:order/o:item[2]/o:name/text()", Some("Two")),
            ("/o:order/*[3]/o:name", Some("Three")),
            ("//o:deep/o:name", Some("Three")),
            ("//o:name", Some("Two")),
            ("/o:order/o:item[@id='a/b']", Some("One")),
            ("/o:order/o:item[@id='2']/@y:at", Some("here")),
            ("/o:order/o:item/@id", Some("a/b")),
            ("/o:order/o:item[3]", None),
            ("/order/item", None),
            ("/z:order", None),
            ("count(/o:order)", None),
            ("", None),
        ] {
            assert_eq!(value(&document, path).as_deref(), text, "{path}");
        }
        for path in ["/o:order/o:item[2]/@y:at", "/o:order/o:deep/o:name"] {
            let place = document.data_place(&binding(path, prefixes)).unwrap();
            document.set_data_at(&place, "new");
            assert_eq!(value(&document, path).as_deref(), Some("new"));
        }
        let all = document.data_items(&binding("/o:order/o:item", prefixes));
        assert_eq!(all.unwrap().1.len(), 2);
    }

    #[test]
    fn properties_know_their_places() {
        let mut document = Document::blank();
        for property in DocumentProperty::ALL {
            let binding = property.binding();
            document.need_cover(property);
            let place = document.data_place(&binding).unwrap();
            document.set_data_at(&place, property.title());
            assert_eq!(
                document.bound_value(&binding).as_deref(),
                Some(property.title())
            );
            let mut control = Control {
                kind: property.kind(),
                ..Control::default()
            };
            control.set_binding(Some(&binding));
            assert_eq!(control.binding(), Some(binding));
            assert_eq!(control.property(), Some(property));
            control.set_binding(None);
            assert!(control.extra.is_empty());
        }
        assert_eq!(document.core.creator.as_deref(), Some("Author"));
        assert_eq!(document.extended.get("Company").as_deref(), Some("Company"));
        assert_eq!(document.data.len(), 1);
    }
}
