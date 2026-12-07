//! Port of `Converters/BitmapTypeConverter.cs`.

use super::type_converter::{service_provider_of, text_of, type_converter_markup};
use super::{ITypeDescriptorContext, TypeConverter};
use crate::{ServiceProviderExtensions, XamlLoadError};
use ferroui_base::data::core::ValueType;
use ferroui_base::logging::{LogArea, LogEventLevel, Logger};
use ferroui_base::media::imaging::{Bitmap, BitmapImage};
use ferroui_base::media::IImage;
use ferroui_base::platform::IAssetLoader;
use ferroui_base::utilities::{CultureInfo, Uri, UriExtensions, UriRef};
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

/// Whether `s` is an `http:` or `https:` URL: an image the network gives, loaded asynchronously
/// by a bitmap image (#1906) rather than read while the document loads.
pub(crate) fn is_web_url(s: &str) -> bool {
    let starts_with = |prefix: &[u8]| s.as_bytes().get(..prefix.len()).is_some_and(|head| head.eq_ignore_ascii_case(prefix));
    starts_with(b"http://") || starts_with(b"https://")
}

impl BitmapTypeConverter {
    /// The bitmap of `s`, or `None` (logged) when its bytes do not decode.
    pub(crate) fn load(context: Option<&Rc<dyn ITypeDescriptorContext>>, s: &str) -> Result<Option<Bitmap>, XamlLoadError> {
        let uri = asset_uri(s)?;

        let loaded = match local_file_path(&uri) {
            Some(path) => Bitmap::from_file(&path),
            None => {
                let assets = FerroLocator::current().get_required_service::<dyn IAssetLoader>();
                let base_uri = service_provider_of(context).and_then(|sp| sp.get_context_base_uri());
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
    ///
    /// An `http:` or `https:` URL converts to a bitmap image (`Rc<dyn IImage>`) that loads it
    /// asynchronously when it is shown (#1906); it is an image source only, not the source of an
    /// image brush.
    fn convert_from(
        &self,
        context: Option<&Rc<dyn ITypeDescriptorContext>>,
        _culture: Option<&CultureInfo>,
        value: Option<&BoxedValue>,
    ) -> Result<Option<BoxedValue>, XamlLoadError> {
        let text = text_of(value)?;
        if is_web_url(text) {
            let uri = Uri::absolute(text).map_err(|e| XamlLoadError::with_inner(e.to_string(), e))?;
            let image: Rc<dyn IImage> = BitmapImage::with_uri_source(uri).into();
            return Ok(Some(Rc::new(image)));
        }
        let Some(bitmap) = Self::load(context, text)? else { return Ok(None) };
        let bitmap: Rc<Bitmap> = Rc::new(bitmap);
        Ok(Some(Rc::new(bitmap)))
    }
}

type_converter_markup!(BitmapTypeConverter);
