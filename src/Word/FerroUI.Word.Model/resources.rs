use crate::Str;

/// Where the part with the text is, which places in the document are relative to.
pub(crate) const TEXT_FOLDER: &str = "/word/";

/// Something outside of the text that the text refers to: a part of the file (a picture, a
/// chart) or an address.
///
/// In the elements of the model an attribute like `r:embed` holds the index of the resource. The
/// identifiers of the file are made when it is written, so content can move between the body,
/// the headers and the notes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Resource {
    /// The type of the relationship.
    pub relationship: Str,
    /// The name of the part in the package, or the address.
    pub target: Str,
    pub external: bool,
}

/// The resources of a document. They are only ever added.
#[derive(Clone, Debug, Default)]
pub struct Resources {
    items: Vec<Resource>,
    index: rustc_hash::FxHashMap<Resource, u32>,
}

impl Resources {
    /// The index of a resource, which is added when it is new.
    pub fn add(&mut self, resource: Resource) -> u32 {
        if let Some(&index) = self.index.get(&resource) {
            return index;
        }
        let index = self.items.len() as u32;
        self.items.push(resource.clone());
        self.index.insert(resource, index);
        index
    }

    pub fn get(&self, index: u32) -> Option<&Resource> {
        self.items.get(index as usize)
    }

    /// The resource an attribute of an element refers to.
    pub fn of_attribute(&self, value: &str) -> Option<&Resource> {
        self.get(value.parse().ok()?)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Resource> {
        self.items.iter()
    }
}
