//! The jump list of the application on Windows (#1276).
//!
//! Not from upstream. The items of `JumpList` become the custom destination list of the shell
//! (`ICustomDestinationList`), which the jump list of the taskbar button and the Start menu entry
//! show: each group is a category with its name, the tasks are the user tasks, and the list of
//! the system is the known category of frequent or recent files. An item is a shell link to the
//! executable of the process with the item's arguments (`IShellLinkW`), its display name the
//! title of the link and its description the tool tip; a separator is a link marked as a
//! separator, which the shell shows among the tasks only. Choosing an item starts the
//! application with the item's arguments on its command line.
//!
//! The shell gives the list of the items the user removed from the jump list when a list is
//! begun, and refuses a category that holds one of them again: the items with the arguments of
//! a removed item are left out of the categories (the tasks are not removable).
//!
//! The interfaces are called through their vtables, in the way of the task bar list
//! (`interop/task_bar_list.rs`): the slots are the methods of the interfaces in the order of the
//! shell's headers.

use ferroui_windowing_contracts::platform::jump_list::{JumpList, JumpListGroup, JumpListItem, JumpListItemKind};

/// The slots of the methods the service calls, after the three of `IUnknown`.
pub(crate) mod slots {
    /// `IUnknown::QueryInterface`.
    pub const QUERY_INTERFACE: usize = 0;
    /// `IUnknown::Release`.
    pub const RELEASE: usize = 2;
    /// `ICustomDestinationList`: SetAppID, BeginList, AppendCategory, AppendKnownCategory,
    /// AddUserTasks, CommitList, GetRemovedDestinations, DeleteList, AbortList.
    pub const BEGIN_LIST: usize = 4;
    pub const APPEND_CATEGORY: usize = 5;
    pub const APPEND_KNOWN_CATEGORY: usize = 6;
    pub const ADD_USER_TASKS: usize = 7;
    pub const COMMIT_LIST: usize = 8;
    pub const ABORT_LIST: usize = 11;
    /// `IObjectArray`: GetCount, GetAt.
    pub const GET_COUNT: usize = 3;
    pub const GET_AT: usize = 4;
    /// `IObjectCollection` (after the two of `IObjectArray`): AddObject.
    pub const ADD_OBJECT: usize = 5;
    /// `IShellLinkW`: GetPath, GetIDList, SetIDList, GetDescription, SetDescription,
    /// GetWorkingDirectory, SetWorkingDirectory, GetArguments, SetArguments, GetHotkey,
    /// SetHotkey, GetShowCmd, SetShowCmd, GetIconLocation, SetIconLocation, SetRelativePath,
    /// Resolve, SetPath.
    pub const SET_DESCRIPTION: usize = 7;
    pub const GET_ARGUMENTS: usize = 10;
    pub const SET_ARGUMENTS: usize = 11;
    pub const SET_ICON_LOCATION: usize = 17;
    pub const SET_PATH: usize = 20;
    /// `IPropertyStore`: GetCount, GetAt, GetValue, SetValue, Commit.
    pub const SET_VALUE: usize = 6;
    pub const COMMIT: usize = 7;
}

/// `KDC_FREQUENT` and `KDC_RECENT`: the known categories of `AppendKnownCategory`.
pub(crate) const KDC_FREQUENT: i32 = 1;
pub(crate) const KDC_RECENT: i32 = 2;

/// The groups of `list` as the shell is given them: the named groups without separators and
/// without the items whose arguments the user removed, and the tasks with their separators.
/// A group left without items is left out.
pub(crate) fn shell_groups<'a>(list: &'a JumpList, removed: &[String]) -> Vec<JumpListGroup<'a>> {
    list.groups()
        .into_iter()
        .map(|mut group| {
            if group.name.is_some() {
                group.items.retain(|item| {
                    item.kind() == JumpListItemKind::Arguments && !removed.iter().any(|r| r == item.arguments())
                });
            }
            group
        })
        .filter(|group| group.items.iter().any(|item: &&JumpListItem| item.kind() == JumpListItemKind::Arguments))
        .collect()
}

/// `text` as the string the shell reads: its UTF-16 code units with a terminator.
pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
pub use imp::Win32JumpList;

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::interop::unmanaged_methods::co_create_instance;
    use crate::win32_platform::Win32Platform;
    use ferroui_windowing_contracts::platform::jump_list::{IJumpListImpl, JumpListError, JumpListSystemGroupKind};
    use ferroui_microcom::Guid;
    use std::cell::OnceCell;
    use std::ffi::c_void;
    use std::ptr::NonNull;

    /// `CLSCTX_INPROC_SERVER`.
    const CLSCTX_INPROC_SERVER: u32 = 1;

    const CLSID_DESTINATION_LIST: Guid = Guid::from_u128(0x77F10CF0_3DB5_4966_B520_B7C54FD35ED6);
    const IID_CUSTOM_DESTINATION_LIST: Guid = Guid::from_u128(0x6332DEBF_87B5_4670_90C0_5E57B408A49E);
    const CLSID_ENUMERABLE_OBJECT_COLLECTION: Guid = Guid::from_u128(0x2D3468C1_36A7_43B6_AC24_D3F02FD9607A);
    const IID_OBJECT_COLLECTION: Guid = Guid::from_u128(0x5632B1A4_E38A_400A_928A_D4CD63230295);
    const IID_OBJECT_ARRAY: Guid = Guid::from_u128(0x92CA9DCD_5622_4BBA_A805_5E9F541BD8C9);
    const CLSID_SHELL_LINK: Guid = Guid::from_u128(0x00021401_0000_0000_C000_000000000046);
    const IID_SHELL_LINK_W: Guid = Guid::from_u128(0x000214F9_0000_0000_C000_000000000046);
    const IID_PROPERTY_STORE: Guid = Guid::from_u128(0x886D8EEB_8CF2_4446_8D02_CDBA1DBDCF99);

    /// `PROPERTYKEY`.
    #[repr(C)]
    struct PropertyKey {
        fmtid: Guid,
        pid: u32,
    }

    /// `PKEY_Title`: the name a link shows in the jump list.
    const PKEY_TITLE: PropertyKey =
        PropertyKey { fmtid: Guid::from_u128(0xF29F85E0_4FF9_1068_AB91_08002B27B3D9), pid: 2 };
    /// `PKEY_AppUserModel_IsDestListSeparator`: a link that is a separator.
    const PKEY_IS_DEST_LIST_SEPARATOR: PropertyKey =
        PropertyKey { fmtid: Guid::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 6 };

    /// `PROPVARIANT`: the type, three reserved words and the value (16 bytes on 64-bit systems,
    /// 8 on 32-bit ones).
    #[repr(C)]
    struct PropVariant {
        vt: u16,
        reserved: [u16; 3],
        value: [usize; 2],
    }

    /// `VT_LPWSTR` and `VT_BOOL`.
    const VT_LPWSTR: u16 = 31;
    const VT_BOOL: u16 = 11;
    /// `VARIANT_TRUE` in the low word of the value.
    const VARIANT_TRUE: usize = 0xFFFF;

    /// An interface pointer the value holds one reference of, released when it is dropped.
    struct Com(NonNull<c_void>);

    impl Com {
        fn new(pointer: *mut c_void) -> Option<Self> {
            NonNull::new(pointer).map(Self)
        }

        fn create(clsid: &Guid, iid: &Guid) -> Result<Self, i32> {
            let pointer = co_create_instance(clsid, CLSCTX_INPROC_SERVER, iid)?;
            Self::new(pointer).ok_or(-1)
        }

        fn raw(&self) -> *mut c_void {
            self.0.as_ptr()
        }

        /// The method in `slot` of the interface.
        ///
        /// # Safety
        /// `F` is the type of the method in that slot of the interface the pointer is of.
        unsafe fn method<F: Copy>(&self, slot: usize) -> F {
            // SAFETY: the pointer is a live interface pointer: it points at the pointer to its
            // vtable, whose slot holds a function of type `F` (the contract).
            unsafe {
                let vtable = *(self.raw() as *const *const *const c_void);
                std::mem::transmute_copy(&*vtable.add(slot))
            }
        }

        fn query(&self, iid: &Guid) -> Option<Self> {
            type QueryInterface = unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32;
            let mut result = std::ptr::null_mut();
            // SAFETY: `QueryInterface` of `IUnknown`, with an identifier and a pointer of this
            // frame.
            let code = unsafe { self.method::<QueryInterface>(slots::QUERY_INTERFACE)(self.raw(), iid, &mut result) };
            if code < 0 {
                return None;
            }
            Self::new(result)
        }

        /// Calls a method that takes a string.
        ///
        /// # Safety
        /// The method in `slot` takes the interface pointer and a string with a terminator.
        unsafe fn call_with_string(&self, slot: usize, text: &str) -> i32 {
            type WithString = unsafe extern "system" fn(*mut c_void, *const u16) -> i32;
            let text = wide(text);
            // SAFETY: the contract; the string lives until the call returns.
            unsafe { self.method::<WithString>(slot)(self.raw(), text.as_ptr()) }
        }

        /// Calls a method that takes nothing.
        ///
        /// # Safety
        /// The method in `slot` takes the interface pointer alone.
        unsafe fn call(&self, slot: usize) -> i32 {
            type Plain = unsafe extern "system" fn(*mut c_void) -> i32;
            // SAFETY: the contract.
            unsafe { self.method::<Plain>(slot)(self.raw()) }
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            type Release = unsafe extern "system" fn(*mut c_void) -> u32;
            // SAFETY: `Release` of `IUnknown`, with the pointer whose reference this value holds
            // and does not use again.
            unsafe { self.method::<Release>(slots::RELEASE)(self.raw()) };
        }
    }

    fn check(code: i32, what: &str) -> Result<(), JumpListError> {
        if code < 0 {
            Err(JumpListError::Failed(format!("{what}: {code:#010x}")))
        } else {
            Ok(())
        }
    }

    /// Sets a property of a link and commits it.
    fn set_property(link: &Com, key: &PropertyKey, value: &PropVariant) -> Result<(), JumpListError> {
        type SetValue = unsafe extern "system" fn(*mut c_void, *const PropertyKey, *const PropVariant) -> i32;
        let store = link.query(&IID_PROPERTY_STORE).ok_or(JumpListError::Failed("IPropertyStore".into()))?;
        // SAFETY: `SetValue` and `Commit` of `IPropertyStore`, with a key and a value of this
        // frame; the store copies the value.
        unsafe {
            check(store.method::<SetValue>(slots::SET_VALUE)(store.raw(), key, value), "SetValue")?;
            check(store.call(slots::COMMIT), "Commit")
        }
    }

    /// The shell link of `item`: the executable with the item's arguments, or a separator.
    fn shell_link(item: &JumpListItem, executable: &str) -> Result<Com, JumpListError> {
        type SetIconLocation = unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32;
        let link = Com::create(&CLSID_SHELL_LINK, &IID_SHELL_LINK_W)
            .map_err(|code| JumpListError::Failed(format!("ShellLink: {code:#010x}")))?;
        if item.kind() == JumpListItemKind::Separator {
            let value = PropVariant { vt: VT_BOOL, reserved: [0; 3], value: [VARIANT_TRUE, 0] };
            set_property(&link, &PKEY_IS_DEST_LIST_SEPARATOR, &value)?;
            return Ok(link);
        }
        // SAFETY: the methods of `IShellLinkW` in their slots, each with the pointer and a
        // string with a terminator (and the index of the icon).
        unsafe {
            check(link.call_with_string(slots::SET_PATH, executable), "SetPath")?;
            check(link.call_with_string(slots::SET_ARGUMENTS, item.arguments()), "SetArguments")?;
            if !item.description().is_empty() {
                check(link.call_with_string(slots::SET_DESCRIPTION, item.description()), "SetDescription")?;
            }
            let icon = wide(executable);
            check(
                link.method::<SetIconLocation>(slots::SET_ICON_LOCATION)(link.raw(), icon.as_ptr(), 0),
                "SetIconLocation",
            )?;
        }
        let title = wide(item.display_name());
        let value = PropVariant { vt: VT_LPWSTR, reserved: [0; 3], value: [title.as_ptr() as usize, 0] };
        set_property(&link, &PKEY_TITLE, &value)?;
        Ok(link)
    }

    /// An object array of the links of `items`.
    fn object_array(items: &[&JumpListItem], executable: &str) -> Result<Com, JumpListError> {
        type AddObject = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
        let collection = Com::create(&CLSID_ENUMERABLE_OBJECT_COLLECTION, &IID_OBJECT_COLLECTION)
            .map_err(|code| JumpListError::Failed(format!("EnumerableObjectCollection: {code:#010x}")))?;
        for item in items {
            let link = shell_link(item, executable)?;
            // SAFETY: `AddObject` of `IObjectCollection`, with a live interface pointer, which
            // the collection takes a reference of.
            check(unsafe { collection.method::<AddObject>(slots::ADD_OBJECT)(collection.raw(), link.raw()) }, "AddObject")?;
        }
        collection.query(&IID_OBJECT_ARRAY).ok_or(JumpListError::Failed("IObjectArray".into()))
    }

    /// The arguments of the links in the array of removed destinations.
    fn removed_arguments(removed: &Com) -> Vec<String> {
        type GetCount = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
        type GetAt = unsafe extern "system" fn(*mut c_void, u32, *const Guid, *mut *mut c_void) -> i32;
        type GetArguments = unsafe extern "system" fn(*mut c_void, *mut u16, i32) -> i32;
        let mut count = 0u32;
        // SAFETY: `GetCount` of `IObjectArray`, with a number of this frame.
        if unsafe { removed.method::<GetCount>(slots::GET_COUNT)(removed.raw(), &mut count) } < 0 {
            return Vec::new();
        }
        let mut arguments = Vec::new();
        for index in 0..count {
            let mut pointer = std::ptr::null_mut();
            // SAFETY: `GetAt` of `IObjectArray`, with an identifier and a pointer of this frame.
            let code = unsafe { removed.method::<GetAt>(slots::GET_AT)(removed.raw(), index, &IID_SHELL_LINK_W, &mut pointer) };
            let Some(link) = (code >= 0).then(|| Com::new(pointer)).flatten() else { continue };
            // `INFOTIPSIZE`: the arguments of a link are shorter.
            let mut buffer = vec![0u16; 1024];
            // SAFETY: `GetArguments` of `IShellLinkW`, with a buffer of this frame and its
            // length.
            if unsafe { link.method::<GetArguments>(slots::GET_ARGUMENTS)(link.raw(), buffer.as_mut_ptr(), buffer.len() as i32) } >= 0 {
                let length = buffer.iter().position(|unit| *unit == 0).unwrap_or(buffer.len());
                arguments.push(String::from_utf16_lossy(&buffer[..length]));
            }
        }
        arguments
    }

    /// The jump list service of Windows: the custom destination list of the shell. Registered by
    /// `use_platform_jump_list()` of the desktop platform.
    #[derive(Default)]
    pub struct Win32JumpList {
        supported: OnceCell<bool>,
    }

    impl Win32JumpList {
        /// The service of the application's jump list.
        pub fn new() -> Self {
            Self::default()
        }

        /// Registers the jump list of the shell as the jump list service of the application.
        pub fn register() {
            ferroui_windowing_contracts::platform::jump_list::register_jump_list_impl(std::rc::Rc::new(Self::new()));
        }

        fn write(list: &JumpList, destinations: &Com) -> Result<(), JumpListError> {
            type BeginList = unsafe extern "system" fn(*mut c_void, *mut u32, *const Guid, *mut *mut c_void) -> i32;
            type AppendCategory = unsafe extern "system" fn(*mut c_void, *const u16, *mut c_void) -> i32;
            type AppendKnownCategory = unsafe extern "system" fn(*mut c_void, i32) -> i32;
            type AddUserTasks = unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32;
            let executable = std::env::current_exe()
                .map_err(|error| JumpListError::Failed(error.to_string()))?
                .to_string_lossy()
                .into_owned();
            let mut slots_shown = 0u32;
            let mut removed = std::ptr::null_mut();
            // SAFETY: `BeginList` of `ICustomDestinationList`, with a number, an identifier and a
            // pointer of this frame.
            check(
                unsafe {
                    destinations.method::<BeginList>(slots::BEGIN_LIST)(
                        destinations.raw(),
                        &mut slots_shown,
                        &IID_OBJECT_ARRAY,
                        &mut removed,
                    )
                },
                "BeginList",
            )?;
            let removed = Com::new(removed).map(|removed| removed_arguments(&removed)).unwrap_or_default();
            for group in shell_groups(list, &removed) {
                let array = object_array(&group.items, &executable)?;
                match group.name {
                    Some(name) => {
                        let name = wide(name);
                        // SAFETY: `AppendCategory`, with a string of this frame and a live array.
                        check(
                            unsafe {
                                destinations.method::<AppendCategory>(slots::APPEND_CATEGORY)(
                                    destinations.raw(),
                                    name.as_ptr(),
                                    array.raw(),
                                )
                            },
                            "AppendCategory",
                        )?;
                    }
                    None => {
                        // SAFETY: `AddUserTasks`, with a live array.
                        check(
                            unsafe { destinations.method::<AddUserTasks>(slots::ADD_USER_TASKS)(destinations.raw(), array.raw()) },
                            "AddUserTasks",
                        )?;
                    }
                }
            }
            let known = match list.system_group_kind() {
                JumpListSystemGroupKind::None => None,
                JumpListSystemGroupKind::Frequent => Some(KDC_FREQUENT),
                JumpListSystemGroupKind::Recent => Some(KDC_RECENT),
            };
            if let Some(known) = known {
                // SAFETY: `AppendKnownCategory`, with a number. The shell refuses it for an
                // application without a registered file type, which leaves the rest of the list.
                let _ = unsafe {
                    destinations.method::<AppendKnownCategory>(slots::APPEND_KNOWN_CATEGORY)(destinations.raw(), known)
                };
            }
            // SAFETY: `CommitList`, with the pointer alone.
            check(unsafe { destinations.call(slots::COMMIT_LIST) }, "CommitList")
        }
    }

    impl IJumpListImpl for Win32JumpList {
        fn is_supported(&self) -> bool {
            *self.supported.get_or_init(|| {
                let version = Win32Platform::windows_version();
                (version.major, version.minor) >= (6, 1)
                    && Com::create(&CLSID_DESTINATION_LIST, &IID_CUSTOM_DESTINATION_LIST).is_ok()
            })
        }

        fn save(&self, list: &JumpList) -> Result<(), JumpListError> {
            let destinations = Com::create(&CLSID_DESTINATION_LIST, &IID_CUSTOM_DESTINATION_LIST)
                .map_err(|code| JumpListError::Failed(format!("DestinationList: {code:#010x}")))?;
            let result = Self::write(list, &destinations);
            if result.is_err() {
                // SAFETY: `AbortList`, with the pointer alone: the list that was begun is dropped.
                let _ = unsafe { destinations.call(slots::ABORT_LIST) };
            }
            result
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use ferroui_windowing_contracts::platform::jump_list::JumpListItem;

        /// Against the system: the shell takes a list of tasks, a group and a separator for the
        /// test executable, and an empty one that clears it again.
        #[test]
        fn the_shell_takes_a_jump_list_and_an_empty_one() {
            let result = crate::interop::unmanaged_methods::ole_initialize();
            assert!(result == 0 || result == 1, "OleInitialize: {result:#010x}");
            let service = Win32JumpList::new();
            if !service.is_supported() {
                // Session 0 (services and the tools of a virtual machine host) has no shell.
                println!("no destination list here");
                return;
            }
            let mut list = JumpList::default();
            list.items_mut().push(JumpListItem::create_with_arguments("/compose", "New Message").with_description("Compose"));
            list.items_mut().push(JumpListItem::create_separator());
            list.items_mut().push(JumpListItem::create_with_arguments("/search", "Search"));
            list.items_mut().push(JumpListItem::create_with_arguments("/alpha", "Project Alpha").with_group_name("Projects"));
            assert_eq!(service.save(&list), Ok(()));
            assert_eq!(service.save(&JumpList::default()), Ok(()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(groups: &[JumpListGroup<'_>]) -> Vec<(Option<String>, Vec<String>)> {
        groups
            .iter()
            .map(|group| {
                let items = group
                    .items
                    .iter()
                    .map(|item| match item.kind() {
                        JumpListItemKind::Separator => "-".to_string(),
                        JumpListItemKind::Arguments => item.display_name().to_string(),
                    })
                    .collect();
                (group.name.map(str::to_string), items)
            })
            .collect()
    }

    #[test]
    fn removed_items_and_separators_are_left_out_of_the_categories() {
        let mut list = JumpList::default();
        list.items_mut().push(JumpListItem::create_with_arguments("/compose", "New Message"));
        list.items_mut().push(JumpListItem::create_separator());
        list.items_mut().push(JumpListItem::create_with_arguments("/search", "Search"));
        list.items_mut().push(JumpListItem::create_with_arguments("/alpha", "Alpha").with_group_name("Projects"));
        list.items_mut().push(JumpListItem::create_separator().with_group_name("Projects"));
        list.items_mut().push(JumpListItem::create_with_arguments("/beta", "Beta").with_group_name("Projects"));
        list.items_mut().push(JumpListItem::create_with_arguments("/old", "Old").with_group_name("Archive"));
        let groups = shell_groups(&list, &["/beta".to_string(), "/old".to_string(), "/search".to_string()]);
        assert_eq!(
            names(&groups),
            [
                (Some("Projects".to_string()), vec!["Alpha".to_string()]),
                (None, vec!["New Message".to_string(), "-".to_string(), "Search".to_string()]),
            ]
        );
        // Separators alone are no list of tasks.
        let mut separators = JumpList::default();
        separators.items_mut().push(JumpListItem::create_separator());
        assert!(shell_groups(&separators, &[]).is_empty());
    }

    #[test]
    fn a_string_ends_with_a_terminator() {
        assert_eq!(wide("/a"), [u16::from(b'/'), u16::from(b'a'), 0]);
    }

    #[test]
    fn the_slots_are_those_of_the_headers() {
        // ICustomDestinationList: SetAppID is the first method after IUnknown.
        assert_eq!((slots::BEGIN_LIST, slots::COMMIT_LIST, slots::ABORT_LIST), (4, 8, 11));
        // IShellLinkW: SetPath is the eighteenth method.
        assert_eq!(slots::SET_PATH, 3 + 17);
        assert_eq!((slots::SET_VALUE, slots::COMMIT), (6, 7));
    }
}
