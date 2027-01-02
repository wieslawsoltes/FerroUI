//! Port of `Diagnostics/XamlSourceInfo.cs`.

use crate::object_casts::{as_object, resource_key_of};
use crate::{FromXamlObject, XamlLoadError};
use ferroui_base::controls::{IResourceDictionary, ResourceDictionary, ResourceKey};
use ferroui_base::utilities::UriExtensions;
use ferroui_base::{
    ferro_markup_type, ferro_properties, ferro_static_type, AttachedProperty, BoxedValue, FerroObject,
    FerroProperty, WeakRef,
};
use ferroui_controls::templates::{IControlTemplate, IDataTemplate};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use url::Url;

mod value_identity;

/// Represents source location information for an element within a XAML
/// file.
///
/// This type is instantiated through the XAML compiler.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XamlSourceInfo {
    source_uri: Option<Url>,
    loader_uri: Option<Arc<str>>,
    line_number: i32,
    line_position: i32,
    source_revision: Option<u64>,
}

ferroui_base::styled_value!(shared XamlSourceInfo);

ferro_static_type!(XamlSourceInfo);

ferro_properties! {
    impl XamlSourceInfo {
        fn xaml_source_info_property() -> AttachedProperty<Option<XamlSourceInfo>> {
            FerroProperty::register_attached::<XamlSourceInfo, FerroObject, _>("XamlSourceInfo", None)
        }
    }
}

enum DictionaryKey {
    Object(WeakRef<FerroObject>),
    Other(Weak<dyn IResourceDictionary>),
}

impl DictionaryKey {
    fn of(dictionary: &Rc<dyn IResourceDictionary>) -> (usize, DictionaryKey) {
        match dictionary.as_object() {
            Some(object) => (object as *const FerroObject as usize, DictionaryKey::Object(object.to_weak())),
            None => (Rc::as_ptr(dictionary) as *const () as usize, DictionaryKey::Other(Rc::downgrade(dictionary))),
        }
    }

    fn is_alive(&self) -> bool {
        match self {
            DictionaryKey::Object(object) => object.upgrade().is_some(),
            DictionaryKey::Other(dictionary) => dictionary.strong_count() > 0,
        }
    }
}

type KeyedSourceInfo = (DictionaryKey, HashMap<ResourceKey, XamlSourceInfo>);

ferroui_base::ferro_thread_local! {
    /// The source info of the entries of resource dictionaries.
    static KEYED_SOURCE_INFO: RefCell<HashMap<usize, KeyedSourceInfo>> = RefCell::new(HashMap::new());
}

impl XamlSourceInfo {
    /// Initializes a new instance with the specified line, column, and file
    /// path.
    pub fn new(line: i32, column: i32, file_path: Option<&str>) -> Self {
        Self {
            line_number: line,
            line_position: column,
            source_uri: file_path.and_then(file_uri),
            loader_uri: None,
            source_revision: None,
        }
    }

    /// Associate the location with the XAML text from which this object was built.
    pub fn with_source_revision(mut self, revision: u64) -> Self {
        self.source_revision = Some(revision);
        self
    }

    /// Update source coordinates and revision while keeping existing `source_uri`
    /// and `loader_uri` intact for in-place hot-reload patching.
    #[doc(hidden)]
    pub fn with_location_and_revision(mut self, line: i32, column: i32, revision: u64) -> Self {
        self.line_number = line;
        self.line_position = column;
        self.source_revision = Some(revision);
        self
    }

    /// The source text's development reload fingerprint, when emitted by the compiler.
    pub fn source_revision(&self) -> Option<u64> {
        self.source_revision
    }

    /// Associate the location with the resource address used to load the document.
    pub fn with_loader_uri(mut self, uri: impl Into<Arc<str>>) -> Self {
        self.loader_uri = Some(uri.into());
        self
    }

    /// The packaged loader address, when the source was loaded as a resource.
    pub fn loader_uri(&self) -> Option<&str> {
        self.loader_uri.as_deref()
    }

    /// The full path of the source file containing the XAML element: the
    /// file URL of the path the element was loaded from.
    pub fn source_uri(&self) -> Option<&Url> {
        self.source_uri.as_ref()
    }

    /// The 1-based line number in the source file where the element is
    /// defined.
    pub fn line_number(&self) -> i32 {
        self.line_number
    }

    /// The 1-based column position in the source file where the element is
    /// defined.
    pub fn line_position(&self) -> i32 {
        self.line_position
    }

    /// Associates XAML source information with the specified object for
    /// debugging or diagnostic purposes.
    ///
    /// This method is typically used to attach source information to objects
    /// at run time, which can be useful for debugging tools or diagnostics.
    /// The information does not keep the object alive.
    pub fn set_xaml_source_info(obj: &BoxedValue, info: Option<XamlSourceInfo>) {
        if let Some(object) = as_object(obj) {
            object.set_value(Self::xaml_source_info_property(), info);
        } else {
            value_identity::set(obj, info);
        }
    }

    /// Associates XAML source information with a specified key in the given
    /// resource dictionary. Passing `None` removes the source information of
    /// the key.
    pub fn set_xaml_source_info_for_key(
        dictionary: &Rc<dyn IResourceDictionary>,
        key: impl Into<ResourceKey>,
        info: Option<XamlSourceInfo>,
    ) {
        let (id, weak) = DictionaryKey::of(dictionary);
        KEYED_SOURCE_INFO.with(|table| {
            let mut table = table.borrow_mut();
            table.retain(|_, (dictionary, _)| dictionary.is_alive());
            let (_, entries) = table.entry(id).or_insert_with(|| (weak, HashMap::new()));
            match info {
                None => {
                    entries.remove(&key.into());
                }
                Some(info) => {
                    entries.insert(key.into(), info);
                }
            }
        });
    }

    /// Retrieves the XAML source information associated with the specified
    /// object, if available.
    pub fn get_xaml_source_info(obj: &BoxedValue) -> Option<XamlSourceInfo> {
        if let Some(object) = as_object(obj) {
            Self::for_object(&object)
        } else {
            value_identity::get(obj)
        }
    }

    /// Return compiler source information for a framework object.
    pub fn for_object(object: &FerroObject) -> Option<Self> {
        object.get_value(Self::xaml_source_info_property())
    }

    /// Return compiler source information for the actual XAML template used
    /// by a control, independent of the boxed handle that created it.
    pub fn for_control_template(template: &Rc<dyn IControlTemplate>) -> Option<Self> {
        value_identity::for_control_template(template)
    }

    /// Return compiler source information for the effective data template handle.
    pub fn for_data_template(template: &Rc<dyn IDataTemplate>) -> Option<Self> {
        value_identity::for_data_template(template)
    }

    /// Keeps a markup source location with the shared `Rc<T>` allocation.
    /// Register plain reference types whose constructor or assignment drops the original box.
    pub fn register_shared_value<T: PartialEq + 'static>() {
        value_identity::register_shared_value::<T>();
    }

    /// Retrieves the XAML source information associated with the specified
    /// key in the given resource dictionary, if available.
    pub fn get_xaml_source_info_for_key(
        dictionary: &Rc<dyn IResourceDictionary>,
        key: impl Into<ResourceKey>,
    ) -> Option<XamlSourceInfo> {
        let (id, _) = DictionaryKey::of(dictionary);
        KEYED_SOURCE_INFO.with(|table| {
            let table = table.borrow();
            let (dictionary, entries) = table.get(&id)?;
            if !dictionary.is_alive() {
                return None;
            }
            entries.get(&key.into()).cloned()
        })
    }
}

/// `new UriBuilder("file", "") { Path = filePath }.Uri`: the text is made
/// here, as the builder does, and parsed as a URL (which escapes what else a
/// path cannot hold).
fn file_uri(file_path: &str) -> Option<Url> {
    let mut path = file_path.replace('\\', "/");
    if !path.starts_with('/') {
        path.insert(0, '/');
    }
    let mut escaped = String::with_capacity(path.len() + 8);
    escaped.push_str("file://");
    for c in path.chars() {
        match c {
            ' ' => escaped.push_str("%20"),
            '%' => escaped.push_str("%25"),
            '#' => escaped.push_str("%23"),
            '?' => escaped.push_str("%3F"),
            c => escaped.push(c),
        }
    }
    Url::parse(&escaped).ok()
}

/// Returns a string that represents the current object:
/// `path:line,position`.
impl fmt::Display for XamlSourceInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let file_path = match &self.source_uri {
            // `Uri.AbsolutePath`, unescaped.
            Some(uri) => UriExtensions::unescape_data_string(uri.path()),
            None => "(unknown)".to_string(),
        };
        write!(f, "{}:{},{}", file_path, self.line_number, self.line_position)
    }
}

impl FromXamlObject for Rc<dyn IResourceDictionary> {
    fn from_xaml_object(value: &BoxedValue) -> Option<Self> {
        as_object(value)?.cast::<ResourceDictionary>().map(Into::into)
    }
}

fn object_argument(obj: Option<BoxedValue>, name: &str) -> Result<BoxedValue, XamlLoadError> {
    obj.ok_or_else(|| XamlLoadError::with_message(format!("Value cannot be null. (Parameter '{name}')")))
}

ferro_markup_type!(class XamlSourceInfo {
    handles: [XamlSourceInfo, Option<XamlSourceInfo>],
    constructors: [
        (i32, i32, Option<String>) => |line: i32, column: i32, file_path: Option<String>| {
            XamlSourceInfo::new(line, column, file_path.as_deref())
        },
    ],
    properties: [
        SourceUri: Option<Url> { get: |info: &XamlSourceInfo| info.source_uri().cloned() },
        LineNumber: i32 { get: XamlSourceInfo::line_number },
        LinePosition: i32 { get: XamlSourceInfo::line_position },
    ],
    methods: [
        static try fn SetXamlSourceInfo(Option<BoxedValue>, Option<XamlSourceInfo>) =>
            |obj: Option<BoxedValue>, info: Option<XamlSourceInfo>| -> Result<(), XamlLoadError> {
                XamlSourceInfo::set_xaml_source_info(&object_argument(obj, "obj")?, info);
                Ok(())
            },
        static try fn SetXamlSourceInfo(Rc<dyn IResourceDictionary>, Option<BoxedValue>, Option<XamlSourceInfo>) =>
            |dictionary: Rc<dyn IResourceDictionary>, key: Option<BoxedValue>, info: Option<XamlSourceInfo>|
             -> Result<(), XamlLoadError> {
                let key = resource_key_of(&object_argument(key, "key")?);
                XamlSourceInfo::set_xaml_source_info_for_key(&dictionary, key, info);
                Ok(())
            },
        static try fn GetXamlSourceInfo(Option<BoxedValue>) -> Option<XamlSourceInfo> =>
            |obj: Option<BoxedValue>| -> Result<Option<XamlSourceInfo>, XamlLoadError> {
                Ok(XamlSourceInfo::get_xaml_source_info(&object_argument(obj, "obj")?))
            },
        static try fn GetXamlSourceInfo(Rc<dyn IResourceDictionary>, Option<BoxedValue>) -> Option<XamlSourceInfo> =>
            |dictionary: Rc<dyn IResourceDictionary>, key: Option<BoxedValue>|
             -> Result<Option<XamlSourceInfo>, XamlLoadError> {
                let key = resource_key_of(&object_argument(key, "key")?);
                Ok(XamlSourceInfo::get_xaml_source_info_for_key(&dictionary, key))
            },
    ],
});

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::metadata::{into_markup_value, MarkupTyped};
    use ferroui_controls::Border;

    #[test]
    fn constructor_builds_a_file_uri() {
        let info = XamlSourceInfo::new(3, 7, Some("/src/My View.xaml"));
        assert_eq!(info.line_number(), 3);
        assert_eq!(info.line_position(), 7);
        assert_eq!(info.source_uri().unwrap().as_str(), "file:///src/My%20View.xaml");
        assert_eq!(info.to_string(), "/src/My View.xaml:3,7");

        // A drive path, and the characters the builder escapes.
        let info = XamlSourceInfo::new(1, 1, Some(r"C:\Views\A #1?.xaml"));
        assert_eq!(info.source_uri().unwrap().as_str(), "file:///C:/Views/A%20%231%3F.xaml");
        assert_eq!(info.to_string(), "/C:/Views/A #1?.xaml:1,1");

        let unknown = XamlSourceInfo::new(1, 2, None);
        assert!(unknown.source_uri().is_none());
        assert_eq!(unknown.to_string(), "(unknown):1,2");
    }

    #[test]
    fn records_compare_by_value() {
        assert_eq!(XamlSourceInfo::new(1, 2, Some("/a")), XamlSourceInfo::new(1, 2, Some("/a")));
        assert_ne!(XamlSourceInfo::new(1, 2, Some("/a")), XamlSourceInfo::new(1, 3, Some("/a")));
    }

    #[test]
    fn source_info_of_a_class_instance_is_an_attached_property() {
        let border: BoxedValue = Rc::new(Border::new());
        assert_eq!(XamlSourceInfo::get_xaml_source_info(&border), None);

        let info = XamlSourceInfo::new(10, 4, Some("/a.xaml"));
        XamlSourceInfo::set_xaml_source_info(&border, Some(info.clone()));
        assert_eq!(XamlSourceInfo::get_xaml_source_info(&border), Some(info));

        // Any handle of the same object reads it.
        let other: BoxedValue = Rc::new(as_object(&border).unwrap());
        assert!(XamlSourceInfo::get_xaml_source_info(&other).is_some());

        XamlSourceInfo::set_xaml_source_info(&border, None);
        assert_eq!(XamlSourceInfo::get_xaml_source_info(&border), None);
    }

    #[test]
    fn source_info_of_other_objects_is_kept_by_identity() {
        let a: BoxedValue = Rc::new("text".to_string());
        let b: BoxedValue = Rc::new("text".to_string());
        let info = XamlSourceInfo::new(1, 1, None);

        XamlSourceInfo::set_xaml_source_info(&a, Some(info.clone()));
        assert_eq!(XamlSourceInfo::get_xaml_source_info(&a), Some(info));
        assert_eq!(XamlSourceInfo::get_xaml_source_info(&b), None);
    }

    #[test]
    fn source_info_of_registered_shared_values_survives_the_original_box() {
        #[derive(PartialEq)]
        struct Column;
        XamlSourceInfo::register_shared_value::<Column>();
        let column = Rc::new(Column);
        let original: BoxedValue = Rc::new(column.clone());
        let info = XamlSourceInfo::new(10, 4, Some("/columns.xaml")).with_source_revision(27);
        XamlSourceInfo::set_xaml_source_info(&original, Some(info.clone()));
        drop(original);
        let native: BoxedValue = column.clone();
        let wrapper: BoxedValue = Rc::new(Some(column.clone()));
        assert_eq!(XamlSourceInfo::get_xaml_source_info(&native), Some(info.clone()));
        assert_eq!(XamlSourceInfo::get_xaml_source_info(&wrapper), Some(info));
        assert_eq!(XamlSourceInfo::get_xaml_source_info(&(Rc::new(Column) as BoxedValue)), None);
        let weak = Rc::downgrade(&column);
        drop((column, native, wrapper));
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn a_control_template_stamp_outlives_the_builders_boxed_handle() {
        let template = crate::templates::ControlTemplate::new();
        let handle = template.as_control_template();
        let weak = Rc::downgrade(&template);
        let boxed: BoxedValue = Rc::new(template);
        let info = XamlSourceInfo::new(12, 7, Some("/templates.xaml")).with_source_revision(77);
        XamlSourceInfo::set_xaml_source_info(&boxed, Some(info.clone()));
        drop(boxed);

        assert_eq!(XamlSourceInfo::for_control_template(&handle), Some(info.clone()));
        let typed: BoxedValue = Rc::new(Some(handle.clone()));
        assert_eq!(XamlSourceInfo::get_xaml_source_info(&typed), Some(info));
        drop(typed);
        drop(handle);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn source_info_of_dictionary_entries_is_keyed() {
        let dictionary = ResourceDictionary::new();
        let handle: Rc<dyn IResourceDictionary> = dictionary.clone().into();
        let info = XamlSourceInfo::new(5, 9, Some("/res.xaml"));

        assert_eq!(XamlSourceInfo::get_xaml_source_info_for_key(&handle, "Brush"), None);
        XamlSourceInfo::set_xaml_source_info_for_key(&handle, "Brush", Some(info.clone()));

        // Another handle of the same dictionary sees the entry.
        let again: Rc<dyn IResourceDictionary> = dictionary.clone().into();
        assert_eq!(XamlSourceInfo::get_xaml_source_info_for_key(&again, "Brush"), Some(info));
        assert_eq!(XamlSourceInfo::get_xaml_source_info_for_key(&again, "Other"), None);

        XamlSourceInfo::set_xaml_source_info_for_key(&handle, "Brush", None);
        assert_eq!(XamlSourceInfo::get_xaml_source_info_for_key(&handle, "Brush"), None);
    }

    #[test]
    fn metadata_constructs_and_attaches() {
        crate::register_types();
        let markup = <XamlSourceInfo as MarkupTyped>::MARKUP;
        assert_eq!(markup.name, "XamlSourceInfo");
        let info = (markup.constructors[0].invoke)(&[
            into_markup_value(2i32),
            into_markup_value(3i32),
            into_markup_value("/x.xaml".to_string()),
        ])
        .unwrap();
        let line = markup.find_property("LineNumber").unwrap();
        assert_eq!((line.get.unwrap())(&[info.clone()]).unwrap().unwrap().downcast_ref::<i32>(), Some(&2));

        let border: BoxedValue = Rc::new(Border::new());
        let set = markup.find_methods("SetXamlSourceInfo").find(|m| m.parameters.len() == 2).unwrap();
        (set.invoke)(&[Some(border.clone()), info]).unwrap();
        assert_eq!(XamlSourceInfo::get_xaml_source_info(&border).unwrap().line_position(), 3);

        let dictionary: BoxedValue = Rc::new(ResourceDictionary::new());
        let set = markup.find_methods("SetXamlSourceInfo").find(|m| m.parameters.len() == 3).unwrap();
        (set.invoke)(&[
            Some(dictionary.clone()),
            into_markup_value("Key".to_string()),
            into_markup_value(XamlSourceInfo::new(8, 8, None)),
        ])
        .unwrap();
        let get = markup.find_methods("GetXamlSourceInfo").find(|m| m.parameters.len() == 2).unwrap();
        let found = (get.invoke)(&[Some(dictionary), into_markup_value("Key".to_string())]).unwrap().unwrap();
        assert_eq!(found.downcast_ref::<XamlSourceInfo>().unwrap().line_number(), 8);
    }
}
