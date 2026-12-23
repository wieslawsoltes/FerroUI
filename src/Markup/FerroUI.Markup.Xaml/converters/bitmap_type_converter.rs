//! Port of `Converters/BitmapTypeConverter.cs`.

use super::type_converter::{service_provider_of, text_of, type_converter_markup};
use super::{ITypeDescriptorContext, TypeConverter};
use crate::{ServiceProviderExtensions, XamlLoadError};
use ferroui_base::data::core::ValueType;
use ferroui_base::logging::{LogArea, LogEventLevel, Logger};
use ferroui_base::media::imaging::{AsyncBitmapImage, AsyncImageOptions, Bitmap};
use ferroui_base::platform::{
    IAssetLoader, ResourceDestination, WebResourceLoader, WebResourceRequest, ASSET_SCHEME,
};
use ferroui_base::utilities::{CultureInfo, UriExtensions, UriRef};
use ferroui_base::{BoxedValue, FerroLocator, LocatorExtensions};
use std::rc::Rc;

/// Converts text to a bitmap: the path of a file or the URI of an asset,
/// which may be relative to the base URI of the document.
pub struct BitmapTypeConverter;

/// `s.StartsWith("/") ? new Uri(s, Relative) : new Uri(s, RelativeOrAbsolute)`: the
/// rule of [`UriRef::parse`].
pub(crate) fn asset_uri(s: &str) -> Result<UriRef, XamlLoadError> {
    UriRef::parse(s).map_err(|e| XamlLoadError::with_inner(e.to_string(), e))
}

/// The path of an absolute file URL, `None` for every other reference.
pub(crate) fn local_file_path(uri: &UriRef) -> Option<String> {
    uri.as_url().filter(|url| url.scheme() == "file").map(UriExtensions::get_unescape_absolute_path)
}

fn io_error(e: std::io::Error) -> XamlLoadError {
    XamlLoadError::with_inner(e.to_string(), e)
}

/// Whether loading an image failed in its decoding: the bytes were read, and the backend found
/// them damaged or in a format it does not decode. A file or an asset that cannot be read is
/// another error.
pub(crate) fn is_decode_failure(error: &std::io::Error) -> bool {
    matches!(error.kind(), std::io::ErrorKind::InvalidData | std::io::ErrorKind::Unsupported)
}

/// Logs that the image `source` of a `what` was not decoded (`error`): the property it sets
/// keeps no image, and the document loads on. Every backend does this, so that an image a
/// backend does not decode leaves a hole rather than stopping the application at start-up.
pub(crate) fn log_undecoded(what: &str, source: &str, error: &std::io::Error) {
    if let Some(log) = Logger::try_get(LogEventLevel::Warning, LogArea::VISUAL) {
        log.log_with_values(None, "The {What} {Source} was not decoded and is left out: {Error}", &[&what, &source, error]);
    }
}

impl BitmapTypeConverter {
    /// The bitmap of `s`, or `None` (logged) when its bytes do not decode.
    pub(crate) fn load(context: Option<&Rc<dyn ITypeDescriptorContext>>, s: &str) -> Result<Option<Bitmap>, XamlLoadError> {
        let uri = asset_uri(s)?;

        let path = local_file_path(&uri);
        let base_uri = if path.is_none() {
            service_provider_of(context).and_then(|sp| sp.get_context_base_uri())
        } else {
            None
        };
        #[cfg(any(unix, windows, target_os = "redox", target_os = "wasi", target_os = "hermit"))]
        let path = path.or_else(|| {
            base_uri.as_ref().filter(|base| base.scheme() == "file")
                .and_then(|base| UriExtensions::ensure_absolute(&uri, Some(base)).ok())
                .and_then(|url| url.to_file_path().ok())
                .map(|path| path.to_string_lossy().into_owned())
        });

        let loaded = match path {
            Some(path) => Bitmap::from_file(&path),
            None => {
                let assets = FerroLocator::current().get_required_service::<dyn IAssetLoader>();
                let mut stream = assets.open(&uri, base_uri.as_ref()).map_err(io_error)?;
                Bitmap::from_stream(&mut *stream)
            }
        };
        match loaded {
            Ok(bitmap) => Ok(Some(bitmap)),
            Err(error) if is_decode_failure(&error) => {
                log_undecoded("bitmap", s, &error);
                Ok(None)
            }
            Err(error) => Err(io_error(error)),
        }
    }
}

impl TypeConverter for BitmapTypeConverter {
    fn can_convert_from(&self, _context: Option<&Rc<dyn ITypeDescriptorContext>>, source_type: ValueType) -> bool {
        source_type.is_string()
    }

    /// The bitmap as its own handle (`Rc<Bitmap>`), which casts to the image handle
    /// (`Rc<dyn IImage>`) image properties hold and to the source of an image brush
    /// (`Rc<dyn IImageBrushSource>`), as the bitmap class of the managed original
    /// implements both. An image whose bytes do not decode converts to null, with a warning in
    /// the log: the property keeps no image.
    fn convert_from(
        &self,
        context: Option<&Rc<dyn ITypeDescriptorContext>>,
        _culture: Option<&CultureInfo>,
        value: Option<&BoxedValue>,
    ) -> Result<Option<BoxedValue>, XamlLoadError> {
        let s = text_of(value)?;
        let uri = asset_uri(s)?;
        let base_uri = service_provider_of(context).and_then(|sp| sp.get_context_base_uri());

        let trimmed = s.trim();
        let is_data = trimmed.len() >= 5 && trimmed[..5].eq_ignore_ascii_case("data:");
        let is_file = local_file_path(&uri).is_some()
            || base_uri.as_ref().is_some_and(|b| b.scheme() == "file");
        let is_embedded_asset = match &uri {
            UriRef::Absolute(url) => {
                url.scheme().eq_ignore_ascii_case(ASSET_SCHEME) || url.scheme().eq_ignore_ascii_case("resm")
            }
            UriRef::Relative(_) => base_uri.as_ref().is_none_or(|b| {
                b.scheme().eq_ignore_ascii_case(ASSET_SCHEME) || b.scheme().eq_ignore_ascii_case("resm")
            }),
        };

        if !is_file && !is_embedded_asset {
            let request = WebResourceRequest::new(uri)
                .with_base_uri(base_uri)
                .with_destination(ResourceDestination::Image);
            let async_supported = is_data
                || WebResourceLoader::try_current().is_some_and(|loader| loader.can_load(&request));
            if async_supported {
                let image: Rc<AsyncBitmapImage> =
                    AsyncBitmapImage::from_request(request, AsyncImageOptions::default());
                return Ok(Some(Rc::new(image)));
            }
        }

        let Some(bitmap) = Self::load(context, s)? else { return Ok(None) };
        let bitmap: Rc<Bitmap> = Rc::new(bitmap);
        Ok(Some(Rc::new(bitmap)))
    }
}

type_converter_markup!(BitmapTypeConverter);
