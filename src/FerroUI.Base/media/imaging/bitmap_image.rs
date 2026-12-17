//! WinUI's `BitmapImage` (`Microsoft.UI.Xaml.Media.Imaging.BitmapImage`): an image loaded from a
//! URI, asynchronously, with a decode size and load events.

use super::image_cache::{ImageCache, ImageCacheKey, InFlightEvent};
use super::image_fetcher::{
    current_image_fetcher, fetch_channel, progress_percent, ImageFetchError, ImageFetchEvent, ImageFetchResult,
};
use super::{Bitmap, BitmapCreateOptions, BitmapInterpolationMode, DecodePixelType};
use crate::logging::{LogArea, LogEventLevel, Logger};
use crate::media::ref_adapter::RefAdapter;
use crate::media::{DrawingContext, IAffectsRender, IImage, ImageLoadHandler, ImageLoadResult, ImageScaleVariant, ImageVariantContext};
use crate::platform::IAssetLoader;
use crate::reactive::{Disposable, IDisposable, Subscription};
use crate::threading::{Dispatcher, DispatcherPriority, JoinHandle};
use crate::utilities::{HandlerList, Uri, UriKind, UriRef};
use crate::{
    ferro_class, ferro_property, instantiate, FerroLocator, FerroObject, FerroObjectImpl, FerroObjectImplExt, FerroProperty,
    FerroPropertyChangedEventArgs, LocatorExtensions, PixelSize, Rect, Ref, Size, StyledProperty, WeakRef,
};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::error::Error;
use std::io::Read;
use std::rc::Rc;

/// The data of a [`BitmapImage::download_progress`] notification (WinUI's
/// `DownloadProgressEventArgs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DownloadProgressEventArgs {
    progress: i32,
}

impl DownloadProgressEventArgs {
    /// The part of the image downloaded, from 0 to 100.
    pub fn progress(&self) -> i32 {
        self.progress
    }
}

/// Where a load is.
enum LoadState {
    /// Nothing is loading: no URI, nothing asks for the image yet, or the last load was cancelled.
    Idle,
    /// A load runs as a task of the UI thread.
    Loading { generation: u64, task: JoinHandle<()> },
    /// The bitmap is ready.
    Opened(Rc<Bitmap>),
    /// The last load failed.
    Failed(Rc<dyn Error>),
}

/// The decode size a load asks for: device pixels, 0 for none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DecodeSize {
    pub(crate) width: i32,
    pub(crate) height: i32,
}

/// Where the bytes of a URI are read from.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ImageLocation {
    /// An application asset, or a relative URI, through the asset loader.
    Asset(UriRef),
    /// A file, read on a worker thread.
    File(String),
    /// An `http:` or `https:` URL, through the [`IImageFetcher`](super::IImageFetcher) of the
    /// application or the platform.
    Http(url::Url),
}

impl ImageLocation {
    /// The location of `uri`: `file:` is a file, `http:` and `https:` the network, and every
    /// other URI (relative, `ferres:`, `resm:`, the asset schemes of the platforms) an asset.
    pub(crate) fn of(uri: &Uri) -> Result<ImageLocation, Rc<dyn Error>> {
        if uri.is_absolute_uri() {
            match uri.scheme() {
                "file" => return Ok(ImageLocation::File(uri.local_path())),
                "http" | "https" => {
                    let url = url::Url::try_from(uri).map_err(|error| Rc::new(error) as Rc<dyn Error>)?;
                    return Ok(ImageLocation::Http(url));
                }
                _ => {}
            }
        }
        UriRef::try_from(uri).map(ImageLocation::Asset).map_err(|error| Rc::new(error) as Rc<dyn Error>)
    }
}

/// What a load needs, read from the properties when it starts.
struct LoadRequest {
    uri: Uri,
    base_uri: Option<url::Url>,
    decode: DecodeSize,
    ignore_cache: bool,
}

/// An image loaded from a URI (WinUI's `BitmapImage`): an application asset, a file, or an
/// `http:`/`https:` URL.
///
/// The load is asynchronous and starts when something asks for the image: an `Image` that shows
/// it, or a handler of [`image_opened`](Self::image_opened), [`image_failed`](Self::image_failed)
/// or [`download_progress`](Self::download_progress). Files are read on a worker thread, URLs are
/// fetched by the [`IImageFetcher`](super::IImageFetcher) an application binds in the locator,
/// else by the platform's ([`set_platform_image_fetcher`](super::set_platform_image_fetcher); the
/// framework crates have no HTTP client), and the bitmap is published on the UI thread. A load is cancelled when the URI or the decode size changes, and when the last
/// subscription goes away (the last `Image` showing the image unloads); a later subscription
/// loads it again. Neither the image nor the load keeps an `Image` alive.
///
/// Unless [`create_options`](Self::create_options) has
/// [`IGNORE_IMAGE_CACHE`](BitmapCreateOptions::IGNORE_IMAGE_CACHE), the bitmap comes from the shared
/// [`ImageCache`](super::ImageCache): images with the same URI and decode size share one bitmap,
/// and their loads that run at the same time share one download and one decode.
///
/// [`decode_pixel_width`](Self::decode_pixel_width) and
/// [`decode_pixel_height`](Self::decode_pixel_height) decode the image to a smaller size: with
/// one of them the aspect ratio is kept, with both the image is decoded to exactly that size.
/// With [`DecodePixelType::Logical`] they are device-independent pixels, multiplied by the render
/// scaling of the `Image` that shows the bitmap.
///
/// In XAML, `<Image Source="https://..."/>` makes a `BitmapImage`, and a binding of text or of a
/// `Uri` to an image source converts it to one.
#[repr(C)]
pub struct BitmapImage {
    base: FerroObject,
    state: RefCell<LoadState>,
    generation: Cell<u64>,
    /// The subscriptions that ask for the image: while there is one, the image loads.
    demand: Cell<usize>,
    /// The render scaling the logical decode size is multiplied by.
    decode_scaling: Cell<f64>,
    base_uri: RefCell<Option<url::Url>>,
    invalidated: HandlerList<dyn Fn()>,
    loaded: HandlerList<dyn Fn(&ImageLoadResult)>,
    opened: HandlerList<dyn Fn()>,
    failed: HandlerList<dyn Fn(&Rc<dyn Error>)>,
    progress: HandlerList<dyn Fn(&DownloadProgressEventArgs)>,
}

ferro_class!(BitmapImage: FerroObject);
crate::ferro_class_info!(BitmapImage {
    new: BitmapImage::new,
    interfaces: [std::rc::Rc<dyn crate::media::IImage>],
    // `BitmapImage(Uri)`: what the markup compiler makes of the text of a web URL set to an image.
    markup: { constructors: [(Uri) => BitmapImage::with_uri_source] },
});

impl FerroObjectImpl for BitmapImage {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);

        let property = change.property();
        if property == Self::uri_source_property().as_property()
            || property == Self::decode_pixel_width_property().as_property()
            || property == Self::decode_pixel_height_property().as_property()
            || property == Self::decode_pixel_type_property().as_property()
        {
            this.reset();
            this.ensure_loading();
        }
    }
}

crate::ferro_properties! { impl BitmapImage {
    ferro_property!(
        /// Defines the `UriSource` property.
        pub fn uri_source_property() -> StyledProperty<Option<Uri>> {
            FerroProperty::register::<BitmapImage, _>("UriSource", None)
        }
    );

    ferro_property!(
        /// Defines the `DecodePixelWidth` property.
        pub fn decode_pixel_width_property() -> StyledProperty<i32> {
            FerroProperty::register::<BitmapImage, _>("DecodePixelWidth", 0)
        }
    );

    ferro_property!(
        /// Defines the `DecodePixelHeight` property.
        pub fn decode_pixel_height_property() -> StyledProperty<i32> {
            FerroProperty::register::<BitmapImage, _>("DecodePixelHeight", 0)
        }
    );

    ferro_property!(
        /// Defines the `DecodePixelType` property.
        pub fn decode_pixel_type_property() -> StyledProperty<DecodePixelType> {
            FerroProperty::register::<BitmapImage, _>("DecodePixelType", DecodePixelType::Physical)
        }
    );

    ferro_property!(
        /// Defines the `CreateOptions` property.
        pub fn create_options_property() -> StyledProperty<BitmapCreateOptions> {
            FerroProperty::register::<BitmapImage, _>("CreateOptions", BitmapCreateOptions::NONE)
        }
    );
} }

impl BitmapImage {
    /// Creates the class data.
    pub fn construct() -> Self {
        Self::register_value_conversions();
        Self {
            base: FerroObject::construct(),
            state: RefCell::new(LoadState::Idle),
            generation: Cell::new(0),
            demand: Cell::new(0),
            decode_scaling: Cell::new(1.0),
            base_uri: RefCell::new(None),
            invalidated: HandlerList::new(),
            loaded: HandlerList::new(),
            opened: HandlerList::new(),
            failed: HandlerList::new(),
            progress: HandlerList::new(),
        }
    }

    /// Creates an image without a URI.
    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }

    /// Creates an image of `uri` (WinUI's `BitmapImage(Uri)`).
    pub fn with_uri_source(uri: Uri) -> Ref<Self> {
        let image = Self::new();
        image.set_uri_source(Some(uri));
        image
    }

    /// The image of a text (an absolute URI, an absolute file path, or a URI relative to the
    /// application's assets), as an image source: what a binding of text to an image source
    /// converts it to. `None` for empty text.
    pub fn from_text(text: &str) -> Option<Rc<dyn IImage>> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let uri = Self::uri_of_text(text)?;
        Some(Self::with_uri_source(uri).into())
    }

    fn uri_of_text(text: &str) -> Option<Uri> {
        if let Some(uri) = file_uri_of_path(text) {
            return Some(uri);
        }
        let kind = if text.starts_with('/') { UriKind::Relative } else { UriKind::RelativeOrAbsolute };
        Uri::try_create(text, kind)
    }

    /// Registers the conversions of text and of a `Uri` to an image source, for the bindings of
    /// image sources: called once per process on first `BitmapImage` use or under `full-reflection`
    /// (`ValueTypes::register_table`), so that an application whose themes only show vector icons
    /// (such as `TextSelectionHandle` in `TextBox`) links none of the bitmap image loader.
    pub fn register_value_conversions() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            use crate::data::core::ValueTypes;
            ValueTypes::register_global(|| {
                ValueTypes::register_conversion::<String, Rc<dyn IImage>>(|text| BitmapImage::from_text(text));
                ValueTypes::register_conversion::<String, Option<Rc<dyn IImage>>>(|text| Some(BitmapImage::from_text(text)));
                ValueTypes::register_conversion::<Uri, Rc<dyn IImage>>(|uri| Some(BitmapImage::with_uri_source(uri.clone()).into()));
                ValueTypes::register_conversion::<Uri, Option<Rc<dyn IImage>>>(|uri| {
                    Some(Some(BitmapImage::with_uri_source(uri.clone()).into()))
                });
            });
        });
    }

    /// The URI of the image.
    pub fn uri_source(&self) -> Option<Uri> {
        self.get_value(Self::uri_source_property())
    }

    pub fn set_uri_source(&self, value: Option<Uri>) {
        self.set_value(Self::uri_source_property(), value);
    }

    /// The width to decode the image to, 0 for its own width.
    pub fn decode_pixel_width(&self) -> i32 {
        self.get_value(Self::decode_pixel_width_property())
    }

    pub fn set_decode_pixel_width(&self, value: i32) {
        self.set_value(Self::decode_pixel_width_property(), value);
    }

    /// The height to decode the image to, 0 for its own height.
    pub fn decode_pixel_height(&self) -> i32 {
        self.get_value(Self::decode_pixel_height_property())
    }

    pub fn set_decode_pixel_height(&self, value: i32) {
        self.set_value(Self::decode_pixel_height_property(), value);
    }

    /// Whether the decode size is in device pixels or device-independent pixels.
    pub fn decode_pixel_type(&self) -> DecodePixelType {
        self.get_value(Self::decode_pixel_type_property())
    }

    pub fn set_decode_pixel_type(&self, value: DecodePixelType) {
        self.set_value(Self::decode_pixel_type_property(), value);
    }

    /// The options of the creation of the bitmap.
    pub fn create_options(&self) -> BitmapCreateOptions {
        self.get_value(Self::create_options_property())
    }

    pub fn set_create_options(&self, value: BitmapCreateOptions) {
        self.set_value(Self::create_options_property(), value);
    }

    /// The URL a relative [`uri_source`](Self::uri_source) is resolved against by the asset
    /// loader (the base URI of the document that declared the image).
    pub fn base_uri(&self) -> Option<url::Url> {
        self.base_uri.borrow().clone()
    }

    pub fn set_base_uri(&self, value: Option<url::Url>) {
        if *self.base_uri.borrow() == value {
            return;
        }
        *self.base_uri.borrow_mut() = value;
        if self.uri_source().is_some_and(|uri| !uri.is_absolute_uri()) {
            self.reset();
            self.ensure_loading();
        }
    }

    /// The width of the loaded bitmap in device pixels, 0 before it is loaded.
    pub fn pixel_width(&self) -> i32 {
        self.bitmap().map_or(0, |bitmap| bitmap.pixel_size().width)
    }

    /// The height of the loaded bitmap in device pixels, 0 before it is loaded.
    pub fn pixel_height(&self) -> i32 {
        self.bitmap().map_or(0, |bitmap| bitmap.pixel_size().height)
    }

    /// The loaded bitmap, `None` while the image loads or when it failed.
    pub fn bitmap(&self) -> Option<Rc<Bitmap>> {
        match &*self.state.borrow() {
            LoadState::Opened(bitmap) => Some(bitmap.clone()),
            _ => None,
        }
    }

    /// Whether a load runs.
    pub fn is_loading(&self) -> bool {
        matches!(*self.state.borrow(), LoadState::Loading { .. })
    }

    /// The error of the last load, when it failed.
    pub fn error(&self) -> Option<Rc<dyn Error>> {
        match &*self.state.borrow() {
            LoadState::Failed(error) => Some(error.clone()),
            _ => None,
        }
    }

    /// Raised on the UI thread when the bitmap is loaded (WinUI's `ImageOpened`). The
    /// subscription asks for the image: it starts the load when nothing else did. Dropping the
    /// guard removes the handler.
    pub fn image_opened(&self, handler: impl Fn() + 'static) -> Subscription {
        let token = self.opened.add(Rc::new(handler));
        self.demand_subscription(move |this| {
            this.opened.remove(token);
        })
    }

    /// Raised on the UI thread when the image cannot be read or decoded (WinUI's `ImageFailed`).
    /// The subscription asks for the image, as [`image_opened`](Self::image_opened) does.
    pub fn image_failed(&self, handler: impl Fn(&Rc<dyn Error>) + 'static) -> Subscription {
        let token = self.failed.add(Rc::new(handler));
        self.demand_subscription(move |this| {
            this.failed.remove(token);
        })
    }

    /// Raised on the UI thread as the image downloads (WinUI's `DownloadProgress`), with 100 when
    /// the bytes are all read. The subscription asks for the image, as
    /// [`image_opened`](Self::image_opened) does.
    pub fn download_progress(&self, handler: impl Fn(&DownloadProgressEventArgs) + 'static) -> Subscription {
        let token = self.progress.add(Rc::new(handler));
        self.demand_subscription(move |this| {
            this.progress.remove(token);
        })
    }

    /// Raised when what the image draws changes: its bitmap arrived or was dropped. Does not ask
    /// for the image.
    pub fn invalidated(&self, handler: impl Fn() + 'static) -> Subscription {
        let token = self.invalidated.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                this.invalidated.remove(token);
            }
        }))
    }

    /// The image load of `IImage::subscribe_load`: a handler of every load that ends while it is
    /// subscribed. An image that is loaded or failed reports nothing more until its URI changes.
    fn subscribe_load(&self, handler: ImageLoadHandler) -> Option<Subscription> {
        if matches!(*self.state.borrow(), LoadState::Opened(_) | LoadState::Failed(_)) {
            return None;
        }
        let token = self.loaded.add(handler);
        Some(self.demand_subscription(move |this| {
            this.loaded.remove(token);
        }))
    }

    /// A subscription that asks for the image while it lives, and runs `remove` when it ends.
    fn demand_subscription(&self, remove: impl FnOnce(&BitmapImage) + 'static) -> Subscription {
        self.demand.set(self.demand.get() + 1);
        self.ensure_loading();
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                remove(&*this);
                this.release_demand();
            }
        }))
    }

    fn release_demand(&self) {
        let demand = self.demand.get().saturating_sub(1);
        self.demand.set(demand);
        if demand == 0 {
            self.cancel_load();
        }
    }

    /// The decode size of the next load, in device pixels.
    fn decode_size(&self) -> DecodeSize {
        let (width, height) = (self.decode_pixel_width().max(0), self.decode_pixel_height().max(0));
        match self.decode_pixel_type() {
            DecodePixelType::Physical => DecodeSize { width, height },
            DecodePixelType::Logical => {
                let scaling = self.decode_scaling.get();
                let scale = |value: i32| if value == 0 { 0 } else { ((value as f64) * scaling).round().max(1.0) as i32 };
                DecodeSize { width: scale(width), height: scale(height) }
            }
        }
    }

    /// Starts a load when something asks for the image, it has a URI, and nothing loads or is
    /// loaded.
    fn ensure_loading(&self) {
        if self.demand.get() == 0 || !matches!(*self.state.borrow(), LoadState::Idle) {
            return;
        }
        let Some(uri) = self.uri_source() else { return };
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        let request = LoadRequest {
            uri,
            base_uri: self.base_uri(),
            decode: self.decode_size(),
            ignore_cache: self.create_options().contains(BitmapCreateOptions::IGNORE_IMAGE_CACHE),
        };
        let target = self.to_ref().downgrade();
        // The first poll is a job of the dispatcher: the load never completes inside the call that
        // asked for it.
        let task = Dispatcher::ui_thread().spawn_local_with_priority(load(target, generation, request), DispatcherPriority::BACKGROUND);
        *self.state.borrow_mut() = LoadState::Loading { generation, task };
    }

    /// Cancels a load that runs. A loaded or failed image keeps its state.
    fn cancel_load(&self) {
        let previous = {
            let mut state = self.state.borrow_mut();
            if !matches!(*state, LoadState::Loading { .. }) {
                return;
            }
            std::mem::replace(&mut *state, LoadState::Idle)
        };
        if let LoadState::Loading { task, .. } = previous {
            task.abort();
        }
    }

    /// Forgets the bitmap, the error or the load in progress: the URI or the decode size changed.
    fn reset(&self) {
        let previous = std::mem::replace(&mut *self.state.borrow_mut(), LoadState::Idle);
        match previous {
            LoadState::Loading { task, .. } => task.abort(),
            LoadState::Opened(_) => self.raise_invalidated(),
            LoadState::Idle | LoadState::Failed(_) => {}
        }
    }

    fn raise_invalidated(&self) {
        if self.invalidated.is_empty() {
            return;
        }
        for (_, handler) in self.invalidated.snapshot().iter() {
            handler();
        }
    }

    fn is_current(&self, generation: u64) -> bool {
        matches!(&*self.state.borrow(), LoadState::Loading { generation: current, .. } if *current == generation)
    }

    fn report_progress(&self, generation: u64, progress: i32) {
        if !self.is_current(generation) || self.progress.is_empty() {
            return;
        }
        let args = DownloadProgressEventArgs { progress };
        for (_, handler) in self.progress.snapshot().iter() {
            handler(&args);
        }
    }

    /// Publishes the outcome of the load `generation`, when it is still the current one.
    fn finish(&self, generation: u64, result: Result<Rc<Bitmap>, Rc<dyn Error>>) {
        if !self.is_current(generation) {
            return;
        }
        // Replacing the state drops the handle of the task that runs this: the task is detached,
        // not aborted, and ends after this call.
        *self.state.borrow_mut() = match &result {
            Ok(bitmap) => LoadState::Opened(bitmap.clone()),
            Err(error) => LoadState::Failed(error.clone()),
        };
        let outcome: ImageLoadResult = result.as_ref().map(|_| ()).map_err(Rc::clone);
        match &result {
            Ok(_) => self.raise_invalidated(),
            Err(error) => log_failure(self.uri_source(), error),
        }
        for (_, handler) in self.loaded.snapshot().iter() {
            handler(&outcome);
        }
        match result {
            Ok(_) => {
                for (_, handler) in self.opened.snapshot().iter() {
                    handler();
                }
            }
            Err(error) => {
                for (_, handler) in self.failed.snapshot().iter() {
                    handler(&error);
                }
            }
        }
    }

    /// The render scaling of the `Image` that shows the image, for a logical decode size: a
    /// change reloads a loaded image at the new size.
    fn set_decode_scaling(&self, scaling: f64) {
        if scaling.is_nan() || scaling <= 0.0 || self.decode_scaling.get() == scaling {
            return;
        }
        self.decode_scaling.set(scaling);
        if self.decode_pixel_type() == DecodePixelType::Logical && self.decode_size() != DecodeSize::default() {
            self.reset();
            self.ensure_loading();
        }
    }

    /// The size of the image in device-independent pixels, empty until the bitmap is loaded.
    pub fn size(&self) -> Size {
        self.bitmap().map_or_else(Size::default, |bitmap| bitmap.size())
    }

    /// Draws the part of the bitmap inside `source_rect` into `dest_rect`, when it is loaded.
    pub fn draw(&self, context: &mut DrawingContext<'_>, source_rect: Rect, dest_rect: Rect) {
        if let Some(bitmap) = self.bitmap() {
            IImage::draw(&*bitmap, context, source_rect, dest_rect);
        }
    }
}

/// The `file:` URI of an absolute path of the file system (`/home/me/a.png`, `C:\a.png`).
#[cfg(not(target_family = "wasm"))]
fn file_uri_of_path(text: &str) -> Option<Uri> {
    if !std::path::Path::new(text).is_absolute() || text.contains("://") {
        return None;
    }
    url::Url::from_file_path(text).ok().map(Uri::from)
}

/// The browser has no file system paths.
#[cfg(target_family = "wasm")]
fn file_uri_of_path(_text: &str) -> Option<Uri> {
    None
}

fn log_failure(uri: Option<Uri>, error: &Rc<dyn Error>) {
    if let Some(log) = Logger::try_get(LogEventLevel::Warning, LogArea::VISUAL) {
        let uri = uri.map(|uri| uri.original_string().to_owned()).unwrap_or_default();
        log.log_with_values(None, "The image {Uri} was not loaded: {Error}", &[&uri, error]);
    }
}

/// Reads the bytes of an asset on the UI thread: the asset loader is a service of the UI thread,
/// and assets are in memory or in the application package.
fn read_asset(uri: &UriRef, base_uri: Option<&url::Url>) -> ImageFetchResult {
    let loader = FerroLocator::current().get_service::<dyn IAssetLoader>().ok_or(ImageFetchError::NotFound)?;
    let mut stream = loader.open(uri, base_uri)?;
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The bytes of `location`: an asset read here, a file read on a worker thread, a URL fetched by
/// the bound fetcher. The progress of a download goes to `progress`.
async fn read_location(
    location: ImageLocation,
    base_uri: Option<url::Url>,
    progress: impl Fn(i32),
) -> ImageFetchResult {
    let (sink, mut receiver) = fetch_channel();
    match location {
        ImageLocation::Asset(uri) => return read_asset(&uri, base_uri.as_ref()),
        ImageLocation::File(path) => {
            let worker_sink = sink;
            if let Err(job) = super::image_workers::run(move || {
                let result = std::fs::read(&path).map_err(ImageFetchError::from);
                worker_sink.complete(result);
            }) {
                // No worker thread on this target: the sink is in the job, which is dropped, and
                // the fetch fails.
                drop(job);
                return Err(ImageFetchError::Forbidden("files are not read on this platform".into()));
            }
        }
        ImageLocation::Http(url) => match current_image_fetcher() {
            Some(fetcher) => fetcher.fetch(&url, sink),
            None => return Err(ImageFetchError::NoFetcher),
        },
    }
    loop {
        match receiver.next().await {
            ImageFetchEvent::Progress { received, total } => progress(progress_percent(received, total)),
            ImageFetchEvent::Done(result) => return result,
        }
    }
}

/// Decodes `bytes` to the decode size, on the UI thread: the platform's decoder is a service of
/// the render interface of the UI thread.
pub(crate) fn decode_bytes(bytes: &[u8], decode: DecodeSize) -> std::io::Result<Bitmap> {
    let mut stream = std::io::Cursor::new(bytes);
    let quality = BitmapInterpolationMode::HighQuality;
    match (decode.width, decode.height) {
        (0, 0) => Bitmap::from_stream(&mut stream),
        (width, 0) => Bitmap::decode_to_width(&mut stream, width, quality),
        (0, height) => Bitmap::decode_to_height(&mut stream, height, quality),
        (width, height) => {
            let bitmap = Bitmap::from_stream(&mut stream)?;
            if bitmap.pixel_size() == PixelSize::new(width, height) {
                return Ok(bitmap);
            }
            Ok(bitmap.create_scaled_bitmap(PixelSize::new(width, height), quality))
        }
    }
}

/// Reads and decodes the bitmap of `location`; the progress of a download goes to `progress`.
async fn produce(
    location: ImageLocation,
    base_uri: Option<url::Url>,
    decode: DecodeSize,
    progress: impl Fn(i32),
) -> Result<Rc<Bitmap>, Rc<dyn Error>> {
    let bytes = read_location(location, base_uri, &progress).await.map_err(|error| Rc::new(error) as Rc<dyn Error>)?;
    progress(100);
    decode_bytes(&bytes, decode).map(Rc::new).map_err(|error| Rc::new(error) as Rc<dyn Error>)
}

/// The key of the shared cache for a load, `None` when the load does not use the cache
/// (`IgnoreImageCache`, or the cache is off).
fn cache_key(request: &LoadRequest, location: &ImageLocation) -> Option<ImageCacheKey> {
    if request.ignore_cache || !ImageCache::is_enabled() {
        return None;
    }
    let uri = match location {
        ImageLocation::Asset(uri) => match &request.base_uri {
            Some(base) if uri.is_relative() => uri.resolve(base).map_or_else(|_| uri.to_string(), |url| url.to_string()),
            _ => uri.to_string(),
        },
        ImageLocation::File(path) => format!("file:{path}"),
        ImageLocation::Http(url) => url.to_string(),
    };
    Some(ImageCacheKey::new(&uri, request.decode.width, request.decode.height))
}

/// The load of the image `target`: the bytes, then the bitmap, published on the UI thread when
/// `generation` is still the current load. Unless the image ignores the cache, a bitmap the cache
/// has is taken from it, and a load of the same key that runs is shared (#1907).
async fn load(target: WeakRef<BitmapImage>, generation: u64, request: LoadRequest) {
    let progress_target = target.clone();
    let report = move |percent: i32| {
        if let Some(target) = progress_target.upgrade() {
            target.report_progress(generation, percent);
        }
    };
    let result = match ImageLocation::of(&request.uri) {
        Err(error) => Err(error),
        Ok(location) => match cache_key(&request, &location) {
            None => produce(location, request.base_uri, request.decode, report).await,
            Some(key) => match ImageCache::get(&key) {
                Some(bitmap) => Ok(bitmap),
                None => {
                    let (base_uri, decode) = (request.base_uri, request.decode);
                    let mut waiter = ImageCache::join_load(key, move |flight| {
                        let progress_flight = flight.clone();
                        let producer = produce(location, base_uri, decode, move |percent| progress_flight.report_progress(percent));
                        Dispatcher::ui_thread().spawn_local_with_priority(
                            async move {
                                let result = producer.await;
                                flight.complete(result);
                            },
                            DispatcherPriority::BACKGROUND,
                        )
                    });
                    loop {
                        match waiter.next().await {
                            InFlightEvent::Progress(percent) => report(percent),
                            InFlightEvent::Done(result) => break result,
                        }
                    }
                }
            },
        },
    };
    if let Some(target) = target.upgrade() {
        target.finish(generation, result);
    }
}

impl IAffectsRender for BitmapImage {
    fn invalidated(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        BitmapImage::invalidated(self, move || handler()).detach()
    }
}

impl IImage for RefAdapter<BitmapImage> {
    fn size(&self) -> Size {
        self.0.size()
    }

    fn draw(&self, context: &mut DrawingContext<'_>, source_rect: Rect, dest_rect: Rect) {
        self.0.draw(context, source_rect, dest_rect)
    }

    fn as_any(&self) -> &dyn Any {
        &*self.0
    }

    fn as_object(&self) -> Option<&FerroObject> {
        Some(self.object())
    }

    fn as_affects_render(&self) -> Option<&dyn IAffectsRender> {
        Some(&*self.0)
    }

    fn reports_load(&self) -> bool {
        true
    }

    fn subscribe_load(&self, handler: ImageLoadHandler) -> Option<Subscription> {
        self.0.subscribe_load(handler)
    }

    /// A logical decode size needs the render scaling of the `Image`.
    fn has_variants(&self) -> bool {
        self.0.decode_pixel_type() == DecodePixelType::Logical
    }

    /// Takes the render scaling of the `Image` for a logical decode size. The image has no
    /// variants of its own: it answers `None`.
    fn resolve_for_context(&self, context: &ImageVariantContext, _current: Option<usize>) -> Option<ImageScaleVariant> {
        self.0.set_decode_scaling(context.scaling);
        None
    }

    fn reference_id(&self) -> *const () {
        RefAdapter::reference_id(self)
    }
}

impl From<Ref<BitmapImage>> for Rc<dyn IImage> {
    #[inline]
    fn from(value: Ref<BitmapImage>) -> Self {
        Rc::new(RefAdapter(value))
    }
}

impl From<&Ref<BitmapImage>> for Rc<dyn IImage> {
    #[inline]
    fn from(value: &Ref<BitmapImage>) -> Self {
        Rc::new(RefAdapter(value.clone()))
    }
}
