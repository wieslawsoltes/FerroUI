//! Port of `App.xaml.cs`: the class of the document `App.xaml`.

use crate::main_view::MainView;
use crate::main_window::MainWindow;
use crate::markup::xaml_class;
use crate::models::CatalogTheme;
use crate::view_models::{ApplicationViewModel, MainWindowViewModel};
use ferroui_base::controls::ResourceKey;
use ferroui_base::media::{FontFallback, FontFamily, UnicodeRange, UnicodeRangeSegment};
use ferroui_base::metadata::from_markup_value;
use ferroui_base::styling::{IStyle, Style, Styles, ThemeVariant};
use ferroui_base::utilities::EventArgs;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, instantiate, BoxedValue, FerroObjectImpl, Ref,
};
use ferroui_controls::application_lifetimes::IActivatableLifetime;
use ferroui_controls::{
    Application, ApplicationImpl, ApplicationImplExt, Control, ItemsSource, NativeDock, NativeMenuItem, NewApplication,
    Page, PageNavigationHost, Window,
};
#[cfg(feature = "classic-themes")]
use ferroui_themes_fluent::FluentTheme;
#[cfg(feature = "classic-themes")]
use ferroui_themes_simple::SimpleTheme;
use ferroui_themes_winui::WinUITheme;
#[cfg(feature = "macos-theme")]
use ferroui_themes_macos::MacOSTheme;
#[cfg(feature = "material-theme")]
use ferroui_themes_material::MaterialTheme;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The symbol font of the WinUI controls in the catalog: Segoe Fluent Icons where the system has
/// it, else the catalog's own font of the same code points.
const SYMBOL_FONT_FAMILY: &str = "Segoe Fluent Icons, Segoe MDL2 Assets, ferres://ControlCatalog/Assets/Fonts/FerroUICatalogSymbols.ttf#FerroUI Catalog Symbols";

/// The application of the catalog.
#[repr(C)]
pub struct App {
    base: Application,
    theme_styles_container: Ref<Styles>,
    /// The themes of the original, with the feature `classic-themes` only (`ClassicThemes.xaml`).
    #[cfg(feature = "classic-themes")]
    fluent_theme: RefCell<Option<Ref<FluentTheme>>>,
    #[cfg(feature = "classic-themes")]
    simple_theme: RefCell<Option<Ref<SimpleTheme>>>,
    /// The WinUI theme of the port (`CatalogTheme::WinUI`), not in the original.
    winui_theme: RefCell<Option<Ref<WinUITheme>>>,
    #[cfg(feature = "macos-theme")]
    macos_theme: RefCell<Option<Ref<MacOSTheme>>>,
    #[cfg(feature = "material-theme")]
    material_theme: RefCell<Option<Ref<MaterialTheme>>>,
    color_picker_fluent: RefCell<Option<Rc<dyn IStyle>>>,
    #[cfg(feature = "classic-themes")]
    color_picker_simple: RefCell<Option<Rc<dyn IStyle>>>,
    tree_data_grid_fluent: RefCell<Option<Rc<dyn IStyle>>>,
    /// The WinUI styles of the inking controls (`ferroui-controls-inking`), not in the original.
    inking_winui: RefCell<Option<Rc<dyn IStyle>>>,
    /// The styles of the contextual help and wizard controls, and of the print preview and the
    /// managed print dialog, for the WinUI and the Fluent theme (the pages HelpCard, HelpOverlay,
    /// Wizard, Printing and PrintPreview), not in the original.
    guidance_winui: RefCell<Option<Rc<dyn IStyle>>>,
    guidance_fluent: RefCell<Option<Rc<dyn IStyle>>>,
    #[cfg(feature = "classic-themes")]
    guidance_simple: RefCell<Option<Rc<dyn IStyle>>>,
    #[cfg(feature = "classic-themes")]
    tree_data_grid_generic: RefCell<Option<Rc<dyn IStyle>>>,
    /// Not in the original: the control themes of the NavigationView shell and of its Frame for the
    /// Fluent and the Simple theme, which have none (`ClassicShell/Fluent.xaml`,
    /// `ClassicShell/Simple.xaml`).
    #[cfg(feature = "classic-themes")]
    classic_shell_fluent: RefCell<Option<Rc<dyn IStyle>>>,
    #[cfg(feature = "classic-themes")]
    classic_shell_simple: RefCell<Option<Rc<dyn IStyle>>>,
    dock_menu_item_count: Cell<i32>,
    prev_theme: Cell<CatalogTheme>,
    /// Not in the original: the theme variant the main view requests when it is loaded
    /// (`Default`, following the platform, unless a start option selected another).
    initial_theme_variant: RefCell<ThemeVariant>,
    /// Not in the original: the active render backend, the backends built into the host, and the
    /// optional callback the desktop host registers to relaunch with another backend.
    renderer_name: RefCell<Option<String>>,
    available_renderers: RefCell<Vec<String>>,
    renderer_switcher: RefCell<Option<Rc<dyn Fn(&str)>>>,
}

ferro_class!(App: Application);
ferro_class_info!(App {
    new: App::new,
    markup: {
        methods: [
            fn OnDockNewWindowClicked(Option<BoxedValue>, EventArgs) =>
                |this: &Ref<App>, sender: Option<BoxedValue>, e: EventArgs| this.on_dock_new_window_clicked(&sender, &e),
            fn OnDockShowMainWindowClicked(Option<BoxedValue>, EventArgs) =>
                |this: &Ref<App>, sender: Option<BoxedValue>, e: EventArgs| {
                    this.on_dock_show_main_window_clicked(&sender, &e)
                },
            fn OnDockAddItemClicked(Option<BoxedValue>, EventArgs) =>
                |this: &Ref<App>, sender: Option<BoxedValue>, e: EventArgs| this.on_dock_add_item_clicked(&sender, &e),
        ],
        fields: [
            CurrentTheme: CatalogTheme => App::current_theme,
            AvailableThemes: ItemsSource => App::available_themes,
        ],
    },
});
ferro_impl_classes!(App: FerroObjectImpl);
xaml_class!(App, "/App.xaml");

impl NewApplication for App {
    fn new_application() -> Ref<Self> {
        Self::new()
    }
}

#[ferroui_base::ferro_override]
impl ApplicationImpl for App {
    fn initialize(this: &Self) {
        this.styles().add(this.theme_styles_container.clone());

        this.load_document();

        // The resources of the themes of the original (`ClassicThemes.xaml`), which `App.xaml` of
        // the original declares itself: with the feature `classic-themes` only. The dictionary is
        // merged into the resources of the application, and its entries are read from it
        // (`Resources[key]` reads the entries of a dictionary itself, not of the ones it merges).
        #[cfg(feature = "classic-themes")]
        {
            let classic_themes = crate::ClassicThemes::new().upcast::<ferroui_base::controls::ResourceDictionary>();
            let resource = |key: &str| classic_themes.try_get_value(&ResourceKey::String(key.into())).flatten();
            *this.fluent_theme.borrow_mut() = from_markup_value::<Ref<FluentTheme>>(&resource("FluentTheme"));
            *this.simple_theme.borrow_mut() = from_markup_value::<Ref<SimpleTheme>>(&resource("SimpleTheme"));
            *this.color_picker_simple.borrow_mut() = from_markup_value::<Rc<dyn IStyle>>(&resource("ColorPickerSimple"));
            *this.tree_data_grid_generic.borrow_mut() = from_markup_value::<Rc<dyn IStyle>>(&resource("TreeDataGridGeneric"));
            *this.classic_shell_fluent.borrow_mut() = from_markup_value::<Rc<dyn IStyle>>(&resource("ClassicShellFluent"));
            *this.classic_shell_simple.borrow_mut() = from_markup_value::<Rc<dyn IStyle>>(&resource("ClassicShellSimple"));
            *this.guidance_simple.borrow_mut() = Self::styles_of(&[resource("ContextHelpSimple"), resource("WizardSimple"), resource("PrintingSimple")]);
            this.resources().merged_dictionaries().add(classic_themes.into());
        }
        *this.winui_theme.borrow_mut() = from_markup_value::<Ref<WinUITheme>>(&this.resource("WinUITheme"));
        #[cfg(feature = "macos-theme")]
        {
            // The independently compiled theme supplies all templates from its own XAML assembly.
            *this.macos_theme.borrow_mut() = Some(MacOSTheme::new());
        }
        #[cfg(feature = "material-theme")]
        {
            // Compiled from its own XAML assembly; its Roboto comes from `with_material_fonts`.
            *this.material_theme.borrow_mut() = Some(MaterialTheme::new());
        }
        *this.color_picker_fluent.borrow_mut() = from_markup_value::<Rc<dyn IStyle>>(&this.resource("ColorPickerFluent"));
        *this.tree_data_grid_fluent.borrow_mut() = from_markup_value::<Rc<dyn IStyle>>(&this.resource("TreeDataGridFluent"));
        *this.inking_winui.borrow_mut() = from_markup_value::<Rc<dyn IStyle>>(&this.resource("InkingWinUI"));
        *this.guidance_winui.borrow_mut() =
            Self::styles_of(&[this.resource("ContextHelpWinUI"), this.resource("WizardWinUI"), this.resource("PrintingWinUI")]);
        *this.guidance_fluent.borrow_mut() =
            Self::styles_of(&[this.resource("ContextHelpFluent"), this.resource("WizardFluent"), this.resource("PrintingFluent")]);

        // Not in the original: the symbol font of the WinUI controls (SymbolIcon, FontIcon and the
        // glyphs of InfoBar, RatingControl, NavigationView...; docs/porting/winui-controls.md,
        // section 5.2). The themes name Segoe Fluent Icons, which only Windows has; the catalog
        // falls back to its own FerroUI Catalog Symbols, which has the glyphs its pages use at the
        // same code points (scripts/winui-controls/catalog_symbol_font.py). Resources of the
        // application come before those of the themes.
        if let Ok(family) = ferroui_base::media::FontFamily::parse(SYMBOL_FONT_FAMILY) {
            this.resources().add("SymbolThemeFontFamily", Some(Rc::new(family) as ferroui_base::BoxedValue));
        }

        // The port starts the catalog in its WinUI theme (not in the original, which starts in the
        // Fluent theme); with the feature `classic-themes` the settings page and
        // `FERROUI_CATALOG_THEME` select the others.
        Self::set_catalog_themes(CatalogTheme::WinUI);
    }

    fn on_framework_initialization_completed(this: &Self) {
        let lifetime = this.application_lifetime();
        if let Some(desktop_lifetime) = lifetime.as_ref().and_then(|l| l.as_classic_desktop_style_application_lifetime()) {
            #[cfg(all(feature = "hot-reload", debug_assertions))]
            desktop_lifetime.exit(Rc::new(|_| crate::hot_reload::shutdown())).detach();
            desktop_lifetime.set_main_window(Some(Self::create_main_window()));
        } else if let Some(single_view_factory_application_lifetime) =
            lifetime.as_ref().and_then(|l| l.as_activity_application_lifetime())
        {
            single_view_factory_application_lifetime.set_main_view_factory(Some(Rc::new(Self::create_main_view_host)));
        } else if let Some(single_view_lifetime) = lifetime.as_ref().and_then(|l| l.as_single_view_application_lifetime())
        {
            single_view_lifetime.set_main_view(Some(Self::create_main_view_host()));
        }

        if let Some(activatable_application_lifetime) = this.try_get::<dyn IActivatableLifetime>() {
            activatable_application_lifetime
                .activated(Rc::new(|args| println!("App activated: {:?}", args.kind())));
            activatable_application_lifetime
                .deactivated(Rc::new(|args| println!("App deactivated: {:?}", args.kind())));
        }

        Self::parent_on_framework_initialization_completed(this);
    }
}

impl App {
    pub fn construct() -> Self {
        Self {
            base: Application::construct(),
            theme_styles_container: Styles::new(),
            #[cfg(feature = "classic-themes")]
            fluent_theme: RefCell::new(None),
            #[cfg(feature = "classic-themes")]
            simple_theme: RefCell::new(None),
            winui_theme: RefCell::new(None),
            #[cfg(feature = "macos-theme")]
            macos_theme: RefCell::new(None),
            #[cfg(feature = "material-theme")]
            material_theme: RefCell::new(None),
            color_picker_fluent: RefCell::new(None),
            #[cfg(feature = "classic-themes")]
            color_picker_simple: RefCell::new(None),
            tree_data_grid_fluent: RefCell::new(None),
            inking_winui: RefCell::new(None),
            guidance_winui: RefCell::new(None),
            guidance_fluent: RefCell::new(None),
            #[cfg(feature = "classic-themes")]
            guidance_simple: RefCell::new(None),
            #[cfg(feature = "classic-themes")]
            tree_data_grid_generic: RefCell::new(None),
            #[cfg(feature = "classic-themes")]
            classic_shell_fluent: RefCell::new(None),
            #[cfg(feature = "classic-themes")]
            classic_shell_simple: RefCell::new(None),
            dock_menu_item_count: Cell::new(0),
            prev_theme: Cell::new(CatalogTheme::WinUI),
            initial_theme_variant: RefCell::new(ThemeVariant::default()),
            renderer_name: RefCell::new(None),
            available_renderers: RefCell::new(Vec::new()),
            renderer_switcher: RefCell::new(None),
        }
    }

    /// One style made of the styles `values` (resources of a dictionary), in their order.
    fn styles_of(values: &[Option<BoxedValue>]) -> Option<Rc<dyn IStyle>> {
        let styles = Styles::new();
        for value in values {
            styles.add(from_markup_value::<Rc<dyn IStyle>>(value)?);
        }
        Some(styles.into())
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate(Self::construct());
        this.set_data_context(Some(ApplicationViewModel::new() as BoxedValue));
        this
    }

    /// The rooted asset path of the dictionary `App.xaml` merges.
    pub const CUSTOM_THEMES_PATH: &'static str = "/CustomThemes.xaml";

    /// `FerroXamlLoader.Load(this)`: populates the application from the
    /// compiled markup of `App.xaml`, which the build links to the dictionary
    /// it includes (`CustomThemes.xaml`) and to the styles of the colour picker.
    #[cfg(not(feature = "runtime-markup"))]
    pub(crate) fn load_document(&self) {
        crate::register_types();
        self.initialize_component();
    }

    /// `FerroXamlLoader.Load(this)`: populates the application from
    /// `App.xaml`, with the dictionary it includes (`CustomThemes.xaml`), with
    /// the run-time loader.
    #[cfg(feature = "runtime-markup")]
    pub(crate) fn load_document(&self) {
        use crate::markup::{describe, try_load_document_group};
        crate::register_types();
        // The styles of the colour picker `App.xaml` includes stay run-time includes of a
        // document loaded at run time, so the application makes the run-time loader the
        // loader of such documents; the include then loads the compiled markup of the
        // library through its loader table.
        ferroui_markup_xaml_loader::FerroRuntimeXamlLoader::register();
        let root: BoxedValue = Rc::new(self.to_ref());
        let result = try_load_document_group(Self::DOCUMENT_PATH, Some(root), &[Self::CUSTOM_THEMES_PATH]).map(|_| ());
        if let Err(error) = result {
            panic!("{}: {}", Self::DOCUMENT_PATH, describe(&error));
        }
    }

    /// `Resources[key]`.
    pub(crate) fn resource(&self, key: &str) -> Option<BoxedValue> {
        self.resources().try_get_value(&ResourceKey::String(key.into())).flatten()
    }

    /// `new MainWindow { DataContext = new MainWindowViewModel() }`.
    fn create_main_window() -> Ref<Window> {
        let window = MainWindow::new();
        window.set_data_context(Some(MainWindowViewModel::new() as BoxedValue));
        window.upcast()
    }

    /// `new PageNavigationHost { Page = new MainView { DataContext = new MainWindowViewModel() } }`.
    fn create_main_view_host() -> Ref<Control> {
        let page = MainView::new();
        page.set_data_context(Some(MainWindowViewModel::new() as BoxedValue));
        let host = PageNavigationHost::new();
        host.set_page(page.upcast::<Page>());
        host.upcast()
    }

    pub fn on_dock_new_window_clicked(&self, _sender: &Option<BoxedValue>, _e: &EventArgs) {
        let lifetime = self.application_lifetime();
        if lifetime.as_ref().and_then(|l| l.as_classic_desktop_style_application_lifetime()).is_some() {
            let window = MainWindow::new();
            window.show();
        }
    }

    pub fn on_dock_show_main_window_clicked(&self, _sender: &Option<BoxedValue>, _e: &EventArgs) {
        let lifetime = self.application_lifetime();
        if let Some(desktop_lifetime) = lifetime.as_ref().and_then(|l| l.as_classic_desktop_style_application_lifetime()) {
            if let Some(main_window) = desktop_lifetime.main_window() {
                main_window.activate();
            }
        }
    }

    pub fn on_dock_add_item_clicked(&self, _sender: &Option<BoxedValue>, _e: &EventArgs) {
        let dock_menu = NativeDock::get_menu(self);
        if let Some(dock_menu) = dock_menu {
            self.dock_menu_item_count.set(self.dock_menu_item_count.get() + 1);
            let item = NativeMenuItem::with_header(&format!("New item {}", self.dock_menu_item_count.get()));
            {
                let dock_menu = dock_menu.downgrade();
                item.click(move |item| {
                    if let Some(dock_menu) = dock_menu.upgrade() {
                        dock_menu.items().remove(&item.to_ref().upcast());
                    }
                }).detach();
            }
            dock_menu.items().insert(0, item.upcast());
        }
    }

    /// The current application as the application of the catalog.
    fn current_app() -> Ref<App> {
        Application::current()
            .and_then(|application| application.cast::<App>())
            .expect("the current application is the application of the catalog")
    }

    /// Not in the original: selects the theme variant the main view requests when it is loaded
    /// (the desktop entry point's `FERROUI_CATALOG_THEME_VARIANT`).
    pub fn select_initial_theme_variant(variant: ThemeVariant) {
        *Self::current_app().initial_theme_variant.borrow_mut() = variant;
    }

    /// The theme variant of [`select_initial_theme_variant`](Self::select_initial_theme_variant).
    pub fn initial_theme_variant() -> ThemeVariant {
        Self::current_app().initial_theme_variant.borrow().clone()
    }

    /// Not in the original: records the active render backend, the backends compiled into the host,
    /// and an optional callback that restarts the host with another backend.
    pub fn configure_renderers(
        current: impl Into<String>,
        available: Vec<String>,
        switcher: Option<Rc<dyn Fn(&str)>>,
    ) {
        let app = Self::current_app();
        *app.renderer_name.borrow_mut() = Some(current.into());
        *app.available_renderers.borrow_mut() = available;
        *app.renderer_switcher.borrow_mut() = switcher;
    }

    /// Not in the original: the display name of the active render backend, when the host reported it.
    pub fn current_renderer() -> Option<String> {
        Application::current()
            .and_then(|application| application.cast::<App>())
            .and_then(|app| app.renderer_name.borrow().clone())
    }

    /// Not in the original: the render backends compiled into the host.
    pub fn available_renderers() -> Vec<String> {
        Application::current()
            .and_then(|application| application.cast::<App>())
            .map(|app| app.available_renderers.borrow().clone())
            .unwrap_or_default()
    }

    /// Not in the original: asks the host to switch to `renderer` when it differs from the active one.
    pub fn switch_renderer(renderer: &str) -> bool {
        let Some(app) = Application::current().and_then(|application| application.cast::<App>()) else {
            return false;
        };
        if app.renderer_name.borrow().as_deref() == Some(renderer) {
            return false;
        }
        let switcher = app.renderer_switcher.borrow().clone();
        if let Some(switcher) = switcher {
            switcher(renderer);
            return true;
        }
        false
    }

    /// Not in the original: the high-contrast variant of the current theme (that of the macOS or
    /// the Material theme when it is selected, else that of the WinUI theme).
    pub fn high_contrast_variant() -> ThemeVariant {
        #[cfg(feature = "macos-theme")]
        if Self::current_theme() == CatalogTheme::MacOS {
            return MacOSTheme::high_contrast();
        }
        #[cfg(feature = "material-theme")]
        if Self::current_theme() == CatalogTheme::Material {
            return MaterialTheme::high_contrast();
        }
        WinUITheme::high_contrast()
    }

    /// `App.CurrentTheme`.
    pub fn current_theme() -> CatalogTheme {
        Self::current_app().prev_theme.get()
    }

    /// Not in the original: the themes the catalog is built with, the items of the theme list
    /// of the settings page. WinUI is always included; `classic-themes` adds Fluent and Simple
    /// before it in the original order, `macos-theme` adds macOS 26 and `material-theme` Android
    /// Material 3 Expressive after it.
    pub fn available_themes() -> ItemsSource {
        ItemsSource::from_values(Self::themes().iter().copied())
    }

    /// The themes of [`available_themes`](Self::available_themes).
    pub fn themes() -> &'static [CatalogTheme] {
        &[
            #[cfg(feature = "classic-themes")]
            CatalogTheme::Fluent,
            #[cfg(feature = "classic-themes")]
            CatalogTheme::Simple,
            CatalogTheme::WinUI,
            #[cfg(feature = "macos-theme")]
            CatalogTheme::MacOS,
            #[cfg(feature = "material-theme")]
            CatalogTheme::Material,
        ]
    }

    /// The retained macOS theme instance, so gallery settings update existing controls live.
    #[cfg(feature = "macos-theme")]
    pub fn macos_theme() -> Option<Ref<MacOSTheme>> {
        Application::current()
            .and_then(|application| application.cast::<App>())
            .and_then(|application| {
                let theme = application.macos_theme.borrow().clone();
                theme
            })
    }

    /// Not in the original: the fonts the optional themes bundle (Roboto of the Material theme),
    /// added to the application builder of an entry point.
    pub fn with_theme_fonts(builder: ferroui_controls::AppBuilder) -> ferroui_controls::AppBuilder {
        #[cfg(feature = "material-theme")]
        let builder = {
            use ferroui_themes_material::MaterialAppBuilderExtension;
            builder.with_material_fonts()
        };
        builder
    }

    /// Not in the original: the font fallbacks of a host without system fonts (the browser), for
    /// the characters of the catalog's pages that its default family, Inter, lacks. Each font is a
    /// small subset (`Assets/FallbackFonts`, written by `scripts/fonts/catalog_fallback_fonts.py`)
    /// that covers the emoji, Arabic, CJK and symbols the pages show; a host with system fonts
    /// leaves the fallbacks empty and draws these characters with the fonts of the system.
    pub fn font_fallbacks() -> Vec<FontFallback> {
        let fallback = |family: &str, ranges: &[(i32, i32)]| FontFallback {
            font_family: FontFamily::new(family),
            unicode_range: UnicodeRange::from_segments(
                ranges.iter().map(|&(start, end)| UnicodeRangeSegment::new(start, end)).collect(),
            ),
        };
        vec![
            fallback(
                "ferres://ControlCatalog/Assets/FallbackFonts/NotoColorEmoji-Catalog.ttf#Noto Color Emoji",
                &[(0x200D, 0x200D), (0x2600, 0x27BF), (0x2B00, 0x2BFF), (0xFE0F, 0xFE0F), (0x1F000, 0x1FAFF)],
            ),
            fallback(
                "ferres://ControlCatalog/Assets/FallbackFonts/NotoSansArabic-Catalog.ttf#Noto Sans Arabic",
                &[(0x0600, 0x06FF), (0x0750, 0x077F), (0xFB50, 0xFDFF), (0xFE70, 0xFEFF)],
            ),
            fallback(
                "ferres://ControlCatalog/Assets/FallbackFonts/WenQuanYiMicroHei-Catalog.ttf#WenQuanYi Micro Hei",
                &[(0x2E80, 0x9FFF), (0xF900, 0xFAFF), (0xFF00, 0xFFEF)],
            ),
            fallback(
                "ferres://ControlCatalog/Assets/FallbackFonts/FerroUICatalogSymbolsFallback.ttf#FerroUI Catalog Symbols Fallback",
                &[(0x2000, 0x2BFF)],
            ),
        ]
    }

    /// The retained Material theme instance.
    #[cfg(feature = "material-theme")]
    pub fn material_theme() -> Option<Ref<MaterialTheme>> {
        Application::current()
            .and_then(|application| application.cast::<App>())
            .and_then(|application| {
                let theme = application.material_theme.borrow().clone();
                theme
            })
    }

    /// Not in the original: selects the theme of the catalog before its main window exists (the
    /// theme a desktop run asks for with `FERROUI_CATALOG_THEME`), so that no window is reopened.
    pub fn select_initial_catalog_theme(theme: CatalogTheme) {
        Self::current_app().prev_theme.set(theme);
        Self::set_catalog_themes(theme);
    }

    /// `App.SetCatalogThemes(theme)`.
    pub fn set_catalog_themes(theme: CatalogTheme) {
        let app = Self::current_app();
        let prev_theme = app.prev_theme.get();
        app.prev_theme.set(theme);
        let should_reopen_window = prev_theme != theme;

        if app.theme_styles_container.count() == 0 {
            app.theme_styles_container.add(Style::new());
            app.theme_styles_container.add(Style::new());
            app.theme_styles_container.add(Style::new());
            // Not in the original: the styles of the TreeDataGrid of the port (the page of the
            // TreeDataGrid demo).
            app.theme_styles_container.add(Style::new());
            // Not in the original: the WinUI styles of the inking controls of the port (the page
            // Inking); the inking controls have no Fluent or Simple styles.
            app.theme_styles_container.add(Style::new());
            // Not in the original: the control themes of the NavigationView shell and of its Frame
            // for the Fluent and the Simple theme (ClassicShell/), which have none; the other themes
            // have their own.
            app.theme_styles_container.add(Style::new());
            // Not in the original: the styles of the contextual help, wizard and printing controls for
            // the theme.
            app.theme_styles_container.add(Style::new());
        }
        let guidance = |styles: &RefCell<Option<Rc<dyn IStyle>>>| {
            styles.borrow().clone().expect("the contextual help and wizard styles of the catalog")
        };

        // The TreeDataGrid has Fluent styles, whose brushes come from resources the Fluent and the
        // WinUI themes define, and the generic styles they build on, which the Simple theme takes.
        let tree_data_grid_fluent = || app.tree_data_grid_fluent.borrow().clone().expect("the TreeDataGrid Fluent styles of App.xaml");
        #[cfg(feature = "classic-themes")]
        let tree_data_grid_generic =
            || app.tree_data_grid_generic.borrow().clone().expect("the TreeDataGrid generic styles of ClassicThemes.xaml");

        match theme {
            #[cfg(feature = "classic-themes")]
            CatalogTheme::Fluent => {
                let fluent_theme = app.fluent_theme.borrow().clone().expect("the Fluent theme of ClassicThemes.xaml");
                app.theme_styles_container.set(0, fluent_theme.as_style());
                let color_picker_fluent =
                    app.color_picker_fluent.borrow().clone().expect("the colour picker Fluent styles of App.xaml");
                app.theme_styles_container.set(1, color_picker_fluent);
                app.theme_styles_container.set(2, Style::new());
                app.theme_styles_container.set(3, tree_data_grid_fluent());
                app.theme_styles_container.set(4, Style::new());
                let classic_shell_fluent =
                    app.classic_shell_fluent.borrow().clone().expect("the Fluent shell styles of ClassicThemes.xaml");
                app.theme_styles_container.set(5, classic_shell_fluent);
                app.theme_styles_container.set(6, guidance(&app.guidance_fluent));
            }
            #[cfg(feature = "classic-themes")]
            CatalogTheme::Simple => {
                let simple_theme = app.simple_theme.borrow().clone().expect("the Simple theme of ClassicThemes.xaml");
                app.theme_styles_container.set(0, simple_theme.as_style());
                let color_picker_simple =
                    app.color_picker_simple.borrow().clone().expect("the colour picker Simple styles of ClassicThemes.xaml");
                app.theme_styles_container.set(1, color_picker_simple);
                app.theme_styles_container.set(2, Style::new());
                app.theme_styles_container.set(3, tree_data_grid_generic());
                app.theme_styles_container.set(4, Style::new());
                let classic_shell_simple =
                    app.classic_shell_simple.borrow().clone().expect("the Simple shell styles of ClassicThemes.xaml");
                app.theme_styles_container.set(5, classic_shell_simple);
                app.theme_styles_container.set(6, guidance(&app.guidance_simple));
            }
            CatalogTheme::WinUI => {
                // Not in the original: the WinUI theme of the port (docs/porting/winui-theme.md),
                // which themes every control, with the Fluent styles of the colour picker (the
                // colour picker library has no WinUI styles; WinUI's ColorPicker is waived,
                // docs/porting/winui-theme.md, section 5.1, and the Fluent styles take their
                // brushes from the resources both themes define).
                let winui_theme = app.winui_theme.borrow().clone().expect("the WinUI theme of App.xaml");
                app.theme_styles_container.set(0, winui_theme.as_style());
                let color_picker_fluent =
                    app.color_picker_fluent.borrow().clone().expect("the colour picker Fluent styles of App.xaml");
                app.theme_styles_container.set(1, color_picker_fluent);
                app.theme_styles_container.set(2, Style::new());
                app.theme_styles_container.set(3, tree_data_grid_fluent());
                let inking_winui = app.inking_winui.borrow().clone().expect("the inking WinUI styles of App.xaml");
                app.theme_styles_container.set(4, inking_winui);
                app.theme_styles_container.set(5, Style::new());
                app.theme_styles_container.set(6, guidance(&app.guidance_winui));
            }
            #[cfg(feature = "macos-theme")]
            CatalogTheme::MacOS => {
                let theme = app.macos_theme.borrow().clone().expect("the macOS theme of the catalog");
                app.theme_styles_container.set(0, theme.as_style());
                let color_picker_fluent =
                    app.color_picker_fluent.borrow().clone().expect("the colour picker Fluent styles of App.xaml");
                app.theme_styles_container.set(1, color_picker_fluent);
                app.theme_styles_container.set(2, Style::new());
                app.theme_styles_container.set(3, tree_data_grid_fluent());
                app.theme_styles_container.set(5, Style::new());
                app.theme_styles_container.set(6, guidance(&app.guidance_fluent));
            }
            #[cfg(not(feature = "macos-theme"))]
            CatalogTheme::MacOS => panic!(
                "the macOS theme needs the feature `macos-theme` of control-catalog"
            ),
            #[cfg(feature = "material-theme")]
            CatalogTheme::Material => {
                let theme = app.material_theme.borrow().clone().expect("the Material theme of the catalog");
                app.theme_styles_container.set(0, theme.as_style());
                let color_picker_fluent =
                    app.color_picker_fluent.borrow().clone().expect("the colour picker Fluent styles of App.xaml");
                app.theme_styles_container.set(1, color_picker_fluent);
                app.theme_styles_container.set(2, Style::new());
                app.theme_styles_container.set(3, tree_data_grid_fluent());
                app.theme_styles_container.set(5, Style::new());
                app.theme_styles_container.set(6, guidance(&app.guidance_fluent));
            }
            #[cfg(not(feature = "material-theme"))]
            CatalogTheme::Material => panic!(
                "the Material theme needs the feature `material-theme` of control-catalog"
            ),
            // Not in the original: the catalog is built without the themes of the original.
            #[cfg(not(feature = "classic-themes"))]
            CatalogTheme::Fluent | CatalogTheme::Simple => panic!(
                "the theme {theme:?} is not built into the catalog: it needs the feature `classic-themes` of control-catalog"
            ),
        }

        if should_reopen_window {
            let lifetime = app.application_lifetime();
            if let Some(desktop_lifetime) = lifetime.as_ref().and_then(|l| l.as_classic_desktop_style_application_lifetime())
            {
                let old_window = desktop_lifetime.main_window();
                let new_window = Self::create_main_window();
                desktop_lifetime.set_main_window(Some(new_window.clone()));
                new_window.show();
                if let Some(old_window) = old_window {
                    old_window.close();
                }
            } else if let Some(single_view_factory_application_lifetime) =
                lifetime.as_ref().and_then(|l| l.as_activity_application_lifetime())
            {
                single_view_factory_application_lifetime
                    .set_main_view_factory(Some(Rc::new(Self::create_main_view_host)));
            } else if let Some(single_view_lifetime) =
                lifetime.as_ref().and_then(|l| l.as_single_view_application_lifetime())
            {
                single_view_lifetime.set_main_view(Some(Self::create_main_view_host()));
            }
        }
    }
}
