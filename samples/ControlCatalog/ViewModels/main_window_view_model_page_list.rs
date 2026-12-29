//! Port of `ViewModels/MainWindowViewModel_PageList.cs`: the sections of
//! the catalog and their pages.
//!
//! The managed original names the class of each page
//! (`s.Add<ButtonsPage>(..)`); here an entry names the document of the
//! class, and the page is created through the table of the classes with a
//! document ([`XamlClass`]).
//!
//! TEMPORARY: an entry whose class is not declared yet, or whose document
//! is listed in `excluded.txt`, is left out of its section and recorded as
//! an [`UnavailablePage`] with what it waits for, so that the application
//! only offers pages that load. With an empty `excluded.txt` the sections
//! are the upstream ones.
//!
//! A page without a document (`ScreenPage`) is added with its constructor.
//!
//! Not from upstream: an entry can be hidden from the side bar for now without being removed
//! (`HomeSectionBuilder::hide`, the OpenGL pages): it is recorded as an [`UnavailablePage`] with
//! the reason [`HIDDEN`].
//!
//! Not ported: the unused method `HomeSectionBuilder.Navigate`.

use crate::controls::SampleInfo;
use crate::icons::Icons;
use crate::markup::XamlClass;
use crate::models::{HomeSection, PageItem};
use ferroui_base::media::StreamGeometry;
use ferroui_base::metadata::from_markup_value;
use ferroui_base::{FerroLocator, LocatorExtensions, Ref};
use ferroui_controls::Page;
use std::rc::Rc;

/// A page of the upstream list that is left out of its section: one that does not load yet, or
/// one that is hidden from the side bar for now ([`HIDDEN`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnavailablePage {
    /// The title of the section of the page.
    pub section: String,
    /// The header of the page.
    pub header: &'static str,
    /// The rooted asset path of the document of the page.
    pub document: &'static str,
    /// What the page waits for: the reason of `excluded.txt`, or that its
    /// class is not ported; [`HIDDEN`] for a page that loads and is hidden.
    pub reason: String,
}

/// Not from upstream: the reason of a page that is hidden from the side bar for now
/// (`HomeSectionBuilder::hide`). The page, its code and its tests are kept and the page loads;
/// it is only not offered.
pub const HIDDEN: &str = "hidden from the side bar for now (not removed): the pages of the section \"3D\" replace it";

/// A host's additional page exclusions, looked up by the catalog's page header.
pub struct PageFilter(pub fn(&str) -> Option<&'static str>);

/// The sections of the catalog, and the pages that are left out of them.
pub(super) fn page_sections() -> (Vec<Rc<HomeSection>>, Vec<UnavailablePage>) {
    let mut unavailable = Vec::new();
    let sections = vec![
        section("Basic Input", Icons::CURSOR2, &mut unavailable, |s| {
            s.add("/Pages/ButtonsPage.xaml", "Buttons", Icons::CURSOR_CLICK, "Button, RepeatButton, ToggleButton and friends");
            s.add("/Pages/ButtonSpinnerPage.xaml", "ButtonSpinner", Icons::SPINNER, "Content with increment and decrement buttons");
            s.add("/Pages/CheckBoxPage.xaml", "CheckBox", Icons::CHECKBOX, "Two- and three-state check boxes");
            s.add("/Pages/ColorPickerPage.xaml", "ColorPicker", Icons::PALETTE, "Pick colors from spectrum and palette views");
            s.add("/Pages/ComboBoxPage.xaml", "ComboBox", Icons::DROPDOWN, "A drop-down list of selectable items");
            // Not from upstream: NumberBox of WinUI (docs/porting/winui-controls.md).
            s.add("/Pages/NumberBoxPage.xaml", "NumberBox", Icons::NUMBER, "Numbers and expressions with spin buttons");
            s.add("/Pages/NumericUpDownPage.xaml", "NumericUpDown", Icons::NUMBER, "Numeric input with spinner buttons");
            s.add("/Pages/RadioButtonPage.xaml", "RadioButton", Icons::RADIO, "Mutually exclusive option groups");
            // Not from upstream: RadioButtons and RatingControl of WinUI (docs/porting/winui-controls.md).
            s.add("/Pages/RadioButtonsPage.xaml", "RadioButtons", Icons::RADIO, "A group of radio buttons with one selection");
            s.add("/Pages/RatingControlPage.xaml", "RatingControl", Icons::STAR, "Rate with stars, with placeholder and clearing");
            s.add("/Pages/SliderPage.xaml", "Slider", Icons::TUNE, "Select a value from a continuous range");
            s.add("/Pages/ToggleSwitchPage.xaml", "ToggleSwitch", Icons::TOGGLE, "An on/off switch with a sliding knob");
        }),
        section("Text", Icons::TEXT_BOX, &mut unavailable, |s| {
            s.add("/Pages/FerroBoardPage.xaml", "FerroBoard", Icons::TEXT_INPUT, "On-screen keyboard with suggestions, gestures, emoji and native input targets");
            s.add("/Pages/FerroEditPage.xaml", "FerroEdit", Icons::TEXT_INPUT, "Code editing with TextMate highlighting, search, snippets and folding");
            s.add("/Pages/AutoCompleteBoxPage.xaml", "AutoCompleteBox", Icons::TEXT_INPUT, "Text input with completion suggestions");
            // Not from upstream: AutoSuggestBox of WinUI (docs/porting/winui-controls.md).
            s.add("/Pages/AutoSuggestBoxPage.xaml", "AutoSuggestBox", Icons::TEXT_INPUT, "Text input with suggestions the app filters");
            s.add("/Pages/LabelsPage.xaml", "Label", Icons::TAG, "Captions with access keys for other controls");
            s.add_with_samples(
                "/Pages/TextBoxPage.xaml",
                "TextBox",
                Icons::TEXT_INPUT,
                "Single- and multi-line text editing",
                Rc::new(crate::pages::TextBoxPage::demos().snapshot().to_vec()),
            );
            // Not from upstream: RichEditBox of WinUI (docs/porting/winui-rich-text.md).
            s.add("/Pages/RichEditBoxPage.xaml", "RichEditBox", Icons::TEXT_INPUT, "Rich text editing with undo and input methods");
            // Not from upstream: RichTextBlock of WinUI (docs/porting/winui-rich-text.md).
            s.add("/Pages/RichTextBlockPage.xaml", "RichTextBlock", Icons::TEXT_INPUT, "Read-only rich text with linked overflow");
            // Not from upstream: the Markdown control of ferroui-controls-markdown.
            s.add("/Pages/MarkdownTextBlockPage.xaml", "MarkdownTextBlock", Icons::TEXT_INPUT, "Markdown shown as selectable rich text");
            // Not from upstream: the PDF control of ferroui-controls-pdf (docs/pdf.md).
            s.add("/Pages/PdfViewPage.xaml", "PdfView", Icons::DOCUMENT, "PDF pages drawn on the GPU");
            s.add("/Pages/TextBlockPage.xaml", "TextBlock", Icons::TEXT_INPUT, "Styled read-only text display");
        }),
        section("Collections & Data", Icons::LISTS, &mut unavailable, |s| {
            // Not from upstream: the page of the port of the Repeater of WinUI.
            s.add("/Pages/ItemsRepeaterPage.xaml", "ItemsRepeater", Icons::GRID, "Virtualized layouts, recycling, and collection changes across 10,000 items");
            s.add("/Pages/CarouselPage.xaml", "Carousel", Icons::SLIDES, "Cycle through a collection of items");
            s.add("/Pages/ListBoxPage.xaml", "ListBox", Icons::LIST, "A selectable, virtualized list of items");
            // Not from upstream: ListView of WinUI (docs/porting/winui-calculator-gaps.md, LV-1).
            // Not from upstream: GridView of WinUI (docs/porting/winui-calculator-gaps.md, LV-2).
            s.add("/Pages/GridViewPage.xaml", "GridView", Icons::GRID, "WinUI's grid of items in wrapping rows");
            // Not from upstream: SemanticZoom of WinUI (docs/porting/winui-controls.md, section 10.20).
            s.add("/Pages/SemanticZoomPage.xaml", "SemanticZoom", Icons::LAYERS, "Two views of grouped items: the items and their groups");
            s.add("/Pages/ListViewPage.xaml", "ListView", Icons::LIST, "WinUI's list with selection modes and item clicks");
            // Not from upstream: PagerControl of WinUI (docs/porting/winui-controls.md, G2).
            s.add("/Pages/PagerControlPage.xaml", "PagerControl", Icons::NUMBER, "Page through content with buttons, a combo box or a number box");
            s.add("/Pages/PipsPagerPage.xaml", "PipsPager", Icons::HORIZONTAL_DOTS, "Dot-style pager for paginated content");
            s.add("/Pages/RefreshContainerPage.xaml", "RefreshContainer", Icons::REFRESH, "Pull-to-refresh for scrollable content");
            // Not from upstream: SwipeControl of WinUI (docs/porting/winui-calculator-gaps.md, SW-1).
            s.add("/Pages/SwipeControlPage.xaml", "SwipeControl", Icons::GESTURE, "Commands revealed by swiping an item");
            s.add("/Pages/TableViewPage.xaml", "TableView", Icons::GRID, "Tabular data with resizable, sortable columns");
            // Not in the original: the pages of the TreeDataGrid demo.
            s.add("/Pages/TreeDataGridPage.xaml", "TreeDataGrid", Icons::GRID, "Virtualized rows and columns of flat and hierarchical data");
            s.add("/Pages/CartesianChartPage.xaml", "CartesianChart", Icons::GRID, "Column, line, area, row, OHLC and heat series on X and Y axes");
            s.add("/Pages/PieChartPage.xaml", "PieChart", Icons::GRID, "Pies, doughnuts, gauges and angular gauges");
            s.add("/Pages/PolarChartPage.xaml", "PolarChart", Icons::GRID, "Polar lines and radars on angle and radius axes");
            s.add("/Pages/SankeyChartPage.xaml", "SankeyChart", Icons::GRID, "Flows between nodes in columns or on arcs");
            s.add("/Pages/TreemapChartPage.xaml", "TreemapChart", Icons::GRID, "Weighted rectangles of flat and nested nodes");
            s.add("/Pages/GeoMapPage.xaml", "GeoMap", Icons::GRID, "Heat lands on Mercator, globe and flat world maps");
            // Not from upstream: the MapControl of ferroui-controls-map (#556).
            s.add("/Pages/MapControlPage.xaml", "MapControl", Icons::GRID, "A map of raster tiles with a pin, pan, zoom and rotation");
            s.add("/Pages/TreeViewPage.xaml", "TreeView", Icons::TREE, "Hierarchical data with expandable nodes");
        }),
        section("Date & Time", Icons::DATE, &mut unavailable, |s| {
            s.add("/Pages/CalendarPage.xaml", "Calendar", Icons::CALENDAR, "A month calendar for selecting dates");
            s.add("/Pages/CalendarDatePickerPage.xaml", "CalendarDatePicker", Icons::CALENDAR, "A date picker with a drop-down calendar");
            s.add("/Pages/DateTimePickerPage.xaml", "Date/Time Picker", Icons::CLOCK, "Spinner-style date and time pickers");
        }),
        section("Menus & Flyouts", Icons::MENUS, &mut unavailable, |s| {
            s.add("/Pages/CommandBarPage.xaml", "CommandBar", Icons::TERMINAL, "A toolbar of commands with an overflow menu");
            // Not from upstream: CommandBarFlyout of WinUI (docs/porting/winui-controls.md, section 10.17).
            s.add("/Pages/CommandBarFlyoutPage.xaml", "CommandBarFlyout", Icons::FLYOUT, "A flyout of commands with a menu of more commands");
            s.add("/Pages/ContextFlyoutPage.xaml", "ContextFlyout", Icons::MENU, "Attach flyouts shown on right-click");
            s.add("/Pages/ContextMenuPage.xaml", "ContextMenu", Icons::MENU, "Traditional right-click context menus");
            s.add("/Pages/FlyoutsPage.xaml", "Flyouts", Icons::FLYOUT, "Lightweight popups anchored to controls");
            s.add("/Pages/MenuPage.xaml", "Menu", Icons::MENU, "Menu bars with nested menu items");
            // Not from upstream: XamlUICommand and StandardUICommand of WinUI (docs/porting/winui-controls.md,
            // section 10.16).
            s.add("/Pages/StandardUICommandPage.xaml", "StandardUICommand", Icons::TERMINAL, "Platform commands with their label, icon and shortcut");
            s.add("/Pages/XamlUICommandPage.xaml", "XamlUICommand", Icons::TERMINAL, "A command that carries its label, icon, shortcut and description");
        }),
        section("Navigation & Pages", Icons::HAMBURGER_UNREAD, &mut unavailable, |s| {
            // Not from upstream: BreadcrumbBar of WinUI (docs/porting/winui-controls.md, section 10.11).
            s.add("/Pages/BreadcrumbBarPage.xaml", "BreadcrumbBar", Icons::NAVIGATION, "The path to the current location as clickable crumbs");
            s.add("/Pages/CarouselDemoPage.xaml", "CarouselPage", Icons::SLIDES, "Swipeable page-based navigation");
            s.add("/Pages/ContentDemoPage.xaml", "ContentPage", Icons::DOCUMENT, "A page that hosts a single content view");
            s.add("/Pages/DrawerDemoPage.xaml", "DrawerPage", Icons::DRAWER, "A page with a sliding navigation drawer");
            s.add("/Pages/NavigationDemoPage.xaml", "NavigationPage", Icons::NAVIGATION, "Stack-based page navigation");
            // Not from upstream: NavigationView and Frame of WinUI (docs/porting/winui-controls.md).
            s.add("/Pages/NavigationViewPage.xaml", "NavigationView", Icons::MENU, "Left, top and compact panes with a Frame");
            // Not from upstream: Pivot of WinUI (docs/porting/winui-calculator-gaps.md, PV-3).
            s.add("/Pages/PivotPage.xaml", "Pivot", Icons::TAB, "Items under a row of headers you pan through");
            s.add("/Pages/SplitViewPage.xaml", "SplitView", Icons::SPLIT, "A collapsible pane beside content");
            s.add("/Pages/TabbedDemoPage.xaml", "TabbedPage", Icons::TAB, "Tab-based page navigation");
            s.add("/Pages/TabControlPage.xaml", "TabControl", Icons::TAB, "Switch between tabbed content views");
            // Not from upstream: ContentDialog of WinUI (docs/porting/winui-controls.md, G2c).
            s.add("/Pages/ContentDialogPage.xaml", "ContentDialog", Icons::HORIZONTAL_DOTS, "A modal dialog over the content of its window");
            // Not from upstream: SelectorBar of WinUI (docs/porting/winui-controls.md, G2).
            s.add("/Pages/SelectorBarPage.xaml", "SelectorBar", Icons::HORIZONTAL_DOTS, "A strip of items of which one can be selected");
            s.add("/Pages/TabStripPage.xaml", "TabStrip", Icons::TAB, "A standalone strip of selectable tabs");
            // Not from upstream: TabView of WinUI (#418).
            s.add("/Pages/TabViewPage.xaml", "TabView", Icons::TAB, "Tabs that can be added and closed, with three width modes");
            // Not from upstream: guided workflows (docs/wizard.md).
            s.add("/Pages/WizardPage.xaml", "Wizard", Icons::NAVIGATION, "Guided workflows over the application's own controls");
        }),
        section("Layout", Icons::LAYOUTS, &mut unavailable, |s| {
            s.add("/Pages/BorderPage.xaml", "Border", Icons::BORDER, "Decorate elements with borders and corner radii");
            s.add("/Pages/CanvasPage.xaml", "Canvas", Icons::CANVAS, "Position children at explicit coordinates");
            s.add("/Pages/ContainerQueryPage.xaml", "Container Queries", Icons::CONTAINER, "Styles that respond to container size");
            s.add("/Pages/ExpanderPage.xaml", "Expander", Icons::EXPAND, "A header that expands to reveal content");
            s.add("/Pages/FlexPage.xaml", "Flex Panel", Icons::GRID, "Flexible, CSS-style child layout");
            s.add("/Pages/HeaderedContentPage.xaml", "HeaderedContentControl", Icons::HEADER, "Content paired with a header");
            s.add("/Pages/LayoutTransformControlPage.xaml", "LayoutTransformControl", Icons::TRANSFORM, "Apply transforms that affect layout");
            s.add("/Pages/RelativePanelPage.xaml", "RelativePanel", Icons::LAYOUT, "Arrange children relative to each other");
            s.add("/Pages/ScrollViewerPage.xaml", "ScrollViewer", Icons::SCROLL, "Scrollable viewport over large content");
            // Not from upstream: ScrollView of WinUI (docs/porting/winui-controls.md, section 10.12).
            s.add("/Pages/ScrollViewPage.xaml", "ScrollView", Icons::SCROLL, "WinUI's scroller with a presenter, scroll bars and animated view changes");
            // Not from upstream: AnnotatedScrollBar of WinUI (docs/porting/winui-controls.md, section 10.13).
            s.add("/Pages/AnnotatedScrollBarPage.xaml", "AnnotatedScrollBar", Icons::SCROLL, "WinUI's scroll bar with labels and a detail label for a ScrollView");
            // Not from upstream: VariableSizedWrapGrid of WinUI (docs/porting/winui-controls.md, section 10.19).
            s.add("/Pages/VariableSizedWrapGridPage.xaml", "VariableSizedWrapGrid", Icons::GRID, "Tiles that span rows and columns of one cell size");
            s.add("/Pages/ViewboxPage.xaml", "Viewbox", Icons::VIEWBOX, "Scale content to fit available space");
            // Not from upstream: WinUI's visual state manager.
            s.add("/Pages/VisualStatesPage.xaml", "Visual States", Icons::LAYOUT, "WinUI visual state groups, states and setters");
            s.add("/Pages/WrapPanelPage.xaml", "WrapPanel", Icons::LAYOUT, "Wrap children onto multiple lines");
        }),
        section("Media & Graphics", Icons::MEDIA, &mut unavailable, |s| {
            s.add_page(crate::media_samples::media_player_element_page, "MediaPlayerElement", Icons::MEDIA, "Poster, autoplay, transport and full-window presentation");
            s.add_page(crate::media_samples::media_player_presenter_page, "MediaPlayerPresenter", Icons::MEDIA, "The shared GPU video surface, stretching and resize");
            s.add_page(crate::media_samples::media_transport_controls_page, "MediaTransportControls", Icons::MEDIA, "Standard and compact native media transport options");
            s.add_page(crate::media_samples::camera_capture_ui_page, "CameraCaptureUI", Icons::IMAGE, "Explicit photo and optional silent video capture");
            s.add_page(crate::media_samples::video_page, "Video", Icons::MEDIA, "Playback, seeking, volume and shared texture presentation");
            s.add_page(crate::media_samples::camera_page, "Camera", Icons::IMAGE, "Camera discovery, consent, preview and still photos");
            s.add_page(crate::media_samples::qr_page, "QR codes", Icons::TARGET, "Offline QR images and optional live camera recognition");
            s.add("/Pages/AcrylicPage.xaml", "Acrylic", Icons::BLUR, "Translucent acrylic window materials");
            s.add("/Pages/BackdropEffectPage.xaml", "BackdropEffect", Icons::BLUR, "Displays backdrop effects under visuals");
            // Not from upstream: AnimatedIcon and AnimatedVisualPlayer of WinUI (ferroui-animated-visuals, #557).
            s.add("/Pages/AnimatedIconPage.xaml", "AnimatedIcon", Icons::SPARKLE, "Icons that animate between the states of their control");
            s.add("/Pages/AnimatedVisualPlayerPage.xaml", "AnimatedVisualPlayer", Icons::MEDIA, "Lottie animations and animated visuals on the compositor");
            s.add("/Pages/BitmapCachePage.xaml", "BitmapCache", Icons::LIGHTNING, "Cache visuals as bitmaps for performance");
            s.add("/Pages/CustomDrawing.xaml", "Custom Drawing", Icons::BRUSH, "Render custom geometry in code");
            s.add_page(|| crate::pages::implicit_transitions_page::page().upcast(), "Implicit transitions", Icons::BRUSH, "Opacity, rotation, scale and translation that animate when they change");
            s.add_page(|| crate::pages::parallax_view_page::page().upcast(), "ParallaxView", Icons::BRUSH, "A background that moves more slowly than its scrolling source");
            s.add_page(|| crate::pages::theme_transitions_page::page().upcast(), "Theme transitions", Icons::BRUSH, "Elements that enter, leave and move with the theme animations");
            s.add_page(|| crate::pages::renderer_parity_page::page().upcast(), "Renderer parity", Icons::BRUSH, "Drawing contracts, native text selection and bitmap inputs");
            // Not from upstream: SymbolIcon and FontIcon of WinUI (docs/porting/winui-controls.md) and PathIcon.
            s.add("/Pages/IconElementPage.xaml", "IconElement", Icons::SPARKLE, "Symbol, font and path icons");
            s.add("/Pages/ImagePage.xaml", "Image", Icons::IMAGE, "Display bitmaps with different stretch modes");
            // Not from upstream: the pages of the port of the inking controls of WinUI.
            s.add("/Pages/InkCanvasPage.xaml", "InkCanvas", Icons::CANVAS, "Pressure-sensitive ink from pen, mouse and touch");
            s.add("/Pages/InkToolbarPage.xaml", "InkToolbar", Icons::BRUSH, "Pens, eraser and stencil guides for an InkCanvas");
            // Not from upstream: PersonPicture of WinUI (docs/porting/winui-controls.md, G2).
            s.add("/Pages/PersonPicturePage.xaml", "PersonPicture", Icons::PERSON, "A person or a group: picture, initials and badges");
            // Hidden from the side bar for now, not removed: the pages of the section "3D" show 3D
            // scenes with the 3D API of the framework instead. The pages, their code and their tests
            // stay; `add` in place of `hide` shows them again.
            s.hide("/Pages/OpenGlPage.xaml", "OpenGL", Icons::CUBE_3D, "Embed custom OpenGL rendering");
            s.hide("/Pages/OpenGl/OpenGlLeasePage.xaml", "OpenGL Lease", Icons::CUBE_3D, "Low-level access to the OpenGL context");
            s.hide("/Pages/OpenGl/OpenGlInteropPage.xaml", "OpenGL Interop", Icons::CUBE_3D, "Compositor and OpenGL interop");
            s.add("/Pages/TransitioningContentControlPage.xaml", "TransitioningContentControl", Icons::TRANSITION, "Animate between content changes");
        }),
        // Not from upstream: the pages of the port of the WinUI composition API and of the WinUI
        // materials, one per feature (`Pages/winui_composition_pages.rs`, docs/porting/winui-composition.md
        // and docs/porting/winui-materials.md).
        section("Composition", Icons::LAYERS, &mut unavailable, |s| {
            s.add("/Pages/CompositionPage.xaml", "Composition overview", Icons::LAYERS, "Implicit animations, a custom visual and brushes of the composition layer");
            s.add_page(|| crate::pages::winui_composition_pages::connected_animations_page().upcast(), "Connected animations", Icons::TRANSITION, "A connected animation between a list and a detail view");
            s.add_page(|| crate::pages::winui_composition_pages::implicit_animations_page().upcast(), "Implicit animations", Icons::SPARKLE, "Implicit show and hide animations of elements");
            s.add_page(|| crate::pages::winui_composition_pages::pointer_position_page().upcast(), "Pointer position", Icons::CURSOR, "A visual that follows the pointer position property set");
            s.add_page(|| crate::pages::winui_composition_pages::parallax_page().upcast(), "Parallax", Icons::SCROLL, "A header driven by the manipulation property set of a scroll viewer");
            s.add_page(|| crate::pages::winui_composition_pages::visuals_page().upcast(), "Visuals", Icons::LAYERS, "Sprite, shape, layer and redirect visuals");
            s.add_page(|| crate::pages::winui_composition_pages::composition_brushes_page().upcast(), "Composition brushes", Icons::BRUSH, "Gradient, nine-grid and mask brushes");
            s.add_page(|| crate::pages::winui_composition_pages::composition_animations_page().upcast(), "Spring and key frame animations", Icons::TRANSITION, "Natural motion, easing functions and scoped batches");
            s.add_page(|| crate::pages::winui_composition_pages::shadows_and_lights_page().upcast(), "Shadows and lights", Icons::LIGHTNING, "Drop shadows and the four composition lights");
            s.add_page(|| crate::pages::winui_composition_pages::interaction_tracker_page().upcast(), "InteractionTracker", Icons::GESTURE, "Drag a surface and let it coast in inertia");
            s.add_page(|| crate::pages::winui_composition_pages::effect_brushes_page().upcast(), "Effect brushes", Icons::BLUR, "Blur, opacity, cross-fade and composite effects");
            s.add_page(|| crate::pages::winui_composition_pages::alpha_mask_shadows_page().upcast(), "Alpha mask shadows", Icons::LAYERS, "Drop shadows that follow the alpha of an element");
            s.add_page(|| crate::pages::winui_composition_pages::theme_shadow_page().upcast(), "ThemeShadow", Icons::LAYERS, "Elevation shadows of the WinUI controls");
            s.add_page(|| crate::pages::winui_composition_pages::zoom_page().upcast(), "Zoom and manipulation", Icons::VIEWBOX, "Visuals that follow the zoom of a scroll viewer");
            s.add_page(|| crate::pages::winui_composition_pages::acrylic_brush_page().upcast(), "Acrylic brush", Icons::BLUR, "The acrylic recipe of WinUI over a busy scene");
            s.add_page(|| crate::pages::winui_composition_pages::blend_effects_page().upcast(), "Blend and colour effects", Icons::PALETTE, "Blend modes, saturation, tint and colour matrices");
            s.add_page(|| crate::pages::winui_composition_pages::lighting_page().upcast(), "Lighting", Icons::LIGHTNING, "Coloured lights and the scene lighting effect");
            s.add_page(|| crate::pages::winui_composition_pages::reveal_page().upcast(), "Reveal", Icons::SPARKLE, "Reveal brushes lit by the XAML lights of WinUI");
            s.add_page(|| crate::pages::winui_composition_pages::system_backdrops_page().upcast(), "System backdrops", Icons::WINDOW, "Mica, Mica Alt and desktop acrylic window backdrops");
            s.add_page(|| crate::pages::winui_composition_pages::acrylic_menus_page().upcast(), "Acrylic menus", Icons::MENU, "Menus whose background is the desktop acrylic backdrop");
        }),
        // Not from upstream: the custom effects of `Visual.Effect`, one page per family
        // (`Pages/custom_effects_pages.rs`, the sections of `samples/CustomEffects`,
        // docs/porting/custom-effects.md, section 3.7).
        section("Custom effects", Icons::PALETTE, &mut unavailable, |s| {
            s.add_page(|| crate::pages::custom_effects_pages::colour_effects_page().upcast(), "Colour effects", Icons::PALETTE, "Tint, grayscale, sepia, saturation, brightness and contrast, and invert as effect graphs");
            s.add_page(|| crate::pages::custom_effects_pages::image_effects_page().upcast(), "Image effects", Icons::IMAGE, "Glow, sharpen, edge detect and pixelate");
            s.add_page(|| crate::pages::custom_effects_pages::shader_effects_page().upcast(), "Shader effects", Icons::SPARKLE, "Scan lines, a grid and a spotlight as runtime shaders");
            s.add_page(|| crate::pages::custom_effects_pages::interactive_effects_page().upcast(), "Interactive effects", Icons::CURSOR, "A spotlight, a grid, water ripples and a burn-away button that follow the pointer");
            s.add_page(|| crate::pages::custom_effects_pages::page_transitions_page().upcast(), "Page transitions", Icons::TRANSITION, "Dissolve and mask transitions between two pages, played by key frames");
        }),
        // Not from upstream: the pages of the 3D API of the framework (`ferroui-media3d`,
        // docs/porting/media3d.md): scenes of models, lights and cameras in a `Viewport3D`.
        section("3D", Icons::CUBE_3D, &mut unavailable, |s| {
            s.add("/Pages/Viewport3DPage.xaml", "Viewport3D", Icons::CUBE, "A lit scene with a perspective camera, materials and rotations");
            s.add("/Pages/Interaction3DPage.xaml", "3D Interaction", Icons::CURSOR, "Models that take pointer input, and the 3D hit test");
            s.add("/Pages/Transforms3DPage.xaml", "3D Transforms and animation", Icons::TRANSFORM, "Transform groups and animated rotations");
            s.add_page(|| crate::pages::diegetic_3d_page::page().upcast(), "Diegetic 3D UI", Icons::CUBE_3D, "Curved holographic Viewport2DVisual3D menu with ray-to-UV input");
        }),
        section("Status & Feedback", Icons::CHAT, &mut unavailable, |s| {
            s.add("/Pages/AdornerLayerPage.xaml", "AdornerLayer", Icons::SPARKLE, "Overlay visuals on top of other controls");
            s.add("/Pages/DataValidationPage.xaml", "Data Validation", Icons::SHIELD, "Display validation errors from bindings");
            s.add("/Pages/DialogsPage.xaml", "Dialogs", Icons::DIALOG, "File pickers and modal dialog windows");
            // Not from upstream: InfoBadge and InfoBar of WinUI (docs/porting/winui-controls.md).
            s.add("/Pages/InfoBadgePage.xaml", "InfoBadge", Icons::DOTS, "A dot, number or icon that draws attention");
            s.add("/Pages/InfoBarPage.xaml", "InfoBar", Icons::INFO, "Inline app-wide messages by severity");
            // Not from upstream: the contextual help library (docs/context-help.md).
            s.add("/Pages/HelpCardPage.xaml", "HelpCard", Icons::INFO, "The help of one topic with history and actions");
            s.add("/Pages/HelpOverlayPage.xaml", "HelpOverlay", Icons::TARGET, "Help beside the control it explains, with a spotlight");
            s.add("/Pages/NotificationsPage.xaml", "Notifications", Icons::BELL, "Toast-style in-app notifications");
            s.add("/Pages/ProgressBarPage.xaml", "ProgressBar", Icons::PROGRESS, "Determinate and indeterminate progress");
            // Not from upstream: ProgressRing of WinUI (docs/porting/winui-controls.md).
            s.add("/Pages/ProgressRingPage.xaml", "ProgressRing", Icons::REFRESH, "Circular indeterminate and determinate progress");
            s.add("/Pages/ToolTipPage.xaml", "ToolTip", Icons::TOOLTIP, "Hover hints for any control");
        }),
        section("Interaction", Icons::KEYBOARD_FLOAT, &mut unavailable, |s| {
            s.add("/Pages/AcceleratorPage.xaml", "Accelerator", Icons::KEYBOARD, "Keyboard shortcuts that invoke commands");
            s.add("/Pages/ClipboardPage.xaml", "Clipboard", Icons::CLIPBOARD, "Read from and write to the system clipboard");
            s.add("/Pages/CursorPage.xaml", "Cursor", Icons::CURSOR, "Change the pointer cursor over elements");
            s.add("/Pages/DragAndDropPage.xaml", "Drag+Drop", Icons::DRAG_DROP, "Drag data within and between applications");
            s.add("/Pages/FocusPage.xaml", "Focus", Icons::TARGET, "Track and control keyboard focus");
            // Not from upstream: interactive showcase and live diagnostics for all input devices.
            s.add_page(|| crate::pages::gamepad_page::page().upcast(), "Gamepad", Icons::GAMEPAD, "Gamepad and remote navigation, XYFocus, RevealFocus and diagnostics");
            s.add("/Pages/GesturePage.xaml", "Gestures", Icons::GESTURE, "Tap, scroll and pinch gesture recognition");
            s.add_page(|| crate::pages::keyboard_input_page::page().upcast(), "Keyboard & IME", Icons::KEYBOARD, "Keys, physical keys, modifiers, media/remote keys and IME options");
            s.add_page(|| crate::pages::mouse_input_page::page().upcast(), "Mouse", Icons::MOUSE, "Mouse buttons, click counts, wheel deltas, hover and pointer capture");
            s.add_page(|| crate::pages::pen_input_page::page().upcast(), "Pen & Stylus", Icons::PEN, "Stylus pressure, tilt, twist, barrel button, eraser and stroke diagnostics");
            s.add("/Pages/PointersPage.xaml", "Pointers", Icons::CURSOR, "Raw pointer input");
            s.add_page(|| crate::pages::touch_input_page::page().upcast(), "Touch & Multi-Touch", Icons::TOUCH, "Multi-touch contacts, contact geometry, holding, pinch and swipe diagnostics");
        }),
        section("Window & Platform", Icons::DESKTOP_MOBILE, &mut unavailable, |s| {
            s.add("/Pages/NativeEmbedPage.xaml", "Native Embed", Icons::PUZZLE, "Host native platform controls");
            s.add("/Pages/PlatformInfoPage.xaml", "Platform Information", Icons::INFO, "Runtime platform and capability info");
            s.add("/Pages/PlatformSettingsPage.xaml", "Platform Settings", Icons::TUNE, "Platform-specific system settings");
            // Not from upstream: printing (ferroui-printing, docs/printing.md).
            s.add("/Pages/PrintingPage.xaml", "Printing", Icons::DOCUMENT, "Print visuals, reports and rich text through the platform or the managed provider");
            s.add("/Pages/PrintPreviewDemoPage.xaml", "PrintPreview", Icons::DOCUMENT, "A document as it prints, with zoom, page layouts and thumbnails");
            // Not from upstream: a list of the platform next to a FerroUI list (#1841).
            s.add_page(|| crate::pages::scroll_physics_page::page().upcast(), "Scroll physics", Icons::SCROLL, "A list of the platform next to a FerroUI list: fling and edge effect");
            s.add_page(|| crate::pages::ScreenPage::new().upcast(), "Screens", Icons::MONITOR, "Enumerate displays and their bounds");
            s.add("/Pages/ThemePage.xaml", "Theme Variants", Icons::THEME, "Switch between light and dark variants");
            // Not from upstream: WebView2 of WinUI (#555).
            s.add("/Pages/WebViewPage.xaml", "WebView2", Icons::WINDOW, "A web page in the native engine of the platform");
            // Not from upstream: the access keys of WinUI (#1262).
            s.add("/Pages/KeyTipsPage.xaml", "Key Tips", Icons::WINDOW, "Alt shows the access keys of the window");
            s.add("/Pages/WindowCustomizationsPage.xaml", "Window Customizations", Icons::WINDOW, "Custom chrome, decorations and sizing");
        }),
    ];
    (sections, unavailable)
}

fn section(
    title: &str,
    icon_path: &str,
    unavailable: &mut Vec<UnavailablePage>,
    builder_callback: impl FnOnce(&mut HomeSectionBuilder),
) -> Rc<HomeSection> {
    let icon_geometry = parse_icon(icon_path);
    let section = HomeSection::new(title, icon_geometry);
    let filter = FerroLocator::current().get_service::<PageFilter>();
    let mut builder = HomeSectionBuilder { section: section.clone(), items: Vec::new(), unavailable, filter };
    builder_callback(&mut builder);
    let items = builder.items;
    section.set_items(Some(Rc::new(items)));
    section
}

fn parse_icon(icon_path: &str) -> Ref<StreamGeometry> {
    StreamGeometry::parse(icon_path).unwrap_or_else(|e| panic!("invalid icon path data: {e}"))
}

struct HomeSectionBuilder<'a> {
    section: Rc<HomeSection>,
    items: Vec<Rc<PageItem>>,
    unavailable: &'a mut Vec<UnavailablePage>,
    filter: Option<Rc<PageFilter>>,
}

impl HomeSectionBuilder<'_> {
    /// `Add<TPageType>(header, iconPath, description)`, where `TPageType` is
    /// the class of `document`.
    fn add(&mut self, document: &'static str, header: &'static str, icon_path: &str, description: &str) {
        self.add_entry(document, header, icon_path, description, None);
    }

    /// `Add<TPageType>(header, iconPath, description, samples)`.
    fn add_with_samples(
        &mut self,
        document: &'static str,
        header: &'static str,
        icon_path: &str,
        description: &str,
        samples: Rc<Vec<Rc<SampleInfo>>>,
    ) {
        self.add_entry(document, header, icon_path, description, Some(samples));
    }

    fn add_entry(
        &mut self,
        document: &'static str,
        header: &'static str,
        icon_path: &str,
        description: &str,
        samples: Option<Rc<Vec<Rc<SampleInfo>>>>,
    ) {
        if self.excluded_by_host(header, document) {
            return;
        }
        let reason = match (XamlClass::find(document), crate::excluded(document)) {
            (_, Some(excluded)) => Some(excluded.reason.to_string()),
            (None, None) => Some("the class of the document is not ported".to_string()),
            (Some(_), None) => None,
        };
        if let Some(reason) = reason {
            self.unavailable.push(UnavailablePage { section: self.section.title(), header, document, reason });
            return;
        }

        let icon_geometry = parse_icon(icon_path);
        self.items.push(PageItem::new(
            header,
            move || create_page(document),
            icon_geometry,
            description,
            Some(&self.section),
            samples,
        ));
    }
}

impl HomeSectionBuilder<'_> {
    /// Not from upstream: an entry of the list that is hidden from the side bar for now, not
    /// removed. It is left out of its section and recorded as an [`UnavailablePage`] with the
    /// reason [`HIDDEN`] (or with what it waits for, when it does not load yet), so that `add` in
    /// its place shows it again with the same header, icon and description.
    fn hide(&mut self, document: &'static str, header: &'static str, _icon_path: &str, _description: &str) {
        let reason = match (XamlClass::find(document), crate::excluded(document)) {
            (_, Some(excluded)) => excluded.reason.to_string(),
            (None, None) => "the class of the document is not ported".to_string(),
            (Some(_), None) => HIDDEN.to_string(),
        };
        self.unavailable.push(UnavailablePage { section: self.section.title(), header, document, reason });
    }
}

impl HomeSectionBuilder<'_> {
    fn excluded_by_host(&mut self, header: &'static str, document: &'static str) -> bool {
        let Some(reason) = self.filter.as_ref().and_then(|filter| (filter.0)(header)) else {
            return false;
        };
        self.unavailable.push(UnavailablePage {
            section: self.section.title(),
            header,
            document,
            reason: reason.to_owned(),
        });
        true
    }

    /// `Add<TPageType>(header, iconPath, description)` for a class without a
    /// document, created by `factory`.
    fn add_page(
        &mut self,
        factory: impl Fn() -> Ref<Page> + 'static,
        header: &'static str,
        icon_path: &str,
        description: &str,
    ) {
        if !self.excluded_by_host(header, "") {
            let icon_geometry = parse_icon(icon_path);
            self.items.push(PageItem::new(header, factory, icon_geometry, description, Some(&self.section), None));
        }
    }
}

/// `new TPageType()` for the class of `document`.
fn create_page(document: &str) -> Ref<Page> {
    let class = XamlClass::find(document).unwrap_or_else(|| panic!("the class of {document} is not declared"));
    from_markup_value::<Ref<Page>>(&Some((class.create)()))
        .unwrap_or_else(|| panic!("the class of {document} is not a page"))
}
