//! The animated visual sources of WinUI (`IAnimatedVisualSource`, `IAnimatedVisualSource2`,
//! `IDynamicAnimatedVisualSource`) and `LottieVisualSource`, which loads a Lottie document and
//! compiles it into composition visuals.

use crate::animated_visual::{AnimatedVisual, IAnimatedVisual};
use crate::evaluate::evaluate;
use crate::model::{Composition, LottieMarker};
#[cfg(test)]
use crate::render::{draw, ImageLookup};
#[cfg(test)]
use ferroui_base::media::imaging::Bitmap;
#[cfg(test)]
use ferroui_base::media::DrawingContext;
use ferroui_base::platform::AssetLoader;
use ferroui_base::rendering::composition::Compositor;
use ferroui_base::utilities::{HandlerList, UriRef};
#[cfg(test)]
use ferroui_base::{Matrix, Rect};
use ferroui_base::Size;
use std::any::Any;
use std::cell::RefCell;
#[cfg(test)]
use std::collections::HashMap;
use std::fmt;
use std::io::Read;
use std::rc::Rc;
use std::time::Duration;

/// The largest Lottie document read, in bytes.
pub const MAX_LOTTIE_BYTES: usize = 32 * 1024 * 1024;

/// Why a Lottie document could not be loaded.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum LottieError {
    /// The document is not valid JSON or not a Lottie composition.
    Invalid(String),
    /// The document is larger than [`MAX_LOTTIE_BYTES`].
    TooLarge(usize),
    /// The document could not be read.
    Io(String),
}

impl fmt::Display for LottieError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(reason) => write!(f, "the Lottie document is not valid: {reason}"),
            Self::TooLarge(bytes) => write!(
                f,
                "the Lottie document has {bytes} bytes, more than the limit"
            ),
            Self::Io(reason) => write!(f, "the Lottie document could not be read: {reason}"),
        }
    }
}

impl std::error::Error for LottieError {}

/// An animated visual: what an `AnimatedVisualPlayer` or an `AnimatedIcon` plays (WinUI's
/// `IAnimatedVisualSource`).
///
/// A source builds its visual as a tree of composition visuals once
/// ([`try_create_animated_visual`](Self::try_create_animated_visual), as in WinUI), which the
/// compositor animates from the visual's `Progress`. The size and the duration are on the source
/// as well (in WinUI they are on the visual it creates), so a host can lay the visual out before
/// it has a compositor.
pub trait IAnimatedVisualSource: 'static {
    /// The size of the visual, in device independent pixels.
    fn size(&self) -> Size;

    /// The length of the animation at a playback rate of one.
    fn duration(&self) -> Duration;

    /// Builds the visual on `compositor` (`TryCreateAnimatedVisual`); `None` when the source has
    /// no visual (a document that failed to load).
    fn try_create_animated_visual(&self, compositor: &Rc<Compositor>) -> Option<Box<dyn IAnimatedVisual>>;

    /// The markers of the visual (`IAnimatedVisualSource2.Markers`), if it has any.
    fn as_markers(&self) -> Option<&dyn IAnimatedVisualSource2> {
        None
    }

    /// The source as one that can change (`IDynamicAnimatedVisualSource`).
    fn as_dynamic(&self) -> Option<&dyn IDynamicAnimatedVisualSource> {
        None
    }

    /// The implementing value, for downcasts.
    fn as_any(&self) -> &dyn Any;
}

impl PartialEq for dyn IAnimatedVisualSource {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::addr_eq(self, other)
    }
}

impl fmt::Debug for dyn IAnimatedVisualSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IAnimatedVisualSource")
            .field("size", &self.size())
            .finish_non_exhaustive()
    }
}

/// The markers of an animated visual (WinUI's `IAnimatedVisualSource2`): named positions of its
/// progress that an `AnimatedIcon` plays between, and the theme colours a document exposes.
pub trait IAnimatedVisualSource2 {
    /// The markers by name, each at its progress (0 to 1).
    fn markers(&self) -> Vec<(String, f64)>;

    /// Sets a colour the visual exposes by name (`SetColorProperty`). Returns whether it has it.
    fn set_color_property(&self, _name: &str, _color: ferroui_base::media::Color) -> bool {
        false
    }
}

/// An animated visual that can change after it was given to a player (WinUI's
/// `IDynamicAnimatedVisualSource`): a player draws again when it raises
/// `AnimatedVisualInvalidated`.
pub trait IDynamicAnimatedVisualSource {
    /// Adds a handler of `AnimatedVisualInvalidated`; returns its token.
    fn animated_visual_invalidated(&self, handler: Rc<dyn Fn()>) -> u64;

    /// Removes a handler of `AnimatedVisualInvalidated`.
    fn remove_animated_visual_invalidated(&self, token: u64);
}

/// What a `LottieVisualSource` holds once a document is loaded.
struct Loaded {
    composition: Composition,
    #[cfg(test)]
    bitmaps: RefCell<HashMap<String, Option<Rc<Bitmap>>>>,
}

#[cfg(test)]
impl ImageLookup for Loaded {
    fn bitmap(&self, asset: &str) -> Option<Rc<Bitmap>> {
        if let Some(bitmap) = self.bitmaps.borrow().get(asset) {
            return bitmap.clone();
        }
        let bitmap = self
            .composition
            .images
            .get(asset)
            .and_then(|image| image.data.as_ref())
            .and_then(|data| Bitmap::from_stream(&mut std::io::Cursor::new(data.as_slice())).ok())
            .map(Rc::new);
        self.bitmaps
            .borrow_mut()
            .insert(asset.to_owned(), bitmap.clone());
        bitmap
    }
}

/// A Lottie (Bodymovin JSON) document as an animated visual (WinUI's `LottieVisualSource`):
/// loaded from a URI, a stream or text, and compiled into a tree of composition visuals whose
/// properties the compositor animates (`compile`), as LottieGen compiles a document for WinUI.
///
/// Supported: shape, solid, null, precomposition (with time remapping and stretch) and image
/// layers (embedded images only); groups, rectangles, ellipses, paths, stars and polygons, solid
/// and gradient fills and strokes with dashes, trim paths, repeaters, merges (as the union of the
/// paths); transforms with the parent chain (anchor, position, separate position, scale,
/// rotation, skew, opacity); keyframes with cubic Bézier easing per dimension and hold
/// keyframes; masks (add, subtract, intersect, inverted); alpha track mattes (luma mattes are
/// drawn as alpha mattes); markers. Not supported: text layers, expressions, effects, spatial
/// Bézier motion paths (positions move in straight lines between keyframes) and blend modes.
pub struct LottieVisualSource {
    loaded: RefCell<Option<Rc<Loaded>>>,
    error: RefCell<Option<LottieError>>,
    uri: RefCell<Option<String>>,
    invalidated: HandlerList<dyn Fn()>,
}

impl fmt::Debug for LottieVisualSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LottieVisualSource")
            .field("uri", &self.uri.borrow())
            .field("loaded", &self.loaded.borrow().is_some())
            .field("error", &self.error.borrow())
            .finish()
    }
}

// A source is a reference object: equal only to itself.
impl PartialEq for LottieVisualSource {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl LottieVisualSource {
    /// A source with no document yet.
    pub fn new() -> Rc<Self> {
        Rc::new(Self {
            loaded: RefCell::new(None),
            error: RefCell::new(None),
            uri: RefCell::new(None),
            invalidated: HandlerList::new(),
        })
    }

    /// A source of the document `text`.
    pub fn from_json(text: &str) -> Result<Rc<Self>, LottieError> {
        let source = Self::new();
        source.set_json(text)?;
        Ok(source)
    }

    /// `CreateFromString`: a source of the document at `uri` (an asset or a file), loaded now.
    /// A source that fails to load keeps its error ([`Self::error`]) and draws nothing, so a
    /// player shows its fallback content.
    pub fn create_from_uri(uri: &str) -> Rc<Self> {
        let source = Self::new();
        let _ = source.set_uri_source(uri);
        source
    }

    /// The URI of the document (`UriSource`).
    pub fn uri_source(&self) -> Option<String> {
        self.uri.borrow().clone()
    }

    /// Loads the document at `uri` (`UriSource`): an asset, or a file by its `file:` URI.
    pub fn set_uri_source(&self, uri: &str) -> Result<(), LottieError> {
        *self.uri.borrow_mut() = Some(uri.to_owned());
        let result = (|| {
            let parsed = UriRef::parse(uri).map_err(|e| LottieError::Io(e.to_string()))?;
            #[cfg(any(unix, windows, target_os = "redox", target_os = "wasi", target_os = "hermit"))]
            if let Some(url) = parsed.as_url().filter(|u| u.scheme().eq_ignore_ascii_case("file")) {
                let path = url.to_file_path().map_err(|_| LottieError::Io(format!("invalid file URI: {uri}")))?;
                let mut file = std::fs::File::open(path).map_err(|e| LottieError::Io(e.to_string()))?;
                return self.read(&mut file);
            }
            let mut stream =
                AssetLoader::open(&parsed, None).map_err(|e| LottieError::Io(e.to_string()))?;
            self.read(&mut *stream)
        })();
        if let Err(error) = &result {
            self.fail(error.clone());
        }
        result
    }

    /// Asynchronously fetches a Lottie JSON document through the universal
    /// [`ferroui_base::platform::WebResourceLoader`] (`https:`, `data:`, `file:`, `ferres:`,
    /// `resm:`, or any custom scheme) and parses it, dropping the payload lease immediately.
    pub fn set_request_async(
        self: &Rc<Self>,
        mut request: ferroui_base::platform::WebResourceRequest,
        cancellation_token: &ferroui_base::threading::CancellationToken,
    ) -> ferroui_base::platform::WebResourceFuture<Result<(), LottieError>> {
        *self.uri.borrow_mut() = Some(request.resolved_uri_string());
        request.destination = ferroui_base::platform::ResourceDestination::Vector;
        if request.max_size.is_none() {
            request.max_size = Some(MAX_LOTTIE_BYTES);
        }
        let fut = ferroui_base::platform::WebResourceLoader::load(request, cancellation_token);
        let weak = Rc::downgrade(self);
        Box::pin(async move {
            let outcome = match fut.await {
                Ok(lease) => {
                    let Some(this) = weak.upgrade() else {
                        return Err(LottieError::Io("LottieVisualSource was disposed".into()));
                    };
                    let mut stream = lease.to_stream();
                    let res = this.read(&mut *stream);
                    drop(stream);
                    drop(lease);
                    res
                }
                Err(err) => Err(LottieError::Io(err.to_string())),
            };
            if let (Err(err), Some(this)) = (&outcome, weak.upgrade()) {
                this.fail(err.clone());
            }
            outcome
        })
    }

    /// Asynchronously fetches a Lottie JSON document from `uri` via
    /// [`Self::set_request_async`].
    pub fn set_uri_source_async(
        self: &Rc<Self>,
        uri: &str,
        cancellation_token: &ferroui_base::threading::CancellationToken,
    ) -> ferroui_base::platform::WebResourceFuture<Result<(), LottieError>> {
        *self.uri.borrow_mut() = Some(uri.to_owned());
        let request = match ferroui_base::platform::WebResourceRequest::parse(uri) {
            Ok(req) => req,
            Err(err) => {
                let e = LottieError::Io(err.to_string());
                self.fail(e.clone());
                return Box::pin(async move { Err(e) });
            }
        };
        self.set_request_async(request, cancellation_token)
    }

    /// Creates a [`LottieVisualSource`] and starts loading `uri` asynchronously via
    /// [`Self::set_uri_source_async`].
    pub fn create_from_uri_async(
        uri: &str,
        cancellation_token: &ferroui_base::threading::CancellationToken,
    ) -> ferroui_base::platform::WebResourceFuture<Result<Rc<Self>, LottieError>> {
        let source = Self::new();
        let fut = source.set_uri_source_async(uri, cancellation_token);
        Box::pin(async move {
            fut.await?;
            Ok(source)
        })
    }

    /// `SetSourceAsync`: loads the document from a stream.
    pub fn set_source(&self, stream: &mut dyn Read) -> Result<(), LottieError> {
        let result = self.read(stream);
        if let Err(error) = &result {
            self.fail(error.clone());
        }
        result
    }

    fn read(&self, stream: &mut dyn Read) -> Result<(), LottieError> {
        let mut bytes = Vec::new();
        stream
            .take(MAX_LOTTIE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| LottieError::Io(e.to_string()))?;
        if bytes.len() > MAX_LOTTIE_BYTES {
            return Err(LottieError::TooLarge(bytes.len()));
        }
        let text = std::str::from_utf8(&bytes).map_err(|e| LottieError::Invalid(e.to_string()))?;
        self.set_json(text)
    }

    /// Loads the document `text`.
    pub fn set_json(&self, text: &str) -> Result<(), LottieError> {
        if text.len() > MAX_LOTTIE_BYTES {
            let error = LottieError::TooLarge(text.len());
            self.fail(error.clone());
            return Err(error);
        }
        match Composition::parse(text) {
            Ok(composition) => {
                *self.loaded.borrow_mut() = Some(Rc::new(Loaded {
                    composition,
                    #[cfg(test)]
                    bitmaps: RefCell::new(HashMap::new()),
                }));
                *self.error.borrow_mut() = None;
                self.raise_invalidated();
                Ok(())
            }
            Err(error) => {
                self.fail(error.clone());
                Err(error)
            }
        }
    }

    fn fail(&self, error: LottieError) {
        *self.loaded.borrow_mut() = None;
        *self.error.borrow_mut() = Some(error);
        self.raise_invalidated();
    }

    fn raise_invalidated(&self) {
        for (_, handler) in self.invalidated.snapshot().iter() {
            handler();
        }
    }

    /// Whether a document is loaded.
    pub fn is_loaded(&self) -> bool {
        self.loaded.borrow().is_some()
    }

    /// The error of the last load, if it failed.
    pub fn error(&self) -> Option<LottieError> {
        self.error.borrow().clone()
    }

    /// The frame rate of the document.
    pub fn frame_rate(&self) -> f64 {
        self.loaded
            .borrow()
            .as_ref()
            .map_or(0.0, |l| l.composition.frame_rate)
    }

    /// The markers of the document, with their frames.
    pub fn lottie_markers(&self) -> Vec<LottieMarker> {
        self.loaded
            .borrow()
            .as_ref()
            .map_or_else(Vec::new, |l| l.composition.markers.clone())
    }

    /// The frame of the composition at `progress`.
    pub fn frame_at(&self, progress: f64) -> f64 {
        self.loaded.borrow().as_ref().map_or(0.0, |l| {
            let c = &l.composition;
            c.in_point + (c.out_point - c.in_point) * progress.clamp(0.0, 1.0)
        })
    }

    /// The number of paint operations of the frame at `progress` (fills, strokes and images),
    /// for tests and diagnostics.
    pub fn paint_count(&self, progress: f64) -> usize {
        fn count(nodes: &[crate::evaluate::Node]) -> usize {
            nodes
                .iter()
                .map(|n| match n {
                    crate::evaluate::Node::Group { children, .. } => count(children),
                    _ => 1,
                })
                .sum()
        }
        let loaded = self.loaded.borrow().clone();
        loaded.map_or(0, |l| {
            count(&evaluate(&l.composition, self.frame_at(progress)))
        })
    }
}

#[cfg(test)]
impl LottieVisualSource {
    /// Draws the frame at `progress` into `destination` through a drawing context: the reference
    /// the tests check the evaluation of the document with.
    pub(crate) fn draw_frame(&self, context: &mut DrawingContext<'_>, progress: f64, destination: Rect) {
        let Some(loaded) = self.loaded.borrow().clone() else {
            return;
        };
        let c = &loaded.composition;
        if destination.width <= 0.0 || destination.height <= 0.0 {
            return;
        }
        let nodes = evaluate(c, self.frame_at(progress));
        let placement =
            Matrix::create_scale(destination.width / c.width, destination.height / c.height)
                * Matrix::create_translation(destination.x, destination.y);
        let clip = context.push_clip(destination);
        let transform = context.push_transform(placement);
        draw(&nodes, context, &*loaded);
        context.pop(transform);
        context.pop(clip);
    }
}

impl IAnimatedVisualSource for LottieVisualSource {
    fn size(&self) -> Size {
        self.loaded
            .borrow()
            .as_ref()
            .map_or_else(Size::default, |l| {
                Size::new(l.composition.width, l.composition.height)
            })
    }

    fn duration(&self) -> Duration {
        self.loaded.borrow().as_ref().map_or(Duration::ZERO, |l| {
            let c = &l.composition;
            Duration::from_secs_f64(((c.out_point - c.in_point) / c.frame_rate).max(0.0))
        })
    }

    fn try_create_animated_visual(&self, compositor: &Rc<Compositor>) -> Option<Box<dyn IAnimatedVisual>> {
        let loaded = self.loaded.borrow().clone()?;
        let root = crate::compile::compile(&loaded.composition, compositor);
        Some(Box::new(AnimatedVisual::new(root, self.size(), self.duration())))
    }

    fn as_markers(&self) -> Option<&dyn IAnimatedVisualSource2> {
        Some(self)
    }

    fn as_dynamic(&self) -> Option<&dyn IDynamicAnimatedVisualSource> {
        Some(self)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IAnimatedVisualSource2 for LottieVisualSource {
    fn markers(&self) -> Vec<(String, f64)> {
        let Some(loaded) = self.loaded.borrow().clone() else {
            return Vec::new();
        };
        let c = &loaded.composition;
        let length = c.out_point - c.in_point;
        c.markers
            .iter()
            .map(|m| {
                (
                    m.name.clone(),
                    ((m.start_frame - c.in_point) / length).clamp(0.0, 1.0),
                )
            })
            .collect()
    }
}

impl IDynamicAnimatedVisualSource for LottieVisualSource {
    fn animated_visual_invalidated(&self, handler: Rc<dyn Fn()>) -> u64 {
        self.invalidated.add(handler)
    }

    fn remove_animated_visual_invalidated(&self, token: u64) {
        self.invalidated.remove(token);
    }
}
