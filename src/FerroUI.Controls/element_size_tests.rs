//! Not from upstream: the sizes of the elements, held against the blocks of the allocator.
//!
//! An element is kept in the block its size falls into: above 1,008 bytes the allocator of macOS
//! has four block sizes for each doubling (1,024, 1,280, 1,536, 1,792, 2,048), and the elements of
//! a tree are most of what a start leaves on the heap. A walk over many elements of one class
//! reads them as far apart as their block: blocks of a power of two (1,024, 2,048) read their heap
//! buffers at the speed of 0.5.0, the others take up to twice as long (#1503). Section 9.107 of
//! `docs/porting/desktop-performance.md` took the common elements into blocks of 1,024 bytes. A
//! field added to a layer or to one of these classes that takes its class over the block fails
//! here: the field belongs behind a pointer if few elements use it (a `OnceCell` of a box, as the
//! rare state of `Control`), or the limit is raised with the bytes it costs every element in mind.

use crate::presenters::{ContentPresenter, ItemsPresenter, ScrollContentPresenter, TextPresenter};
use crate::primitives::{AccessText, ScrollBar, TemplatedControl, Thumb, ToggleButton, Track, UniformGrid};
use crate::shapes::{Path, Rectangle};
use crate::{
    Border, Button, Canvas, CheckBox, ComboBox, ComboBoxItem, ContentControl, Control, Decorator, DockPanel, Grid,
    Image, ItemsControl, Label, ListBox, ListBoxItem, MenuItem, Panel, ProgressBar, RadioButton, RepeatButton,
    ScrollViewer, Slider, StackPanel, TabItem, TextBlock, TextBox, ToggleSwitch, VirtualizingStackPanel, WrapPanel,
};
use ferroui_base::input::InputElement;
use std::mem::size_of;

/// The two counts an element is allocated with.
const COUNTS: usize = 16;

/// The bytes an element of `T` asks the allocator for in the build that ships: without what the
/// debug build of hot reload adds to every object (`DEVELOPMENT_OBJECT_BYTES`, 0 in other builds),
/// so that the limits hold in the test run of the whole workspace too, where `ferroui-hot-reload`
/// turns the feature on.
fn block_of<T>() -> usize {
    size_of::<T>() - ferroui_base::DEVELOPMENT_OBJECT_BYTES + COUNTS
}

#[test]
#[cfg(target_pointer_width = "64")]
fn the_common_elements_fit_their_blocks() {
    // The object itself, as `instance_data_adds_nothing_to_an_object` of `ferroui-base` holds it:
    // a field added to every object fails here as well as there.
    let object = size_of::<ferroui_base::FerroObject>();
    assert_eq!(block_of::<ferroui_base::FerroObject>(), 216 + COUNTS, "FerroObject: {object}");

    // The layers below a control leave the room the common classes need in a block of 1,024.
    assert!(block_of::<InputElement>() <= 816, "InputElement: {}", size_of::<InputElement>());

    let in_1024: [(&str, usize); 35] = [
        ("Control", block_of::<Control>()),
        ("TemplatedControl", block_of::<TemplatedControl>()),
        ("Decorator", block_of::<Decorator>()),
        ("Panel", block_of::<Panel>()),
        ("StackPanel", block_of::<StackPanel>()),
        ("Canvas", block_of::<Canvas>()),
        ("DockPanel", block_of::<DockPanel>()),
        ("WrapPanel", block_of::<WrapPanel>()),
        ("UniformGrid", block_of::<UniformGrid>()),
        ("Grid", block_of::<Grid>()),
        ("Border", block_of::<Border>()),
        ("TextBlock", block_of::<TextBlock>()),
        ("AccessText", block_of::<AccessText>()),
        ("ContentPresenter", block_of::<ContentPresenter>()),
        ("ItemsPresenter", block_of::<ItemsPresenter>()),
        ("ContentControl", block_of::<ContentControl>()),
        ("Label", block_of::<Label>()),
        ("Button", block_of::<Button>()),
        ("RepeatButton", block_of::<RepeatButton>()),
        ("ToggleButton", block_of::<ToggleButton>()),
        ("CheckBox", block_of::<CheckBox>()),
        ("RadioButton", block_of::<RadioButton>()),
        ("ToggleSwitch", block_of::<ToggleSwitch>()),
        ("ListBoxItem", block_of::<ListBoxItem>()),
        ("ComboBoxItem", block_of::<ComboBoxItem>()),
        ("ItemsControl", block_of::<ItemsControl>()),
        ("ScrollBar", block_of::<ScrollBar>()),
        ("Thumb", block_of::<Thumb>()),
        ("Track", block_of::<Track>()),
        ("Slider", block_of::<Slider>()),
        ("ProgressBar", block_of::<ProgressBar>()),
        ("Image", block_of::<Image>()),
        ("Rectangle", block_of::<Rectangle>()),
        ("Path", block_of::<Path>()),
        ("TabItem", block_of::<TabItem>()),
    ];
    for (name, block) in in_1024 {
        assert!(block <= 1_024, "{name} asks for {block} bytes, more than a block of 1,024");
    }

    // Not there yet (#1503): the scrolling and text editing parts of a template and the selecting
    // item controls, each in the block it is in.
    let larger: [(&str, usize, usize); 8] = [
        ("ScrollViewer", block_of::<ScrollViewer>(), 1_280),
        ("TextPresenter", block_of::<TextPresenter>(), 1_280),
        ("VirtualizingStackPanel", block_of::<VirtualizingStackPanel>(), 1_280),
        ("TextBox", block_of::<TextBox>(), 1_536),
        ("ScrollContentPresenter", block_of::<ScrollContentPresenter>(), 1_536),
        ("ListBox", block_of::<ListBox>(), 1_536),
        ("ComboBox", block_of::<ComboBox>(), 1_792),
        ("MenuItem", block_of::<MenuItem>(), 1_792),
    ];
    for (name, block, limit) in larger {
        assert!(block <= limit, "{name} asks for {block} bytes, more than a block of {limit}");
    }
}

/// The size and the block of each layer and of the common elements, for a change of their fields:
/// `cargo test -p ferroui-controls --lib element_sizes_report -- --ignored --nocapture`. The
/// columns are the size, the size with the counts, the block it is kept in and what is left of a
/// block of 1,024 bytes.
#[test]
#[ignore = "a report, not a check"]
fn element_sizes_report() {
    use crate::Expander;
    macro_rules! row {
        ($($t:ty),* $(,)?) => {$(
            let size = size_of::<$t>();
            let block = size + COUNTS;
            let class = [1024usize, 1280, 1536, 1792, 2048, 4096].into_iter().find(|b| block <= *b).unwrap_or(0);
            println!("{:<44} {:>5} {:>5} {:>5} {:>+5}", stringify!($t), size, block, class, 1024i64 - block as i64);
        )*};
    }
    row!(
        ferroui_base::FerroObject,
        ferroui_base::animation::Animatable,
        ferroui_base::StyledElement,
        ferroui_base::Visual,
        ferroui_base::layout::Layoutable,
        ferroui_base::interactivity::Interactive,
        InputElement,
        Control,
        TemplatedControl,
        Decorator,
        Border,
        Panel,
        StackPanel,
        Canvas,
        Grid,
        DockPanel,
        WrapPanel,
        UniformGrid,
        VirtualizingStackPanel,
        TextBlock,
        AccessText,
        TextPresenter,
        ContentPresenter,
        ItemsPresenter,
        ScrollContentPresenter,
        ContentControl,
        Button,
        RepeatButton,
        ToggleButton,
        CheckBox,
        RadioButton,
        ToggleSwitch,
        Label,
        ListBoxItem,
        ComboBoxItem,
        ListBox,
        ItemsControl,
        ComboBox,
        TextBox,
        ScrollViewer,
        ScrollBar,
        Thumb,
        Track,
        Slider,
        ProgressBar,
        Image,
        Rectangle,
        Path,
        MenuItem,
        TabItem,
        Expander,
    );
}
