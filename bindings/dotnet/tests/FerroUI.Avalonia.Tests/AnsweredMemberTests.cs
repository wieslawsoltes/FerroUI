using System;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.ComponentModel;
using System.Globalization;
using System.Linq;
using Avalonia;
using Avalonia.Collections;
using Avalonia.Controls;
using Avalonia.Controls.Documents;
using Avalonia.Controls.Presenters;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Primitives.PopupPositioning;
using Avalonia.Controls.Templates;
using Avalonia.Headless;
using Avalonia.Input;
using Avalonia.Input.GestureRecognizers;
using Avalonia.Layout;
using Avalonia.LogicalTree;
using Avalonia.Media;
using Avalonia.Media.TextFormatting;
using Avalonia.Threading;
using Avalonia.Utilities;
using Avalonia.VisualTree;

namespace FerroUI.Avalonia.Tests;

/// <summary>Members that compiled and did nothing before they were bound.</summary>
internal static partial class Program
{
    /// <summary>A tree that says what it finds for the source of an event.</summary>
    private sealed class SourceTree : TreeView
    {
        protected override Type StyleKeyOverride => typeof(TreeView);
        public Control? Of(object source) => GetContainerFromEventSource(source);
        public bool Select(object source, bool select = true) => UpdateSelectionFromEventSource(source, select);
    }

    /// <summary>A function of the application says where a popup goes, also that of a flyout and of a tool tip.</summary>
    private static void TestPlacementByApplication()
    {
        var button = new Button { Content = "b", Width = 60, Height = 20, HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Top };
        var seen = new List<(Size Size, Visual Target, Rect Area)>();
        void Place(CustomPopupPlacement placement)
        {
            seen.Add((placement.PopupSize, placement.Target, placement.AnchorRectangle));
            placement.Anchor = PopupAnchor.BottomRight;
            placement.Gravity = PopupGravity.BottomRight;
            placement.Offset = new Point(5, 7);
        }
        string Told() => string.Join("; ", seen);

        var child = new Border { Width = 30, Height = 25 };
        var popup = new Popup { PlacementTarget = button, Placement = PlacementMode.Custom, CustomPopupPlacementCallback = Place, Child = child };
        // The host of a popup in the window has its theme from what is above the popup: without a parent it has no template, and no size to place.
        var window = new Window { Width = 400, Height = 300, Content = new Panel { Children = { button, popup } } };
        window.Show();
        popup.IsOpen = true;
        Dispatcher.UIThread.RunJobs();
        Assert(seen.Count > 0 && seen[^1] is { Size: { Width: 30, Height: 25 }, Area: { Width: 60, Height: 20 } } last && ReferenceEquals(last.Target, button), $"The function gets the size, the target and its area, got {Told()}, {popup.IsOpen}");
        var at = child.TranslatePoint(default, window);
        Assert(at == new Point(65, 27), $"The popup goes where the function says, not to {at}");
        popup.IsOpen = false;

        seen.Clear();
        var flyout = new Flyout { Content = new Border { Width = 30, Height = 25 }, Placement = PlacementMode.Custom, CustomPopupPlacementCallback = Place };
        flyout.ShowAt(button);
        Dispatcher.UIThread.RunJobs();
        Assert(seen.Count > 0 && ReferenceEquals(seen[^1].Target, button), $"The function of a flyout is asked, got {Told()}");
        flyout.Hide();

        seen.Clear();
        ToolTip.SetTip(button, new Border { Width = 30, Height = 25 });
        ToolTip.SetPlacement(button, PlacementMode.Custom);
        ToolTip.SetCustomPopupPlacementCallback(button, Place);
        ToolTip.SetIsOpen(button, true);
        Dispatcher.UIThread.RunJobs();
        Assert(seen.Count > 0 && ReferenceEquals(seen[^1].Target, button), $"The function of a tool tip is asked, got {Told()}");
        ToolTip.SetIsOpen(button, false);

        // What the function throws comes to who opens the popup.
        popup.CustomPopupPlacementCallback = static _ => throw new InvalidOperationException("no place");
        string? thrown = null;
        try { popup.IsOpen = true; Dispatcher.UIThread.RunJobs(); }
        catch (InvalidOperationException e) { thrown = e.Message; }
        Assert(thrown == "no place", $"The error of the function is thrown, not '{thrown}'");
        window.Close();
    }

    /// <summary>A row of an application with a value the grid is measured for.</summary>
    private sealed class FoldingRow : RowDefinition
    {
        public static readonly StyledProperty<bool> IsFoldedProperty = AvaloniaProperty.Register<FoldingRow, bool>("IsFolded");
        static FoldingRow() => AffectsParentMeasure(IsFoldedProperty);
        public bool IsFolded { set => SetValue(IsFoldedProperty, value); }
    }

    private sealed class MeasuredGrid : Grid
    {
        public int Count { get; private set; }
        protected override Size MeasureOverride(Size constraint)
        {
            Count++;
            return base.MeasureOverride(constraint);
        }
    }

    private sealed class HearingPanel : StackPanel
    {
        public readonly List<string> Heard = new();
        protected override void ChildrenChanged(object? sender, System.Collections.Specialized.NotifyCollectionChangedEventArgs e)
        {
            Heard.Add($"{e.Action} {e.OldItems?.Count ?? 0} {e.NewItems?.Count ?? 0}");
            base.ChildrenChanged(sender, e);
        }
    }

    /// <summary>A class of an application hears the children of its panel, whoever changes them.</summary>
    private static void TestChildrenAreHeard()
    {
        var panel = new HearingPanel { Children = { new Border(), new Border() } };
        panel.Children.Move(0, 1);
        panel.Children.Clear();
        Assert(string.Join(", ", panel.Heard) == "Add 0 1, Add 0 1, Move 1 1, Remove 2 0", $"Each change is heard once, got {string.Join(", ", panel.Heard)}");

        HearingPanel? shown = null;
        var items = new ItemsControl { ItemsSource = new[] { "one", "two" }, ItemsPanel = new global::Avalonia.Controls.Templates.FuncTemplate<Panel?>(() => shown = new HearingPanel()) };
        var window = new Window { Width = 100, Height = 100, Content = items };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        Assert(shown is { Children.Count: 2 } && shown.Heard.TrueForAll(static one => one.StartsWith("Add", StringComparison.Ordinal)) && shown.Heard.Count is 1 or 2, $"The panel of items hears its containers, got {string.Join(", ", shown?.Heard ?? [])}");
        window.Close();

        var definitions = new ColumnDefinitions("*,2*");
        var actions = new List<System.Collections.Specialized.NotifyCollectionChangedAction>();
        definitions.CollectionChanged += (_, e) => actions.Add(e.Action);
        definitions.Clear();
        Assert(actions is [System.Collections.Specialized.NotifyCollectionChangedAction.Remove], "A list that is cleared says what left it");
    }

    /// <summary>What a row has an effect on, and which element above one is the nearest of a class.</summary>
    private static void TestAncestors()
    {
        var row = new FoldingRow();
        var grid = new MeasuredGrid { RowDefinitions = { row } };
        var window = new Window { Width = 100, Height = 100, Content = grid };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        int before = grid.Count;
        row.IsFolded = true;
        Dispatcher.UIThread.RunJobs();
        Assert(grid.Count > before, "The grid is measured again for a value of its row");
        window.Close();

        var (child, parent, first, second) = (new Control(), new Decorator(), new Border { Name = "first" }, new Border { Name = "second" });
        var found = new List<string?>();
        var follows = global::Avalonia.Controls.Utils.AncestorFinder.Create<Border>(child).Subscribe(new global::Avalonia.Reactive.AnonymousObserver<Border?>(border => found.Add(border?.Name)));
        parent.Child = child;
        first.Child = parent;
        first.Child = null;
        second.Child = parent;
        Assert(found is [null, .., "second"] && found.Contains("first"), $"The nearest one is told each time, got {string.Join(' ', found)}");
        int count = found.Count;
        follows.Dispose();
        second.Child = null;
        Assert(found.Count == count, "and no more after that");

        Assert(new TrayIcon().NativeMenuExporter is null, "Nothing shows the menu of an icon without a platform");
    }

    /// <summary>What a property refuses, and what it does with a value it takes.</summary>
    private static void TestValuesOfProperties()
    {
        static string? Refusal<T>(Action does) where T : Exception
        {
            try { does(); }
            catch (T e) { return e.Message; }
            return null;
        }
        var place = new PopupPositionerParameters { Anchor = PopupAnchor.TopLeft, Gravity = PopupGravity.Bottom };
        Assert(Refusal<ArgumentException>(() => place.Anchor = PopupAnchor.Left | PopupAnchor.Right) == "Opposite edges specified" && place.Anchor == PopupAnchor.TopLeft, $"Opposite edges are refused, got {place.Anchor}");
        Assert(Refusal<ArgumentException>(() => place.Gravity = PopupGravity.TopLeft | PopupGravity.Bottom) == "Opposite edges specified" && place.Gravity == PopupGravity.Bottom, $"as for the gravity, got {place.Gravity}");
        Assert(place != new PopupPositionerParameters { Anchor = PopupAnchor.TopLeft, Gravity = PopupGravity.Top }, "The gravity is compared");
        Assert(place == new PopupPositionerParameters { Anchor = PopupAnchor.TopLeft, Gravity = PopupGravity.Bottom }, "Parameters with the same values are equal");

        var error = new CalendarDatePickerDateValidationErrorEventArgs(null!, "text");
        Assert(Refusal<ArgumentException>(() => error.ThrowException = true) == "Cannot Throw Null Exception" && !error.ThrowException, "No exception can not be thrown");
        var application = Application.Current!;
        Assert(Refusal<InvalidOperationException>(() => application.ApplicationLifetime = null)?.Contains("ApplicationLifetime") == true, "An application that runs keeps its lifetime");

        var (first, second) = (new Border(), new Border());
        var content = new global::Avalonia.Controls.Chrome.WindowDrawnDecorationsContent { Overlay = first, Underlay = second };
        Assert(ReferenceEquals(content.Overlay, first) && ReferenceEquals(first.Parent, content) && ReferenceEquals(second.Parent, content), $"What decorates a window is a child of it, got {first.Parent}, {second.Parent}");
        content.Overlay = null;
        Assert(content.Overlay is null && first.Parent is null, "and is none when it is replaced");

        var day = new DateTimeOffset(2024, 5, 6, 0, 0, 0, TimeSpan.Zero);
        var picker = new DatePicker();
        var told = new List<DateTimeOffset?>();
        picker.SelectedDateChanged += (_, e) => told.Add(e.NewDate);
        picker.SelectedDate = day;
        Assert(told is [{ } one] && one == day, $"A picker tells its date once, not {told.Count} times");
    }

    /// <summary>The container of the source of an event in a tree, the gestures of the platform, and the feedback of an element.</summary>
    private static void TestMembersThatAnswer()
    {
        var inner = new TreeViewItem { Header = "inner" };
        var outer = new TreeViewItem { Header = "outer", IsExpanded = true, Items = { inner } };
        var (tree, other) = (new SourceTree { Items = { outer } }, new SourceTree());
        var window = new Window { Width = 300, Height = 300, Content = new StackPanel { Children = { tree, other } } };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        var part = inner.FindDescendantOfType<Visual>();
        Assert(part != null && ReferenceEquals(tree.Of(part), inner) && ReferenceEquals(tree.Of(outer), outer), $"What is in a row is of the row, got {(part is null ? "no part" : tree.Of(part))}");
        Assert(tree.Of(window) is null && other.Of(inner) is null, "What is in no row of the tree has no container");
        Assert(tree.Select(part!) && ReferenceEquals(tree.SelectedItem, inner) && inner.IsSelected, $"The row of a source is selected, not {tree.SelectedItem}");
        Assert(!tree.Select(window) && ReferenceEquals(tree.SelectedItem, inner), "A source beside the rows selects nothing");
        bool isRefused = false;
        try { tree.Of("a text"); }
        catch (InvalidCastException) { isRefused = true; }
        Assert(isRefused, "What is no element is refused");

        Assert(TextBox.CopyGesture is { Key: Key.C } copy && TextBox.CutGesture is { Key: Key.X } cut && TextBox.PasteGesture is { Key: Key.V } paste && copy.KeyModifiers != KeyModifiers.None
            && copy.KeyModifiers == cut.KeyModifiers && cut.KeyModifiers == paste.KeyModifiers, $"The platform has the gestures of a text box, got {TextBox.CopyGesture}, {TextBox.CutGesture}, {TextBox.PasteGesture}");
        PlatformFeedback.SetFeedbackType(tree, FeedbackType.None);
        Assert(!tree.PerformFeedback(FeedbackAction.Click), "An element that wants no feedback has none");
        window.Close();
    }

    /// <summary>A text block whose class makes the layout of its text and draws around it.</summary>
    private sealed class OwnText : TextBlock
    {
        protected override Type StyleKeyOverride => typeof(TextBlock);
        public string? Shown;
        public List<string?> Made { get; } = [];
        public List<Point> Drawn { get; } = [];

        protected override TextLayout CreateTextLayout(string? text)
        {
            Made.Add(text);
            if (Shown is null) return base.CreateTextLayout(text);
            var look = new GenericTextRunProperties(new Typeface(FontFamily), FontSize);
            return new TextLayout(new SimpleTextSource(Shown, look), new GenericTextParagraphProperties(look));
        }

        protected override void RenderTextLayout(DrawingContext context, Point origin)
        {
            context.DrawRectangle(Brushes.Red, null, new Rect(origin, new Size(4, 4)));
            base.RenderTextLayout(context, origin);
            Drawn.Add(origin);
        }

        public static string RunsOf(IReadOnlyList<ValueSpan<TextRunProperties>>? looks, TextRunProperties look)
        {
            var source = new InlinesTextSource([new TextCharacters("one ", look), new TextCharacters("two", look)], looks);
            var found = new List<string>();
            for (int at = 0; source.GetTextRun(at) is { Length: > 0 } run and not TextEndOfParagraph; at += run.Length) found.Add($"{run.Text}{(ReferenceEquals(run.Properties, look) ? "" : "!")}");
            return string.Join("|", found);
        }
    }

    /// <summary>A presenter whose class makes the layout, and hears when it counts no more.</summary>
    private sealed class OwnPresenter : TextPresenter
    {
        public int Made, Gone;
        protected override TextLayout CreateTextLayout() { Made++; return base.CreateTextLayout(); }
        protected override void InvalidateTextLayout() { Gone++; base.InvalidateTextLayout(); }
    }

    /// <summary>A list of inlines that tells each change.</summary>
    private sealed class OwnInlines : InlineCollection
    {
        public void Again() => Invalidate();
    }

    /// <summary>The layout of a text is what the class makes, and drawn as it says; the list of inlines says when it changes.</summary>
    private static void TestLayoutsOfTexts()
    {
        var text = new OwnText { Text = "Hi", FontSize = 20 };
        var presenter = new OwnPresenter { Text = "Here" };
        var window = new Window { Width = 400, Height = 200, Content = new StackPanel { Children = { text, presenter } } };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        double narrow = text.TextLayout.Width;
        Assert(text.Made.Contains("Hi") && narrow > 0, $"The class is asked for the layout with the text, got {string.Join("|", text.Made)} and {narrow}");
        text.Shown = "Quite a long text";
        text.FontSize = 21;
        Dispatcher.UIThread.RunJobs();
        Assert(text.TextLayout.Width > narrow * 3 && text.DesiredSize.Width >= text.TextLayout.Width, $"The layout is the one the class made, {text.TextLayout.Width} wide");
        window.CaptureRenderedFrame();
        Assert(text.Drawn.Count > 0, "The class draws the layout");

        Assert(presenter.Made > 0 && presenter.TextLayout.Width > 0, "The class of a presenter is asked for the layout");
        int gone = presenter.Gone;
        presenter.Text = "There";
        Assert(presenter.Gone > gone, "It hears that the layout counts no more");
        presenter.Foreground = Brushes.Green;
        presenter.FontFeatures = FontFeatureCollection.Parse("liga=0");
        Assert(ReferenceEquals(TextElement.GetForeground(presenter), Brushes.Green) && ReferenceEquals(presenter.Foreground, Brushes.Green), "The foreground of a presenter is the attached one");
        Assert(presenter.FontFeatures?.Count == 1 && TextElement.GetFontFeatures(presenter)?.Count == 1, "Its font features are the attached ones");

        var look = new GenericTextRunProperties(Typeface.Default, 12);
        var other = new GenericTextRunProperties(Typeface.Default, 14);
        Assert(OwnText.RunsOf(null, look) == "one |two", $"The runs of a source are those it was given, got {OwnText.RunsOf(null, look)}");
        string parts = OwnText.RunsOf([new ValueSpan<TextRunProperties>(1, 2, other)], look);
        Assert(parts == "o|ne!| |two", $"A look counts for its part of a run, got {parts}");

        var inlines = new OwnInlines();
        var block = new TextBlock { Inlines = inlines };
        int told = 0;
        inlines.Invalidated += (_, _) => told++;
        inlines.Add(new Run("one"));
        inlines.Add(new Bold { Inlines = { new Run("two") } });
        inlines.RemoveAt(0);
        inlines.Again();
        Assert(told == 4 && block.Inlines!.Text == "two", $"The list says each change, got {told} and '{block.Inlines!.Text}'");
        window.Close();
    }

    /// <summary>A combo box whose class shows what it wants in the box.</summary>
    private sealed class OwnCombo : ComboBox
    {
        public void Show(object? item) => SelectionBoxItem = item;
    }

    /// <summary>What FerroUI itself gives a direct property is what .NET reads and hears.</summary>
    private static void TestDirectPropertiesOfFerro()
    {
        static List<object?> Told(AvaloniaObject of, AvaloniaProperty property)
        {
            var told = new List<object?>();
            of.PropertyChanged += (_, e) => { if (e.Property == property) told.Add(e.NewValue); };
            return told;
        }

        var item = new object();
        var box = new OwnCombo { ItemsSource = new[] { "one", item } };
        var shown = Told(box, ComboBox.SelectionBoxItemProperty);
        box.SelectedIndex = 0;
        Assert(box.SelectionBoxItem is "one", $"The box shows the item that is selected, got {box.SelectionBoxItem}");
        box.SelectedIndex = 1;
        Assert(ReferenceEquals(box.SelectionBoxItem, item) && shown.Count == 2, $"It is the object itself, and each one is told, got {box.SelectionBoxItem} and {string.Join(", ", shown)}");
        box.Show("mine");
        Assert(box.SelectionBoxItem is "mine", $"A class shows what it wants, got {box.SelectionBoxItem}");
        box.SelectedItem = null;
        Assert(box.SelectionBoxItem is null, $"Nothing is shown without an item, got {box.SelectionBoxItem}");

        var template = new FuncDataTemplate<string>((text, _) => new TextBlock { Text = text });
        var tabs = new TabControl { ContentTemplate = template, Items = { new TabItem { Header = "a", Content = "first" }, new TabItem { Header = "b", Content = item } } };
        var contents = Told(tabs, TabControl.SelectedContentProperty);
        var window = new Window { Width = 400, Height = 300, Content = tabs };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        Assert(tabs.SelectedContent is "first" && ReferenceEquals(tabs.SelectedContentTemplate, template), $"The content is that of the first tab, got {tabs.SelectedContent} with {tabs.SelectedContentTemplate}");
        tabs.SelectedIndex = 1;
        Assert(ReferenceEquals(tabs.SelectedContent, item) && contents.Count > 0 && ReferenceEquals(contents[^1], item), $"Another tab has another content, got {tabs.SelectedContent} and {string.Join(", ", contents)}");
        window.Close();

        var pages = new CarouselPage();
        var places = Told(pages, SelectingMultiPage.SelectedIndexProperty);
        ((AvaloniaList<Page>)pages.Pages!).AddRange([new ContentPage(), new ContentPage()]);
        Assert(pages.SelectedIndex == 0 && places is [0], $"The first page is selected with the pages, got {pages.SelectedIndex} and {string.Join(", ", places)}");
        pages.SelectedIndex = 9;
        Assert(pages.SelectedIndex == 0, $"There is no such page, got {pages.SelectedIndex}");
        pages.SelectedIndex = 1;
        Assert(pages.SelectedIndex == 1 && ReferenceEquals(pages.SelectedPage, ((AvaloniaList<Page>)pages.Pages!)[1]), $"The second page is selected, got {pages.SelectedIndex}");

        var recognizer = new ScrollGestureRecognizer { CanVerticallyScroll = true };
        Assert(recognizer is { CanVerticallyScroll: true, CanHorizontallyScroll: false, IsScrollInertiaEnabled: false } && recognizer.ScrollStartDistance > 0, $"A recognizer has its values, got {recognizer.ScrollStartDistance}");
        var visualizer = new RefreshVisualizer { Orientation = RefreshVisualizerOrientation.Normal };
        var container = new RefreshContainer { Visualizer = visualizer };
        Assert(visualizer.Orientation == RefreshVisualizerOrientation.Normal && ReferenceEquals(container.Visualizer, visualizer), "A container has the visualizer it was given");
    }

    /// <summary>What a drop-down, a menu and a tree say reaches the handlers, and a handler that cancels is asked before.</summary>
    private static void TestEventsOfDropDowns()
    {
        var said = new List<string>();
        var combo = new ComboBox { ItemsSource = new[] { "one", "two" } };
        combo.DropDownOpened += (sender, _) => said.Add($"opened {ReferenceEquals(sender, combo)}");
        combo.DropDownClosed += (sender, _) => said.Add($"closed {ReferenceEquals(sender, combo)}");
        var tree = new TreeView { ItemsSource = new[] { "first", "second" } };
        tree.SelectionChanged += (sender, e) => said.Add($"selected {ReferenceEquals(sender, tree)} {string.Join(",", e.AddedItems.Cast<object>())}");
        bool cancels = true;
        var menu = new ContextMenu { Items = { new MenuItem { Header = "Cut" } } };
        menu.Opening += (sender, e) => { said.Add($"opening {ReferenceEquals(sender, menu)}"); e.Cancel = cancels; };
        menu.Closing += (sender, e) => { said.Add($"closing {ReferenceEquals(sender, menu)}"); e.Cancel = cancels; };
        var window = new Window { Width = 300, Height = 300, Content = new StackPanel { Children = { combo, tree } }, ContextMenu = menu };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        void Says(string expected, string what)
        {
            Dispatcher.UIThread.RunJobs();
            Assert(string.Join("; ", said) == expected, $"{what}, got {string.Join("; ", said)}");
            said.Clear();
        }

        combo.IsDropDownOpen = true;
        Says("opened True", "A drop-down says that it opened");
        combo.IsDropDownOpen = false;
        Says("closed True", "It says that it closed");
        tree.SelectedItem = "second";
        Says("selected True second", "A tree says what is selected");

        void AsksToOpen() { window.RaiseEvent(new ContextRequestedEventArgs { Source = window }); Dispatcher.UIThread.RunJobs(); }
        AsksToOpen();
        Assert(!menu.IsOpen, "A handler keeps the menu closed");
        Says("opening True", "It is asked once");
        cancels = false;
        AsksToOpen();
        Assert(menu.IsOpen, "It opens where nobody cancels");
        cancels = true;
        menu.Close();
        Assert(menu.IsOpen, "A handler keeps it open");
        cancels = false;
        menu.Close();
        Assert(!menu.IsOpen, "It closes where nobody cancels");
        Says("opening True; closing True; closing True", "Each is asked once");
        window.Close();
    }

    /// <summary>A masked text box takes what a provider of .NET says and gives one with its own text, and an old name is that of the new property.</summary>
    private static void TestMaskOfABox()
    {
        var given = new MaskedTextProvider("00/00", CultureInfo.InvariantCulture, true, '#', '*', true);
        var box = new MaskedTextBox(given);
        Assert(box is { Mask: "00/00", PromptChar: '#', PasswordChar: '*', AsciiOnly: true } && Equals(box.Culture, CultureInfo.InvariantCulture), $"The box has the mask of the provider, got {box.Mask} with {box.PromptChar} and {box.PasswordChar}");
        Assert(box.MaskProvider is { Mask: "00/00", PromptChar: '#', PasswordChar: '*', AsciiOnly: true, MaskCompleted: false }, $"The box gives a provider that says the same, got {box.MaskProvider?.Mask}");
        var date = new MaskedTextBox { Mask = "00/00", Text = "1234" };
        Assert(date.MaskProvider is { MaskCompleted: true, AssignedEditPositionCount: 4 } full && full.ToDisplayString() == date.Text && date.MaskCompleted == true, $"The provider has the text of the box, got {date.MaskProvider?.ToDisplayString()} for {date.Text}");
        Assert(new MaskedTextBox().MaskProvider is null, "There is none without a mask");
        Assert(Refuses<ArgumentNullException>(static () => _ = new MaskedTextBox(null!)), "Nothing refused a box without a provider");

#pragma warning disable CS0618
        var window = new Window { SystemDecorations = WindowDecorations.None };
        Assert(window.WindowDecorations == WindowDecorations.None, $"The old name sets the new property, got {window.WindowDecorations}");
        window.WindowDecorations = WindowDecorations.BorderOnly;
        Assert(window.SystemDecorations == WindowDecorations.BorderOnly, $"The old name reads it, got {window.SystemDecorations}");
#pragma warning restore CS0618
    }

    /// <summary>The pages .NET gives a page with several are those FerroUI shows, each change is told with what changed, and items have the pages of a template.</summary>
    private static void TestPagesOfAPage()
    {
        var page = new TabbedPage();
        Assert(page.Pages is AvaloniaList<Page> { Count: 0 } && new CarouselPage().Pages is AvaloniaList<Page> { Count: 0 }, $"A new page has a list of its own, got {page.Pages}");
        var pages = (AvaloniaList<Page>)page.Pages!;
        var told = new List<NotifyCollectionChangedEventArgs>();
        page.PagesChanged += (sender, e) => { if (ReferenceEquals(sender, page)) told.Add(e); };
        var (one, two, three) = (new ContentPage { Header = "one" }, new ContentPage { Header = "two" }, new ContentPage { Header = "three" });
        pages.Add(one);
        pages.AddRange([two, three]);
        Assert(told is [{ Action: NotifyCollectionChangedAction.Add, NewItems: [var first] }, { Action: NotifyCollectionChangedAction.Add, NewItems.Count: 2, NewStartingIndex: 1 }] && ReferenceEquals(first, one), $"Each change is told once with what came, got {string.Join(", ", told.ConvertAll(static e => $"{e.Action} {e.NewItems?.Count}"))}");
        Assert(ReferenceEquals(one.Parent, page) && ReferenceEquals(three.Parent, page), $"The pages are children of the page, got {one.Parent} and {three.Parent}");

        var window = new Window { Width = 400, Height = 300, Content = page };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        Assert(ReferenceEquals(page.SelectedPage, one) && page.SelectedIndex == 0, $"The first page is shown, got {page.SelectedPage?.Header} at {page.SelectedIndex}");
        page.SelectedIndex = 2;
        Dispatcher.UIThread.RunJobs();
        Assert(ReferenceEquals(page.SelectedPage, three) && ReferenceEquals(page.CurrentPage, three), $"The selected page is the current one, got {page.SelectedPage?.Header} and {page.CurrentPage?.Header}");
        pages.Remove(three);
        Dispatcher.UIThread.RunJobs();
        Assert(told is [_, _, { Action: NotifyCollectionChangedAction.Remove, OldStartingIndex: 2 }] && three.Parent is null && page.SelectedPage is { } left && pages.Contains(left), $"A page that goes is no longer selected, got {page.SelectedPage?.Header} after {told.Count}");
        page.Pages = null;
        Assert(one.Parent is null && page.CurrentPage is null, $"Without pages there is none, got {page.CurrentPage?.Header}");

        page.PageTemplate = new FuncDataTemplate<string>((text, _) => new ContentPage { Header = text, Content = new TextBlock { Text = $"of {text}" } });
        page.ItemsSource = new AvaloniaList<string> { "red", "green" };
        Dispatcher.UIThread.RunJobs();
        Assert(page.GetVisualDescendants().OfType<TextBlock>().Any(static block => block.Text == "of red"), "An item has the page of the template");
        window.Close();
    }

    /// <summary>Events that nobody raised: the buttons of a calendar hear the pointer, and the panel of a picker says that it scrolls.</summary>
    private static void TestEventsOfParts()
    {
        int scrolled = 0;
        var panel = new DateTimePickerPanel();
        panel.ScrollInvalidated += (sender, _) => scrolled += ReferenceEquals(sender, panel) ? 1 : 0;
        panel.RaiseScrollInvalidated(EventArgs.Empty);
        Assert(scrolled == 1, $"The panel says that it scrolls, got {scrolled}");

        var calendar = new global::Avalonia.Controls.Calendar { HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Top };
        var window = new Window { Width = 400, Height = 400, Content = calendar };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        var heard = new List<string>();
        void Press(Control part)
        {
            var at = part.TranslatePoint(new Point(part.Bounds.Width / 2, part.Bounds.Height / 2), window)!.Value;
            window.MouseMove(at);
            window.MouseDown(at, MouseButton.Left);
            window.MouseUp(at, MouseButton.Left);
        }

        var day = window.GetVisualDescendants().OfType<CalendarDayButton>().Skip(10).First();
        day.CalendarDayButtonMouseDown += (sender, e) => heard.Add($"down {ReferenceEquals(sender, day)} {e.GetCurrentPoint(day).Properties.IsLeftButtonPressed}");
        day.CalendarDayButtonMouseUp += (sender, e) => heard.Add($"up {ReferenceEquals(sender, day)} {e.InitialPressMouseButton}");
        Press(day);
        Assert(heard.SequenceEqual(["down True True", "up True Left"]), $"A day hears the pointer once each, got {string.Join(", ", heard)}");

        heard.Clear();
        calendar.DisplayMode = CalendarMode.Year;
        Dispatcher.UIThread.RunJobs();
        var month = window.GetVisualDescendants().OfType<CalendarButton>().First(static button => button.IsEffectivelyVisible);
        month.CalendarLeftMouseButtonDown += (sender, _) => heard.Add($"down {ReferenceEquals(sender, month)}");
        month.CalendarLeftMouseButtonUp += (sender, _) => heard.Add($"up {ReferenceEquals(sender, month)}");
        Press(month);
        Assert(heard.SequenceEqual(["down True", "up True"]), $"A month hears it as well, got {string.Join(", ", heard)}");
        window.Close();
    }

    /// <summary>What a class answers through an interface only: the function of FerroUI for the interface takes the element.</summary>
    private static void TestMembersOfInterfaces()
    {
        var (one, two) = (new Border { Width = 40, Height = 20 }, new Border { Width = 40, Height = 20 });
        var panel = new StackPanel { Children = { one, two } };
        var places = (IChildIndexProvider)panel;
        var changed = new List<ChildIndexChangedAction>();
        places.ChildIndexChanged += (sender, e) => { if (ReferenceEquals(sender, panel)) changed.Add(e.Action); };
        Assert(places.GetChildIndex(two) == 1 && places.GetChildIndex(new Border()) == -1 && places.TryGetTotalCount(out int count) && count == 2, $"A panel knows the places of its children, got {places.GetChildIndex(two)}");
        panel.Children.Insert(0, new Border());
        Assert(places.GetChildIndex(two) == 2 && changed.Contains(ChildIndexChangedAction.ChildIndexesReset), $"It says that they changed, got {places.GetChildIndex(two)} and {string.Join(", ", changed)}");

        var carousel = new Carousel { ItemsSource = new[] { "one", "two", "three" } };
        var tree = new TreeView { ItemsSource = new[] { "first", "second" } };
        var scroller = new ScrollViewer { Height = 60, Content = new StackPanel { Children = { new Border { Height = 100 }, new Border { Height = 100 } } } };
        var target = new Border { Width = 30, Height = 10 };
        var window = new Window { Width = 300, Height = 400, Content = new StackPanel { Children = { carousel, tree, scroller, target } } };
        window.Show();
        Dispatcher.UIThread.RunJobs();

        // A carousel scrolls by its items: its panel does, and the presenter of the items passes it on.
        var items = carousel.GetVisualDescendants().OfType<ItemsPresenter>().First();
        ILogicalScrollable presenter = items, slides = (VirtualizingCarouselPanel)items.Panel!;
        int invalidated = 0;
        slides.ScrollInvalidated += (sender, _) => invalidated += ReferenceEquals(sender, slides) ? 1 : 0;
        Assert(presenter.IsLogicalScrollEnabled && presenter.ScrollSize == new Size(1, 1) && slides.Extent.Width == 3 && presenter.Extent == slides.Extent && presenter.Viewport.Width == 1, $"The presenter answers as its panel, got {presenter.Extent} of {slides.Extent} and {presenter.Viewport}");
        presenter.CanHorizontallyScroll = true;
        Assert(slides.CanHorizontallyScroll && ((IScrollable)presenter).CanHorizontallyScroll, "What is set at the presenter reaches the panel");
        presenter.Offset = new Vector(1, 0);
        Assert(slides.Offset == new Vector(1, 0), $"An offset does as well, got {slides.Offset}");
        slides.RaiseScrollInvalidated(EventArgs.Empty);
        Assert(invalidated > 0 && presenter.GetControlInDirection(NavigationDirection.Next, null) is null, $"The panel says that it scrolls, got {invalidated}");

        var leaves = (ICustomKeyboardNavigation)tree;
        Assert(leaves.GetNext(target, NavigationDirection.Next) is (true, TreeViewItem { Header: "first" }), $"A tree is entered at its first item, got {leaves.GetNext(target, NavigationDirection.Next)}");
        Assert(leaves.GetNext(tree.ContainerFromIndex(0)!, NavigationDirection.Next) is (true, null) && leaves.GetNext(target, NavigationDirection.Down) is (false, null), "It is left from an item, and has nothing to say of an arrow");

        var anchors = (IScrollAnchorProvider)scroller.GetVisualDescendants().OfType<ScrollContentPresenter>().First();
        var anchor = (Control)((Panel)scroller.Content!).Children[1];
        anchors.RegisterAnchorCandidate(anchor);
        anchors.UnregisterAnchorCandidate(anchor);
        Assert(anchors.CurrentAnchor is null, $"One that is taken back is no anchor, got {anchors.CurrentAnchor}");

        var popup = new Popup { PlacementTarget = target, ShouldUseOverlayLayer = true, Child = new Border { Width = 50, Height = 50 } };
        ((StackPanel)window.Content!).Children.Add(popup);
        popup.Open();
        Dispatcher.UIThread.RunJobs();
        IManagedPopupPositionerPopup host = TopLevel.GetTopLevel((Visual)popup.Child!) is { } root ? root.GetVisualDescendants().OfType<OverlayPopupHost>().First() : throw new InvalidOperationException("The popup is in the window");
        Assert(host.Screens is [{ Bounds: var bounds }] && bounds.Size == window.ClientSize && host.ParentClientAreaScreenGeometry.Size == window.ClientSize && host.Scaling == 1, $"The layer is the screen of a popup on it, got {string.Join(", ", host.Screens.Select(static screen => screen.Bounds))}");
        host.MoveAndResize(new Point(7, 9), new Size(50, 50));
        window.CaptureRenderedFrame()?.Dispose();
        Dispatcher.UIThread.RunJobs();
        Assert(Canvas.GetLeft((OverlayPopupHost)host) == 7 && Canvas.GetTop((OverlayPopupHost)host) == 9, $"It is moved where it is asked to, got {Canvas.GetLeft((OverlayPopupHost)host)}, {Canvas.GetTop((OverlayPopupHost)host)}");
        popup.Close();
        window.Close();
    }
}
