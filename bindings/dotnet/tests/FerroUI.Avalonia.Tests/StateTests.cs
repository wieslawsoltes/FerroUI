using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Threading;
using Avalonia;
using Avalonia.Animation;
using Avalonia.Controls;
using Avalonia.Controls.Documents;
using Avalonia.Controls.Presenters;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Headless;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.LogicalTree;
using Avalonia.Markup.Xaml.MarkupExtensions;
using Avalonia.Media;
using Avalonia.Styling;
using Avalonia.Threading;
using Avalonia.Utilities;
using Avalonia.VisualTree;
using FerroUI.Avalonia.Interop;

namespace FerroUI.Avalonia.Tests;

/// <summary>What .NET and FerroUI share of the state of elements.</summary>
internal static partial class Program
{
    private sealed class HearingBorder : Border
    {
        public readonly List<(string Name, object? Old, object? New)> Heard = [];
        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            Heard.Add((change.Property.Name, change.OldValue, change.NewValue));
        }
    }

    private sealed class SizingPanel : Panel
    {
        public double Wanted = 10;
        protected override Size MeasureOverride(Size availableSize)
        {
            foreach (var child in Children)
            {
                child.Width = Wanted;
                child.Measure(availableSize);
                if (child.DesiredSize.Width != Wanted) throw new InvalidOperationException($"{child.DesiredSize.Width} for {Wanted}");
                // After its measure: the layout comes to it again.
                child.Height = Wanted;
            }
            return new Size(Wanted, Wanted);
        }
    }

    /// <summary>An element that counts what is asked of it.</summary>
    private sealed class CountedElement : Control
    {
        public int Measured, Arranged;
        public Size Wanted = new(10, 5);
        protected override Size MeasureOverride(Size availableSize) { Measured++; return Wanted; }
        protected override Size ArrangeOverride(Size finalSize) { Arranged++; return finalSize; }
    }

    /// <summary>A panel of an application, one child under the other.</summary>
    private sealed class PilePanel : Panel
    {
        protected override Size MeasureOverride(Size availableSize)
        {
            var (width, height) = (0d, 0d);
            foreach (var child in Children)
            {
                child.Measure(new Size(availableSize.Width, double.PositiveInfinity));
                (width, height) = (Math.Max(width, child.DesiredSize.Width), height + child.DesiredSize.Height);
            }
            return new Size(width, height);
        }

        protected override Size ArrangeOverride(Size finalSize)
        {
            double y = 0;
            foreach (var child in Children)
            {
                child.Arrange(new Rect(0, y, finalSize.Width, child.DesiredSize.Height));
                y += child.DesiredSize.Height;
            }
            return finalSize;
        }
    }

    /// <summary>A measure and an arrangement that would do nothing do nothing, whatever was written just before is taken in first, and what is no size and no place is
    /// refused.</summary>
    private static void TestAMeasureThatHolds()
    {
        var children = Enumerable.Range(0, 5).Select(static _ => new CountedElement()).ToArray();
        var panel = new PilePanel();
        panel.Children.AddRange(children);
        var window = new Window { Width = 100, Height = 100, Content = panel };
        window.Show();
        window.UpdateLayout();
        foreach (var child in children) (child.Measured, child.Arranged) = (0, 0);

        // Only the one that changed is measured, and those below it are placed again.
        children[1].Wanted = new Size(10, 8);
        children[1].InvalidateMeasure();
        children[1].InvalidateMeasure();
        window.UpdateLayout();
        Assert(string.Join(" ", children.Select(static c => c.Measured)) == "0 1 0 0 0", $"One is measured: {string.Join(" ", children.Select(static c => c.Measured))}");
        Assert(string.Join(" ", children.Select(static c => c.Bounds.Y)) == "0 5 13 18 23", $"All are in their places: {string.Join(" ", children.Select(static c => c.Bounds.Y))}");

        // At the same size and place there is nothing to do, at another there is.
        var one = new CountedElement();
        var (size, place) = (new Size(50, 50), new Rect(0, 0, 50, 50));
        one.Measure(size);
        one.Measure(size);
        one.Arrange(place);
        one.Arrange(place);
        Assert((one.Measured, one.Arranged) == (1, 1), $"Once at the same size: {one.Measured}, {one.Arranged}");
        one.Measure(new Size(60, 50));
        one.Arrange(new Rect(0, 0, 60, 50));
        Assert((one.Measured, one.Arranged) == (2, 2), $"Again at another size: {one.Measured}, {one.Arranged}");

        // What was written waits for FerroUI: a measure takes it in first.
        one.MinWidth = 30;
        one.Measure(new Size(60, 50));
        Assert(one.Measured == 3 && one.DesiredSize.Width == 30, $"With a value written just before: {one.Measured}, {one.DesiredSize}");

        Assert(Refused(() => one.Measure(new Size(double.NaN, 5))) == "Cannot call Measure using a size with NaN values.", "What is no size is refused");
        foreach (var bad in new[] { new Rect(0, 0, double.NaN, 5), new Rect(double.PositiveInfinity, 0, 5, 5), new Rect(0, 0, -1, 5) })
            Assert(Refused(() => one.Arrange(bad)) == "Invalid Arrange rectangle.", $"{bad} is refused");
        window.Close();

        static string? Refused(Action action)
        {
            try { action(); }
            catch (InvalidOperationException e) { return e.Message; }
            return null;
        }
    }

    /// <summary>The child of a decorator is one value that both sides have: it is written once, and read as the object it is.</summary>
    private static void TestAChildIsOneValue()
    {
        var (first, second) = (new Border { Width = 10, Height = 10 }, new TextBlock { Text = "second" });
        var holder = new Border { Child = first };
        var told = new List<(object?, object?)>();
        var parents = new List<object?>();
        holder.PropertyChanged += (_, e) => { if (e.Property == Decorator.ChildProperty) told.Add((e.OldValue, e.NewValue)); };
        first.PropertyChanged += (_, e) => { if (e.Property == Visual.VisualParentProperty) parents.Add(e.NewValue); };
        var window = new Window { Width = 100, Height = 100, Content = holder };
        window.Show();
        Assert(ReferenceEquals(holder.Child, first) && first.Parent == holder && first.GetVisualParent() == holder && first.Bounds.Width == 10, $"The child is there: {holder.Child}, {first.Bounds}");
        holder.Child = second;
        window.UpdateLayout();
        Assert(ReferenceEquals(holder.Child, second) && first.Parent == null && first.GetVisualParent() == null && second.IsEffectivelyVisible, "Another child takes its place");
        holder.SetCurrentValue(Decorator.ChildProperty, first);
        holder.Child = null;
        Assert(holder.Child is null && first.Parent == null && !holder.GetVisualChildren().GetEnumerator().MoveNext(), "No child is there any more");
        Assert(parents.Count == 3 && parents[0] is null && parents[1] == holder && parents[2] is null, $"Each visual parent is told once: {parents.Count}");
        var followed = new Border { [!StyledElement.DataContextProperty] = new Binding("Length") };
        holder.DataContext = "four";
        holder.Child = followed;
        Assert(followed.DataContext is 4, $"The data of the element is a part of its parent's, got {followed.DataContext}");
        holder.Child = null;
        told.RemoveRange(3, 2);
        Assert(told.Count == 3 && told[0] == (first, second) && told[1] == (second, first) && told[2] == (first, null), $"Each change is told once: {told.Count}");

        // It goes to another one after the first let it go.
        var other = new Viewbox { Child = second };
        window.Content = other;
        window.UpdateLayout();
        Assert(ReferenceEquals(other.Child, second) && ReferenceEquals(other.GetValue(Viewbox.ChildProperty), second) && second.Bounds.Height > 0, $"A view box has it: {second.Bounds}");

        // A weaker value that is hidden is the same object later, whatever the collector did meanwhile.
        Hide(holder);
        GC.Collect();
        GC.WaitForPendingFinalizers();
        Dispatcher.UIThread.RunJobs();
        Assert(holder.Child is TextBlock { Text: "seen" }, $"The stronger value is seen: {holder.Child}");
        holder.ClearValue(Decorator.ChildProperty);
        Assert(holder.Child is TextBlock { Text: "hidden", Tag: "kept" } hidden && hidden.Parent == holder, $"The weaker one comes back: {holder.Child}");

        // Bound to a value of another object, and in a popup.
        var source = new ContentControl { Tag = first };
        var bound = new Border();
        bound.Bind(Decorator.ChildProperty, new Binding("Tag") { Source = source });
        Assert(ReferenceEquals(bound.Child, first) && first.Parent == bound, $"The child comes from a binding: {bound.Child}");
        source.Tag = null;
        Assert(bound.Child is null && first.Parent == null, $"And goes with it: {bound.Child}");
        // A template in a style makes one for each element.
        var styled = new Decorator();
        var setting = new Style(x => x.OfType<Decorator>()) { Setters = { new Setter(Decorator.ChildProperty, new FuncTemplate<Control>(() => new Canvas { Name = "made" })) } };
        window.Styles.Add(setting);
        window.Content = styled;
        window.UpdateLayout();
        Assert(styled.Child is Canvas { Name: "made" } made && made.Parent == styled, $"The template of a style made the child: {styled.Child}");
        var popup = new global::Avalonia.Controls.Primitives.Popup { Child = first };
        Assert(ReferenceEquals(popup.Child, first) && first.Parent == popup, $"A popup has its child: {popup.Child}, {first.Parent}");
        popup.Child = null;
        Assert(first.Parent == null, "And lets it go");
        window.Close();
        Dispatcher.UIThread.RunJobs();

        [System.Runtime.CompilerServices.MethodImpl(System.Runtime.CompilerServices.MethodImplOptions.NoInlining)]
        static void Hide(Border holder)
        {
            holder.SetValue(Decorator.ChildProperty, new TextBlock { Text = "hidden", Tag = "kept" }, BindingPriority.Style);
            holder.Child = new TextBlock { Text = "seen" };
        }
    }

    /// <summary>.NET writes values nobody hears into the memory of FerroUI. Nothing about them may differ from a value that was set by a call.</summary>
    private static void TestQuietWrites()
    {
        var border = new Border { Width = 30, Height = 20 };
        var panel = new StackPanel { HorizontalAlignment = HorizontalAlignment.Left, Children = { border } };
        var window = new Window { Width = 400, Height = 300, Content = panel };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        FerroChanges.TakeIfPending();

        // What has no layout yet, or is in no window, has nothing that could become invalid.
        var apart = new Border { Width = 10, MinHeight = 5, Opacity = .5, ClipToBounds = true };
        Assert(FerroChanges.Waiting == 0, "Nothing waits for an element without a layout");
        apart.Measure(new Size(100, 100));
        apart.Arrange(new Rect(0, 0, 100, 100));
        apart.Opacity = .7;
        Assert(FerroChanges.Waiting == 0, "Nobody draws it");
        apart.Width = 20;
        Assert(FerroChanges.Waiting == 1 && !apart.IsMeasureValid, "Its measure was valid");
        apart.Height = 30;
        Assert(FerroChanges.Waiting == 0, "It is not any more");
        apart.Measure(new Size(100, 100));
        Assert(apart.DesiredSize == new Size(20, 30), $"Both values are in the next measure: {apart.DesiredSize}");

        // The layout follows, through each way to ask for it.
        border.Width = 40;
        Assert(FerroChanges.Waiting == 1, "The change waits for FerroUI");
        Assert(border.Width == 40 && border.IsSet(Layoutable.WidthProperty), "The value is there at once");
        Assert(!border.IsMeasureValid, "Asking for the layout takes the change");
        Assert(FerroChanges.Waiting == 0, "Nothing waits after that");
        window.UpdateLayout();
        Assert(border.Bounds.Width == 40, $"The layout has it: {border.Bounds}");
        border.Width = 40;
        Assert(FerroChanges.Waiting == 0, "The same value is no change");
        border.Width = 50;
        border.Height = 25;
        Assert(FerroChanges.Waiting == 1, "An object waits once, however many of its values changed");
        Dispatcher.UIThread.RunJobs();
        Assert(border.Bounds.Size == new Size(50, 25), $"The jobs lay it out: {border.Bounds}");
        border.MinWidth = 70;
        border.Measure(new Size(1000, 1000));
        Assert(border.DesiredSize.Width == 70, $"A measure sees what was written before it: {border.DesiredSize}");

        // Whoever listens hears each change when it happens, with both values, also when he came after others were written.
        border.Height = 26;
        var heard = new List<string>();
        border.PropertyChanged += (_, e) => heard.Add($"{e.Property.Name} {e.OldValue}>{e.NewValue}");
        border.Width = 60;
        border.Width = 61;
        border.Height = 27;
        Assert(string.Join(", ", heard) == "Width 50>60, Width 60>61, Height 26>27", $"The listener heard {string.Join(", ", heard)}");
        var seen = new List<double>();
        var watched = new Border { Width = 1 };
        using (watched.GetObservable(Layoutable.WidthProperty).Subscribe(new Seen(seen)))
        {
            watched.Width = 2;
            watched.Width = 3;
        }
        Assert(string.Join(",", seen) == "1,2,3", $"The observer saw {string.Join(",", seen)}");
        var overriding = new HearingBorder { Width = 5 };
        overriding.Width = 6;
        Assert(overriding.Heard.Count == 2 && overriding.Heard[1] is ("Width", 5d, 6d), "A class that overrides OnPropertyChanged hears");

        // A handler for every object, added when objects have the value already.
        int all = 0;
        using (Layoutable.MaxHeightProperty.Changed.Subscribe(new Counter(() => all++))) border.MaxHeight = 500;
        Assert(all == 1, "A listener of the property hears");

        // Bindings, coercion, validation, styles, animations and transitions.
        var other = new Border { [!Layoutable.WidthProperty] = border[!Layoutable.WidthProperty] };
        border.Width = 62;
        Assert(other.Width == 62, "A binding to the property follows");
        bool refused = false;
        try { border.Width = -1; }
        catch (ArgumentException) { refused = true; }
        Assert(refused && border.Width == 62, "A value the property refuses is refused");
        var styled = new Border();
        styled.Styles.Add(new Style(static x => x.OfType<Border>()) { Setters = { new Setter(Layoutable.WidthProperty, 11d), new Setter(Layoutable.HeightProperty, 12d) } });
        panel.Children.Add(styled);
        window.UpdateLayout();
        Assert(styled.Width == 11, "The style gives the value");
        styled.Width = 21;
        Assert(styled.Width == 21, "A local value is above the one of a style");
        styled.ClearValue(Layoutable.WidthProperty);
        Assert(styled.Width == 11, "Without it the style gives the value again");
        styled.SetValue(Layoutable.HeightProperty, 99d, BindingPriority.Animation);
        styled.Height = 5;
        Assert(styled.Height == 99, "A local value is below an animation");
        // All slots, and values that have none.
        var full = new Border { Width = 1, Height = 2, MinWidth = 3, MinHeight = 4, MaxWidth = 5, MaxHeight = 6, Opacity = .5, Margin = new Thickness(7), Padding = new Thickness(8), CornerRadius = new CornerRadius(9), ZIndex = 10 };
        for (int i = 0; i < 2; i++)
        {
            Assert((full.Width, full.Height, full.MinWidth, full.MinHeight, full.MaxWidth, full.MaxHeight, full.Opacity) == (1 + i, 2 + i, 3, 4, 5, 6, .5), "More values than slots");
            Assert(full.Margin == new Thickness(7 + i) && full.Padding == new Thickness(8) && full.CornerRadius == new CornerRadius(9) && full.ZIndex == 10 + i, "More values than slots, and larger ones");
            (full.Width, full.Height, full.Margin, full.ZIndex) = (2, 3, new Thickness(8), 11);
        }

        // Written by a panel while FerroUI measures it.
        var sizing = new SizingPanel { Children = { new Border(), new Border() } };
        window.Content = sizing;
        foreach (double wanted in (double[])[10, 33, 12])
        {
            sizing.Wanted = wanted;
            sizing.InvalidateMeasure();
            window.UpdateLayout();
            Assert(sizing.Children[1].Bounds.Width == wanted && sizing.Children[1].DesiredSize == new Size(wanted, wanted), $"A panel that sizes its children: {sizing.Children[1].DesiredSize} for {wanted}");
        }

        // Written by the handlers of a layout: the same pass takes them.
        var follower = new Border { Width = 1, Height = 1 };
        var leader = new Border { Width = 40, Height = 40 };
        window.Content = new StackPanel { Children = { leader, follower } };
        window.UpdateLayout();
        leader.SizeChanged += (_, e) => follower.Width = e.NewSize.Width / 2;
        follower.EffectiveViewportChanged += (_, _) => follower.Height = leader.Bounds.Width / 4;
        leader.Width = 80;
        window.UpdateLayout();
        Assert(follower.Bounds.Size == new Size(40, 20), $"What the handlers of a layout write is laid out with it: {follower.Bounds}");
        leader.Width = 120;
        leader.Height = 60;
        window.UpdateLayout();
        Assert(follower.Bounds.Size == new Size(60, 30), $"What the handlers of a layout write is laid out with it: {follower.Bounds}");

        // One that has an effect on the arrangement alone.
        var item = new Border { Width = 20, Height = 20 };
        var wrap = new WrapPanel { Width = 100, Height = 20, Children = { item } };
        var before = new Border { Width = 40, Height = 40 };
        window.Content = new StackPanel { Children = { wrap, before } };
        window.UpdateLayout();
        Assert(item.Bounds.X == 0, $"The item is at the start: {item.Bounds}");
        before.SizeChanged += (_, _) => wrap.ItemsAlignment = WrapPanelItemsAlignment.End;
        before.Width = 50;
        window.UpdateLayout();
        Assert(item.Bounds.X == 80, $"What a handler changes of the arrangement is arranged with the layout: {item.Bounds}");
        Assert(wrap.IsArrangeValid, "Nothing is left to arrange");

        // Many children leave a panel at once: each is told, in their order, and those that stay are where they were.
        var left = new List<int>();
        var some = new Border[6];
        var line = new StackPanel();
        for (int i = 0; i < some.Length; i++)
        {
            int at = i;
            line.Children.Add(some[i] = new Border { Width = 5, Height = 10 + i });
            some[i].DetachedFromVisualTree += (_, _) => left.Add(at);
            some[i].DetachedFromLogicalTree += (_, _) => left.Add(10 + at);
        }
        window.Content = line;
        window.UpdateLayout();
        line.Children.RemoveRange(1, 3);
        window.UpdateLayout();
        Assert(string.Join(",", left) == "11,12,13,1,2,3", $"The ones in the middle left: {string.Join(",", left)}");
        Assert(line.Children.Count == 3 && some[4].Bounds.Y == 10 && some[2].Parent == null && some[2].GetVisualParent() == null, $"The others moved up: {some[4].Bounds}");
        left.Clear();
        line.Children.Clear();
        Assert(string.Join(",", left) == "10,14,15,0,4,5" && !line.GetVisualChildren().GetEnumerator().MoveNext(), $"All left: {string.Join(",", left)}");
        line.Children.Add(some[2]);
        window.UpdateLayout();
        Assert(some[2].Bounds.Height == 12, $"One of them is there again: {some[2].Bounds}");

        // FerroUI keeps the changes of a property nobody hears to itself, until somebody asks for them, on whatever thread.
        var given = new Border { MinHeight = 1 };
        var taking = new Border();
        taking.Bind(Layoutable.MinHeightProperty, new Binding("MinHeight") { Source = given });
        given.MinHeight = 2;
        given.MinHeight = 3;
        int told = 0;
        IDisposable? asking = null;
        var asks = new System.Threading.Thread(() => asking = Layoutable.MinHeightProperty.Changed.Subscribe(new Hearer(e => { if (e.Sender == taking) told++; })));
        asks.Start();
        asks.Join();
        given.MinHeight = 4;
        Assert(taking.MinHeight == 4 && told == 1, $"Who asks on another thread hears the change: {taking.MinHeight}, told {told} times");
        asking!.Dispose();

        // Many objects at once, more than the list holds, and one that is gone before FerroUI looks.
        var many = new Border[5000];
        var all5000 = new Canvas();
        for (int i = 0; i < many.Length; i++) all5000.Children.Add(many[i] = new Border { Width = 1, Height = 1 });
        window.Content = all5000;
        window.UpdateLayout();
        for (int i = 0; i < many.Length; i++) many[i].Width = 2 + i % 7;
        window.UpdateLayout();
        for (int i = 0; i < many.Length; i++) Assert(many[i].Bounds.Width == 2 + i % 7, $"Element {i} is {many[i].Bounds.Width} wide");
        window.Close();
        many[3].Width = 77;
        Assert(many[3].Width == 77, "An element takes values after its window closed");
        Dispatcher.UIThread.RunJobs();
    }

    private class LevelPanel : Panel
    {
        public static readonly StyledProperty<double> LevelProperty = AvaloniaProperty.Register<LevelPanel, double>("Level", 1, inherits: true);
        public static readonly StyledProperty<string?> MarkProperty = AvaloniaProperty.Register<LevelPanel, string?>("Mark", "one", inherits: true);
    }

    private sealed class OtherLevelPanel : LevelPanel
    {
        static OtherLevelPanel()
        {
            LevelProperty.OverrideDefaultValue<OtherLevelPanel>(2);
            MarkProperty.OverrideDefaultValue<OtherLevelPanel>("two");
        }
    }

    private sealed class LeftPanel : Panel
    {
        static LeftPanel()
        {
            HorizontalAlignmentProperty.OverrideDefaultValue<LeftPanel>(HorizontalAlignment.Left);
            BackgroundProperty.OverrideDefaultValue<LeftPanel>(Brushes.Blue);
        }
    }

    /// <summary>Objects that inherit from the same one read a value together: each reads what a walk over its parents finds, and the default of
    /// its own class where that finds none, after values are set and cleared and elements moved at random.</summary>
    private static void TestInheritedValues()
    {
        // With more values than there are slots, and each bit of the filter taken, FerroUI looks for the value: it has the default of the class too.
        var (crowded, plain) = (new OtherLevelPanel(), new LevelPanel());
        for (int i = 0; i < 64; i++)
        {
            var one = AvaloniaProperty.RegisterAttached<LevelPanel, Control, int>($"Crowd{i}");
            crowded.SetValue(one, i + 1);
            plain.SetValue(one, i + 1);
        }
        Assert(crowded.GetValue(LevelPanel.LevelProperty) == 2 && crowded.GetValue(LevelPanel.MarkProperty) == "two", $"The default of a class, got {crowded.GetValue(LevelPanel.LevelProperty)}");
        Assert(plain.GetValue(LevelPanel.LevelProperty) == 1 && plain.GetValue(LevelPanel.MarkProperty) == "one", $"The default of the property, got {plain.GetValue(LevelPanel.LevelProperty)}");

        // The default of a class hides no value of a style.
        var left = new LeftPanel { Width = 10 };
        Assert(left is { HorizontalAlignment: HorizontalAlignment.Left, Background: ISolidColorBrush { Color: var blue } } && blue == Colors.Blue, $"The defaults of a class, got {left.HorizontalAlignment} and {left.Background}");
        var around = new Window { Width = 100, Height = 50, Content = left };
        around.Styles.Add(new Style(static x => x.OfType<LeftPanel>().Class("right")) { Setters = { new Setter(Layoutable.HorizontalAlignmentProperty, HorizontalAlignment.Right), new Setter(Panel.BackgroundProperty, Brushes.Red) } });
        around.Show();
        around.UpdateLayout();
        Assert(left.Bounds.X == 0, $"The panel is at the left: {left.Bounds}");
        left.Classes.Add("right");
        around.UpdateLayout();
        Assert(left.HorizontalAlignment == HorizontalAlignment.Right && left.Bounds.X == 90 && ((ISolidColorBrush)left.Background!).Color == Colors.Red, $"A style gives another value than the default of the class: {left.HorizontalAlignment} at {left.Bounds}, {left.Background}");
        around.Close();

        // An element that has null itself had null before its next value, also where the one above it has another one. So has who inherits it.
        var (above, middle, below) = (new Decorator { DataContext = "above" }, new Decorator(), new Border());
        (above.Child, middle.Child) = (middle, below);
        var changes = new Dictionary<object, List<string>> { { middle, [] }, { below, [] } };
        foreach (var one in new Control[] { middle, below })
            one.PropertyChanged += (sender, e) => { if (e.Property == StyledElement.DataContextProperty) changes[sender!].Add($"{e.OldValue ?? "null"} to {e.NewValue ?? "null"}"); };
        foreach (string? context in new[] { null, "own", null }) middle.DataContext = context;
        middle.ClearValue(StyledElement.DataContextProperty);
        foreach (var (one, all) in changes)
            Assert(all.SequenceEqual(["above to null", "null to own", "own to null", "null to above"]), $"The contexts of {(one == middle ? "the element" : "the one below")}: {string.Join(", ", all)}");

        var random = new Random(20261222);
        var panels = Enumerable.Range(0, 24).Select(static i => i % 3 == 0 ? new OtherLevelPanel() : new LevelPanel()).ToArray();
        var levels = new Dictionary<LevelPanel, double>();
        var marks = new Dictionary<LevelPanel, string?>();
        // An inherited object reaches the property of FerroUI where it is set, and those below inherit it there.
        FontFamily[] families = [new("Family A"), new("Family B, Family C"), new("Family D")];
        var given = new Dictionary<LevelPanel, FontFamily>();
        var contexts = new Dictionary<LevelPanel, object?>();
        var (seen, told, expected) = (new object?[panels.Length], new int[panels.Length], new int[panels.Length]);
        // What shows text reads its family from the property of FerroUI, which it inherits there.
        var readers = panels.Select(static _ => new TextPresenter()).ToArray();
        for (int i = 0; i < panels.Length; i++) panels[i].Children.Add(readers[i]);
        string none = readers[0].FontFamily.Name;
        // Every other one is listened to, so that some of a tree are and some are not.
        for (int i = 0; i < panels.Length; i += 2)
        {
            int number = i;
            panels[i].DataContextChanged += (_, _) => told[number]++;
        }
        for (int step = 0; step < 6000; step++)
        {
            int at = random.Next(panels.Length);
            var panel = panels[at];
            switch (random.Next(11))
            {
                case 7: panel.SetValue(TextElement.FontFamilyProperty, given[panel] = families[random.Next(families.Length)]); break;
                case 8: panel.ClearValue(TextElement.FontFamilyProperty); given.Remove(panel); break;
                case 9: panel.DataContext = contexts[panel] = $"context {random.Next(3)}"; break;
                case 10: panel.ClearValue(StyledElement.DataContextProperty); contexts.Remove(panel); break;
                case 0: panel.SetValue(LevelPanel.LevelProperty, levels[panel] = random.Next(5)); break;
                case 1: panel.SetValue(LevelPanel.MarkProperty, marks[panel] = random.Next(4) is > 0 and var mark ? $"mark {mark}" : null); break;
                case 2: panel.ClearValue(LevelPanel.LevelProperty); levels.Remove(panel); break;
                case 3: panel.ClearValue(LevelPanel.MarkProperty); marks.Remove(panel); break;
                default:
                    (panel.Parent as Panel)?.Children.Remove(panel);
                    SeeContexts();
                    // Parents have lower numbers, so that no element is its own ancestor.
                    if (at > 0 && random.Next(3) > 0) panels[random.Next(at)].Children.Add(panel);
                    break;
            }
            foreach (var each in panels)
            {
                var (level, mark) = (Of(each, levels, each is OtherLevelPanel ? 2 : 1), Of(each, marks, each is OtherLevelPanel ? "two" : "one"));
                Assert(each.GetValue(LevelPanel.LevelProperty) == level, $"Step {step}: a number, got {each.GetValue(LevelPanel.LevelProperty)} for {level}");
                Assert(each.GetValue(LevelPanel.MarkProperty) == mark, $"Step {step}: a text, got {each.GetValue(LevelPanel.MarkProperty)} for {mark}");
                var family = Of(each, given, null!);
                Assert(ReferenceEquals(each.GetValue(TextElement.FontFamilyProperty), family ?? FontFamily.Default), $"Step {step}: a family of .NET");
                string own = readers[Array.IndexOf(panels, each)].FontFamily.Name;
                Assert(own == (family?.Name ?? none), $"Step {step}: the family of FerroUI, got {own} for {family}");
            }
            SeeContexts();
            for (int i = 0; i < panels.Length; i++)
            {
                Assert(Equals(panels[i].DataContext, seen[i]), $"Step {step}: a context, got {panels[i].DataContext} for {seen[i]}");
                Assert(told[i] == expected[i], $"Step {step}: {told[i]} changes of the context of {i} for {expected[i]}");
            }
        }

        void SeeContexts()
        {
            for (int i = 0; i < panels.Length; i++)
            {
                var context = Of(panels[i], contexts, null);
                if (i % 2 == 0 && !Equals(seen[i], context)) expected[i]++;
                seen[i] = context;
            }
        }

        static T Of<T>(LevelPanel panel, Dictionary<LevelPanel, T> values, T other)
        {
            for (var at = panel; at != null; at = at.Parent as LevelPanel)
                if (values.TryGetValue(at, out var value)) return value;
            return other;
        }
    }

    /// <summary>What has the same form on both sides is given once, and what one side does with it the other one sees.</summary>
    private static void TestSmallValues()
    {
        var grid = new Grid { RowDefinitions = new RowDefinitions("56,Auto,2*,*"), ColumnDefinitions = new ColumnDefinitions("Auto,*"), Height = 356, Width = 200 };
        for (int row = 0; row < 4; row++)
        {
            var cell = new Border { MinHeight = 24, MinWidth = 30 };
            Grid.SetRow(cell, row);
            Grid.SetColumn(cell, row & 1);
            grid.Children.Add(cell);
        }
        var toggle = new CheckBox { IsThreeState = true };
        var text = new TextBlock { Text = "weight" };
        var panel = new StackPanel { Children = { grid, toggle, text } };
        var window = new Window { Width = 400, Height = 600, Content = panel };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        string Heights() => string.Join(' ', grid.Children.Select(static child => child.Bounds.Height));
        Console.WriteLine($"      rows {Heights()}, columns {string.Join(' ', grid.Children.Select(static child => child.Bounds.Width))}");
        Assert(Heights() == "56 24 184 92", "a row in pixels, one of its content and two that share the rest");
        Assert(grid.Children[0].Bounds.Width == 30 && grid.Children[1].Bounds.Width == 170, "a column of its content and one with the rest");
        grid.RowDefinitions[0].Height = new GridLength(1, GridUnitType.Star);
        grid.RowDefinitions[2].Height = GridLength.Auto;
        Dispatcher.UIThread.RunJobs();
        Assert(Heights() == "154 24 24 154" && grid.RowDefinitions[2].Height.IsAuto && grid.RowDefinitions[0].Height == new GridLength(1, GridUnitType.Star), "rows with other lengths");
        grid.RowDefinitions[0].ClearValue(RowDefinition.HeightProperty);
        Assert(!grid.RowDefinitions[0].IsSet(RowDefinition.HeightProperty) && grid.RowDefinitions[0].Height.IsStar, "the default is a share");

        var states = new List<bool?>();
        toggle.PropertyChanged += (_, e) => { if (e.Property == ToggleButton.IsCheckedProperty) states.Add((bool?)e.NewValue); };
        toggle.IsChecked = null;
        toggle.IsChecked = true;
        toggle.IsChecked = true;
        toggle.IsChecked = false;
        Assert(states.SequenceEqual(new bool?[] { null, true, false }) && toggle.IsChecked == false, "a state that is none, one that is set twice, and the last one");

        window.FontWeight = FontWeight.Bold;
        Assert(text.FontWeight == FontWeight.Bold && toggle.FontWeight == FontWeight.Bold, "a weight is inherited");
        text.FontWeight = (FontWeight)350;
        Assert((int)text.FontWeight == 350 && toggle.FontWeight == FontWeight.Bold, "a weight without a name");
        text.ClearValue(TextBlock.FontWeightProperty);
        Assert(text.FontWeight == FontWeight.Bold, "the inherited one is back");

        Assert(text.RenderTransformOrigin == RelativePoint.Center, "the default point is the center");
        text.RenderTransformOrigin = new RelativePoint(3, 4, RelativeUnit.Absolute);
        Assert(text.RenderTransformOrigin == new RelativePoint(3, 4, RelativeUnit.Absolute), "a point in pixels");
        window.Close();

        // Flags have the same bits on both sides, with any of them.
        var list = new ListBox { ItemsSource = new[] { "one", "two", "three" }, SelectionMode = SelectionMode.Multiple };
        var modes = new List<SelectionMode>();
        list.PropertyChanged += (_, e) => { if (e.Property == ListBox.SelectionModeProperty) modes.Add((SelectionMode)e.NewValue!); };
        list.SelectionMode = SelectionMode.Multiple | SelectionMode.Toggle;
        list.SelectedItems!.Add("one");
        list.SelectedItems.Add("three");
        Assert(list.SelectedItems.Count == 2 && list.SelectionMode == (SelectionMode.Multiple | SelectionMode.Toggle), "several are selected at once with the flags .NET wrote");
        list.ClearValue(ListBox.SelectionModeProperty);
        Assert(modes.SequenceEqual([SelectionMode.Multiple | SelectionMode.Toggle, SelectionMode.Single]) && list.SelectionMode == SelectionMode.Single, "the default is back");
    }

    private sealed class Sided : Control
    {
        public static readonly StyledProperty<double> SideProperty = AvaloniaProperty.Register<Sided, double>("Side", 10);
        public static readonly StyledProperty<Color> InkProperty = AvaloniaProperty.Register<Sided, Color>("Ink");
        public static readonly DirectProperty<Sided, double> ExtraProperty = AvaloniaProperty.RegisterDirect<Sided, double>("Extra", static o => o.Extra, static (o, value) => o.Extra = value);
        private double _extra;

        static Sided()
        {
            AffectsMeasure<Sided>(SideProperty, ExtraProperty);
            AffectsRender<Sided>(InkProperty);
        }

        public int Measured, Drawn;
        public double Extra { get => _extra; set => SetAndRaise(ExtraProperty, ref _extra, value); }

        protected override Size MeasureOverride(Size availableSize)
        {
            Measured++;
            return new Size(GetValue(SideProperty) + Extra, GetValue(SideProperty));
        }

        public override void Render(DrawingContext context)
        {
            Drawn++;
            context.DrawRectangle(new SolidColorBrush(GetValue(InkProperty)), null, new Rect(Bounds.Size));
        }
    }

    private sealed class Late : Control
    {
        public static readonly DirectProperty<Late, double> ExtraProperty = AvaloniaProperty.RegisterDirect<Late, double>("Extra", static o => o.Extra, static (o, value) => o.Extra = value);
        private double _extra;

        static Late() => AffectsMeasure<Late>(ExtraProperty, TagProperty);

        public double Extra { get => _extra; set => SetAndRaise(ExtraProperty, ref _extra, value); }
    }

    /// <summary>What a class of an application says of its properties, FerroUI does: a value of one makes the measure or the drawing invalid,
    /// whoever gives it, and that of another class does not.</summary>
    private static void TestWhatPropertiesAffect()
    {
        var sided = new Sided { HorizontalAlignment = HorizontalAlignment.Left, VerticalAlignment = VerticalAlignment.Top };
        var other = new Border();
        var window = new Window { Width = 200, Height = 200, Content = new StackPanel { Children = { sided, other } } };
        window.Show();
        window.CaptureRenderedFrame()?.Dispose();
        var (measured, drawn) = (sided.Measured, sided.Drawn);
        Assert(sided.Bounds.Size == new Size(10, 10) && measured > 0 && drawn > 0, $"it is measured and drawn, {sided.Bounds}");
        sided.SetValue(Sided.SideProperty, 20);
        Assert(!sided.IsMeasureValid, "its measure is invalid at once");
        window.CaptureRenderedFrame()?.Dispose();
        Assert(sided.Bounds.Size == new Size(20, 20) && sided.Measured == measured + 1, $"it is measured again, once, {sided.Bounds}");
        sided.Extra = 5;
        Assert(!sided.IsMeasureValid, "a direct property does the same");
        window.CaptureRenderedFrame()?.Dispose();
        Assert(sided.Bounds.Size == new Size(25, 20), $"with that value too, {sided.Bounds}");
        (measured, drawn) = (sided.Measured, sided.Drawn);
        sided.SetValue(Sided.InkProperty, Colors.Red);
        Assert(sided.IsMeasureValid, "a color does not change the size");
        window.CaptureRenderedFrame()?.Dispose();
        Assert(sided.Drawn > drawn && sided.Measured == measured, "it is drawn again and not measured");
        other.SetValue(Sided.SideProperty, 30);
        Assert(other.IsMeasureValid, "an object of another class is not affected");
        window.Styles.Add(new Style(static x => x.OfType<Sided>().Class("wide")) { Setters = { new Setter(Sided.SideProperty, 40d) } });
        sided.ClearValue(Sided.SideProperty);
        sided.Classes.Add("wide");
        window.CaptureRenderedFrame()?.Dispose();
        Assert(sided.Bounds.Size == new Size(45, 40), $"a value of a style does it as well, {sided.Bounds}");

        // A class may be used first on another thread: what it says there holds as well, also of a property of FerroUI.
        System.Threading.Tasks.Task.Run(static () => System.Runtime.CompilerServices.RuntimeHelpers.RunClassConstructor(typeof(Late).TypeHandle)).Wait();
        var late = new Late();
        window.Content = late;
        window.CaptureRenderedFrame()?.Dispose();
        Assert(late.IsMeasureValid, "it is measured");
        late.Extra = 1;
        Assert(!late.IsMeasureValid, "the value .NET keeps makes its measure invalid");
        window.CaptureRenderedFrame()?.Dispose();
        late.Tag = "tag";
        Assert(!late.IsMeasureValid, "and so does the one FerroUI has");
        window.Close();
    }

    private sealed class Others
    {
        private Others() { }
    }

    /// <summary>A value FerroUI gave an element it made is found whatever else .NET gave the element: 64 properties have every bit of what says
    /// that an object may have a value, and most of them have no slot.</summary>
    private static void TestWhatFerroGaveIsFound()
    {
        var panel = new DateTimePickerPanel { MinimumValue = 1, MaximumValue = 3, ItemHeight = 20 };
        panel.Measure(new Size(100, 100));
        panel.Arrange(new Rect(0, 0, 100, 100));
        var item = panel.Children.OfType<ListBoxItem>().First();
        Assert(item.Tag is 1, $"the item has the number of its value, not {item.Tag ?? "none"}");
        for (int i = 0; i < 64; i++) item.SetValue(AvaloniaProperty.RegisterAttached<Others, Control, int>($"Other{i}"), i + 1);
        Assert(item.Tag is 1, $"it has it beside other values, too, not {item.Tag ?? "none"}");
        item.Tag = null;
        Assert(item.Tag is null, "a value .NET takes away is not there");
    }

    /// <summary>A structure of an application that does something when it is compared.</summary>
    private readonly struct DoesWhenCompared(int number) : IEquatable<DoesWhenCompared>
    {
        public static Action? Next;
        public readonly int Number = number;

        public bool Equals(DoesWhenCompared other)
        {
            (var next, Next) = (Next, null);
            next?.Invoke();
            return Number == other.Number;
        }

        public override bool Equals(object? other) => other is DoesWhenCompared one && Equals(one);
        public override int GetHashCode() => Number;
    }

    /// <summary>A value is compared with the one before when it is given, which may be code of an application. What that takes away or gives moves the other values, and none of them is
    /// written over by the one that is given.</summary>
    private static void TestAComparisonMovesOtherValues()
    {
        var compared = AvaloniaProperty.RegisterAttached<Others, Control, DoesWhenCompared>("Compared");
        var kept = AvaloniaProperty.RegisterAttached<Others, Control, object?>("KeptBeside");
        foreach (var (beside, value) in new (AvaloniaProperty, object)[] { (kept, "kept"), (Layoutable.WidthProperty, 12.0) })
        {
            foreach (var (isCleared, isGiven, isHeard) in new[] { (true, false, false), (true, true, false), (false, true, false), (true, false, true), (true, true, true), (false, true, true) })
            {
                var border = new Border();
                border.SetValue(compared, new DoesWhenCompared(1));
                border.SetValue(beside, value);
                object? told = null;
                if (isHeard) border.PropertyChanged += (_, e) => { if (e.Property == compared) told = e.NewValue; };
                DoesWhenCompared.Next = () =>
                {
                    if (isCleared) border.ClearValue(compared);
                    if (isGiven) border.SetValue(compared, new DoesWhenCompared(9));
                };
                border.SetValue(compared, new DoesWhenCompared(2));
                Assert(DoesWhenCompared.Next is null && border.GetValue(compared).Number == 2, $"The two values are compared, and the one that is given stands, not {border.GetValue(compared).Number}");
                Assert(!isHeard || told is DoesWhenCompared { Number: 2 }, $"The last change that is told is the one to the value there is, not {told}");
                Assert(Equals(border.GetValue(beside), value), $"{beside.Name} is {border.GetValue(beside)}, not {value}");
                border.SetValue(compared, new DoesWhenCompared(3));
                Assert(border.GetValue(compared).Number == 3 && Equals(border.GetValue(beside), value), $"{beside.Name} stays {value} beside {border.GetValue(compared).Number}");
            }
        }
    }

    /// <summary>Brings what it has back when it is finalized.</summary>
    private sealed class BringsBack(object what)
    {
        public static readonly List<object> Back = new();
        ~BringsBack() { lock (Back) Back.Add(what); }
    }

    /// <summary>The weak handle of a template stands for it as long as it is there, also when a finalizer brought it back after FerroUI let go of it: the next
    /// elements get other ones.</summary>
    private static void TestWhatAFinalizerBringsBack()
    {
        int count = Shown().Length;
        var holder = new ContentControl();
        Leave(holder);
        for (int i = 0; i < 3; i++)
        {
            GC.Collect();
            GC.WaitForPendingFinalizers();
            Dispatcher.UIThread.RunJobs();
        }
        Assert(BringsBack.Back.Count == 200, $"The templates are back: {BringsBack.Back.Count}");
        var shown = Shown();
        // A cast to what the array says it has is taken out when this is compiled, so the objects are asked.
        var others = shown.Select(static one => one?.GetType()).Where(static type => !typeof(Visual).IsAssignableFrom(type)).Distinct().ToArray();
        Assert(shown.Length == count && others.Length == 0, $"Each element has an object of its own: {shown.Length} of {count}, and {string.Join(", ", others.Select(static type => type?.Name ?? "none"))}");
        BringsBack.Back.Clear();

        [System.Runtime.CompilerServices.MethodImpl(System.Runtime.CompilerServices.MethodImplOptions.NoInlining)]
        static void Leave(ContentControl holder)
        {
            for (int i = 0; i < 200; i++)
            {
                var template = new FuncDataTemplate<string>(static (_, _) => null);
                holder.ContentTemplate = template;
                _ = new BringsBack(template);
            }
            holder.ContentTemplate = null;
        }

        static Visual[] Shown()
        {
            var panel = new StackPanel();
            for (int i = 0; i < 100; i++) panel.Children.Add(new Button { Content = "one" });
            var window = new Window { Width = 200, Height = 400, Content = panel };
            window.Show();
            var inside = window.GetVisualDescendants().ToArray();
            window.Close();
            return inside;
        }
    }

    /// <summary>A window that is shown and what is open in it stay as they are when no code holds them and the collector runs.</summary>
    private static void TestShownStaysWithoutHolders()
    {
        foreach (var (name, open) in new (string, Func<Panel, (Control Owner, Func<bool> IsOpen)>)[]
        {
            ("date picker", static panel => Opened(panel, new DatePicker())), ("time picker", static panel => Opened(panel, new TimePicker())),
            ("combo box", static panel => { var box = new ComboBox { ItemsSource = new[] { "one", "two" } }; panel.Children.Add(box); box.IsDropDownOpen = true; return (box, () => box.IsDropDownOpen); }),
        })
        {
            var others = Enumerable.Range(0, 4).Select(static _ => new Window { Width = 100, Height = 100, Content = new Button { Content = "other" } }).ToArray();
            foreach (var other in others) other.Show();
            ((Button)others[0].Content!).Focus();
            var (window, inside, isOpen) = Show(open);
            bool hasFocus = inside.Any(static one => one is IInputElement { IsFocused: true });
            Console.WriteLine($"      {name}: focus inside {hasFocus}, attached {inside.Count(static one => one.IsAttachedToVisualTree())} of {inside.Length}");
            for (int round = 0; round < 4; round++)
            {
                GC.Collect();
                GC.WaitForPendingFinalizers();
                // Another window goes, which was not the active one.
                others[round].Close();
                Dispatcher.UIThread.RunJobs();
                Assert(window.TryGetTarget(out _), $"{name}: the window is there after {round + 1} collections");
                Assert(isOpen(), $"{name}: it is open after {round + 1} collections");
                Assert(window.TryGetTarget(out _), $"{name}: the window is there after {round + 1} collections");
                Assert(inside.Any(static one => one is IInputElement { IsFocused: true }) == hasFocus, $"{name}: the focus is where it was, inside {hasFocus}, after {round + 1} collections");
                if (hasFocus)
                {
                    var before = inside.OfType<InputElement>().First(static one => one.IsFocused);
                    before.RaiseEvent(new KeyEventArgs { RoutedEvent = InputElement.KeyDownEvent, Key = Key.Tab });
                    Assert(inside.Any(one => one is IInputElement { IsFocused: true } && one != before), $"{name}: the tab key moves the focus inside, after {round + 1} collections, from {before.GetType().Name} {before.Name}");
                }
            }
            if (window.TryGetTarget(out var shown)) shown.Close();
        }

        static (Control, Func<bool>) Opened(Panel panel, Control picker)
        {
            panel.Children.Add(picker);
            ((Window)panel.Parent!).UpdateLayout();
            picker.GetVisualDescendants().OfType<Button>().First().RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
            var popup = new WeakReference<Popup>(picker.GetVisualDescendants().OfType<Popup>().First());
            return (picker, () => popup.TryGetTarget(out var one) && one.IsOpen);
        }

        [System.Runtime.CompilerServices.MethodImpl(System.Runtime.CompilerServices.MethodImplOptions.NoInlining)]
        static (WeakReference<Window>, Visual[], Func<bool>) Show(Func<Panel, (Control Owner, Func<bool> IsOpen)> open)
        {
            var panel = new StackPanel();
            var window = new Window { Width = 400, Height = 400, Content = panel };
            window.Show();
            var (owner, isOpen) = open(panel);
            Dispatcher.UIThread.RunJobs();
            var popup = owner.GetVisualDescendants().OfType<Popup>().First();
            Assert(popup.IsOpen && popup.Child != null, "The popup is open");
            var inside = popup.Child!.GetSelfAndVisualDescendants().ToArray();
            return (new(window), inside, isOpen);
        }
    }

    /// <summary>A write may leave a value the one it is and still say who gives it: the property of FerroUI beside follows, whether a style of .NET
    /// gives the other value or a theme of FerroUI. .NET reads that of the theme where it gives none itself.</summary>
    private static void TestWhoGivesAValue()
    {
        foreach (bool isStyled in new[] { false, true })
        {
            var buttons = Enumerable.Range(0, 5).Select(static _ => new Button { Content = "a" }).ToArray();
            var (plain, late, back, bound, red) = (buttons[0], buttons[1], buttons[2], buttons[3], buttons[4]);
            red.Background = Brushes.Green;
            var panel = new StackPanel();
            foreach (var button in buttons) panel.Children.Add(button);
            var window = new Window { Content = panel };
            if (isStyled) window.Styles.Add(new Style(static x => x.OfType<Button>()) { Setters = { new Setter(TemplatedControl.BackgroundProperty, Brushes.Red), new Setter(Layoutable.MinHeightProperty, 40.0) } });
            window.Show();
            double height = MinHeight(plain);
            Assert(HasBrush(plain) && HasBrush(red) && height == (isStyled ? 40 : 0), $"The theme gives values, {height}");
            Assert(plain.Background is ISolidColorBrush && plain.IsSet(TemplatedControl.BackgroundProperty), $"They are read, got {plain.Background}");
            Assert(!isStyled || ReferenceEquals(plain.Background, Brushes.Red), "A style of .NET comes before the theme");
            late.Background = back.Background = null;
            late.MinHeight = back.MinHeight = 0;
            var binding = bound.Bind(TemplatedControl.BackgroundProperty, new Constant(null));
            foreach (var button in new[] { late, back, bound }) Assert(!HasBrush(button), "None is a value too");
            Assert(MinHeight(late) == 0 && MinHeight(back) == 0, $"A number like the default is a value too, got {MinHeight(late)}");
            back.ClearValue(TemplatedControl.BackgroundProperty);
            back.ClearValue(Layoutable.MinHeightProperty);
            red.ClearValue(TemplatedControl.BackgroundProperty);
            binding.Dispose();
            foreach (var button in new[] { back, bound, red }) Assert(HasBrush(button) && button.Background is ISolidColorBrush, "What is taken away leaves the value of the theme");
            Assert(late.Background is null && late.IsSet(TemplatedControl.BackgroundProperty), "None is read as none");
            Assert(MinHeight(back) == height && !HasBrush(late), $"The height of the theme again, got {MinHeight(back)} for {height}");
            // A current value has no giver, and is one all the same.
            plain.SetCurrentValue(Layoutable.MinHeightProperty, 7.0);
            Assert(MinHeight(plain) == 7, $"A current value, got {MinHeight(plain)}");
            window.Close();
        }

        // The expression of a setter, which FerroUI follows itself, is there while the setter gives the value.
        var styled = new Border { Classes = { "on" } };
        var around = new Window { Content = styled, Resources = { ["key"] = 5.0 } };
        around.Styles.Add(new Style(static x => x.OfType<Border>().Class("on")) { Setters = { new Setter(Layoutable.MinHeightProperty, new DynamicResourceExtension("key")), new Setter(Layoutable.MinWidthProperty, new TemplateBinding(Layoutable.MinWidthProperty)) } });
        around.Show();
        foreach (var property in new[] { Layoutable.MinHeightProperty, Layoutable.MinWidthProperty })
        {
            Assert(BindingOperations.GetBindingExpressionBase(styled, property) is not null, $"The expression of {property} in a setter");
            Assert(BindingOperations.GetBindingExpressionBase(around, property) is null, $"No expression where nothing gives {property}");
        }
        Assert(styled.MinHeight == 5, $"The resource, got {styled.MinHeight}");
        styled.Classes.Clear();
        Assert(BindingOperations.GetBindingExpressionBase(styled, Layoutable.MinHeightProperty) is null, "No expression without the style");
        around.Close();

        // A brush that takes the place of another: its color waits until FerroUI looks, and goes with a value that is taken away before.
        var shown = new Border { Background = Brushes.Red };
        var frame = new Window { Width = 40, Height = 40, Content = shown };
        frame.Styles.Add(new Style(static x => x.OfType<Border>()) { Setters = { new Setter(Border.BackgroundProperty, Brushes.Blue) } });
        frame.Show();
        Assert(Drawn() == Colors.Red, $"The first brush, got {Drawn()}");
        foreach (var brush in new[] { Brushes.Lime, Brushes.Yellow }) shown.Background = brush;
        Assert(Drawn() == Colors.Yellow && shown.Background == Brushes.Yellow, $"The last brush, got {Drawn()}");
        shown.Background = Brushes.Lime;
        shown.Background = new SolidColorBrush(Colors.Red);
        Assert(Drawn() == Colors.Red, $"A brush that may change, got {Drawn()}");
        shown.Background = Brushes.Lime;
        shown.ClearValue(Border.BackgroundProperty);
        Assert(Drawn() == Colors.Blue, $"The brush of the style, got {Drawn()}");
        frame.Close();

        // A text waits in the same way, with those of others, until FerroUI looks.
        var texts = Enumerable.Range(0, 40).Select(static at => new TextBlock { Text = $"first {at}" }).ToArray();
        var lines = new StackPanel();
        foreach (var text in texts) lines.Children.Add(text);
        var page = new Window { Width = 400, Height = 2000, Content = lines };
        page.Show();
        // The panel gives all of them its width: what a text takes is what it asks for.
        double narrow = texts[3].DesiredSize.Width;
        for (int turn = 0; turn < 3; turn++)
        {
            for (int at = 0; at < texts.Length; at++) texts[at].Text = $"{turn}: {new string('w', at)} \u00e9\U0001f33f";
            texts[5].Text = "";
            // More than wait at once.
            texts[6].Text = new string('x', 70_000);
            texts[6].Text = "after a long one";
            texts[7].ClearValue(TextBlock.TextProperty);
            texts[8].Text = null;
            page.UpdateLayout();
            for (int at = 9; at < texts.Length; at++) Assert(TextOf(texts[at]) == texts[at].Text && texts[at].Text!.StartsWith($"{turn}: "), $"The last text, got {TextOf(texts[at])}");
            Assert(TextOf(texts[5]) == "" && TextOf(texts[6]) == "after a long one" && TextOf(texts[7]) == "" && TextOf(texts[8]) == "", $"No text, got {TextOf(texts[6])}");
        }
        Assert(texts[30].DesiredSize.Width > narrow && narrow > texts[8].DesiredSize.Width && texts[3].DesiredSize.Width > 0, $"The layout is that of the last text, got {texts[30].DesiredSize.Width} and {texts[8].DesiredSize.Width} after {narrow}");
        // One with inlines loses them at once.
        texts[9].Text = "before";
        texts[9].Inlines!.Add(new Run("more"));
        texts[9].Text = "alone";
        Assert(texts[9].Inlines!.Count == 0 && TextOf(texts[9]) == "alone", $"A new text instead of the inlines, got {texts[9].Inlines!.Count}");
        page.Close();

        Color Drawn()
        {
            Dispatcher.UIThread.RunJobs();
            return PixelAt(frame, 20, 20);
        }

        static unsafe bool HasBrush(Button button)
        {
            ulong brush = 0;
            var read = (delegate* unmanaged<ulong, long, ulong*, int>)NativeLibrary.GetExport(Ferro, "ferro_get_handle");
            // A brush that is no object has no handle, and none has the handle 0.
            return read(button.FerroHandle, FerroIds.Properties.Background, &brush) != 0 || brush != 0;
        }

        static unsafe string TextOf(TextBlock block)
        {
            byte* buffer = stackalloc byte[512];
            long length = 0;
            var read = (delegate* unmanaged<ulong, long, byte*, long, long*, int>)NativeLibrary.GetExport(Ferro, "ferro_get_str");
            Assert(read(block.FerroHandle, FerroIds.Properties.Text, buffer, 512, &length) == 0, "The text of FerroUI");
            return System.Text.Encoding.UTF8.GetString(buffer, (int)Math.Min(length, 511));
        }

        static unsafe double MinHeight(Button button)
        {
            double height = 0;
            var read = (delegate* unmanaged<ulong, long, double*, int>)NativeLibrary.GetExport(Ferro, "ferro_get_f64");
            Assert(read(button.FerroHandle, FerroIds.Properties.MinHeight, &height) == 0, "The height is a number");
            return height;
        }
    }

    /// <summary>The library itself: only macOS finds the functions of a library through the program that loaded it.</summary>
    private static nint Ferro => NativeLibrary.Load(FerroNative.LoadedLibraryPath!);

    private static readonly StyledProperty<object?> s_note = AvaloniaProperty.Register<Border, object?>("Note");
    private static readonly StyledProperty<double> s_number = AvaloniaProperty.Register<Border, double>("Number");

    /// <summary>A handler sees every value as it is when its change happens, also one that writes again: the change of a write comes with the answer of
    /// it, where FerroUI does nothing after it (<c>tell</c> in <c>store.rs</c>), and by a call where it does.</summary>
    private static void TestHandlersOfWrites()
    {
        var border = new Border();
        var window = new Window { Width = 40, Height = 40, Content = border };
        window.Show();
        var heard = new List<string>();
        bool refuses = false;
        border.PropertyChanged += (_, e) =>
        {
            if (e.Property.Name is not ("Background" or "Note" or "Number" or "Width")) return;
            heard.Add($"{e.Property.Name} {Text(e.OldValue)}>{Text(e.NewValue)} {e.Priority}: {Text(border.Background)} {HasBrush()} {Text(border.GetValue(s_note))} {border.GetValue(s_number)} {border.Width}");
            // One that writes the same property again, and one that writes another.
            if (e.Property == Border.BackgroundProperty && e.NewValue == Brushes.Red) border.SetValue(s_note, "red");
            if (e.Property == s_note && e.NewValue is "red") border.Background = Brushes.Green;
            if (e.Property == s_number && e.NewValue is 2d) border.Width = 5;
            if (refuses) throw new InvalidOperationException("refused by a handler");
        };
        border.Background = Brushes.Red;
        Heard("Background none>Red LocalValue: Red True none 0 NaN", "Note none>red LocalValue: Red True red 0 NaN", "Background Red>Green LocalValue: Green True red 0 NaN");
        border.SetValue(s_number, 2);
        Heard("Number 0>2 LocalValue: Green True red 2 NaN", "Width NaN>5 LocalValue: Green True red 2 5");
        border.Background = Brushes.Green;
        border.SetValue(s_note, "red");
        border.SetValue(s_number, 2);
        Heard();
        border.ClearValue(Border.BackgroundProperty);
        border.ClearValue(s_note);
        border.ClearValue(s_number);
        Heard("Background Green>none Unset: none False red 2 5", "Note red>none Unset: none False none 2 5", "Number 2>0 Unset: none False none 0 5");

        // What a source gives, and what stays when it ends.
        border.SetValue(s_note, "own");
        heard.Clear();
        var source = new Giver();
        using (border.Bind(Border.BackgroundProperty, source, BindingPriority.Style))
        using (border.Bind(s_note, source, BindingPriority.Animation))
        {
            source.Give(Brushes.Blue);
            Heard("Background none>Blue Style: Blue True own 0 5", "Note own>Blue Animation: Blue True Blue 0 5");
            source.Give(null);
            Heard("Background Blue>none Style: none False Blue 0 5", "Note Blue>none Animation: none False none 0 5");
            source.Give(Brushes.Blue);
            heard.Clear();
        }
        Heard("Note Blue>own LocalValue: Blue True own 0 5", "Background Blue>none Unset: none False own 0 5");

        // What a handler throws comes to the one that wrote; the value is there, and the next write is as any other.
        foreach (var write in (Action[])[() => border.Background = Brushes.Lime, () => border.SetValue(s_note, "thrown"), () => border.SetValue(s_number, 3)])
        {
            refuses = true;
            string thrown = "";
            try { write(); }
            catch (InvalidOperationException e) { thrown = e.Message; }
            refuses = false;
            Assert(thrown == "refused by a handler", $"What a handler throws, got '{thrown}'");
        }
        Assert((border.Background, border.GetValue(s_note), border.GetValue(s_number)) == (Brushes.Lime, "thrown", 3d) && HasBrush(), "The value is there, whatever a handler threw");
        heard.Clear();
        border.Background = null;
        Heard("Background Lime>none LocalValue: none False thrown 3 5");
        window.Close();

        void Heard(params string[] wanted)
        {
            Assert(heard.SequenceEqual(wanted), $"The handler heard\n  {string.Join("\n  ", heard)}\nand not\n  {string.Join("\n  ", wanted)}");
            heard.Clear();
        }

        unsafe bool HasBrush()
        {
            ulong brush = 0;
            var read = (delegate* unmanaged<ulong, long, ulong*, int>)NativeLibrary.GetExport(Ferro, "ferro_get_handle");
            return read(border.FerroHandle, FerroIds.Properties.Background, &brush) != 0 || brush != 0;
        }

        static string Text(object? value) => value is ISolidColorBrush brush ? brush.Color == Colors.Red ? "Red" : brush.Color == Colors.Green ? "Green" : brush.Color == Colors.Blue ? "Blue" : "Lime" : value?.ToString() ?? "none";
    }

    private sealed class HearingButton : Button
    {
        public readonly List<string> Heard = [];
        protected override Type StyleKeyOverride => typeof(Button);
        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property.IsDirect) Heard.Add($"{change.Property.Name} {change.OldValue}>{change.NewValue}");
        }
    }

    /// <summary>FerroUI tells the change of a direct property it has only to who hears it: whoever begins to listen hears the next one, with both values.</summary>
    private static void TestHeardDirectProperties()
    {
        var (first, second) = (new Button { Width = 50, Height = 50 }, new Button { Width = 50, Height = 50 });
        var hearing = new HearingButton { Width = 50, Height = 50 };
        var text = new SelectableTextBlock { Text = "some text", Width = 50, Height = 50 };
        var scroll = new ScrollViewer { Width = 50, Height = 50, Content = new Border { Width = 10, Height = 10 } };
        var window = new Window { Width = 300, Height = 300, Content = new StackPanel { HorizontalAlignment = HorizontalAlignment.Left, Children = { first, second, hearing, text, scroll } } };
        window.Show();
        var heard = new List<string>();
        void Over(int at) => window.MouseMove(new Point(25, 25 + 50 * at));
        void Heard(string wanted)
        {
            Assert(string.Join(", ", heard) == wanted, $"Heard '{string.Join(", ", heard)}' and not '{wanted}'");
            heard.Clear();
        }

        // Nobody hears these; what an override hears it hears from the first change on.
        for (int i = 0; i < 2; i++) { Over(0); Over(1); Over(2); }
        Assert(string.Join(", ", hearing.Heard.Where(static one => one.StartsWith("IsPointerOver"))) == "IsPointerOver False>True, IsPointerOver True>False, IsPointerOver False>True", $"The override heard {string.Join(", ", hearing.Heard)}");
        Assert(hearing.IsPointerOver && !first.IsPointerOver, "The values are there, whether or not they are told");

        // One property of one object, then all of one, then one of all.
        using (first.GetObservable(InputElement.IsPointerOverProperty).Subscribe(new Each<bool>(value => heard.Add($"{value}"))))
        {
            Over(0);
            Over(1);
        }
        Heard("False, True, False");
        void Tell(object? sender, AvaloniaPropertyChangedEventArgs e) => heard.Add($"{e.Property.Name} {e.OldValue}>{e.NewValue} {e.Priority} {second.IsPressed}");
        second.PropertyChanged += Tell;
        window.MouseDown(new Point(25, 75), MouseButton.Left);
        window.MouseUp(new Point(25, 75), MouseButton.Left);
        Assert(heard.Contains("IsPressed False>True LocalValue True") && heard.Contains("IsPressed True>False LocalValue False") && heard.Count(static one => one.StartsWith("IsPressed")) == 2, $"The handler heard {string.Join(", ", heard)}");
        second.PropertyChanged -= Tell;
        heard.Clear();
        using (InputElement.IsPointerOverProperty.Changed.Subscribe(new Each<AvaloniaPropertyChangedEventArgs<bool>>(e => { if (e.Sender is Button) heard.Add($"{((Button)e.Sender == first ? "first" : "second")} {e.OldValue.Value}>{e.NewValue.Value}"); })))
        {
            Over(0);
            Over(1);
        }
        Heard("second True>False, first False>True, first True>False, second False>True");

        // A text, which the control tells as an empty one and which is read from it, a size and a member of an enumeration; one that is added to another
        // class is told as the first one.
        text.PropertyChanged += (_, e) => { if (e.Property == SelectableTextBlock.SelectedTextProperty) heard.Add($"'{e.OldValue}'>'{e.NewValue}' {text.SelectedText}"); };
        text.SelectionEnd = 4;
        text.SelectionStart = 1;
        Assert(heard.Count > 0 && heard[^1] == "''>'' ome", $"The text heard {string.Join(", ", heard)}");
        heard.Clear();
        using (ScrollContentPresenter.ExtentProperty.Changed.Subscribe(new Each<AvaloniaPropertyChangedEventArgs<Size>>(e => { if (e.Sender == scroll) heard.Add($"{e.OldValue.Value}>{e.NewValue.Value}"); })))
        {
            ((Border)scroll.Content!).Height = 200;
            window.UpdateLayout();
        }
        Assert(heard.Count > 0 && heard[^1].EndsWith(", 200"), $"The extent heard {string.Join("; ", heard)}");
        heard.Clear();
        window.PropertyChanged += (_, e) => { if (e.Property == Window.WindowStateProperty) heard.Add($"{e.OldValue}>{e.NewValue}"); };
        window.WindowState = WindowState.Maximized;
        Heard("Normal>Maximized");
        window.Close();
    }

    private sealed class Hovered : Border { }

    /// <summary>Who listens to a property or to an object finds done what FerroUI does by the change, whoever makes it, also the first one on objects of a class.</summary>
    private static void TestHeardAfterFerro()
    {
        var tip = new ToolTip { Content = "tip" };
        var owner = new Hovered { Width = 50, Height = 50, Background = Brushes.Red };
        ToolTip.SetTip(owner, tip);
        ToolTip.SetShowDelay(owner, 0);
        var button = new Button { Content = "A" };
        var window = new Window { Width = 300, Height = 300, Content = new StackPanel { HorizontalAlignment = HorizontalAlignment.Left, Children = { owner, button } } };
        window.Show();
        var heard = new List<string>();
        void Heard(string wanted)
        {
            Assert(string.Join(", ", heard) == wanted, $"Heard '{string.Join(", ", heard)}' and not '{wanted}'");
            heard.Clear();
        }
        void Note(string who, bool isOpen) => heard.Add($"{who} {isOpen} {tip.Classes.Contains(":open")}");
        owner.PropertyChanged += (_, e) => { if (e.Property == ToolTip.IsOpenProperty) Note("object", (bool)e.NewValue!); };
        using (ToolTip.IsOpenProperty.Changed.Subscribe(new Each<AvaloniaPropertyChangedEventArgs<bool>>(e => Note("property", e.NewValue.Value))))
        {
            window.MouseMove(new Point(25, 25));
            Heard("property True True, object True True");
            window.MouseMove(new Point(200, 200));
            Heard("property False False, object False False");
            ToolTip.SetIsOpen(owner, true);
            Heard("property True True, object True True");
            ToolTip.SetIsOpen(owner, false);
            Heard("property False False, object False False");
        }
        ToolTip.SetIsOpen(owner, true);
        Heard("object True True");
        // And on a part of a control, which FerroUI made.
        var part = button.GetVisualDescendants().OfType<global::Avalonia.Controls.Presenters.ContentPresenter>().Single();
        ToolTip.SetTip(part, tip = new ToolTip { Content = "of a part" });
        part.PropertyChanged += (_, e) => { if (e.Property == ToolTip.IsOpenProperty) Note("part", (bool)e.NewValue!); };
        ToolTip.SetIsOpen(part, true);
        Heard("part True True");
        window.Close();
        heard.Clear();

        // A direct property with another owner has the listeners of the first one, whichever of the two a program listens to.
        var (first, second) = (new Counted(), new CountedToo());
        foreach (var property in new AvaloniaProperty<int>[] { Counted.CountProperty, CountedToo.CountProperty })
            using (property.Changed.Subscribe(new Each<AvaloniaPropertyChangedEventArgs<int>>(e => heard.Add($"{e.Sender.GetType().Name} {e.NewValue.Value}"))))
            {
                first.Count++;
                second.Count++;
            }
        Heard("Counted 1, CountedToo 1, Counted 2, CountedToo 2");
    }

    /// <summary>Has a direct property of another class.</summary>
    private sealed class CountedToo : AvaloniaObject
    {
        public static readonly DirectProperty<CountedToo, int> CountProperty = Counted.CountProperty.AddOwner<CountedToo>(static o => o.Count, static (o, v) => o.Count = v);
        public int Count { get; set => SetAndRaise(CountProperty, ref field, value); }
    }

    private sealed class Each<T>(Action<T> next) : IObserver<T>
    {
        public void OnCompleted() { }
        public void OnError(Exception error) { }
        public void OnNext(T value) => next(value);
    }

    /// <summary>Gives all who listen a value.</summary>
    private sealed class Giver : IObservable<object?>
    {
        private readonly List<IObserver<object?>> _observers = [];
        public IDisposable Subscribe(IObserver<object?> observer) { _observers.Add(observer); return new Constant(null); }
        public void Give(object? value) { foreach (var observer in _observers.ToArray()) observer.OnNext(value); }
    }

    /// <summary>Has a value for whoever listens, and says how many do.</summary>
    private sealed class Held<T>(T value) : IObservable<T>
    {
        private readonly List<IObserver<T>> _observers = [];
        public int Count => _observers.Count;
        public T Value { get; set { field = value; foreach (var observer in _observers.ToArray()) observer.OnNext(value); } } = value;

        public IDisposable Subscribe(IObserver<T> observer)
        {
            _observers.Add(observer);
            observer.OnNext(Value);
            return new Left(() => _observers.Remove(observer));
        }

        private sealed class Left(Action then) : IDisposable { public void Dispose() => then(); }
    }

    /// <summary>A source at a priority is followed while no value of the same or a stronger one hides its own, and again when that goes, whatever gives it.</summary>
    private static void TestHiddenSourcesRest()
    {
        Rest(new Border(), Layoutable.WidthProperty, 10, 11, 20);
        Rest(new Border(), Layoutable.HorizontalAlignmentProperty, HorizontalAlignment.Left, HorizontalAlignment.Right, HorizontalAlignment.Center);
        Rest(new Border(), Border.BackgroundProperty, Brushes.Red, new SolidColorBrush(Colors.Green), Brushes.Blue);
        Rest(new Border(), Control.TagProperty, "one", new object(), 3);
        Rest(new TextBlock(), TextBlock.TextProperty, "one", "two", "three");
        Rest(new Border(), Decorator.ChildProperty, new Border(), new TextBlock(), new Canvas());

        // Its first value, which comes before there is a subscription, may already bring one that hides it.
        var (held, hidden) = (new Held<double>(10), new Border());
        IDisposable? stronger = null;
        hidden.PropertyChanged += (_, e) => { if (e.Property == Layoutable.WidthProperty && e.NewValue is 10d) stronger ??= hidden.SetValue(Layoutable.WidthProperty, 20, BindingPriority.StyleTrigger); };
        using (hidden.Bind(Layoutable.WidthProperty, held, BindingPriority.Style))
        {
            Assert(hidden.Width == 20 && held.Count == 0, $"Nobody follows what its own value hid: {hidden.Width}, {held.Count}");
            stronger!.Dispose();
            Assert(hidden.Width == 10 && held.Count == 1, $"It is followed once: {hidden.Width}, {held.Count}");
        }
        Assert(held.Count == 0, $"And not after its end: {held.Count}");

        // The same for a binding, which listens to its source.
        var (model, border) = (new BoundModel { Width = 10 }, new Border());
        using (border.Bind(Layoutable.WidthProperty, new Binding(nameof(BoundModel.Width)) { Source = model, Priority = BindingPriority.Style }))
        {
            Assert(border.Width == 10 && model.IsHeard, $"The binding gives its value: {border.Width}, {model.IsHeard}");
            using (border.SetValue(Layoutable.WidthProperty, 20, BindingPriority.StyleTrigger))
            {
                Assert(border.Width == 20 && !model.IsHeard, $"A stronger value hides it: {border.Width}, {model.IsHeard}");
                model.Width = 30;
            }
            Assert(border.Width == 30 && model.IsHeard, $"It gives the value there is by now: {border.Width}, {model.IsHeard}");
            model.Width = 40;
            Assert(border.Width == 40, $"And the next one: {border.Width}");
        }
        Assert(double.IsNaN(border.Width) && !model.IsHeard, $"The binding ended: {border.Width}, {model.IsHeard}");

        // The data may be another object by the time the value comes back, and the first one again after that: the binding hears the one it reads, and only that.
        var (before, after) = (new BoundModel { Width = 1 }, new BoundModel { Width = 2 });
        border = new Border { DataContext = before };
        using (border.Bind(Layoutable.WidthProperty, new Binding(nameof(BoundModel.Width)) { Priority = BindingPriority.Style }))
            foreach (var (data, other) in new[] { (before, after), (after, before), (after, before), (before, after) })
            {
                using (border.SetValue(Layoutable.WidthProperty, 20, BindingPriority.StyleTrigger)) border.DataContext = data;
                Assert(border.Width == data.Width && data.IsHeard && !other.IsHeard, $"The data there is by now: {border.Width}, {data.IsHeard}, {other.IsHeard}");
                (data.Width, other.Width) = (data.Width + 10, other.Width + 100);
                Assert(border.Width == data.Width, $"It hears that one: {border.Width}, not {other.Width}");
            }
        Assert(!before.IsHeard && !after.IsHeard, "And neither after its end");

        // Of several that follow one model each comes and goes by itself, and the model is heard as long as one does.
        var some = Enumerable.Range(0, 4).Select(_ => new Border()).ToArray();
        foreach (var one in some) one.Bind(Layoutable.WidthProperty, new Binding(nameof(BoundModel.Width)) { Source = model, Priority = BindingPriority.Style });
        for (int hid = 0; hid < 1 << some.Length; hid++)
        {
            var over = some.Where((_, i) => (hid >> i & 1) != 0).Select(one => one.SetValue(Layoutable.WidthProperty, 20, BindingPriority.StyleTrigger)!).ToArray();
            model.Width = 50 + hid;
            Assert(some.Select((one, i) => one.Width == ((hid >> i & 1) != 0 ? 20 : 50 + hid)).All(static isRight => isRight) && model.IsHeard == (over.Length < some.Length),
                $"{hid} hidden: {string.Join(", ", some.Select(static one => one.Width))}, {model.IsHeard}");
            foreach (var value in over) value.Dispose();
            Assert(some.All(one => one.Width == 50 + hid) && model.IsHeard, $"{hid} came again: {string.Join(", ", some.Select(static one => one.Width))}, {model.IsHeard}");
        }

        static void Rest<T>(Control control, StyledProperty<T> property, T one, T another, T other)
        {
            var (first, second, start) = (new Held<T>(one), new Held<T>(other), control.GetValue(property));
            var changes = new List<object?>();
            control.PropertyChanged += (_, e) => { if (e.Property == property) changes.Add(e.NewValue); };
            var following = control.Bind(property, first, BindingPriority.Style);
            Is("the first", one, 1, 0);
            var hiding = control.Bind(property, second, BindingPriority.Style);
            Is("another one of the same priority", other, 0, 1);
            first.Value = another;
            Is("nobody follows the first", other, 0, 1);
            hiding.Dispose();
            Is("the second ended", another, 1, 0);
            hiding = control.SetValue(property, other, BindingPriority.StyleTrigger)!;
            Is("a stronger value", other, 0, 0);
            hiding.Dispose();
            Is("the stronger value went", another, 1, 0);
            following.Dispose();
            Is("the first ended", start, 0, 0);
            Assert(changes.SequenceEqual([one, other, another, other, another, start]), $"{property}: each change is told once: {string.Join(", ", changes)}");

            // One that comes below a local value waits until that goes. One below an animation has the value the property has without it.
            control.SetValue(property, one);
            following = control.Bind(property, second, BindingPriority.Style);
            Is("below a local value", one, 0, 0);
            control.ClearValue(property);
            Is("the local value went", other, 0, 1);
            var animation = control.SetValue(property, one, BindingPriority.Animation)!;
            Is("an animation", one, 0, 1);
            second.Value = another;
            Assert(Equals(control.GetBaseValue(property), new Optional<T>(another)), $"{property}: below the animation is {control.GetBaseValue(property)}");
            animation.Dispose();
            Is("the animation ended", another, 0, 1);
            following.Dispose();
            Is("all ended", start, 0, 0);

            void Is(string when, T value, int ofFirst, int ofSecond)
                => Assert(Equals(control.GetValue(property), value) && (first.Count, second.Count) == (ofFirst, ofSecond), $"{property}, {when}: {control.GetValue(property)} and not {value}, {first.Count} and {second.Count} follow");
        }
    }

    /// <summary>A value at a priority is there until it is taken back, once and in any order, and the object of one nobody has any more is let go: also of a source that
    /// ends while it is asked for its value.</summary>
    private static void TestValuesAtAPriorityComeAndGo()
    {
        var border = new Border();
        var changes = new List<object?>();
        border.PropertyChanged += (_, e) => { if (e.Property == Control.TagProperty) changes.Add(e.NewValue); };
        var values = new[] { "a", "b", "c" }.Select(one => border.SetValue(Control.TagProperty, one, BindingPriority.Style)!).ToArray();
        foreach (int place in (int[])[1, 1, 2, 1, 0, 2]) values[place].Dispose();
        Assert(border.Tag is null && !border.IsSet(Control.TagProperty) && changes.SequenceEqual(["a", "b", "c", "a", null]), $"Each goes once: {string.Join(", ", changes)}");

        // Below a local value, which goes on being written, and below an animation.
        border.Tag = "local";
        var below = border.SetValue(Control.TagProperty, "below", BindingPriority.Style)!;
        border.Tag = "another";
        Assert(border.Tag is "another" && Equals(border.GetBaseValue(Control.TagProperty), new Optional<object?>("another")), $"A weaker one waits: {border.Tag}");
        border.ClearValue(Control.TagProperty);
        using (border.SetValue(Control.TagProperty, "animated", BindingPriority.Animation)) Assert(border.Tag is "animated" && Equals(border.GetBaseValue(Control.TagProperty), new Optional<object?>("below")), $"And is the base value: {border.Tag}");
        Assert(border.Tag is "below", $"It is there when the others went: {border.Tag}");
        below.Dispose();
        Assert(border.Tag is null, $"And goes: {border.Tag}");

        // One that comes while another one is told, and takes that back.
        IDisposable? stronger = null;
        border.PropertyChanged += (_, e) => { if (e.NewValue is "first") stronger = border.SetValue(Control.TagProperty, "second", BindingPriority.StyleTrigger); };
        var first = border.SetValue(Control.TagProperty, "first", BindingPriority.Style)!;
        Assert(border.Tag is "second", $"The stronger one: {border.Tag}");
        first.Dispose();
        stronger!.Dispose();
        Assert(border.Tag is null, $"Both went: {border.Tag}");

        var (holder, over, given) = (new Border(), new Over(), new List<WeakReference>());
        Give(holder, over, given);
        Assert(holder.Tag is null && over.Count == 2 && given.Count == 3, $"It ended when it was asked again: {holder.Tag}, {over.Count}");
        for (int i = 0; i < 5 && given.Exists(static one => one.IsAlive); i++) { GC.Collect(); GC.WaitForPendingFinalizers(); Dispatcher.UIThread.RunJobs(); }
        Assert(!given.Exists(static one => one.IsAlive), "Nobody has its objects, nor the one that was taken back");

        [MethodImpl(MethodImplOptions.NoInlining)]
        static void Give(Border holder, Over over, List<WeakReference> given)
        {
            over.Gives = () => { var one = new object(); given.Add(new(one)); return one; };
            holder.Bind(Control.TagProperty, over, BindingPriority.Style);
            Assert(holder.Tag == given[0].Target, "The first object of a source");
            var one = new object();
            given.Add(new(one));
            holder.SetValue(Control.TagProperty, one, BindingPriority.StyleTrigger)!.Dispose();
        }
    }

    /// <summary>Gives each who comes an object, and is over for the second one.</summary>
    private sealed class Over : IObservable<object?>, IDisposable
    {
        public Func<object>? Gives;
        public int Count;

        public IDisposable Subscribe(IObserver<object?> observer)
        {
            observer.OnNext(Gives!());
            if (++Count == 2) observer.OnCompleted();
            return this;
        }

        public void Dispose() { }
    }

    private sealed class Bell
    {
        public static readonly WeakEvent<Bell, EventArgs> Event = WeakEvent.Register<Bell>(static (bell, handler) => bell.Rung += handler, static (bell, handler) => bell.Rung -= handler);
        private event EventHandler? Rung;
        public bool IsHeard => Rung != null;
        public void Ring() => Rung?.Invoke(this, EventArgs.Empty);
    }

    private sealed class Listener(Action<Listener> hears) : IWeakEventSubscriber<EventArgs>
    {
        public void OnEvent(object? sender, WeakEvent ev, EventArgs e) => hears(this);
    }

    /// <summary>A weak event tells each who hears it as often as it came. One that leaves while the event is raised is told still, and one that comes then is not. Who comes
    /// takes the place of one that left, so coming and going makes nothing.</summary>
    private static void TestWhoHearsAWeakEvent()
    {
        var (bell, heard, random) = (new Bell(), new List<Listener>(), new Random(1));
        var (all, times) = (Enumerable.Range(0, 12).Select(_ => new Listener(heard.Add)).ToArray(), new int[12]);
        for (int step = 0; step < 4000; step++)
        {
            int one = random.Next(all.Length);
            // Now many come, and now many leave.
            if (random.Next(10) < (step / 100 % 2 == 0 ? 7 : 2)) { Bell.Event.Subscribe(bell, all[one]); times[one]++; }
            else { Bell.Event.Unsubscribe(bell, all[one]); times[one] = Math.Max(times[one] - 1, 0); }
            heard.Clear();
            bell.Ring();
            Assert(all.Select((it, at) => heard.Count(known => known == it) == times[at]).All(static isRight => isRight) && bell.IsHeard == times.Any(static many => many > 0),
                $"Step {step}: {string.Join(", ", times)} and {heard.Count} heard it, {bell.IsHeard}");
        }
        for (int one = 0; one < all.Length; one++) for (; times[one] > 0; times[one]--) Bell.Event.Unsubscribe(bell, all[one]);
        Assert(!bell.IsHeard, "All left");

        var (late, last) = (new Listener(heard.Add), new Listener(heard.Add));
        var first = new Listener(it => { heard.Add(it); Bell.Event.Unsubscribe(bell, last); Bell.Event.Subscribe(bell, late); });
        Bell.Event.Subscribe(bell, first);
        Bell.Event.Subscribe(bell, last);
        heard.Clear();
        bell.Ring();
        Assert(heard.SequenceEqual([first, last]), $"One that leaves is told still, and one that comes is not: {heard.Count}");
        heard.Clear();
        bell.Ring();
        Assert(heard.SequenceEqual([first, late]), $"The next time it is the other way round: {heard.Count}");

        // One that is gone without leaving counts until the event is raised.
        Bell.Event.Unsubscribe(bell, first);
        for (int left = 0; left < 2; left++) Bell.Event.Unsubscribe(bell, late);
        Assert(!bell.IsHeard, "All left again");
        Lose(bell, 3);
        GC.Collect();
        GC.WaitForPendingFinalizers();
        bell.Ring();
        Assert(!bell.IsHeard, "Those that are gone hear nothing");

        // One leaves on another thread while the event is raised: the one that stays is told each time.
        var (told, isOver, ringing, leaves) = (0, false, (Bell?)null, new Listener(static _ => { }));
        var stays = new Listener(_ => told++);
        var other = new Thread(() => { while (!Volatile.Read(ref isOver)) if (Interlocked.Exchange(ref ringing, null) is { } left) Bell.Event.Unsubscribe(left, leaves); });
        other.Start();
        for (int round = 1; round <= 50_000; round++)
        {
            var next = new Bell();
            Bell.Event.Subscribe(next, leaves);
            Bell.Event.Subscribe(next, stays);
            Volatile.Write(ref ringing, next);
            next.Ring();
            if (told != round) break;
        }
        Volatile.Write(ref isOver, true);
        other.Join();
        Assert(told == 50_000, $"Who stays is told while another one leaves: {told} times");

        foreach (var one in all) Bell.Event.Subscribe(bell, one);
        ComeAndGo();
        long before = GC.GetAllocatedBytesForCurrentThread();
        ComeAndGo();
        long made = GC.GetAllocatedBytesForCurrentThread() - before;
        Assert(made < 1000, $"Coming and going makes nothing: {made} bytes for 1,200 that left and came");

        void ComeAndGo()
        {
            for (int round = 0; round < 100; round++)
                foreach (var one in all) { Bell.Event.Unsubscribe(bell, one); Bell.Event.Subscribe(bell, one); }
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        static void Lose(Bell bell, int count)
        {
            for (int i = 0; i < count; i++) Bell.Event.Subscribe(bell, new Listener(static _ => Assert(false, "Nobody is there")));
        }
    }

    private class Branch : Panel
    {
        public global::Avalonia.Collections.IAvaloniaList<ILogical> Logical => LogicalChildren;
    }

    private sealed class Fork : Branch;

    /// <summary>What an application puts into the logical tree and is no element.</summary>
    private sealed class Twig : ILogical, ISetLogicalParent
    {
        public ILogical? LogicalParent { get; private set; }
        public global::Avalonia.Collections.IAvaloniaReadOnlyList<ILogical> LogicalChildren { get; init; } = new global::Avalonia.Collections.AvaloniaList<ILogical>();
        public bool IsAttachedToLogicalTree => LogicalParent?.IsAttachedToLogicalTree == true;
        public event EventHandler<LogicalTreeAttachmentEventArgs>? AttachedToLogicalTree { add { } remove { } }
        public event EventHandler<LogicalTreeAttachmentEventArgs>? DetachedFromLogicalTree { add { } remove { } }
        public void NotifyAttachedToLogicalTree(LogicalTreeAttachmentEventArgs e) { }
        public void NotifyDetachedFromLogicalTree(LogicalTreeAttachmentEventArgs e) { }
        public void NotifyResourcesChanged(ResourcesChangedEventArgs e) { }
        public void SetParent(ILogical? parent) => LogicalParent = parent;
    }

    private static void TestWalksWhileTheTreeChanges()
    {
        // After any changes, and in windows that close, the walks find what the lists of the children have, in their order.
        var random = new Random(57);
        var branches = Enumerable.Range(0, 24).Select(static i => i % 3 == 2 ? new Fork() : new Branch()).ToArray();
        var window = new Window { Width = 100, Height = 100, Content = branches[0] };
        window.Show();
        for (int step = 0; step < 1500; step++)
        {
            var (one, other) = (branches[random.Next(1, branches.Length)], branches[random.Next(branches.Length)]);
            switch (random.Next(9))
            {
                case < 5 when one != other && !Below(one).Contains(other):
                    (one.Parent as Panel)?.Children.Remove(one);
                    other.Children.Insert(random.Next(other.Children.Count + 1), one);
                    break;
                case 5:
                    other.Children.Clear();
                    break;
                case 6 when other.Children.Count > 1:
                    other.Children.Move(0, other.Children.Count - 1);
                    break;
                case 7 when step % 20 == 0:
                    window.Close();
                    window.Content = null;
                    Assert(!branches[0].GetVisualAncestors().Any() && !branches[0].GetLogicalAncestors().Any(), "Nothing is above what was in a window");
                    window = new Window { Width = 100, Height = 100, Content = branches[0] };
                    window.Show();
                    break;
                default:
                    one.IsVisible = !one.IsVisible;
                    break;
            }
            foreach (var branch in branches)
            {
                var below = Below(branch).ToArray();
                Assert(branch.GetVisualDescendants().SequenceEqual(below) && branch.GetLogicalDescendants().SequenceEqual(below), $"The way down after {step} changes");
                Assert(branch.GetVisualChildren().SequenceEqual(branch.Children), $"The children after {step} changes");
                Assert(branch.FindDescendantOfType<Fork>() == below.OfType<Fork>().FirstOrDefault() && branch.FindLogicalDescendantOfType<Fork>() == below.OfType<Fork>().FirstOrDefault(), $"The first of a class after {step} changes");
                Assert(below.All(found => found.GetVisualAncestors().Contains(branch) && found.GetLogicalAncestors().Contains(branch)), $"The way up after {step} changes");
                Assert(below.All(found => branch.IsVisualAncestorOf(found) && branch.IsLogicalAncestorOf(found) && !found.IsVisualAncestorOf(branch)) && !branch.IsVisualAncestorOf(branch), $"Who is above whom after {step} changes");
                Assert(!branch.IsAttachedToVisualTree() || branch.IsEffectivelyVisible == (branch.IsVisible && branch.GetVisualParent() is null or { IsEffectivelyVisible: true }), $"Visible with all above after {step} changes");
            }
            Visual[] up = [one, .. one.GetVisualAncestors()], over = [other, .. other.GetVisualAncestors()];
            Assert(one.FindCommonVisualAncestor(other) == up.FirstOrDefault(found => Array.IndexOf(over, found) >= 0), $"What has both after {step} changes");
            Assert(one.CalculateDistanceFromAncestor(other) == Array.IndexOf(up, other) && one.CalculateDistanceFromAncestor(null) == -1 && global::Avalonia.VisualTree.VisualExtensions.CalculateDistanceFromRoot(one) == up.Length - 1, $"How far it is after {step} changes");
        }
        window.Close();

        // Who changes the children a walk goes through hears of it, as with a list; what comes below the element it is at is found.
        var (root, first, second, late) = (new Branch(), new Branch(), new Branch(), new Fork());
        root.Children.AddRange([first, second]);
        foreach (var walk in new Func<IEnumerable<object>>[] { root.GetVisualDescendants, root.GetVisualChildren, root.GetLogicalDescendants })
        {
            bool isHeard = false;
            try { foreach (var _ in walk()) root.Children.Move(0, 1); }
            catch (InvalidOperationException) { isHeard = true; }
            Assert(isHeard, "A walk does not go on over children that changed");
        }
        if (root.Children[0] != first) root.Children.Move(0, 1);
        var found = new List<Visual>();
        foreach (var one in root.GetVisualDescendants())
        {
            if (one == first) first.Children.Add(late);
            if (one == late) first.Children.Remove(late);
            found.Add(one);
            if (one == late) break;
        }
        Assert(found.SequenceEqual([first, late]) && root.GetVisualDescendants().SequenceEqual([first, second]), "What comes below an element is found when the walk goes on after it");

        // Who reads on after the end still has the last element, as from an iterator the compiler makes of the same steps.
        static IEnumerable<Visual> VisualUp(Visual one, bool andSelf) { for (var at = andSelf ? one : one.GetVisualParent(); at != null; at = at.GetVisualParent()) yield return at; }
        static IEnumerable<ILogical> LogicalUp(ILogical one, bool andSelf) { for (var at = andSelf ? one : one.LogicalParent; at != null; at = at.LogicalParent) yield return at; }
        static object?[] Steps(System.Collections.IEnumerable walk)
        {
            var (at, seen) = (walk.GetEnumerator(), new List<object?>());
            for (int i = 0; i < 6; i++) { seen.Add(at.Current); seen.Add(at.MoveNext()); }
            return [.. seen, at.Current];
        }
        first.Children.Add(late);
        foreach (var one in new Visual[] { late, first, root })
        {
            Assert(Steps(one.GetVisualAncestors()).SequenceEqual(Steps(VisualUp(one, false))) && Steps(one.GetLogicalAncestors()).SequenceEqual(Steps(LogicalUp(one, false))), "The end of the ways up");
            Assert(Steps(one.GetSelfAndVisualAncestors()).SequenceEqual(Steps(VisualUp(one, true))) && Steps(one.GetSelfAndLogicalAncestors()).SequenceEqual(Steps(LogicalUp(one, true))), "The end of the ways up from the element itself");
        }
        using (var walk = late.GetVisualAncestors().GetEnumerator())
        {
            while (walk.MoveNext()) { }
            Assert(walk.Current == root && walk.Current.GetVisualChildren().First() == first, "What is there after the end is an element");
        }
        first.Children.Remove(late);

        // One of an application that is no element has a place on the way.
        var twig = new Twig { LogicalChildren = new global::Avalonia.Collections.AvaloniaList<ILogical> { new Twig() } };
        first.Logical.Add(twig);
        Assert(root.GetLogicalDescendants().SequenceEqual([first, twig, twig.LogicalChildren[0], second]) && twig.GetLogicalAncestors().SequenceEqual([first, root]), "What is no element is on the way too");
        Assert(root.FindLogicalDescendantOfType<Twig>() == twig && twig.FindLogicalAncestorOfType<Branch>() == first, "And is found by its type");
        first.Logical.Remove(twig);

        // The classes are known on both sides by the same classes above them.
        var find = typeof(global::Avalonia.VisualTree.VisualExtensions).GetMethods().Single(static m => m.Name == nameof(global::Avalonia.VisualTree.VisualExtensions.FindDescendantOfType) && m.GetParameters().Length == 2);
        foreach (var type in typeof(Control).Assembly.GetExportedTypes().Where(static type => type.IsSubclassOf(typeof(Control)) && !type.IsAbstract && !type.IsAssignableTo(typeof(TopLevel)) && type.GetConstructor(Type.EmptyTypes) != null))
        {
            var one = (Control)Activator.CreateInstance(type)!;
            var holder = new Decorator { Child = one };
            for (var of = type; of != typeof(AvaloniaObject); of = of.BaseType!)
                Assert(find.MakeGenericMethod(of).Invoke(null, [holder, false]) == one, $"{type.Name} is a {of.Name}");
        }

        // What FerroUI made gets its objects on the first way down, many with one call: each has one, which hears what happens to it.
        var button = new Button { Content = "A" };
        var page = new Window { Width = 200, Height = 200, Content = new StackPanel { Children = { button, new CheckBox { Content = "B" }, new TextBox { Text = "C" } } } };
        page.Show();
        var parts = page.GetVisualDescendants().ToArray();
        Assert(parts.Length > 20 && parts.Distinct().Count() == parts.Length && parts.SequenceEqual(page.GetVisualDescendants()), $"Each part has one object: {parts.Length}");
        Assert(parts.All(static part => part.GetVisualParent() is { } above && above.GetVisualChildren().Contains(part)), "And is where the walk found it");
        var told = new List<AvaloniaProperty>();
        var presenter = button.GetVisualDescendants().OfType<global::Avalonia.Controls.Presenters.ContentPresenter>().Single();
        presenter.PropertyChanged += (_, e) => told.Add(e.Property);
        button.IsEnabled = false;
        Assert(told.Count(static of => of == InputElement.IsEffectivelyEnabledProperty) == 1, $"A part hears once what FerroUI does with it: {string.Join(", ", told)}");
        page.Close();

        // Who hears that another element is above one finds that one there, however often the one before was read.
        var (moving, places) = (new Border(), new[] { new Branch(), new Branch() });
        var heard = new List<bool>();
        moving.PropertyChanged += (_, e) =>
        {
            if (e.Property == Visual.VisualParentProperty) heard.Add(moving.GetVisualParent() == e.NewValue && moving.GetVisualParent() == e.NewValue);
            if (e.Property == StyledElement.ParentProperty) heard.Add(moving.Parent == e.NewValue && moving.Parent == e.NewValue);
        };
        for (int turn = 0; turn < 6; turn++)
        {
            (moving.Parent as Panel)?.Children.Remove(moving);
            for (int i = 0; i < 3; i++) Assert(moving.Parent is null && moving.GetVisualParent() is null, "Nothing is above it");
            places[turn % 2].Children.Add(moving);
            for (int i = 0; i < 3; i++) Assert(moving.Parent == places[turn % 2] && moving.GetVisualParent() == places[turn % 2], "It is in another place");
        }
        Assert(heard.Count == 22 && heard.All(static isThere => isThere), $"Each change is there when it is told: {string.Join(", ", heard)}");

        // A parent nobody holds goes, and its child has none, however often it was asked for before.
        var orphan = new Border();
        PutBelowAnother(orphan);
        for (int turn = 0; turn < 20 && orphan.Parent != null; turn++)
        {
            GC.Collect();
            GC.WaitForPendingFinalizers();
            Dispatcher.UIThread.RunJobs();
        }
        Assert(orphan.Parent is null && orphan.GetVisualParent() is null && !orphan.GetVisualAncestors().Any(), "A parent that is gone is above nobody");

        // Another thread is refused, however often it asks, and leaves nothing in the element.
        var (asked, refused) = (new Border(), new List<string>());
        places[0].Children.Add(asked);
        var asking = new System.Threading.Thread(() =>
        {
            object? Ask(int what) => what switch
            {
                0 => asked.Parent,
                1 => asked.GetVisualParent(),
                2 => asked.CalculateDistanceFromAncestor(places[0]),
                3 => asked.FindCommonVisualAncestor(places[0]),
                4 => places[0].FindDescendantOfType<Border>(),
                _ => places[0].GetVisualDescendants().Count(),
            };
            for (int i = 0; i < 18; i++) try { Ask(i % 6); } catch (InvalidOperationException error) { refused.Add(error.Message); }
        });
        asking.Start();
        asking.Join();
        places[0].Children.Remove(asked);
        places[1].Children.Add(asked);
        Assert(refused.Count == 18 && refused.Distinct().Count() == 1 && asked.Parent == places[1] && asked.GetVisualParent() == places[1], $"Another thread is refused each time in the same words: {refused.Count} of 18, {string.Join(", ", refused.Distinct())}");

        static IEnumerable<Visual> Below(Branch branch)
        {
            foreach (var child in branch.Children)
            {
                yield return child;
                foreach (var one in Below((Branch)child)) yield return one;
            }
        }

        [System.Runtime.CompilerServices.MethodImpl(System.Runtime.CompilerServices.MethodImplOptions.NoInlining)]
        static void PutBelowAnother(Border child)
        {
            var above = new StackPanel { Children = { child } };
            for (int i = 0; i < 3; i++) Assert(child.Parent == above && child.GetVisualParent() == above, "It has a parent as long as that is there");
        }
    }

    /// <summary>The objects of the elements that come next on a way down are made together. The way is through the tree as it is when somebody comes there: it does not
    /// give what a program took away meanwhile, and gives what it moved where that is now. What comes back has the same objects.</summary>
    private static void TestMadeAheadFollowsTheTree()
    {
        static StackPanel Column()
        {
            var column = new StackPanel();
            for (int i = 0; i < 6; i++) column.Children.Add(new Button { Content = $"Button {i}" });
            return column;
        }

        static IEnumerable<Visual> Below(Visual element)
        {
            foreach (var child in element.GetVisualChildren())
            {
                yield return child;
                foreach (var one in Below(child)) yield return one;
            }
        }

        StackPanel[] columns = [Column(), Column(), Column(), Column()];
        var around = new StackPanel();
        around.Children.AddRange(columns);
        var window = new Window { Width = 400, Height = 900, Content = around };
        window.Show();
        window.UpdateLayout();
        var (gone, moved) = (columns[2].Children[1], columns[2].Children[2]);
        var seen = new List<Visual>();
        foreach (var one in window.GetVisualDescendants())
        {
            seen.Add(one);
            if (one != columns[1].Children[0]) continue;
            columns[2].Children.Remove(gone);
            columns[2].Children.Remove(moved);
            columns[3].Children.Add(moved);
        }
        Assert(seen.Count > 60 && seen.SequenceEqual(Below(window)), $"The way is through the tree as it is, {seen.Count} elements");
        var parts = Below(gone).ToArray();
        Assert(parts.Length > 0 && !seen.Contains(gone) && !seen.Intersect(parts).Any(), "What was taken away is not given");
        Assert(gone.GetVisualParent() is null && parts.All(static part => TopLevel.GetTopLevel(part) is null && !part.IsAttachedToVisualTree()), "And is in no window");
        Assert(seen[^1] == Below(moved).Last() && Below(moved).All(part => TopLevel.GetTopLevel(part) == window && part.GetVisualAncestors().Contains(columns[3])), "What was moved is where it is now");

        columns[2].Children.Insert(0, gone);
        Assert(window.GetVisualDescendants().SequenceEqual(Below(window)) && Below(gone).SequenceEqual(parts), "What comes back has the same objects");
        Assert(parts.All(part => TopLevel.GetTopLevel(part) == window && part.GetVisualAncestors().Contains(gone)), "Below the same control");

        bool isRefused = false;
        try
        {
            foreach (var one in window.GetVisualDescendants()) if (one == columns[0].Children[0]) columns[0].Children.RemoveAt(3);
        }
        catch (InvalidOperationException) { isRefused = true; }
        Assert(isRefused, "A list the way is in may not change");
        window.Close();

        // Who stops at the first part of a template makes no object for another one, however many elements of the application come before it.
        var pages = new StackPanel();
        for (int i = 0; i < 40; i++)
        {
            var page = new StackPanel();
            for (int border = 0; border < 20; border++) page.Children.Add(new Border());
            for (int button = 0; button < 4; button++) page.Children.Add(new Button { Content = "Press" });
            pages.Children.Add(page);
        }
        window = new Window { Width = 400, Height = 900, Content = pages };
        window.Show();
        window.UpdateLayout();
        long ToTheFirst(int from, Func<Panel, Visual> of)
        {
            long before = GC.GetAllocatedBytesForCurrentThread();
            for (int i = from; i < from + 20; i++) foreach (var one in of((Panel)pages.Children[i]).GetVisualDescendants()) if (one is ContentPresenter) break;
            return GC.GetAllocatedBytesForCurrentThread() - before;
        }

        // What the second time takes is the way itself.
        long ofButton = ToTheFirst(0, static page => page.Children[20]) - ToTheFirst(0, static page => page.Children[20]);
        long ofPage = ToTheFirst(20, static page => page) - ToTheFirst(20, static page => page);
        Assert(ofButton > 0 && ofPage <= ofButton * 5 / 4, $"A way makes what it came to: {ofPage} bytes from the page, {ofButton} from the button");
        window.Close();
        TestAnObjectThatIsNotMade();
        TestWhatAPartMakes();
    }

    [UnsafeAccessor(UnsafeAccessorKind.StaticMethod, Name = "Take")]
    private static extern object? TakeOne([UnsafeAccessorType("Avalonia.FerroObjects, Avalonia.Base")] object? none, nint place, Func<object>? make, ReadOnlySpan<(AvaloniaObject, uint, uint)> way, bool isVisual, int room);

    private static unsafe nint PartOf(Button button) => FerroTrees.Child(FerroTrees.VisualChildren((nint)FerroImports.ObjectAddress(button.FerroHandle)), 0);

    /// <summary>A part whose constructor makes objects, some of which have a list.</summary>
    private sealed class PartWithGroups : ContentPresenter
    {
        public readonly GeometryGroup Group;
        public readonly Border Around;

        public PartWithGroups()
        {
            Group = new GeometryGroup { Children = { new RectangleGeometry(new Rect(0, 0, 3, 4)) } };
            Around = new Border { Width = 7, Background = new LinearGradientBrush { GradientStops = { new GradientStop(Colors.Red, 0) } } };
        }
    }

    /// <summary>The object of an element FerroUI made has the parts FerroUI has for it. What its constructor makes is new, and has the empty lists each new one has.</summary>
    private static void TestWhatAPartMakes()
    {
        var button = new Button { Content = "One" };
        var window = new Window { Width = 100, Height = 200, Content = button };
        window.Show();
        window.UpdateLayout();
        var part = TakeOne(null, PartOf(button), static () => new PartWithGroups(), default, false, 1) as PartWithGroups;
        Assert(part?.GetVisualParent() == button && part.Content is "One", "The part has its element");
        Assert(part is { Group.Children: [RectangleGeometry { Rect.Width: 3 }], Around: { Width: 7, Background: LinearGradientBrush { GradientStops: [{ Color: var color }] } } } && color == Colors.Red, "What it made has its own parts");
        Assert(part!.Around.GetVisualParent() is null, "And is in no tree");
        window.Close();
    }

    /// <summary>What makes the object of an element FerroUI made may throw, before that has its element or after. What is made next is an object of its own, also where another one is
    /// being made around it, and the element gets its object when it is asked for again.</summary>
    private static unsafe void TestAnObjectThatIsNotMade()
    {
        static bool Throws(nint part, Func<object> make)
        {
            try { TakeOne(null, part, make, default, false, 1); }
            catch (InvalidOperationException) { return true; }
            return false;
        }

        // One that takes over what FerroUI has for another has its size and parent, and makes no list.
        static bool IsItsOwn() => new Border { Width = 7 } is { Width: 7, Parent: null } border && border.GetVisualParent() is null && new GeometryGroup().Children is { Count: 0 };

        Func<object>[] refused = [static () => throw new InvalidOperationException("before"), static () => { _ = new ContentPresenter(); throw new InvalidOperationException("after"); }];
        Button[] buttons = [new() { Content = "One" }, new() { Content = "Two" }, new() { Content = "Three" }, new() { Content = "Four" }];
        var panel = new StackPanel();
        panel.Children.AddRange(buttons);
        var window = new Window { Width = 100, Height = 200, Content = panel };
        window.Show();
        window.UpdateLayout();
        for (int i = 0; i < 2; i++) Assert(Throws(PartOf(buttons[i]), refused[i]) && IsItsOwn(), $"What is made after one that threw is its own, {i}");
        for (int i = 0; i < 2; i++)
        {
            bool isInside = false;
            var one = TakeOne(null, PartOf(buttons[i + 2]), () =>
            {
                isInside = Throws(PartOf(buttons[1 - i]), refused[i]);
                return new ContentPresenter();
            }, default, false, 1);
            Assert(isInside && one is ContentPresenter part && part.GetVisualParent() == buttons[i + 2], $"One that threw while another is made leaves that one its element, {i}");
            Assert(IsItsOwn(), $"And what is made after both is its own, {i}");
        }
        foreach (var button in buttons)
        {
            var part = button.GetVisualChildren().Single();
            Assert(part is ContentPresenter && part.GetVisualParent() == button && part == button.GetVisualChildren().Single(), $"The part of {button.Content} has its object");
        }
        window.Close();
    }

    private sealed class Constant(object? value) : IObservable<object?>, IDisposable
    {
        public IDisposable Subscribe(IObserver<object?> observer) { observer.OnNext(value); return this; }
        public void Dispose() { }
    }

    private sealed class Seen(List<double> values) : IObserver<double>
    {
        public void OnCompleted() { }
        public void OnError(Exception error) { }
        public void OnNext(double value) => values.Add(value);
    }

    private sealed class Counter(Action count) : IObserver<AvaloniaPropertyChangedEventArgs<double>>
    {
        public void OnCompleted() { }
        public void OnError(Exception error) { }
        public void OnNext(AvaloniaPropertyChangedEventArgs<double> value) => count();
    }

    private sealed class Hearer(Action<AvaloniaPropertyChangedEventArgs> then) : IObserver<AvaloniaPropertyChangedEventArgs>
    {
        public void OnNext(AvaloniaPropertyChangedEventArgs value) => then(value);
        public void OnCompleted() { }
        public void OnError(Exception error) { }
    }
}
