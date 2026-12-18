//! The list of the platform of the scroll physics page (#1841): an `android.widget.ListView` with the
//! items of the page, in a theme of the system that matches the catalog's (light or dark), so its
//! fling and its edge effect (the stretch from API 31, the glow before) can be compared with the
//! FerroUI list next to it.

use control_catalog::pages::INativeListControl;
use ferroui_android::interop::java::{
    call_int, call_object, call_static_object, call_void, new_object, new_string_array, JavaClass, JavaObject,
    JavaValue,
};
use ferroui_android::{AndroidViewControlHandle, FerroAndroidApplication};
use ferroui_controls::platform::IPlatformHandle;
use std::rc::Rc;

pub struct PlatformListAndroid;

/// The value of a resource of the system, `android.R.<kind>.<name>` (read by reflection: the
/// identifiers of the system are not fixed by its documentation).
fn system_resource(kind: &str, name: &str) -> Option<i32> {
    let class = call_static_object(
        &JavaClass::find("java/lang/Class"),
        "forName",
        "(Ljava/lang/String;)Ljava/lang/Class;",
        &[JavaValue::String(&format!("android.R${kind}"))],
    )?;
    let field =
        call_object(&class, "getField", "(Ljava/lang/String;)Ljava/lang/reflect/Field;", &[JavaValue::String(name)])?;
    Some(call_int(&field, "getInt", "(Ljava/lang/Object;)I", &[JavaValue::Object(None)]))
}

impl INativeListControl for PlatformListAndroid {
    fn create_list(
        &self,
        items: &[String],
        dark: bool,
        parent: Rc<dyn IPlatformHandle>,
        _create_default: &dyn Fn() -> Rc<dyn IPlatformHandle>,
    ) -> Rc<dyn IPlatformHandle> {
        let parent_context: JavaObject = parent
            .as_any()
            .downcast_ref::<AndroidViewControlHandle>()
            .and_then(AndroidViewControlHandle::view)
            .and_then(|view| call_object(&view, "getContext", "()Landroid/content/Context;", &[]))
            .map(|context| context.to_global())
            .unwrap_or_else(FerroAndroidApplication::context);

        // The text colours of the rows come from the theme of the context.
        let theme = if dark { "Theme_DeviceDefault_NoActionBar" } else { "Theme_DeviceDefault_Light_NoActionBar" };
        let context = match system_resource("style", theme) {
            Some(theme) => new_object(
                &JavaClass::find("android/view/ContextThemeWrapper"),
                "(Landroid/content/Context;I)V",
                &[JavaValue::Object(Some(&parent_context)), JavaValue::Int(theme)],
            )
            .to_global(),
            None => parent_context,
        };

        let list = new_object(
            &JavaClass::find("android/widget/ListView"),
            "(Landroid/content/Context;)V",
            &[JavaValue::Object(Some(&context))],
        )
        .to_global();
        let row_layout = system_resource("layout", "simple_list_item_1").unwrap_or(0);
        let values = new_string_array(items);
        let adapter = new_object(
            &JavaClass::find("android/widget/ArrayAdapter"),
            "(Landroid/content/Context;I[Ljava/lang/Object;)V",
            &[JavaValue::Object(Some(&context)), JavaValue::Int(row_layout), JavaValue::Object(Some(&values))],
        );
        call_void(&list, "setAdapter", "(Landroid/widget/ListAdapter;)V", &[JavaValue::Object(Some(&adapter))]);
        // Opaque, as the FerroUI list beside it is drawn on the page's background.
        let background = if dark { 0xff20_2020_u32 } else { 0xffff_ffff_u32 };
        call_void(&list, "setBackgroundColor", "(I)V", &[JavaValue::Int(background as i32)]);

        Rc::new(AndroidViewControlHandle::new(list))
    }
}
