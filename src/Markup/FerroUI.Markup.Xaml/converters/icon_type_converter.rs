//! Port of `Converters/IconTypeConverter.cs`.

use super::bitmap_type_converter::{asset_uri, is_decode_failure, local_file_path, log_undecoded};
use super::type_converter::{service_provider_of, type_converter_markup};
use super::{ITypeDescriptorContext, TypeConverter};
use crate::{ServiceProviderExtensions, XamlLoadError};
use ferroui_base::data::core::ValueType;
use ferroui_base::media::imaging::Bitmap;
use ferroui_base::media::IImage;
use ferroui_base::platform::IAssetLoader;
use ferroui_base::utilities::CultureInfo;
use ferroui_base::{BoxedValue, FerroLocator, LocatorExtensions};
use ferroui_controls::WindowIcon;
use std::rc::Rc;

/// Converts text (the path of a file or the URI of an asset) or a bitmap to
/// a window icon.
pub struct IconTypeConverter;

fn io_error(e: std::io::Error) -> XamlLoadError {
    XamlLoadError::with_inner(e.to_string(), e)
}

impl IconTypeConverter {
    /// The icon of `s`, or `None` (logged) when its bytes do not decode: a window or a tray
    /// icon then has no icon, and the application starts.
    fn create_icon_from_path(
        context: Option<&Rc<dyn ITypeDescriptorContext>>,
        s: &str,
    ) -> Result<Option<Rc<WindowIcon>>, XamlLoadError> {
        let uri = asset_uri(s)?;

        let loaded = match local_file_path(&uri) {
            Some(path) => WindowIcon::from_file(&path),
            None => {
                let assets = FerroLocator::current().get_required_service::<dyn IAssetLoader>();
                let base_uri = service_provider_of(context).and_then(|sp| sp.get_context_base_uri());
                let mut stream = assets.open(&uri, base_uri.as_ref()).map_err(io_error)?;
                WindowIcon::from_stream(&mut *stream)
            }
        };
        match loaded {
            Ok(icon) => Ok(Some(icon)),
            Err(error) if is_decode_failure(&error) => {
                log_undecoded("icon", s, &error);
                Ok(None)
            }
            Err(error) => Err(io_error(error)),
        }
    }
}

impl TypeConverter for IconTypeConverter {
    fn can_convert_from(&self, _context: Option<&Rc<dyn ITypeDescriptorContext>>, source_type: ValueType) -> bool {
        source_type.is_string()
    }

    fn convert_from(
        &self,
        context: Option<&Rc<dyn ITypeDescriptorContext>>,
        _culture: Option<&CultureInfo>,
        value: Option<&BoxedValue>,
    ) -> Result<Option<BoxedValue>, XamlLoadError> {
        if let Ok(path) = super::type_converter::text_of(value) {
            return Ok(Self::create_icon_from_path(context, path)?.map(|icon| Rc::new(icon) as BoxedValue));
        }

        let image = value.and_then(|v| v.downcast_ref::<Rc<dyn IImage>>());
        if let Some(bitmap) = image.and_then(|image| image.as_any().downcast_ref::<Bitmap>()) {
            return Ok(Some(Rc::new(WindowIcon::from_bitmap(bitmap))));
        }

        Err(XamlLoadError::with_message("Specified method is not supported."))
    }
}

type_converter_markup!(IconTypeConverter);
