//! The icons of the commands of Office editors: lines and areas on a grid of 20 by 20, in the color
//! of the text and one more.
//!
//! An icon is made of layers with `|` between them. The first letters of a layer say how it is
//! drawn: `-` is a line, `+` a thick line and `#` an area, and with an `a` before it in the second
//! color; `a~` is an area in a pale second color. A layer has parts with `;` between them: `r` is a
//! rectangle with its left, top, width and height, `c` a circle with its center and radius, and all
//! else is path data.

use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::{
    Color, DrawingContext, Geometry, IBrush, IPen, Pen, PenLineCap, PenLineJoin, SolidColorBrush,
};
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, instantiate, FerroObjectImpl, FerroProperty, Matrix, Rect, Ref,
    Size, StyledElementImpl, StyledProperty, Visual, VisualImpl,
};
use ferroui_controls::documents::TextElement;
use ferroui_controls::{Control, ControlImpl};
use rustc_hash::FxHashMap;
use std::cell::RefCell;
use std::fmt::Write;
use std::rc::Rc;

/// The second color of the icons. It can be seen on light and on dark.
const ACCENT: Color = Color::from_rgb(0x2F, 0x80, 0xDA);
/// The size of the grid.
const GRID: f64 = 20.0;
const THIN: f64 = 1.25;
const THICK: f64 = 2.0;
const PALE: f64 = 0.35;

#[rustfmt::skip]
const ICONS: &[(&str, &str)] = &[
    // Files
    ("New", "-M5,2.5H11.5L15.5,6.5V9 M9,17.5H5V2.5 M11.5,2.5V6.5H15.5|a+M14,11.5V17.5 M11,14.5H17"),
    ("Open", "-M2.5,16V4.5H7.5L9.5,6.5H16V9 M2.5,16L5.5,9H18.5L15.5,16Z"),
    ("Save", "-M3,3H14L17,6V17H3Z;r6.5,3,6,4|a-M6,17V11.5H14V17"),
    ("SaveAs", "-M9,17H3V3H14L17,6V9;r6.5,3,6,4|a-M10.5,18L11.2,15.3L16.3,10.2L18.3,12.2L13.2,17.3Z"),
    ("Export", "-M10,17.5H4.5V2.5H11L15,6.5V9 M11,2.5V6.5H15|a-M9,13H17.5 M14.5,10L17.5,13L14.5,16"),
    ("ExportPictures", "-M9,16H2.5V4H17.5V9;c6.5,7.5,1.2;M2.5,14L7,10.5L9.5,12.5|a-M11,14H18 M15.5,11.5L18,14L15.5,16.5"),
    ("Print", "-M5.5,7V2.5H14.5V7 M5.5,14H2.5V7H17.5V14H14.5|a-r5.5,11.5,9,6"),
    ("Info", "-c10,10,7.5|+M10,9V14|#c10,6.3,1"),
    ("InspectDocument", "-M9,17.5H4.5V2.5H11L15,6.5V8 M11,2.5V6.5H15|a-c13,12.5,3;M15.2,14.7L17.8,17.3"),
    ("Close", "-M4.5,4.5L15.5,15.5 M15.5,4.5L4.5,15.5"),
    // Steps, the clipboard and the search
    ("Undo", "-M4,8H12A4.5,4.5 0 0 1 12,17H8|a-M7.5,4.5L4,8L7.5,11.5"),
    ("Redo", "-M16,8H8A4.5,4.5 0 0 0 8,17H12|a-M12.5,4.5L16,8L12.5,11.5"),
    ("Cut", "-M6.6,13.2L13.5,2.5 M13.4,13.2L6.5,2.5|a-c5,15.3,2.3;c15,15.3,2.3"),
    ("Copy", "-M7,14H3.5V2.5H12.5V5|a-r7,5.5,9.5,12"),
    ("Paste", "-M8.5,16.5H3.5V4H6.5 M12.5,4H15.5V7.5;r6.5,2.5,6,3|a-r9.5,8.5,7.5,9"),
    ("PasteSource", "-M8.5,16.5H3.5V4H6.5 M12.5,4H15.5V7.5;r6.5,2.5,6,3|a-M10,17.5L11,14.5L15.5,9L17.5,11L12.5,16.5Z"),
    ("PasteText", "-M8.5,16.5H3.5V4H6.5 M12.5,4H15.5V7.5;r6.5,2.5,6,3|a-M9.5,17.5L13.3,8.5L17,17.5 M10.8,14.5H15.7"),
    ("PastePicture", "-M8.5,16.5H3.5V4H6.5 M12.5,4H15.5V7;r6.5,2.5,6,3|a-r9,9.5,8.5,7.5;M9,15.5L12,12.8L14,14.5L17.5,11.8"),
    ("Duplicate", "-M6.5,13H2.5V3H12.5V6.5|a-r6.5,6.5,11,10;M12,9V14 M9.5,11.5H14.5"),
    ("Delete", "-M3.5,5H16.5 M7.5,5V2.5H12.5V5 M5,5L6,17.5H14L15,5 M8.3,8L8.7,14.5 M11.7,8L11.3,14.5"),
    ("SelectAll", "-M5,2.5H2.5V5 M8,2.5H12 M15,2.5H17.5V5 M17.5,8V12 M17.5,15V17.5H15 M12,17.5H8 M5,17.5H2.5V15 M2.5,12V8|a~r6,6,8,8|a-r6,6,8,8"),
    ("SelectObjects", "-M5,2.5L15.5,12H10.5L13,17L10.8,18L8.3,13L5,16Z"),
    ("AnimationPainter", "-M10,2L11.6,6.2L16,6.5L12.6,9.3L13.7,13.6L10,11.2L6.3,13.6L7.4,9.3L4,6.5L8.4,6.2Z|a-M3,17.5H8 M10.5,17.5H13 M15.5,17.5H17"),
    ("FormatPainter", "-r4,2.5,10.5,4.5;M14.5,4.5H17V9.5H9.5V12|a-r8,12,3,5.5"),
    ("Find", "-c8.5,8.5,5.5;M12.6,12.6L17.5,17.5"),
    ("Replace", "-M3,8.5L5.5,2.5L8,8.5 M3.9,6.5H7.1|a-M12,11.5H15A1.5,1.5 0 0 1 15,14.5H12ZM12,14.5H15.5A1.5,1.5 0 0 1 15.5,17.5H12Z|-M11,4H15V8 M13,6L15,8L17,6 M5.5,11.5V15.5H9 M7,13.5L9,15.5L7,17.5"),
    // Slides
    ("NewSlide", "-M10,15.5H2.5V4.5H17.5V9.5;M5.5,7.5H14.5|a+M14.5,11.5V17.5 M11.5,14.5H17.5"),
    ("DuplicateSlide", "-M5,12.5H2.5V3.5H14.5V6|a-r5.5,6.5,12,9;M8,9.5H15"),
    ("DeleteSlide", "-M9.5,15.5H2.5V4.5H17.5V9.5;M5.5,7.5H14.5|a-M12,12L17,17 M17,12L12,17"),
    ("ReuseSlides", "-M8.5,15.5H2.5V6.5H13.5V9;M5,9.5H11|a+M14.5,11.5V17.5 M12,15L14.5,17.5L17,15|a-M6.5,3.5H17.5V9"),
    ("HideSlide", "-r2.5,4.5,15,11|a-M4,17L16,3"),
    ("Layout", "-r2.5,3.5,15,13;r5,6,10,2.5|a-r5,11,4,3;r11,11,4,3"),
    ("ResetSlide", "-M9,15.5H2.5V4.5H17.5V9;M5.5,7.5H14.5|a-M11,14A3.2,3.2 0 1 0 12,11.7 M11.5,9.8V12.2H13.9"),
    ("AddSection", "-M2.5,4H17.5 M6,8H17.5V11.5H6Z;M6,14.5H17.5V18H6Z|a-M2.5,7V16.5 M2.5,9.7H6 M2.5,16.2H6"),
    ("SlideSize", "-r2.5,5,15,10|a-M5,10H15 M7,8L5,10L7,12 M13,8L15,10L13,12"),
    // Text
    ("Bold", "+M6,3.5H10.5A3.1,3.1 0 0 1 10.5,9.7H6Z M6,9.7H11.3A3.4,3.4 0 0 1 11.3,16.5H6Z"),
    ("Italic", "-M8.5,3.5H14 M6,16.5H11.5 M11.5,3.5L8.5,16.5"),
    ("Underline", "-M5.5,3V9A4.5,4.5 0 0 0 14.5,9V3|a-M4.5,17H15.5"),
    ("Strikethrough", "-M14,5.5C13,3 6.5,2.5 6.5,6.5C6.5,8.5 8,9.3 10,10 M12.5,11.5C16,14 12.5,17 10,17C7.5,17 6,15.5 5.5,13.5|a-M3,10.5H17"),
    ("Superscript", "-M3,7L10,16.5 M10,7L3,16.5|a-M13,4.5A1.8,1.8 0 1 1 16.3,5.5L13,9H17"),
    ("Subscript", "-M3,3.5L10,13 M10,3.5L3,13|a-M13,12.5A1.8,1.8 0 1 1 16.3,13.5L13,17H17"),
    ("GrowFont", "-M2.5,16.5L7.5,4L12.5,16.5 M4.3,12H10.7|a-M13.5,7L15.7,4.5L18,7"),
    ("ShrinkFont", "-M4,16.5L8,6.5L12,16.5 M5.5,13H10.5|a-M13.5,4.5L15.7,7L18,4.5"),
    ("ClearFormatting", "-M2.5,13.5L7.5,2.5L11,10 M4.3,9.5H10|a-M9,15L13.5,10.5L17.5,14.5L14.5,17.5H11.5Z"),
    ("ChangeCase", "-M1.8,15.5L6,4.5L10.2,15.5 M3.3,11.8H8.7|a-c14,12.2,3.3;M17.5,8.7V15.7"),
    ("Eyedropper", "-M12,5L15,8L7,16L3.5,17L4.5,13.5Z|a+M10,4.5L15.5,10|a#M13.2,6.2L15.2,3.4A1.3,1.3 0 0 1 17.1,5.3L14.3,7.3Z"),
    ("FontColor", "-M5,13L10,2.5L15,13 M6.9,9H13.1|a#r3,15,14,3"),
    ("Highlight", "-M6.5,10.5L12.5,3L16.5,6.5L10,13.5Z M6.5,10.5L5.5,13L7.5,14.5L10,13.5|a#r3,16,14,2.5"),
    ("CharacterSpacing", "-M2.5,11.5L5.5,3.5L8.5,11.5 M3.7,8.7H7.3 M11.5,3.5L14.5,11.5L17.5,3.5|a-M3,15.5H17 M5,13.5L3,15.5L5,17.5 M15,13.5L17,15.5L15,17.5"),
    ("TextTransform", "-M3,15Q10,8 17,15|a-M3,10Q10,1 17,10 M6.5,7.5V12 M10,5.5V10.5 M13.5,7.5V12"),
    ("TextEffects", "-M4,16L10,3L16,16H12.8L11.6,13H8.4L7.2,16Z M9.3,10.3H10.7L10,8.5Z|a-M15,2.5V5.5 M13.5,4H16.5 M17.5,8V10 M16.5,9H18.5"),
    ("Font", "-M2.5,15.5L7,4L11.5,15.5 M4.2,11.5H9.8|a-M12,16.5L15,8.5L18,16.5 M13.1,13.7H16.9"),
    // Paragraphs
    ("AlignTextLeft", "-M3,4H17 M3,8H12 M3,12H17 M3,16H12"),
    ("AlignTextCenter", "-M3,4H17 M5.5,8H14.5 M3,12H17 M5.5,16H14.5"),
    ("AlignTextRight", "-M3,4H17 M8,8H17 M3,12H17 M8,16H17"),
    ("JustifyText", "-M3,4H17 M3,8H17 M3,12H17 M3,16H17"),
    ("DistributeText", "-M5.5,4H14.5 M5.5,8H14.5 M5.5,12H14.5 M5.5,16H14.5|a-M2.5,3V17 M17.5,3V17"),
    ("Bullets", "-M8,4.5H17.5 M8,10H17.5 M8,15.5H17.5|a#c4,4.5,1.4;c4,10,1.4;c4,15.5,1.4"),
    ("Numbering", "-M8.5,4.5H17.5 M8.5,10H17.5 M8.5,15.5H17.5|a-M3,3.5L4.3,2.5V6.5 M2.8,9A1.3,1.3 0 1 1 5.2,9.6L2.8,12H5.5 M2.8,13.8H5.3L4,15.3A1.3,1.3 0 1 1 2.8,17.2"),
    ("IncreaseIndent", "-M3,3.5H17 M10,8H17 M10,12H17 M3,16.5H17|a-M2.5,10H7.5 M5.5,8L7.5,10L5.5,12"),
    ("DecreaseIndent", "-M3,3.5H17 M10,8H17 M10,12H17 M3,16.5H17|a-M2.5,10H7.5 M4.5,8L2.5,10L4.5,12"),
    ("LineSpacing", "-M9.5,4H17.5 M9.5,8H17.5 M9.5,12H17.5 M9.5,16H17.5|a-M4.5,4V16 M2.5,6L4.5,4L6.5,6 M2.5,14L4.5,16L6.5,14"),
    ("LeftToRight", "-M9,13V3H15 M12.5,3V13 M9,3A3,3 0 0 0 9,9|a-M4,16.5H16 M14,14.5L16,16.5L14,18.5"),
    ("RightToLeft", "-M9,13V3H15 M12.5,3V13 M9,3A3,3 0 0 0 9,9|a-M4,16.5H16 M6,14.5L4,16.5L6,18.5"),
    ("TextDirection", "-M3,13L6.5,3.5L10,13 M4.3,9.7H8.7|a-M14,3V16.5 M11.5,14L14,16.5L16.5,14"),
    ("TextTop", "-M3,3H17|a-M5,6.5H15 M5,9.5H15|-M10,18V13 M8,15L10,13L12,15"),
    ("TextMiddle", "-M3,10H17|a-M5,7H15 M5,13H15|-M10,1.5V4.5 M8.5,3L10,4.5L11.5,3 M10,18.5V15.5 M8.5,17L10,15.5L11.5,17"),
    ("TextBottom", "-M3,17H17|a-M5,10.5H15 M5,13.5H15|-M10,2V7 M8,5L10,7L12,5"),
    ("TextColumns", "-M3,4H8.5 M3,8H8.5 M3,12H8.5 M3,16H8.5|a-M11.5,4H17 M11.5,8H17 M11.5,12H17 M11.5,16H17"),
    // Inserting
    ("Table", "-r2.5,3.5,15,13;M2.5,11.5H17.5 M7.5,7.5V16.5 M12.5,7.5V16.5|a#r2.5,3.5,15,4"),
    ("InsertPicture", "-r2.5,3.5,15,13|a-c7,7.8,1.5;M2.5,14.5L7.5,10.5L10.5,13L14,9.5L17.5,12.5"),
    ("PhotoAlbum", "-r4.5,2.5,13,15;M4.5,6H2.5 M4.5,10H2.5 M4.5,14H2.5|a-r7,5.5,8,7;c9.5,8,0.9;M7,11.5L9.8,9.8L11.3,11L13,9.3L15,11"),
    ("InsertVideo", "-r2.5,3.5,15,13;M6,3.5V16.5 M14,3.5V16.5 M2.5,7.8H6 M2.5,12.2H6 M14,7.8H17.5 M14,12.2H17.5|a#M8.5,7.3L12.3,10L8.5,12.7Z"),
    ("InsertObject", "-r2.5,3.5,15,13;M2.5,6.8H17.5|a-M7.3,9H11L13,11V14.3H7.3Z"),
    ("InsertSlideZoom", "-M12,4H2.5V16H17.5V11|a-r9,2.5,8.5,6;M5,13.5L8,10.5 M5,11V13.5H7.5"),
    ("InsertSectionZoom", "-M2.5,4H7 M2.5,8H7 M2.5,12H7 M2.5,16H7|a-r10,3,7.5,5.5;M13.7,17V11.5 M11.5,13.5L13.7,11.3L15.9,13.5"),
    ("InsertSummaryZoom", "-r2.5,3.5,15,13|a-r5,6.5,4,3;r11,6.5,4,3;r5,11.5,4,3;r11,11.5,4,3"),
    ("ReturnToZoom", "-r2.5,3.5,15,13|a-M14,13V9.5A2,2 0 0 0 12,7.5H6.5 M9,5L6.5,7.5L9,10"),
    ("ZoomTransition", "-r6.5,7,7,6|a-M6,6L2.5,3 M2.5,5.5V3H5 M14,6L17.5,3 M15,3H17.5V5.5 M6,14L2.5,17 M2.5,14.5V17H5 M14,14L17.5,17 M15,17H17.5V14.5"),
    ("PlayMedia", "-c10,10,7.5|a#M8,6.3L14,10L8,13.7Z"),
    ("TrimMedia", "-M2.5,10H4 M16,10H17.5 M6.5,10V10.5 M8.3,7.5V12.5 M10.1,5.8V14.2 M11.9,8V12 M13.7,9.5V10.5|a+M6,4H4.2V16H6 M14,4H15.8V16H14"),
    ("AddBookmark", "-M9.5,3H4.5V17L9,13.2L13.5,17V9.5|a+M14.5,2.5V7.5 M12,5H17"),
    ("RemoveBookmark", "-M9.5,3H4.5V17L9,13.2L13.5,17V9.5|a+M12.5,3.2L16.5,6.8 M16.5,3.2L12.5,6.8"),
    ("PlayInBackground", "-M2.5,8H5L8.5,5V15L5,12H2.5Z|a-M10.5,8A3,3 0 0 1 10.5,12 M12.2,6A5.5,5.5 0 0 1 12.2,14;M15,10H18 M16.5,8.5L18,10L16.5,11.5"),
    ("InsertAudio", "-M3,7.5H6L10.5,3.5V16.5L6,12.5H3Z|a-M13,7.5A3.5,3.5 0 0 1 13,12.5 M15,5A7,7 0 0 1 15,15"),
    ("Shapes", "-r2.5,8.5,8.5,8.5|a-c12.7,7.3,4.8"),
    ("Icons", "-c10,10,7.5|a-M6.5,11.5A3.8,3.8 0 0 0 13.5,11.5|#c7.5,8,1;c12.5,8,1"),
    ("SmartArt", "-r2.5,3.5,6,4;r2.5,12.5,6,4|a-r12,8,5.5,4;M8.5,5.5H10.2V14.5H8.5 M10.2,10H12"),
    ("Chart", "-M2.5,2.5V17.5H17.5|a#r5,10,2.6,5.5;r9,6,2.6,9.5;r13,8,2.6,7.5"),
    ("TextBox", "-r2.5,3.5,15,13|a-M6.5,13.5L10,6L13.5,13.5 M7.8,11H12.2"),
    ("VerticalTextBox", "-r3.5,2.5,13,15|a-M6.5,13.5L14,10L6.5,6.5 M9,7.8V12.2"),
    ("HeaderFooter", "-M5,2.5H15V17.5H5Z|a#r7,4.5,6,2.3;r7,13.2,6,2.3"),
    ("WordArt", "-M3,5L5.5,15L8,8L10.5,15L13,5|a-M12,17L15,9L18,17 M13.1,14.2H16.9"),
    ("InsertDate", "-r2.5,4,15,13.5;M2.5,8H17.5 M6.5,2.5V5.5 M13.5,2.5V5.5|a#r5.5,10.5,3,2.5;r11,10.5,3,2.5"),
    ("InsertSlideNumber", "-r2.5,3.5,15,13|a-M8,7L6.5,13 M13,7L11.5,13 M5.5,9H14 M5,11.3H13.5"),
    ("InsertLink", "-M8.5,6H6A4,4 0 0 0 6,14H8.5 M11.5,6H14A4,4 0 0 1 14,14H11.5|a-M6.5,10H13.5"),
    ("RemoveLink", "-M8.5,6H6A4,4 0 0 0 6,14H8.5 M11.5,6H14A4,4 0 0 1 14,14H11.5|a-M4,17L16,3"),
    ("ActionButton", "-r2.5,4.5,15,11|a#M8,7L13.5,10L8,13Z"),
    ("ChartAxes", "-M4,2.5V16H17.5|a-M2,5H4 M2,10.5H4 M7,16V18 M12,16V18"),
    ("ChartAxisTitles", "-M6.5,2.5V13.5H17.5|a-M2.5,5V11 M9,17H15"),
    ("ChartTitle", "-M3.5,7.5V17.5H17.5|#r6,12,2.4,5;r10,9.5,2.4,8;r14,11,2.4,6.5|a+M5.5,3.5H15.5"),
    ("ChartLabels", "-M2.5,17.5H17.5;r4,10,4,7.5;r12,7.5,4,10|a+M4,6.5H8 M12,4H16"),
    ("ChartTable", "-M5,2.5V9.5H17.5|#r7,5.5,2.4,4;r12,3.5,2.4,6|a-r2.5,11.5,15,6;M2.5,14.5H17.5 M7.5,11.5V17.5 M12.5,11.5V17.5"),
    ("ChartErrorBars", "-M2.5,17.5H17.5;r4,10,4,7.5;r12,8,4,9.5|a-M6,6.5V13 M4.5,6.5H7.5 M4.5,13H7.5 M14,3.5V12 M12.5,3.5H15.5 M12.5,12H15.5"),
    ("ChartGridlines", "-M3.5,2.5V17.5H17.5|a-M3.5,5H17.5 M3.5,9H17.5 M3.5,13H17.5"),
    ("ChartLegend", "-M2.5,2.5V17.5H11.5|#r4.5,10,2.2,7.5;r8,6.5,2.2,11|a#r13,5,2,2;r13,9.5,2,2|a-M16.3,6H18 M16.3,10.5H18"),
    ("ChartLines", "-M2.5,17.5H17.5 M3,8L8,4.5L12.5,9L17,5|a-M3,8V17.5 M8,4.5V17.5 M12.5,9V17.5 M17,5V17.5"),
    ("ChartTrendline", "-M2.5,2.5V17.5H17.5|#c6,12.5,1.2;c9,13,1.2;c11.5,8.5,1.2;c15.5,8.5,1.2|a+M4.5,15L17,4.5"),
    ("ChartUpDownBars", "-M2.5,17.5H17.5;r4,5,3.6,7|#r11.5,7.5,3.6,6.5|a-M3,5L9.5,7.5L17,4 M3,12L9.5,10L17,14"),
    ("ChartColumn", "-M2.5,17.5H17.5|#r3.5,9,3,8.5;r13,6.5,3,11|a#r8.2,3.5,3,14"),
    ("ChartLine", "-M2.5,2.5V17.5H17.5 M4.5,13L8.5,8L12,11L17,4.5|a-M4.5,15L9,12.5L13,14.5L17,10"),
    ("ChartPie", "-M9,4A7,7 0 1 0 16,11H9Z|a#M11.5,2A6.5,6.5 0 0 1 18,8.5H11.5Z"),
    ("ChartBar", "-M2.5,2.5V17.5|#r2.5,3.5,8.5,3;r2.5,13,11,3|a#r2.5,8.2,14,3"),
    ("ChartArea", "-M2.5,17.5H17.5|#M2.5,17.5V13L7.5,9.5L12.5,12.5L17.5,8.5V17.5Z|a-M2.5,9L7.5,4.5L12.5,8L17.5,3"),
    ("ChartScatter", "-M2.5,2.5V17.5H17.5|#c6.5,13,1.4;c10,8.5,1.4;c15,11.5,1.4|a#c8,5,1.4;c13.5,5.5,1.4;c11.5,14,1.4"),
    ("ChartStock", "-M2.5,17.5H17.5 M5,3.5V14.5 M10,5V12.5 M15,2.5V13|#r3.5,6,3,5|a#r8.5,7,3,4;r13.5,4.5,3,5.5"),
    ("ChartSurface", "-M2,12.5L8,7.5L12,10.5L18,5V11L12,17L8,13.5L2,17.5Z|a-M8,7.5V13.5 M12,10.5V17 M2,15L8,10.5L12,13.7L18,8"),
    ("ChartRadar", "-M10,2.5L17.3,7.8L14.5,16.5H5.5L2.7,7.8Z|a-M10,6L13.5,9L12.5,14L7,13L5.8,8.7Z"),
    ("ChartType", "-M2.5,2.5V12.5H11.5|#r4.5,7.5,2.2,5;r8,4.5,2.2,8|a-M17.5,11A4.5,4.5 0 1 1 13,6.5V11Z"),
    ("ChartElements", "-M2.5,2.5V15.5H11|#r5,9.5,2.4,6;r9,5,2.4,10.5|a+M15.5,11V18 M12,14.5H19"),
    ("ChartLayout", "-r2.5,2.5,15,15;M2.5,6.5H17.5|#r5,12,2,4;r8,9.5,2,6.5|a-M13,9H15.5 M13,12H15.5"),
    ("ChartColors", "#r2.5,3,3.4,14;r10.1,3,3.4,14|a#r6.3,3,3.4,14|a~r13.9,3,3.4,14"),
    ("ChartStyles", "-M2.5,2.5V15H10|#r4.5,9,2.2,6;r8,5.5,2.2,7|a-M10.5,17.5L11.5,14.5L16,9L18,11L13.5,16.5Z"),
    ("ChartData", "-r2.5,2.5,15,15;M2.5,6.5H17.5 M7.5,2.5V17.5 M2.5,12H7.5|a#r9,13,1.8,3;r11.8,10.5,1.8,5.5;r14.6,8.5,1.8,7.5"),
    ("ChartSwitch", "-r2.5,2.5,6.5,4;r2.5,11,4,6.5|a-M11.5,4.5H15.5V14.5H9 M11.5,12L9,14.5L11.5,17 M13,7L15.5,4.5"),
    ("ChartSelectData", "-M5,2.5H2.5V5 M8,2.5H12 M15,2.5H17.5V5 M17.5,8V12 M17.5,15V17.5H15 M12,17.5H8 M5,17.5H2.5V15 M2.5,12V8|a#r5.5,10.5,2.2,4.5;r8.9,5.5,2.2,9.5;r12.3,8,2.2,7"),
    ("Equation", "-M4,5H13 M6.5,5C6.5,9 6,13 4.5,16 M11,5V13.5C11,15.5 13,16 14,14.5|a-M14.5,8.5H18 M14.5,11H18"),
    ("EquationFraction", "-M3.5,10H16.5|a-r7,2.5,6,5;r7,12.5,6,5"),
    ("EquationScript", "-r3,7,8,10|a-r13,2.5,4.5,5.5"),
    ("EquationRadical", "-M2,10.5L4,9.5L7,17L10,3.5H18|a-r11.5,7,5.5,9"),
    ("EquationIntegral", "-M12.5,4C11.5,1.5 9.5,2 9,5L7,15C6.5,18 4.5,18.5 3.5,16|a-r13,7.5,4.5,6"),
    ("EquationOperator", "-M11,5V3H3L7.5,10L3,17H11V15|a-r13.5,7,4,6"),
    ("EquationBracket", "-M6,2.5H3V17.5H6 M14,2.5H17V17.5H14|a-r6.8,6.5,6.4,7"),
    ("EquationFunction", "-M9.5,3.5C7,2 6,4 5.8,7L5,13C4.7,16.5 3.5,17.5 2,16.5 M3,8.5H8.5|a-M11.5,8L17,15.5 M17,8L11.5,15.5"),
    ("EquationAccent", "-r5,8,10,9.5|a-M5.5,5.5L10,2.5L14.5,5.5"),
    ("EquationLimit", "-M3,3V10H6 M8.5,5.5V10 M11,10V5.5L13.7,8L16.5,5.5V10 M8.5,3V3.8|a-r7,13,6.5,4.5"),
    ("EquationArrow", "-M2.5,13H17.5 M14.5,10L17.5,13L14.5,16|a-r7,3,6,5.5"),
    ("EquationMatrix", "-M5,2.5H2.5V17.5H5 M15,2.5H17.5V17.5H15|a-r5.5,5,3,3.5;r11.5,5,3,3.5;r5.5,11.5,3,3.5;r11.5,11.5,3,3.5"),
    ("EquationProfessional", "-M3,10H12|a-M5,3.5L10,8 M10,3.5L5,8 M5,12.5L7.5,15L10,12.5 M7.5,15V17.5|-M14,8.5H18 M14,11.5H18"),
    ("EquationLinear", "-M2.5,7L7,13.5 M7,7L2.5,13.5 M12,5L8.5,15.5|a-M12.5,7L15,10.3L17.5,7 M15,10.3V14"),
    ("EquationText", "-M4,15.5L8.5,4L13,15.5 M5.7,11.5H11.3|a-M15.5,8.5V15.5 M15.5,12A1.8,2 0 1 0 15.5,12.5"),
    ("Symbol", "-M4,16.5H8V14.5A6,6 0 1 1 12,14.5V16.5H16"),
    // Drawing
    ("Pen", "-M4,16L5,12.5L14,3.5L16.5,6L7.5,15Z M12.3,5.2L14.8,7.7|a-M3,18H11"),
    ("Highlighter", "-M6.5,10.5L12.5,3L16.5,6.5L10,13.5Z M6.5,10.5L5.5,13L7.5,14.5L10,13.5|a+M3,17.5H13"),
    ("Eraser", "-M3,12.5L11.5,4L17,9.5L9.5,17H7Z M7.5,8L13,13.5|a-M9.5,17H17"),
    ("Freeform", "-M3,15L6,4L12,7.5L17,5L14,16Z|a#c3,15,1.5;c6,4,1.5;c12,7.5,1.5;c17,5,1.5;c14,16,1.5"),
    ("Curve", "-M3,15C5,2 9,2 10.5,9C12,17 16,16 17,5|a#c3,15,1.5;c10.5,9,1.5;c17,5,1.5"),
    ("Scribble", "-M3,13C4,5 8,3 7.5,8C7,13 5,15 7.5,15C11,15 11,5 13.5,6C16,7 11,15 17,13"),
    ("Line", "-M3.5,16.5L16.5,3.5"),
    ("Arrow", "-M3.5,16.5L16,4 M10,4H16V10"),
    ("ElbowConnector", "-M3,4H10V16H17"),
    ("CurvedConnector", "-M3,4C12,4 8,16 17,16"),
    // Arranging
    ("BringToFront", "-M5,8.5H2.5V2.5H8.5V5 M15,11.5H17.5V17.5H11.5V15|a~r5.5,5.5,9,9|a-r5.5,5.5,9,9"),
    ("SendToBack", "-r2.5,2.5,7,7;r10.5,10.5,7,7|a-M12.5,7H14V8 M7,12.5V14H8"),
    ("BringForward", "-M6,12.5H2.5V2.5H12.5V6|a~r6.5,6.5,11,11|a-r6.5,6.5,11,11"),
    ("SendBackward", "-r2.5,2.5,10,10|a-M15,7.5H17.5V17.5H7.5V15"),
    ("Arrange", "-r2.5,2.5,8,8|a~r7.5,7.5,10,10|a-r7.5,7.5,10,10"),
    ("Group", "-r2.5,2.5,3,3;r14.5,2.5,3,3;r2.5,14.5,3,3;r14.5,14.5,3,3;M5.5,4H14.5 M5.5,16H14.5 M4,5.5V14.5 M16,5.5V14.5|a#r7,7,4,4;r9.5,9.5,4,4"),
    ("Ungroup", "-r2.5,2.5,3,3;r8,8,3,3;r2.5,8,3,3;r8,2.5,3,3|a-r14.5,14.5,3,3;M13,9H16V13 M9,13V16H13"),
    ("AlignLeft", "-M3,2.5V17.5|a#r5.5,4.5,11,3.5;r5.5,12,6.5,3.5"),
    ("AlignCenter", "-M10,2.5V17.5|a#r4,4.5,12,3.5;r6.5,12,7,3.5"),
    ("AlignRight", "-M17,2.5V17.5|a#r3.5,4.5,11,3.5;r8,12,6.5,3.5"),
    ("AlignTop", "-M2.5,3H17.5|a#r4.5,5.5,3.5,11;r12,5.5,3.5,6.5"),
    ("AlignMiddle", "-M2.5,10H17.5|a#r4.5,4,3.5,12;r12,6.5,3.5,7"),
    ("AlignBottom", "-M2.5,17H17.5|a#r4.5,3.5,3.5,11;r12,8,3.5,6.5"),
    ("DistributeHorizontally", "-M2.5,2.5V17.5 M17.5,2.5V17.5|a#r5,6,3,8;r12,6,3,8"),
    ("DistributeVertically", "-M2.5,2.5H17.5 M2.5,17.5H17.5|a#r6,5,8,3;r6,12,8,3"),
    ("RotateRight", "-M16,16.5H6.5V10H16Z|a-M4,11V8A4.5,4.5 0 0 1 8.5,3.5H12 M10,1.5L12,3.5L10,5.5"),
    ("RotateLeft", "-M4,16.5H13.5V10H4Z|a-M16,11V8A4.5,4.5 0 0 0 11.5,3.5H8 M10,1.5L8,3.5L10,5.5"),
    ("FlipHorizontal", "-M8,4.5V15.5H2.5Z|a-M12,4.5V15.5H17.5Z|-M10,2V4 M10,6V8 M10,10V12 M10,14V16 M10,18V18.5"),
    ("FlipVertical", "-M4.5,8H15.5V2.5Z|a-M4.5,12H15.5V17.5Z|-M2,10H4 M6,10H8 M10,10H12 M14,10H16 M18,10H18.5"),
    ("SelectionPane", "-r2.5,3.5,15,13;M11,3.5V16.5 M13,7H15.5 M13,10H15.5 M13,13H15.5|a~r4.5,7,4.5,5|a-r4.5,7,4.5,5"),
    ("HideShape", "-M2.5,10C6,4 14,4 17.5,10C14,16 6,16 2.5,10Z;c10,10,2.5|a-M4,16.5L16,3.5"),
    ("LockShape", "-r4.5,9,11,8.5;M7,9V6A3,3 0 0 1 13,6V9|a#c10,13.2,1.5"),
    // Shapes and pictures
    ("ShapeFill", "-M4,9L10,3L16,9L10,15Z M8,1.5L10,3.5|a#M17,11C18.5,13.5 18.3,15 17,15C15.7,15 15.5,13.5 17,11Z;r3,16.5,14,2"),
    ("ShapeOutline", "-M4,13L5,10L12.5,2.5L15,5L7.5,12.5Z|a#r3,16,14,2.5"),
    ("ShapeEffects", "-M10,2.5L16,5.5V12L10,15L4,12V5.5Z M4,5.5L10,8.5L16,5.5 M10,8.5V15|a-M5,17.5H15"),
    ("EditShape", "-M3.5,6L10,3L16.5,6V13L10,17L3.5,13Z|a#c3.5,6,1.6;c16.5,6,1.6;c10,17,1.6"),
    ("EditPoints", "-M4,15C5,7 9,4.5 16,5|a#r2.5,13.5,3,3;r14.5,3.5,3,3|a-M4,15L11,15;c12.5,15,1.5"),
    ("MergeShapes", "-M3,3H12V8H17V17H8V12H3Z|a-M8,12V8H12V12Z"),
    ("MergeUnion", "a#M3,3H12V8H17V17H8V12H3Z"),
    ("MergeCombine", "a#M3,3H12V8H8V12H3Z;M12,8H17V17H8V12H12Z"),
    ("MergeFragment", "a#M2.5,2.5H11.5V7H7V11.5H2.5Z;r8.5,8.5,3,3;M13,8.5H17.5V17.5H8.5V13H13Z"),
    ("MergeIntersect", "-r3,3,9,9;r8,8,9,9|a#r8,8,4,4"),
    ("MergeSubtract", "-r8,8,9,9|a#M3,3H12V8H8V12H3Z"),
    ("QuickStyles", "-r2.5,2.5,6.5,6.5;r2.5,11,6.5,6.5|a#r11,2.5,6.5,6.5|a~r11,11,6.5,6.5|a-r11,11,6.5,6.5"),
    ("Crop", "-M5.5,1.5V14.5H18.5 M1.5,5.5H14.5V18.5"),
    ("ChangePicture", "-M9,16.5H2.5V3.5H17.5V9;c6.5,7.3,1.3;M2.5,14L7,10.5L9,12|a-M11,13.5H17.5L15.5,11.5 M17.5,16.5H11L13,18.5"),
    ("ResetPicture", "-M9,16.5H2.5V3.5H17.5V9;c6.5,7.3,1.3;M2.5,14L7,10.5L9,12|a-M11,14.5A3.2,3.2 0 1 0 12,12.2 M11.5,10.3V12.7H13.9"),
    ("CompressPictures", "-r2.5,3.5,15,13|a-M5,6L8.5,8.8 M8.5,6V8.8H5 M15,14L11.5,11.2 M11.5,14V11.2H15"),
    ("SetTransparentColor", "-r2.5,3.5,15,13|a#r5,6,3.3,2.7;r11.6,6,3.4,2.7;r8.3,8.7,3.3,2.7;r5,11.4,3.3,2.7;r11.6,11.4,3.4,2.7"),
    ("Corrections", "-c10,10,3.5;M10,2V4 M10,16V18 M2,10H4 M16,10H18 M4.3,4.3L5.8,5.8 M14.2,14.2L15.7,15.7 M15.7,4.3L14.2,5.8 M5.8,14.2L4.3,15.7|a#M10,6.5A3.5,3.5 0 0 1 10,13.5Z"),
    ("ColorView", "-r2.5,3.5,15,13|a#r4.5,5.5,3.5,9|#r8.3,5.5,3.5,9|a~r12,5.5,3.5,9"),
    ("GrayscaleView", "-c10,10,7.5|#M10,2.5A7.5,7.5 0 0 1 10,17.5Z|a-M5,10H8"),
    ("BlackAndWhiteView", "-r2.5,3.5,15,13|#M2.5,16.5L17.5,3.5V16.5Z"),
    ("PictureColor", "-M10,2.5A7.5,7.5 0 1 0 10,17.5C12,17.5 11,15.5 11,14.5C11,13 12,12.5 13.5,12.5H15C17,12.5 17.5,11 17.5,10A7.5,7.5 0 0 0 10,2.5Z|a#c6.3,9,1.3;c9,5.8,1.3;c13,6.8,1.3"),
    ("Transparency", "-r2.5,2.5,15,15|a#r2.5,2.5,5,5;r12.5,2.5,5,5;r7.5,7.5,5,5;r2.5,12.5,5,5;r12.5,12.5,5,5"),
    ("PictureBorder", "-r2.5,2.5,15,11;r5.5,5.5,9,5|a#r3,16,14,2.5"),
    ("FormatPane", "-r2.5,3.5,15,13;M11.5,3.5V16.5|a-M13.2,7H16 M13.2,10H16 M13.2,13H16"),
    // Tables
    ("InsertRowAbove", "-r2.5,9.5,15,8;M2.5,13.5H17.5 M10,9.5V17.5|a+M10,2V7 M7.5,4.5H12.5"),
    ("InsertRowBelow", "-r2.5,2.5,15,8;M2.5,6.5H17.5 M10,2.5V10.5|a+M10,13V18 M7.5,15.5H12.5"),
    ("InsertColumnLeft", "-r9.5,2.5,8,15;M13.5,2.5V17.5 M9.5,10H17.5|a+M2,10H7 M4.5,7.5V12.5"),
    ("InsertColumnRight", "-r2.5,2.5,8,15;M6.5,2.5V17.5 M2.5,10H10.5|a+M13,10H18 M15.5,7.5V12.5"),
    ("DeleteRows", "-M2.5,7V3H17.5V7 M2.5,13V17H17.5V13|a~r2.5,7,15,6|a-M8,8L12,12 M12,8L8,12"),
    ("DeleteColumns", "-M7,2.5H3V17.5H7 M13,2.5H17V17.5H13|a~r7,2.5,6,15|a-M8,8L12,12 M12,8L8,12"),
    ("ClearTable", "-M9.5,16.5H2.5V3.5H17.5V9.5 M2.5,7.5H17.5 M7.5,7.5V16.5|a-M10.5,15L14,11.5L17.5,15L15,17.5H13Z"),
    ("RenameLayout", "-M9,13.5H2.5V4H17.5V8;M5,7H12|a-M10.5,17.5L11.2,14.8L15.8,10.2L17.8,12.2L13.2,16.8Z"),
    ("DeleteTable", "-M9.5,16.5H2.5V3.5H17.5V9.5 M2.5,7.5H17.5 M7.5,7.5V16.5|a-M12,12L17,17 M17,12L12,17"),
    ("MergeCells", "-r2.5,3.5,15,13;M10,3.5V6 M10,14V16.5|a-M4.5,10H8 M6.5,8L8.5,10L6.5,12 M15.5,10H12 M13.5,8L11.5,10L13.5,12"),
    ("SplitCells", "-r2.5,3.5,15,13;M10,3.5V16.5|a-M8,10H4.5 M6.3,8.2L4.5,10L6.3,11.8 M12,10H15.5 M13.7,8.2L15.5,10L13.7,11.8"),
    ("SelectTable", "-r2.5,3.5,15,13;M2.5,8H17.5 M7.5,3.5V16.5|a#M9.5,9.5L17,14.5L13.5,15L12,18Z"),
    ("DistributeRows", "-r2.5,2.5,15,15;M2.5,10H17.5|a-M10,4.5V8 M8.5,6.5L10,8L11.5,6.5 M10,12V15.5 M8.5,14L10,15.5L11.5,14"),
    ("DistributeColumns", "-r2.5,2.5,15,15;M10,2.5V17.5|a-M4.5,10H8 M6.5,8.5L8,10L6.5,11.5 M12,10H15.5 M14,8.5L15.5,10L14,11.5"),
    ("Borders", "-r2.5,2.5,15,15;|a-M10,2.5V17.5 M2.5,10H17.5"),
    ("TableStyles", "-r2.5,3.5,15,13|a#r2.5,3.5,15,3.5|a~r2.5,10,15,3.3"),
    // Design
    ("Themes", "-r2.5,3.5,15,13|a-M5,13L8,6L11,13 M6,10.7H10|a#r12.5,6.5,3,6.5"),
    ("ThemeColors", "-r2.5,2.5,15,15|a#r2.5,2.5,7.5,7.5|a~r10,10,7.5,7.5"),
    ("Background", "-r2.5,3.5,15,13|a~M2.5,16.5L17.5,3.5V16.5Z|a-M2.5,16.5L17.5,3.5"),
    // Transitions and animations
    ("Transition", "-M8,4.5H2.5V15.5H8|a~M8.5,2.5L17.5,4.5V15.5L8.5,17.5Z|a-M8.5,2.5L17.5,4.5V15.5L8.5,17.5Z"),
    ("PreviewTransition", "-r2.5,3.5,15,13|a#M8,6.5L13.5,10L8,13.5Z"),
    ("PreviewAnimations", "-M10,2.5L12.2,7.6L17.5,8L13.5,11.6L14.8,17L10,14L5.2,17L6.5,11.6L2.5,8L7.8,7.6Z|a#M8.5,8L12.3,10.5L8.5,13Z"),
    ("TransitionToAll", "-r2.5,2.5,10,8;M5,13.5H15.5V5.5|a-M8,17H18V8.5"),
    ("EffectOptions", "-M10,3L12,7.5L17,8L13.2,11.3L14.3,16L10,13.5L5.7,16L6.8,11.3L3,8L8,7.5Z|a-M15,13V18 M13,16L15,18L17,16"),
    ("AddAnimation", "-M9.5,14.3L5.2,17L6.5,11.6L2.5,8L7.8,7.6L10,2.5L12.2,7.6L17.5,8L15.5,9.8|a+M14.5,12V18 M11.5,15H17.5"),
    ("AnimationPane", "-r2.5,3.5,15,13;M11.5,3.5V16.5|a#M7,6.5L8,8.8L10.3,9L8.6,10.6L9.2,13L7,11.8L4.8,13L5.4,10.6L3.7,9L6,8.8Z|-M13.2,7H16 M13.2,10H16 M13.2,13H16"),
    ("RemoveAnimations", "-M9.5,14.3L5.2,17L6.5,11.6L2.5,8L7.8,7.6L10,2.5L12.2,7.6L17.5,8L15.5,9.8|a-M12,12L17,17 M17,12L12,17"),
    ("Trigger", "-M11,2L4.5,11H9L8,18L15.5,8H10.5Z"),
    ("MoveUp", "-M10,17V4|a-M5,9L10,4L15,9"),
    ("MoveDown", "-M10,3V16|a-M5,11L10,16L15,11"),
    ("Clock", "-c10,10,7.5|a-M10,5.5V10L13,12"),
    // The show
    ("ShowFromStart", "-r2.5,3,15,10.5;M10,13.5V17 M6.5,17.5H13.5|a#M8,5.5L13,8.3L8,11Z"),
    ("ShowFromCurrent", "-r2.5,3,15,10.5;M10,13.5V17 M6.5,17.5H13.5|a#r6,5.5,1.5,5.5;M9,5.5L14,8.3L9,11Z"),
    ("PresenterView", "-r2.5,3.5,15,13;M12.5,3.5V16.5 M12.5,9H17.5|a#r4.5,6,6,4.5"),
    ("RehearseTimings", "-M9,14H2.5V3.5H17.5V8|a-c14,14,4;M14,11.5V14L15.8,15"),
    ("CustomShows", "-M5,13.5H2.5V3H15V5.5|a-r5.5,6,12,9.5;M8.5,18H14.5|a#M10,8.3L13.5,10.7L10,13Z"),
    ("ShowSettings", "-M9,14H2.5V3.5H17.5V8|a-c14,14,2;M14,10V12 M14,16V18 M10,14H12 M16,14H18 M11.2,11.2L12.6,12.6 M15.4,15.4L16.8,16.8 M16.8,11.2L15.4,12.6 M12.6,15.4L11.2,16.8"),
    // Comments
    ("NewComment", "-M9,14.5H8L5,17.5V14.5H2.5V3.5H17.5V8.5|a+M14.5,11V17 M11.5,14H17.5"),
    ("DeleteComment", "-M9,14.5H8L5,17.5V14.5H2.5V3.5H17.5V8.5|a-M12,11.5L17,16.5 M17,11.5L12,16.5"),
    ("PreviousComment", "-M17.5,8V3.5H2.5V14.5H5V17.5L8,14.5H9|a-M18,13.5H11 M13.5,11L11,13.5L13.5,16"),
    ("NextComment", "-M17.5,8V3.5H2.5V14.5H5V17.5L8,14.5H9|a-M11,13.5H18 M15.5,11L18,13.5L15.5,16"),
    ("Compare", "-M8.5,16.5H2.5V3.5H8.5 M10,2V18|a-M11.5,3.5H17.5V16.5H11.5 M13,8H16 M13,11H16|-M4.5,8H7 M4.5,11H7"),
    ("Accessibility", "-c10,10,7.8;M5.6,8L8.7,8.8V11.6L7.2,15.4 M14.4,8L11.3,8.8V11.6L12.8,15.4 M8.7,8.8H11.3 M8.7,11.6H11.3|a#c10,5.7,1.4"),
    ("Comments", "-M17.5,3.5H2.5V14.5H5V17.5L8,14.5H17.5Z|a-M5.5,7.5H14.5 M5.5,10.5H11.5"),
    // Views
    ("NormalView", "-r2.5,3.5,15,13;M7,3.5V16.5|a#r9,6,6.5,5|-M9,13.8H15.5"),
    ("OutlineView", "-r2.5,3.5,15,13;M10,3.5V16.5|a-M4.5,7H8 M5.5,10H8 M5.5,13H8|a#r11.8,7,4,4"),
    ("SorterView", "-r2.5,3.5,6.5,5.5;r11,3.5,6.5,5.5;r2.5,11.5,6.5,5.5|a#r11,11.5,6.5,5.5"),
    ("NotesPage", "-r4,2.5,12,15;M6.5,12H13.5 M6.5,14.5H11.5|a#r6.5,5,7,4.8"),
    ("ReadingView", "-M10,5.5C8,4 5,3.8 2.5,4.3V15.3C5,14.8 8,15 10,16.5C12,15 15,14.8 17.5,15.3V4.3C15,3.8 12,4 10,5.5Z;M10,5.5V16.5|a-M4.8,7.5H7.7 M4.8,10.3H7.7 M12.3,7.5H15.2 M12.3,10.3H15.2"),
    ("MasterView", "-r2.5,3.5,10.5,8;M5,6H10.5|a-r7,8.5,10.5,8;M9.5,11H15"),
    ("HandoutMasterView", "-r4,2.5,12,15|a-r6.3,5.2,2.9,2.4;r10.8,5.2,2.9,2.4;r6.3,9.9,2.9,2.4;r10.8,9.9,2.9,2.4;M6.5,15H13.5"),
    ("Rulers", "-M2.5,2.5H17.5V7H7V17.5H2.5Z|a-M6,2.5V4.5 M9.5,2.5V5 M13,2.5V4.5 M2.5,10H5 M2.5,13.5H4.5"),
    ("Gridlines", "-r2.5,2.5,15,15|a-M7.5,2.5V17.5 M12.5,2.5V17.5 M2.5,7.5H17.5 M2.5,12.5H17.5"),
    ("Guides", "-r2.5,3.5,15,13|a-M10,2V4.5 M10,6.5V9 M10,11V13.5 M10,15.5V18 M2,10H4.5 M6.5,10H8.5 M11.5,10H13.5 M15.5,10H18"),
    ("Notes", "-r2.5,2.5,15,10|a-M2.5,15H17.5 M2.5,17.5H12"),
    ("ZoomIn", "-c8.5,8.5,5.5;M12.6,12.6L17.5,17.5|a-M6,8.5H11 M8.5,6V11"),
    ("ZoomOut", "-c8.5,8.5,5.5;M12.6,12.6L17.5,17.5|a-M6,8.5H11"),
    ("ZoomTo100", "-r2.5,4,15,12|a-M5,8.5L7,7V13 M13,8.5L15,7V13 M10,8V9.2 M10,11.2V12.4"),
    ("ZoomToFit", "-r5,6,10,8|a-M2.5,6V3H5.5 M14.5,3H17.5V6 M17.5,14V17H14.5 M5.5,17H2.5V14"),
    ("Settings", "-c10,10,2.5;M10,2.5V5 M10,15V17.5 M2.5,10H5 M15,10H17.5 M4.7,4.7L6.5,6.5 M13.5,13.5L15.3,15.3 M15.3,4.7L13.5,6.5 M6.5,13.5L4.7,15.3"),
    ("Page", PAGE_ICON),
];

/// The icons of this table and those for the other editors.
fn all() -> impl Iterator<Item = &'static (&'static str, &'static str)> {
    ICONS.iter().chain(crate::word_icons::ICONS).chain(crate::sheet_icons::ICONS)
}

/// A page, which stands for a document.
const PAGE_ICON: &str = "-M5,2.5H11.5L15.5,6.5V17.5H5Z M11.5,2.5V6.5H15.5";

/// How a layer is drawn.
#[derive(Clone, Copy, PartialEq)]
enum Ink {
    Line(f64),
    Area(f64),
}

/// The layers of an icon: how each is drawn, whether in the second color, and its path data.
fn layers(name: &str) -> Option<Vec<(Ink, bool, String)>> {
    let (_, icon) = all().find(|(icon, _)| *icon == name)?;
    let layer = |text: &str| {
        let (is_accent, text) = text.strip_prefix('a').map_or((false, text), |rest| (true, rest));
        let (kind, parts) = text.split_at(1);
        let ink = match kind {
            "-" => Ink::Line(THIN),
            "+" => Ink::Line(THICK),
            "~" => Ink::Area(PALE),
            _ => Ink::Area(1.0),
        };
        (ink, is_accent, parts.split(';').filter(|part| !part.is_empty()).fold(String::new(), add_part))
    };
    Some(icon.split('|').map(layer).collect())
}

/// Adds a part of a layer to path data.
fn add_part(mut path: String, part: &str) -> String {
    let numbers = |text: &str| text.split(',').filter_map(|number| number.parse::<f64>().ok()).collect::<Vec<_>>();
    let result = match (part.split_at(1), &numbers(&part[1..])[..]) {
        (("r", _), [x, y, width, height]) => write!(path, "M{x},{y}H{}V{}H{x}Z ", x + width, y + height),
        (("c", _), [x, y, radius]) => {
            let (left, right) = (x - radius, x + radius);
            write!(path, "M{left},{y}A{radius},{radius} 0 1 1 {right},{y}A{radius},{radius} 0 1 1 {left},{y}Z ")
        }
        _ => write!(path, "{part} "),
    };
    debug_assert!(result.is_ok());
    path
}

/// The names of all icons.
pub fn icon_names() -> impl Iterator<Item = &'static str> {
    all().map(|(name, _)| *name)
}

/// An icon as text that the ribbon of FerroRibbon reads: path data in layers, each with its line,
/// color and opacity before it.
pub fn icon_text(name: &str) -> Option<String> {
    let mut text = String::new();
    for (index, (ink, is_accent, path)) in layers(name)?.into_iter().enumerate() {
        let (stroke, opacity) = match ink {
            Ink::Line(width) => (width, 1.0),
            Ink::Area(opacity) => (0.0, opacity),
        };
        let mut settings = Vec::new();
        if index == 0 {
            settings.push(format!("viewBox={GRID}"));
        }
        if stroke > 0.0 {
            settings.push(format!("stroke={stroke}"));
        }
        if is_accent {
            settings.push(format!("color=#{:02X}{:02X}{:02X}", ACCENT.r, ACCENT.g, ACCENT.b));
        }
        if opacity < 1.0 {
            settings.push(format!("opacity={opacity}"));
        }
        let separator = if index == 0 { "" } else { "|" };
        let _ = write!(text, "{separator}[{}]{}", settings.join(";"), path.trim_end());
    }
    Some(text)
}

/// The geometries of an icon.
type Drawn = Rc<[(Ink, bool, Ref<Geometry>)]>;

ferroui_base::ferro_thread_local! {
    static DRAWN: RefCell<FxHashMap<&'static str, Drawn>> = RefCell::default();
}

fn drawn(name: &str) -> Option<Drawn> {
    if let Some(icon) = DRAWN.with_borrow(|icons| icons.get(name).cloned()) {
        return Some(icon);
    }
    let name = icon_names().find(|icon| *icon == name)?;
    let geometry = |(ink, is_accent, path): (Ink, bool, String)| {
        let geometry = Geometry::parse(&path);
        debug_assert!(geometry.is_ok(), "the icon {name}: {path}");
        geometry.ok().map(|geometry| (ink, is_accent, geometry))
    };
    let icon: Drawn = layers(name)?.into_iter().filter_map(geometry).collect();
    DRAWN.with_borrow_mut(|icons| icons.insert(name, Rc::clone(&icon)));
    Some(icon)
}

/// Draws an icon in the middle of an area, with its lines in the color of `brush`. Nothing is drawn
/// when there is no icon with the name.
pub fn draw_icon(context: &mut DrawingContext, name: &str, area: Rect, brush: &Rc<dyn IBrush>) {
    let Some(icon) = drawn(name) else { return };
    let scale = (area.width / GRID).min(area.height / GRID);
    let (left, top) = (area.x + (area.width - GRID * scale) / 2.0, area.y + (area.height - GRID * scale) / 2.0);
    let _place = context.push_transform(Matrix::create_scale(scale, scale) * Matrix::create_translation(left, top));
    let accent: Rc<dyn IBrush> = SolidColorBrush::with_color(ACCENT).into();
    for (ink, is_accent, geometry) in icon.iter() {
        let brush = if *is_accent { &accent } else { brush };
        match *ink {
            Ink::Line(width) => {
                let brush = Some(Rc::clone(brush));
                let pen: Rc<dyn IPen> =
                    Pen::with_all(brush, width, None, PenLineCap::Round, PenLineJoin::Round, 10.0).into();
                context.draw_geometry(None, Some(&pen), geometry);
            }
            Ink::Area(opacity) => {
                let _opacity = (opacity < 1.0).then(|| context.push_opacity(opacity));
                context.draw_geometry(Some(brush), None, geometry);
            }
        }
    }
}

/// Shows an icon in the color of the text around it, as in a menu item or a button.
#[repr(C)]
pub struct OfficeIcon {
    base: Control,
}

ferro_class!(OfficeIcon: Control);
ferroui_base::ferro_class_info!(OfficeIcon { new: OfficeIcon::new, markup: { namespace: "FerroUI.Controls" } });

ferro_properties! {
    impl OfficeIcon {
        /// The name of the icon, such as `Cut`.
        pub fn icon_property() -> StyledProperty<Option<String>> {
            FerroProperty::register::<Self, _>("Icon", None)
        }
    }
}

ferro_impl_classes!(OfficeIcon: StyledElementImpl, InteractiveImpl, FerroObjectImpl, InputElementImpl, ControlImpl);

impl LayoutableImpl for OfficeIcon {
    fn measure_override(_: &Self, _: Size) -> Size {
        Size::new(16.0, 16.0)
    }
}

impl VisualImpl for OfficeIcon {
    fn render(this: &Self, context: &mut DrawingContext) {
        let (Some(icon), Some(brush)) = (this.icon(), TextElement::get_foreground(this)) else { return };
        draw_icon(context, &icon, Rect::from_size(this.bounds().size()), &brush);
    }
}

impl OfficeIcon {
    fn static_constructor() {
        Visual::affects_render::<Self>(&[
            Self::icon_property().as_property(),
            TextElement::foreground_property().as_property(),
        ]);
    }

    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self { base: Control::construct() }
    }

    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// The control for an icon, or nothing when there is none with the name.
    pub fn of(name: &str) -> Option<Ref<Self>> {
        icon_names().any(|icon| icon == name).then(|| {
            let icon = Self::new();
            icon.set_icon(Some(name));
            icon
        })
    }

    pub fn icon(&self) -> Option<String> {
        self.get_value(Self::icon_property())
    }

    pub fn set_icon(&self, name: Option<&str>) {
        self.set_value(Self::icon_property(), name.map(str::to_owned));
    }
}
