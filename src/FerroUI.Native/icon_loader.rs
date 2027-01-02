use ferroui_platform_core::{FerroLocator, LocatorExtensions};
use ferroui_rendering_contracts::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions};
use ferroui_rendering_contracts::platform::{IPlatformRenderInterface, SharedBitmapImpl};
use ferroui_windowing_contracts::platform::{IPlatformIconLoader, IWindowIconImpl};
use std::io;
use std::rc::Rc;

// OSX doesn't have a concept of *window* icon.
// Icons in the title bar are only shown if there is
// an opened file (on disk) associated with the current window
// see https://stackoverflow.com/a/7038671/2231814
#[derive(Default)]
pub struct IconLoader {
    render_interface: Option<Rc<dyn IPlatformRenderInterface>>,
}

impl IconLoader {
    /// Creates an icon loader without a pinned render interface.
    pub fn new() -> Self {
        Self { render_interface: None }
    }

    /// Creates an icon loader bound explicitly to `render_interface` for
    /// locator-free multi-instance isolation.
    pub fn with_render_interface(render_interface: Rc<dyn IPlatformRenderInterface>) -> Self {
        Self { render_interface: Some(render_interface) }
    }

    fn resolve_render_interface(&self) -> io::Result<Rc<dyn IPlatformRenderInterface>> {
        self.render_interface
            .clone()
            .or_else(|| FerroLocator::current().get_service::<dyn IPlatformRenderInterface>())
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::Unsupported,
                    "no IPlatformRenderInterface configured for IconLoader; pass one via IconLoader::with_render_interface",
                )
            })
    }
}

struct IconStub {
    bitmap: std::sync::Arc<SharedBitmapImpl>,
}

impl IWindowIconImpl for IconStub {
    fn save(&self, output_stream: &mut dyn io::Write) -> io::Result<()> {
        self.bitmap.save(output_stream, &BitmapEncoderOptions::Png(PngBitmapEncoderOptions::DEFAULT))
    }
}

impl IPlatformIconLoader for IconLoader {
    fn load_icon_from_file(&self, file_name: &str) -> io::Result<Rc<dyn IWindowIconImpl>> {
        Ok(Rc::new(IconStub { bitmap: self.resolve_render_interface()?.load_bitmap_from_file(file_name)? }))
    }

    fn load_icon_from_stream(&self, stream: &mut dyn io::Read) -> io::Result<Rc<dyn IWindowIconImpl>> {
        Ok(Rc::new(IconStub { bitmap: self.resolve_render_interface()?.load_bitmap(stream)? }))
    }

    /// # Panics
    /// Panics when the bitmap cannot be encoded to PNG, where the
    /// reference implementation throws.
    fn load_icon_from_bitmap(&self, bitmap: std::sync::Arc<SharedBitmapImpl>) -> Rc<dyn IWindowIconImpl> {
        if let Ok(render_interface) = self.resolve_render_interface() {
            let mut ms = Vec::new();
            if let Err(error) = bitmap.save(&mut ms, &BitmapEncoderOptions::Png(PngBitmapEncoderOptions::DEFAULT)) {
                panic!("Unable to save the icon bitmap: {error}");
            }
            match render_interface.load_bitmap(&mut io::Cursor::new(ms)) {
                Ok(reloaded) => return Rc::new(IconStub { bitmap: reloaded }),
                Err(error) => panic!("Unable to load the icon bitmap: {error}"),
            }
        }
        Rc::new(IconStub { bitmap })
    }
}
