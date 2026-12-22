using System;
using System.Collections.Generic;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Documents;
using Avalonia.Controls.Presenters;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Primitives.PopupPositioning;
using Avalonia.Headless;
using Avalonia.Input;
using Avalonia.Layout;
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
}
