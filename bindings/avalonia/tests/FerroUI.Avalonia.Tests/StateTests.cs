using System;
using System.Collections.Generic;
using System.Linq;
using Avalonia;
using Avalonia.Animation;
using Avalonia.Controls;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Layout;
using Avalonia.Styling;
using Avalonia.Threading;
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

    /// <summary>The child of a decorator is one value that both sides have: it is written once, and read as the object it is.</summary>
    private static void TestAChildIsOneValue()
    {
        var (first, second) = (new Border { Width = 10, Height = 10 }, new TextBlock { Text = "second" });
        var holder = new Border { Child = first };
        var told = new List<(object?, object?)>();
        holder.PropertyChanged += (_, e) => { if (e.Property == Decorator.ChildProperty) told.Add((e.OldValue, e.NewValue)); };
        var window = new Window { Width = 100, Height = 100, Content = holder };
        window.Show();
        Assert(ReferenceEquals(holder.Child, first) && first.Parent == holder && first.GetVisualParent() == holder && first.Bounds.Width == 10, $"The child is there: {holder.Child}, {first.Bounds}");
        holder.Child = second;
        window.UpdateLayout();
        Assert(ReferenceEquals(holder.Child, second) && first.Parent == null && first.GetVisualParent() == null && second.IsEffectivelyVisible, "Another child takes its place");
        holder.SetCurrentValue(Decorator.ChildProperty, first);
        holder.Child = null;
        Assert(holder.Child is null && first.Parent == null && !holder.GetVisualChildren().GetEnumerator().MoveNext(), "No child is there any more");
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
        var asks = new System.Threading.Thread(() => asking = Layoutable.MinHeightProperty.Changed.Subscribe(new Told(e => { if (e.Sender == taking) told++; })));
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

    /// <summary>Objects that inherit from the same one read a value together: each reads what a walk over its parents finds, and the default of
    /// its own class where that finds none, after values are set and cleared and elements moved at random.</summary>
    private static void TestInheritedValues()
    {
        var random = new Random(20261222);
        var panels = Enumerable.Range(0, 24).Select(static i => i % 3 == 0 ? new OtherLevelPanel() : new LevelPanel()).ToArray();
        var levels = new Dictionary<LevelPanel, double>();
        var marks = new Dictionary<LevelPanel, string?>();
        for (int step = 0; step < 6000; step++)
        {
            int at = random.Next(panels.Length);
            var panel = panels[at];
            switch (random.Next(7))
            {
                case 0: panel.SetValue(LevelPanel.LevelProperty, levels[panel] = random.Next(5)); break;
                case 1: panel.SetValue(LevelPanel.MarkProperty, marks[panel] = random.Next(4) is > 0 and var mark ? $"mark {mark}" : null); break;
                case 2: panel.ClearValue(LevelPanel.LevelProperty); levels.Remove(panel); break;
                case 3: panel.ClearValue(LevelPanel.MarkProperty); marks.Remove(panel); break;
                default:
                    (panel.Parent as Panel)?.Children.Remove(panel);
                    // Parents have lower numbers, so that no element is its own ancestor.
                    if (at > 0 && random.Next(3) > 0) panels[random.Next(at)].Children.Add(panel);
                    break;
            }
            foreach (var each in panels)
            {
                var (level, mark) = (Of(each, levels, each is OtherLevelPanel ? 2 : 1), Of(each, marks, each is OtherLevelPanel ? "two" : "one"));
                Assert(each.GetValue(LevelPanel.LevelProperty) == level, $"Step {step}: a number, got {each.GetValue(LevelPanel.LevelProperty)} for {level}");
                Assert(each.GetValue(LevelPanel.MarkProperty) == mark, $"Step {step}: a text, got {each.GetValue(LevelPanel.MarkProperty)} for {mark}");
            }
        }

        static T Of<T>(LevelPanel panel, Dictionary<LevelPanel, T> values, T other)
        {
            for (var at = panel; at != null; at = at.Parent as LevelPanel)
                if (values.TryGetValue(at, out var value)) return value;
            return other;
        }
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

    private sealed class Told(Action<AvaloniaPropertyChangedEventArgs> then) : IObserver<AvaloniaPropertyChangedEventArgs>
    {
        public void OnNext(AvaloniaPropertyChangedEventArgs value) => then(value);
        public void OnCompleted() { }
        public void OnError(Exception error) { }
    }
}
