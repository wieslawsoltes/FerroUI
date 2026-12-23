//! Attached-property loaders for existing [`Image`] (`VirtualImageLoader`) and
//! [`ImageBrush`] (`VirtualImageBrushLoader`) controls.

use crate::decode_size::DecodeSizeCalculator;
use crate::handle::{RequestGenerationGate, RequestToken};
use crate::pipeline::{ImageLoaderRef, VirtualImagePipeline};
use crate::types::{ImageFetchRequest, ImageLoadPriority};
use ferroui_base::media::{IImage, IImageBrushSource, ImageBrush};
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_base::{
    ferro_properties, ferro_property, ferro_static_type, AttachedProperty, FerroProperty, WeakRef,
};
use ferroui_controls::{Image, TopLevel};
use rustc_hash::FxHashMap;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// Default debounce delay for [`VirtualImageLoader`] attached properties (`25 ms`).
pub const DEFAULT_ATTACHED_DEBOUNCE_MS: i32 = 25;

// =========================================================================
// VirtualImageLoader (attached to Image)
// =========================================================================

/// Attached-property integration for existing [`Image`] controls with lifecycle handle release,
/// debounce, and automatic DPI-aware downsampling.
pub struct VirtualImageLoader;

ferro_static_type!(VirtualImageLoader);

struct BitmapImageBrushSource(Rc<dyn IImage>);

impl IImageBrushSource for BitmapImageBrushSource {
    fn bitmap(&self) -> Option<&ferroui_base::utilities::RefCounted<ferroui_base::platform::SharedBitmapImpl>> {
        let bmp = self.0.as_bitmap()?;
        let platform = bmp.platform_impl();
        if platform.is_alive() {
            Some(platform)
        } else {
            None
        }
    }
}

fn image_to_brush_source(img: Rc<dyn IImage>) -> Option<Rc<dyn IImageBrushSource>> {
    let bmp = img.as_bitmap()?;
    if !bmp.platform_impl().is_alive() {
        return None;
    }
    Some(Rc::new(BitmapImageBrushSource(img)))
}

struct AttachedImageState {
    owner: WeakRef<Image>,
    gate: RequestGenerationGate,
    _attached_sub: Option<Subscription>,
    _detached_sub: Option<Subscription>,
}

ferroui_base::ferro_thread_local! {
    static IMAGE_STATES: RefCell<FxHashMap<usize, Rc<RefCell<AttachedImageState>>>> =
        RefCell::new(FxHashMap::default());
    static IMAGE_HANDLERS_REGISTERED: Cell<bool> = const { Cell::new(false) };
    static BRUSH_HANDLERS_REGISTERED: Cell<bool> = const { Cell::new(false) };
}

fn image_key(image: &Image) -> usize {
    image as *const Image as usize
}

fn prune_dead_image_states(map: &mut FxHashMap<usize, Rc<RefCell<AttachedImageState>>>) -> Vec<Rc<RefCell<AttachedImageState>>> {
    let mut dead = Vec::new();
    map.retain(|_, st| {
        let alive = st.borrow().owner.upgrade().is_some();
        if !alive {
            dead.push(st.clone());
        }
        alive
    });
    dead
}

fn dispose_dead_image_states(dead: Vec<Rc<RefCell<AttachedImageState>>>) {
    for st in dead {
        st.borrow().gate.dispose();
    }
}

fn prune_dead_brush_states(map: &mut FxHashMap<usize, Rc<RefCell<BrushState>>>) -> Vec<Rc<RefCell<BrushState>>> {
    let mut dead = Vec::new();
    map.retain(|_, st| {
        let alive = st.borrow().owner.upgrade().is_some();
        if !alive {
            dead.push(st.clone());
        }
        alive
    });
    dead
}

fn dispose_dead_brush_states(dead: Vec<Rc<RefCell<BrushState>>>) {
    for st in dead {
        st.borrow().gate.dispose();
    }
}

/// Reclaims attached-loader entries whose owning `Image` or `ImageBrush` has been dropped,
/// cancelling any pending requests and releasing pinned [`crate::ImageHandle`] leases.
pub(crate) fn sweep_dead_attached_states() {
    let mut dead_images = Vec::new();
    let _ = IMAGE_STATES.try_with(|table| {
        if let Ok(mut map) = table.try_borrow_mut() {
            dead_images = prune_dead_image_states(&mut map);
        }
    });
    dispose_dead_image_states(dead_images);

    let mut dead_brushes = Vec::new();
    let _ = BRUSH_STATES.try_with(|table| {
        if let Ok(mut map) = table.try_borrow_mut() {
            dead_brushes = prune_dead_brush_states(&mut map);
        }
    });
    dispose_dead_brush_states(dead_brushes);
}

fn get_or_init_image_state(image: &Image) -> Rc<RefCell<AttachedImageState>> {
    let key = image_key(image);
    let mut dead = Vec::new();
    let entry = IMAGE_STATES.with(|table| {
        let mut map = table.borrow_mut();
        if let Some(existing) = map.get(&key) {
            if existing.borrow().owner.upgrade().is_some() {
                return existing.clone();
            }
        }
        dead = prune_dead_image_states(&mut map);
        let weak_attach: WeakRef<Image> = image.to_ref().downgrade();
        let attached_sub = image.attached_to_visual_tree(move |_| {
            if let Some(img) = weak_attach.upgrade() {
                let state = get_or_init_image_state(&img);
                VirtualImageLoader::schedule_load(&img, state);
            }
        });
        let weak_detach: WeakRef<Image> = image.to_ref().downgrade();
        let detached_sub = image.detached_from_visual_tree(move |_| {
            if let Some(img) = weak_detach.upgrade() {
                VirtualImageLoader::release(&img);
            }
        });
        let entry = Rc::new(RefCell::new(AttachedImageState {
            owner: image.to_ref().downgrade(),
            gate: RequestGenerationGate::new(),
            _attached_sub: Some(attached_sub),
            _detached_sub: Some(detached_sub),
        }));
        map.insert(key, entry.clone());
        entry
    });
    dispose_dead_image_states(dead);
    entry
}

ferro_properties! { impl VirtualImageLoader, also [
    VirtualImageLoader::source_property,
    VirtualImageLoader::is_loading_property,
    VirtualImageLoader::decode_width_property,
    VirtualImageLoader::decode_height_property,
    VirtualImageLoader::debounce_delay_ms_property,
    VirtualImageLoader::auto_decode_size_property,
    VirtualImageLoader::placeholder_image_property,
    VirtualImageLoader::fallback_image_property,
    VirtualImageLoader::pipeline_property,
] {} }

impl VirtualImageLoader {
    pub(crate) fn ensure_handlers_registered() {
        let already = IMAGE_HANDLERS_REGISTERED.with(|flag| flag.replace(true));
        if already {
            return;
        }
        Self::source_property()
            .changed()
            .add_class_handler::<Image>(|img, _| Self::on_config_changed(img))
            .detach();
        Self::decode_width_property()
            .changed()
            .add_class_handler::<Image>(|img, _| Self::on_config_changed(img))
            .detach();
        Self::decode_height_property()
            .changed()
            .add_class_handler::<Image>(|img, _| Self::on_config_changed(img))
            .detach();
        Self::auto_decode_size_property()
            .changed()
            .add_class_handler::<Image>(|img, _| Self::on_config_changed(img))
            .detach();
        Self::pipeline_property()
            .changed()
            .add_class_handler::<Image>(|img, _| Self::on_config_changed(img))
            .detach();
    }

    ferro_property!(for VirtualImageLoader;
        /// Defines the `VirtualImageLoader.Source` attached property.
        pub fn source_property() -> AttachedProperty<Option<String>> {
            FerroProperty::register_attached::<VirtualImageLoader, Image, _>("Source", None)
        }
    );

    ferro_property!(for VirtualImageLoader;
        /// Defines the `VirtualImageLoader.IsLoading` attached property.
        pub fn is_loading_property() -> AttachedProperty<bool> {
            FerroProperty::register_attached::<VirtualImageLoader, Image, _>("IsLoading", false)
        }
    );

    ferro_property!(for VirtualImageLoader;
        /// Defines the `VirtualImageLoader.DecodeWidth` attached property.
        pub fn decode_width_property() -> AttachedProperty<Option<i32>> {
            FerroProperty::register_attached::<VirtualImageLoader, Image, _>("DecodeWidth", None)
        }
    );

    ferro_property!(for VirtualImageLoader;
        /// Defines the `VirtualImageLoader.DecodeHeight` attached property.
        pub fn decode_height_property() -> AttachedProperty<Option<i32>> {
            FerroProperty::register_attached::<VirtualImageLoader, Image, _>("DecodeHeight", None)
        }
    );

    ferro_property!(for VirtualImageLoader;
        /// Defines the `VirtualImageLoader.DebounceDelayMs` attached property.
        pub fn debounce_delay_ms_property() -> AttachedProperty<i32> {
            FerroProperty::register_attached::<VirtualImageLoader, Image, _>(
                "DebounceDelayMs",
                DEFAULT_ATTACHED_DEBOUNCE_MS,
            )
        }
    );

    ferro_property!(for VirtualImageLoader;
        /// Defines the `VirtualImageLoader.AutoDecodeSize` attached property.
        pub fn auto_decode_size_property() -> AttachedProperty<bool> {
            FerroProperty::register_attached::<VirtualImageLoader, Image, _>("AutoDecodeSize", true)
        }
    );

    ferro_property!(for VirtualImageLoader;
        /// Defines the `VirtualImageLoader.PlaceholderImage` attached property.
        pub fn placeholder_image_property() -> AttachedProperty<Option<Rc<dyn IImage>>> {
            FerroProperty::register_attached::<VirtualImageLoader, Image, _>("PlaceholderImage", None)
        }
    );

    ferro_property!(for VirtualImageLoader;
        /// Defines the `VirtualImageLoader.FallbackImage` attached property.
        pub fn fallback_image_property() -> AttachedProperty<Option<Rc<dyn IImage>>> {
            FerroProperty::register_attached::<VirtualImageLoader, Image, _>("FallbackImage", None)
        }
    );

    ferro_property!(for VirtualImageLoader;
        /// Defines the `VirtualImageLoader.Pipeline` attached property.
        pub fn pipeline_property() -> AttachedProperty<Option<ImageLoaderRef>> {
            FerroProperty::register_attached::<VirtualImageLoader, Image, _>("Pipeline", None)
        }
    );

    pub fn get_source(image: &Image) -> Option<String> {
        image.get_value(Self::source_property())
    }
    pub fn set_source(image: &Image, value: Option<String>) {
        Self::ensure_handlers_registered();
        image.set_value(Self::source_property(), value);
    }

    pub fn get_is_loading(image: &Image) -> bool {
        image.get_value(Self::is_loading_property())
    }
    fn set_is_loading(image: &Image, value: bool) {
        image.set_value(Self::is_loading_property(), value);
    }

    pub fn get_decode_width(image: &Image) -> Option<i32> {
        image.get_value(Self::decode_width_property())
    }
    pub fn set_decode_width(image: &Image, value: Option<i32>) {
        Self::ensure_handlers_registered();
        image.set_value(Self::decode_width_property(), value);
    }

    pub fn get_decode_height(image: &Image) -> Option<i32> {
        image.get_value(Self::decode_height_property())
    }
    pub fn set_decode_height(image: &Image, value: Option<i32>) {
        Self::ensure_handlers_registered();
        image.set_value(Self::decode_height_property(), value);
    }

    pub fn get_debounce_delay_ms(image: &Image) -> i32 {
        image.get_value(Self::debounce_delay_ms_property())
    }
    pub fn set_debounce_delay_ms(image: &Image, value: i32) {
        Self::ensure_handlers_registered();
        image.set_value(Self::debounce_delay_ms_property(), value);
    }

    pub fn get_auto_decode_size(image: &Image) -> bool {
        image.get_value(Self::auto_decode_size_property())
    }
    pub fn set_auto_decode_size(image: &Image, value: bool) {
        Self::ensure_handlers_registered();
        image.set_value(Self::auto_decode_size_property(), value);
    }

    pub fn get_placeholder_image(image: &Image) -> Option<Rc<dyn IImage>> {
        image.get_value(Self::placeholder_image_property())
    }
    pub fn set_placeholder_image(image: &Image, value: Option<Rc<dyn IImage>>) {
        image.set_value(Self::placeholder_image_property(), value);
    }

    pub fn get_fallback_image(image: &Image) -> Option<Rc<dyn IImage>> {
        image.get_value(Self::fallback_image_property())
    }
    pub fn set_fallback_image(image: &Image, value: Option<Rc<dyn IImage>>) {
        image.set_value(Self::fallback_image_property(), value);
    }

    pub fn get_pipeline(image: &Image) -> Option<ImageLoaderRef> {
        image.get_value(Self::pipeline_property())
    }
    pub fn set_pipeline(image: &Image, value: Option<ImageLoaderRef>) {
        Self::ensure_handlers_registered();
        image.set_value(Self::pipeline_property(), value);
    }

    /// Explicitly cancels any in-flight load and releases the active handle held for `image`.
    pub fn release(image: &Image) {
        image.set_source(None);
        let key = image_key(image);
        IMAGE_STATES.with(|table| {
            if let Some(st) = table.borrow().get(&key) {
                st.borrow().gate.cancel_and_release();
            }
        });
        Self::set_is_loading(image, false);
    }

    fn on_config_changed(image: &Image) {
        let state = get_or_init_image_state(image);
        if !image.is_attached_to_visual_tree() {
            image.set_source(None);
            state.borrow().gate.cancel_and_release();
            Self::set_is_loading(image, false);
            return;
        }
        Self::schedule_load(image, state);
    }

    fn schedule_load(image: &Image, state: Rc<RefCell<AttachedImageState>>) {
        let source = Self::get_source(image).filter(|s| !s.trim().is_empty());
        let Some(source) = source else {
            image.set_source(Self::get_fallback_image(image));
            state.borrow().gate.cancel_and_release();
            Self::set_is_loading(image, false);
            return;
        };

        image.set_source(Self::get_placeholder_image(image));
        let Some(token) = state.borrow().gate.begin_new() else {
            return;
        };
        Self::set_is_loading(image, true);

        let delay_ms = Self::get_debounce_delay_ms(image).max(0) as u64;
        if delay_ms > 0 {
            let weak: WeakRef<Image> = image.to_ref().downgrade();
            let state_clone = state.clone();
            let token_clone = token.clone();
            let sub = DispatcherTimer::run_once(
                move || {
                    if let Some(img) = weak.upgrade() {
                        Self::start_load(&img, state_clone.clone(), source.clone(), token_clone.clone());
                    }
                },
                Duration::from_millis(delay_ms),
                DispatcherPriority::NORMAL,
            );
            state.borrow().gate.set_debounce(&token, sub);
        } else {
            Self::start_load(image, state, source, token);
        }
    }

    fn start_load(
        image: &Image,
        state: Rc<RefCell<AttachedImageState>>,
        source: String,
        token: RequestToken,
    ) {
        if !state.borrow().gate.is_current(&token) {
            return;
        }
        let scaling = TopLevel::get_top_level(Some(image))
            .map(|tl| tl.render_scaling())
            .unwrap_or(1.0);
        let (decode_w, decode_h) = DecodeSizeCalculator::compute(
            image.bounds().size(),
            scaling,
            Self::get_decode_width(image),
            Self::get_decode_height(image),
            Self::get_auto_decode_size(image),
            crate::decode_size::DEFAULT_DECODE_SIZE_STEP,
        );
        let service = Self::get_pipeline(image)
            .map(|r| r.service().clone())
            .unwrap_or_else(VirtualImagePipeline::default_pipeline);
        let request = ImageFetchRequest::new(source)
            .with_decode_size(decode_w, decode_h)
            .with_priority(ImageLoadPriority::High);

        let weak: WeakRef<Image> = image.to_ref().downgrade();
        let state_for_task = state.clone();
        let token_for_task = token.clone();
        let ct = token.cancellation_token().clone();
        let task = Dispatcher::ui_thread().spawn_local(async move {
            let outcome = service.load(request, ct).await;
            let Some(img) = weak.upgrade() else {
                drop(outcome);
                return;
            };
            match outcome {
                Ok(handle) => {
                    let loaded_img = handle.as_ref().and_then(|h| h.image());
                    if !state_for_task.borrow().gate.try_commit_handle(&token_for_task, handle) {
                        return;
                    }
                    img.set_source(loaded_img.or_else(|| Self::get_fallback_image(&img)));
                    if state_for_task.borrow().gate.try_complete(&token_for_task) {
                        Self::set_is_loading(&img, false);
                    }
                }
                Err(err) if err.is_canceled() => {
                    if state_for_task.borrow().gate.try_complete(&token_for_task) {
                        Self::set_is_loading(&img, false);
                    }
                }
                Err(_) => {
                    if state_for_task.borrow().gate.try_commit_handle(&token_for_task, None) {
                        img.set_source(Self::get_fallback_image(&img));
                        if state_for_task.borrow().gate.try_complete(&token_for_task) {
                            Self::set_is_loading(&img, false);
                        }
                    }
                }
            }
        });
        state.borrow().gate.set_abort_handle(&token, task.abort_handle());
    }
}

// =========================================================================
// VirtualImageBrushLoader (attached to ImageBrush)
// =========================================================================

/// Attached-property integration for [`ImageBrush`] with fallback support and explicit or
/// automatic handle release.
pub struct VirtualImageBrushLoader;

ferro_static_type!(VirtualImageBrushLoader);

struct BrushState {
    owner: WeakRef<ImageBrush>,
    gate: RequestGenerationGate,
}

ferroui_base::ferro_thread_local! {
    static BRUSH_STATES: RefCell<FxHashMap<usize, Rc<RefCell<BrushState>>>> =
        RefCell::new(FxHashMap::default());
}

fn brush_key(brush: &ImageBrush) -> usize {
    brush as *const ImageBrush as usize
}

fn get_or_init_brush_state(brush: &ImageBrush) -> Rc<RefCell<BrushState>> {
    let key = brush_key(brush);
    let mut dead = Vec::new();
    let entry = BRUSH_STATES.with(|table| {
        let mut map = table.borrow_mut();
        if let Some(existing) = map.get(&key) {
            if existing.borrow().owner.upgrade().is_some() {
                return existing.clone();
            }
        }
        dead = prune_dead_brush_states(&mut map);
        let entry = Rc::new(RefCell::new(BrushState {
            owner: brush.to_ref().downgrade(),
            gate: RequestGenerationGate::new(),
        }));
        map.insert(key, entry.clone());
        entry
    });
    dispose_dead_brush_states(dead);
    entry
}

ferro_properties! { impl VirtualImageBrushLoader, also [
    VirtualImageBrushLoader::source_property,
    VirtualImageBrushLoader::is_loading_property,
    VirtualImageBrushLoader::fallback_image_property,
    VirtualImageBrushLoader::decode_width_property,
    VirtualImageBrushLoader::decode_height_property,
    VirtualImageBrushLoader::pipeline_property,
] {} }

impl VirtualImageBrushLoader {
    pub(crate) fn ensure_handlers_registered() {
        let already = BRUSH_HANDLERS_REGISTERED.with(|flag| flag.replace(true));
        if already {
            return;
        }
        Self::source_property()
            .changed()
            .add_class_handler::<ImageBrush>(|brush, _| Self::on_config_changed(brush))
            .detach();
        Self::fallback_image_property()
            .changed()
            .add_class_handler::<ImageBrush>(|brush, _| Self::on_fallback_changed(brush))
            .detach();
        Self::decode_width_property()
            .changed()
            .add_class_handler::<ImageBrush>(|brush, _| Self::on_config_changed(brush))
            .detach();
        Self::decode_height_property()
            .changed()
            .add_class_handler::<ImageBrush>(|brush, _| Self::on_config_changed(brush))
            .detach();
        Self::pipeline_property()
            .changed()
            .add_class_handler::<ImageBrush>(|brush, _| Self::on_config_changed(brush))
            .detach();
    }

    ferro_property!(for VirtualImageBrushLoader;
        /// Defines the `VirtualImageBrushLoader.Source` attached property.
        pub fn source_property() -> AttachedProperty<Option<String>> {
            FerroProperty::register_attached::<VirtualImageBrushLoader, ImageBrush, _>("Source", None)
        }
    );

    ferro_property!(for VirtualImageBrushLoader;
        /// Defines the `VirtualImageBrushLoader.IsLoading` attached property.
        pub fn is_loading_property() -> AttachedProperty<bool> {
            FerroProperty::register_attached::<VirtualImageBrushLoader, ImageBrush, _>("IsLoading", false)
        }
    );

    ferro_property!(for VirtualImageBrushLoader;
        /// Defines the `VirtualImageBrushLoader.FallbackImage` attached property.
        pub fn fallback_image_property() -> AttachedProperty<Option<Rc<dyn IImageBrushSource>>> {
            FerroProperty::register_attached::<VirtualImageBrushLoader, ImageBrush, _>("FallbackImage", None)
        }
    );

    ferro_property!(for VirtualImageBrushLoader;
        /// Defines the `VirtualImageBrushLoader.DecodeWidth` attached property.
        pub fn decode_width_property() -> AttachedProperty<Option<i32>> {
            FerroProperty::register_attached::<VirtualImageBrushLoader, ImageBrush, _>("DecodeWidth", None)
        }
    );

    ferro_property!(for VirtualImageBrushLoader;
        /// Defines the `VirtualImageBrushLoader.DecodeHeight` attached property.
        pub fn decode_height_property() -> AttachedProperty<Option<i32>> {
            FerroProperty::register_attached::<VirtualImageBrushLoader, ImageBrush, _>("DecodeHeight", None)
        }
    );

    ferro_property!(for VirtualImageBrushLoader;
        /// Defines the `VirtualImageBrushLoader.Pipeline` attached property.
        pub fn pipeline_property() -> AttachedProperty<Option<ImageLoaderRef>> {
            FerroProperty::register_attached::<VirtualImageBrushLoader, ImageBrush, _>("Pipeline", None)
        }
    );

    pub fn get_source(brush: &ImageBrush) -> Option<String> {
        brush.get_value(Self::source_property())
    }
    pub fn set_source(brush: &ImageBrush, value: Option<String>) {
        Self::ensure_handlers_registered();
        brush.set_value(Self::source_property(), value);
    }

    pub fn get_is_loading(brush: &ImageBrush) -> bool {
        brush.get_value(Self::is_loading_property())
    }
    fn set_is_loading(brush: &ImageBrush, value: bool) {
        brush.set_value(Self::is_loading_property(), value);
    }

    pub fn get_fallback_image(brush: &ImageBrush) -> Option<Rc<dyn IImageBrushSource>> {
        brush.get_value(Self::fallback_image_property())
    }
    pub fn set_fallback_image(brush: &ImageBrush, value: Option<Rc<dyn IImageBrushSource>>) {
        Self::ensure_handlers_registered();
        brush.set_value(Self::fallback_image_property(), value);
    }

    pub fn get_decode_width(brush: &ImageBrush) -> Option<i32> {
        brush.get_value(Self::decode_width_property())
    }
    pub fn set_decode_width(brush: &ImageBrush, value: Option<i32>) {
        Self::ensure_handlers_registered();
        brush.set_value(Self::decode_width_property(), value);
    }

    pub fn get_decode_height(brush: &ImageBrush) -> Option<i32> {
        brush.get_value(Self::decode_height_property())
    }
    pub fn set_decode_height(brush: &ImageBrush, value: Option<i32>) {
        Self::ensure_handlers_registered();
        brush.set_value(Self::decode_height_property(), value);
    }

    pub fn get_pipeline(brush: &ImageBrush) -> Option<ImageLoaderRef> {
        brush.get_value(Self::pipeline_property())
    }
    pub fn set_pipeline(brush: &ImageBrush, value: Option<ImageLoaderRef>) {
        Self::ensure_handlers_registered();
        brush.set_value(Self::pipeline_property(), value);
    }

    /// Explicitly cancels any in-flight load and releases the handle held for `brush`.
    pub fn release(brush: &ImageBrush) {
        brush.set_source(None);
        let key = brush_key(brush);
        BRUSH_STATES.with(|table| {
            if let Some(st) = table.borrow().get(&key) {
                st.borrow().gate.cancel_and_release();
            }
        });
        Self::set_is_loading(brush, false);
    }

    fn on_fallback_changed(brush: &ImageBrush) {
        let empty = Self::get_source(brush).is_none_or(|s| s.trim().is_empty());
        let has_handle = BRUSH_STATES.with(|table| {
            table
                .borrow()
                .get(&brush_key(brush))
                .is_some_and(|st| st.borrow().gate.has_active_handle())
        });
        if empty || (!has_handle && !Self::get_is_loading(brush)) {
            brush.set_source(Self::get_fallback_image(brush));
        }
    }

    fn on_config_changed(brush: &ImageBrush) {
        let state = get_or_init_brush_state(brush);
        let source = Self::get_source(brush).filter(|s| !s.trim().is_empty());
        let Some(source) = source else {
            state.borrow().gate.cancel_and_release();
            brush.set_source(Self::get_fallback_image(brush));
            Self::set_is_loading(brush, false);
            return;
        };

        brush.set_source(None);
        let Some(token) = state.borrow().gate.begin_new() else {
            return;
        };
        Self::set_is_loading(brush, true);

        let service = Self::get_pipeline(brush)
            .map(|r| r.service().clone())
            .unwrap_or_else(VirtualImagePipeline::default_pipeline);
        let request = ImageFetchRequest::new(source).with_decode_size(
            Self::get_decode_width(brush).unwrap_or(0),
            Self::get_decode_height(brush).unwrap_or(0),
        );

        let weak: WeakRef<ImageBrush> = brush.to_ref().downgrade();
        let state_for_task = state.clone();
        let token_for_task = token.clone();
        let ct = token.cancellation_token().clone();
        let task = Dispatcher::ui_thread().spawn_local(async move {
            let outcome = service.load(request, ct).await;
            let Some(br) = weak.upgrade() else {
                drop(outcome);
                return;
            };
            match outcome {
                Ok(handle) => {
                    let brush_source = handle
                        .as_ref()
                        .and_then(|h| h.image())
                        .and_then(image_to_brush_source);
                    let accepted_handle = if brush_source.is_some() { handle } else { None };
                    if !state_for_task
                        .borrow()
                        .gate
                        .try_commit_handle(&token_for_task, accepted_handle)
                    {
                        return;
                    }
                    br.set_source(brush_source.or_else(|| Self::get_fallback_image(&br)));
                    if state_for_task.borrow().gate.try_complete(&token_for_task) {
                        Self::set_is_loading(&br, false);
                    }
                }
                Err(err) if err.is_canceled() => {
                    if state_for_task.borrow().gate.try_complete(&token_for_task) {
                        Self::set_is_loading(&br, false);
                    }
                }
                Err(_) => {
                    if state_for_task.borrow().gate.try_commit_handle(&token_for_task, None) {
                        br.set_source(Self::get_fallback_image(&br));
                        if state_for_task.borrow().gate.try_complete(&token_for_task) {
                            Self::set_is_loading(&br, false);
                        }
                    }
                }
            }
        });
        state.borrow().gate.set_abort_handle(&token, task.abort_handle());
    }
}
