using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Threading;
using Avalonia;
using Avalonia.Animation;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Headless;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Styling;
using Avalonia.Threading;

namespace FerroUI.Avalonia.Budgets;

/// <summary>Histories after which nothing may be left: each is told three times, and what is alive must be what was alive after the first.</summary>
internal static class Lives
{
    private static void Jobs() => Dispatcher.UIThread.RunJobs();

    private static Window Show(Control content)
    {
        var window = new Window { Width = 300, Height = 200, Content = content };
        window.Show();
        Jobs();
        return window;
    }

    /// <summary>Knows an element, which is gone with it, and does something with it at its end: then, on another thread and after the finalizer of the
    /// element may have run, somebody has the element again.</summary>
    private sealed class Late(Action<Late> atTheEnd)
    {
        public static Border? Found;
        public Border? Kept;
        ~Late() => atTheEnd(this);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static void Leave(Action<Late> atTheEnd) => _ = new Late(atTheEnd) { Kept = new Border { Width = 3, Tag = "kept" } };

    /// <summary>The memory of an element is its own as long as somebody has the element: others that are made, and written, do not change it.</summary>
    private static void IsItself(Border element, double width = 3)
    {
        var others = new Border[300];
        for (int i = 0; i < others.Length; i++) others[i] = new Border { Width = 1000 + i, Height = 1000 + i, Tag = i };
        if (element.Width != width || (string?)element.Tag != "kept") throw new InvalidOperationException($"The element has the values of another one: {element.Width}, {element.Tag}");
        element.Width = 5;
        element.Height = 6;
        for (int i = 0; i < others.Length; i++)
            if (others[i].Width != 1000 + i || others[i].Height != 1000 + i) throw new InvalidOperationException($"A write to the element changed another one: {others[i].Width} x {others[i].Height}");
        element.Measure(new Size(100, 100));
        if (element.DesiredSize != new Size(5, 6)) throw new InvalidOperationException($"{element.DesiredSize}");
    }

    private class Overriding : Border
    {
        public int Measured, Arranged, Heard, Sized;
        protected override Size MeasureOverride(Size availableSize) { Measured++; return base.MeasureOverride(availableSize); }
        protected override Size ArrangeOverride(Size finalSize) { Arranged++; return base.ArrangeOverride(finalSize); }
        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change) { base.OnPropertyChanged(change); if (change.Property == WidthProperty) Heard++; }
        protected override void OnSizeChanged(SizeChangedEventArgs e) { base.OnSizeChanged(e); Sized++; }
        // Members of the same names that override nothing.
        public void OnPropertyChanged(string name) => Heard += name.Length;
        public Size MeasureOverride(double width) => new(width, width);
    }

    private sealed class Derived : Overriding;

    private sealed class Drawing : Control
    {
        public int Drawn;
        public override void Render(DrawingContext context) { Drawn++; base.Render(context); }
    }

    private static readonly (string Name, Action<List<WeakReference>> Tell)[] s_histories =
    [
        ("elements nobody shows", static gone => { for (int i = 0; i < 200; i++) gone.Add(new(new Border { Width = i })); }),
        ("a window with children, closed", static gone =>
        {
            var panel = new StackPanel();
            for (int i = 0; i < 100; i++) { var b = new Border { Width = i, Child = new TextBlock { Text = "x" } }; gone.Add(new(b)); panel.Children.Add(b); }
            var window = Show(panel);
            gone.Add(new(window));
            window.Close();
        }),
        ("children that left a window that stays open", static gone =>
        {
            var panel = new StackPanel();
            var window = Show(panel);
            for (int i = 0; i < 100; i++) { var b = new Border { Width = i, Child = new Button { Content = "x" } }; gone.Add(new(b)); panel.Children.Add(b); }
            Jobs();
            panel.Children.Clear();
            Jobs();
            Alive.Settle();
            if (gone.Count(static g => g.IsAlive) > 1) throw new InvalidOperationException($"{gone.Count(static g => g.IsAlive)} children of a panel live after they left it");
            window.Close();
        }),
        ("brushes, pens and transforms", static gone =>
        {
            for (int i = 0; i < 50; i++)
            {
                var brush = new LinearGradientBrush { GradientStops = { new GradientStop(Colors.Red, 0), new GradientStop(Colors.Blue, 1) } };
                var b = new Border { Background = brush, RenderTransform = new RotateTransform(i), Child = new TextBlock { Foreground = new SolidColorBrush(Colors.Red) } };
                gone.Add(new(b)); gone.Add(new(brush));
            }
        }),
        ("values that are objects, replaced", static gone =>
        {
            var b = new Border();
            for (int i = 0; i < 50; i++) { var tag = new object(); gone.Add(new(tag)); b.Tag = tag; b.DataContext = tag; }
            b.Tag = null; b.DataContext = null;
        }),
        ("a value written while another is told", static gone =>
        {
            var b = new Border();
            b.PropertyChanged += (_, e) => { if (e.Property == Layoutable.WidthProperty && b.Width < 5) { b.Width++; b.Tag = new object(); } };
            b.Width = 1;
            gone.Add(new(b));
            if (b.Width != 5) throw new InvalidOperationException($"{b.Width} after nested writes");
        }),
        ("an animation over a local value, ended", static gone =>
        {
            for (int i = 0; i < 50; i++)
            {
                var b = new Border { Tag = new object(), Width = 3 };
                gone.Add(new(b));
                using (b.SetValue(Layoutable.WidthProperty, 9d, BindingPriority.Animation))
                using (b.SetValue(Control.TagProperty, new object(), BindingPriority.Animation))
                    if (b.Width != 9) throw new InvalidOperationException("The animation is not above the local value");
                if (b.Width != 3 || b.Tag is null) throw new InvalidOperationException("The local value is gone");
            }
        }),
        ("bindings, ended and not", static gone =>
        {
            var source = new Border { Width = 4 };
            for (int i = 0; i < 50; i++)
            {
                var b = new Border();
                gone.Add(new(b));
                var lease = b.Bind(Layoutable.WidthProperty, new Binding("Width") { Source = source });
                if (b.Width != 4) throw new InvalidOperationException("The binding gives no value");
                if (i % 2 == 0) lease.Dispose();
            }
            source.Width = 5;
            gone.Add(new(source));
        }),
        ("styles and classes", static gone =>
        {
            var panel = new StackPanel();
            var window = Show(panel);
            window.Styles.Add(new Style(static x => x.OfType<Border>().Class("a")) { Setters = { new Setter(Layoutable.WidthProperty, 7d), new Setter(Border.BackgroundProperty, new SolidColorBrush(Colors.Red)) } });
            for (int i = 0; i < 50; i++) { var b = new Border { Classes = { "a" } }; gone.Add(new(b)); panel.Children.Add(b); }
            Jobs();
            foreach (var child in panel.Children) child.Classes.Clear();
            window.Close();
        }),
        ("a binding between direct properties, whose source goes", static gone =>
        {
            // The targets live on: a binding does not keep its source, and the target has its default when it is asked again after it went.
            var targets = new List<(ListBox Target, BindingExpressionBase Binding, WeakReference Source)>();
            for (int i = 0; i < 20; i++) targets.Add(Bind(gone));
            for (int i = 0; i < 4; i++) { GC.Collect(); GC.WaitForPendingFinalizers(); Jobs(); }
            foreach (var (target, binding, source) in targets)
            {
                if (binding.GetType().Name != "DirectBindingExpression") throw new InvalidOperationException($"The binding is a {binding.GetType().Name}");
                if (target.SelectedIndex != 1) throw new InvalidOperationException($"The target has {target.SelectedIndex} before it is asked again");
                binding.UpdateTarget();
                if (!source.IsAlive && target.SelectedIndex != -1) throw new InvalidOperationException($"The target has {target.SelectedIndex} after its source went");
            }

            [MethodImpl(MethodImplOptions.NoInlining)]
            static (ListBox, BindingExpressionBase, WeakReference) Bind(List<WeakReference> gone)
            {
                var (target, source) = (new ListBox { ItemsSource = s_items }, new ListBox { ItemsSource = s_items, SelectedIndex = 1 });
                gone.Add(new(source));
                target[!SelectingItemsControl.SelectedIndexProperty] = source[!SelectingItemsControl.SelectedIndexProperty];
                return (target, BindingOperations.GetBindingExpressionBase(target, SelectingItemsControl.SelectedIndexProperty)!, gone[^1]);
            }
        }),
        ("bindings of a template to a source that lives on", static gone =>
        {
            // Rows come and go, bound to a list that stays and tells no change: nothing of theirs is left, and their listeners do not pile up.
            for (int i = 0; i < 400; i++)
            {
                Bind(gone);
                if (i % 40 == 39) { GC.Collect(); GC.WaitForPendingFinalizers(); }
            }
            var count = typeof(AvaloniaObject).GetField("_propertyChanged", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic)!.GetValue(s_source) is Delegate all ? all.GetInvocationList().Length : 0;
            if (count > 100) throw new InvalidOperationException($"The source has {count} listeners of bindings that are gone");

            [MethodImpl(MethodImplOptions.NoInlining)]
            static void Bind(List<WeakReference> gone)
            {
                var row = new ListBox();
                gone.Add(new(row));
                row[!SelectingItemsControl.SelectedIndexProperty] = s_source[!SelectingItemsControl.SelectedIndexProperty];
            }
        }),
        ("a child that is replaced, and one that is hidden", static gone =>
        {
            var holder = new Border();
            for (int i = 0; i < 20; i++)
            {
                var (child, weaker) = (new Border { Width = i }, new Border { Width = -i + 20 });
                gone.Add(new(child));
                gone.Add(new(weaker));
                using (holder.SetValue(Decorator.ChildProperty, weaker, BindingPriority.Style)) holder.Child = child;
            }
            holder.Child = null;
            GC.KeepAlive(holder);
        }),
        ("a list that changes its items", static gone =>
        {
            var items = new ObservableCollection<string>(Enumerable.Range(0, 100).Select(static i => $"item {i}"));
            var list = new ListBox { ItemsSource = items, ItemTemplate = new FuncDataTemplate<string>(static (text, _) => new TextBlock { Text = text }) };
            gone.Add(new(list));
            var window = Show(list);
            for (int i = 0; i < 30; i++) { items.RemoveAt(0); items.Add($"more {i}"); list.SelectedIndex = i; }
            Jobs();
            window.Close();
        }),
        ("an element that moves from window to window", static gone =>
        {
            var b = new Border { Width = 8, Child = new TextBlock { Text = "moves" } };
            gone.Add(new(b));
            Window? last = null;
            for (int i = 0; i < 5; i++)
            {
                if (last != null) last.Content = null;
                var window = Show(b);
                gone.Add(new(window));
                b.Width = 10 + i;
                window.UpdateLayout();
                if (b.Bounds.Width != 10 + i) throw new InvalidOperationException($"{b.Bounds} in window {i}");
                last?.Close();
                last = window;
            }
            last!.Close();
        }),
        ("elements used after their window closed", static gone =>
        {
            var b = new Border { Width = 8 };
            var window = Show(new StackPanel { Children = { b } });
            gone.Add(new(window));
            window.Close();
            Jobs();
            Alive.Settle();
            b.Width = 12;
            b.Classes.Add("late");
            b.Measure(new Size(100, 100));
            if (b.Width != 12 || b.DesiredSize.Width != 12) throw new InvalidOperationException($"{b.DesiredSize} after the window closed");
        }),
        ("an element a finalizer keeps", static gone =>
        {
            Leave(static late => Late.Found = late.Kept);
            GC.Collect();
            GC.WaitForPendingFinalizers();
            Jobs();
            if (Late.Found is not { } found) throw new InvalidOperationException("The finalizer did not run");
            Late.Found = null;
            gone.Add(new(found));
            IsItself(found);
        }),
        ("an element a finalizer gives to the thread of the interface", static gone =>
        {
            Border? got = null;
            Leave(late => Dispatcher.UIThread.Post(() => got = late.Kept));
            for (int i = 0; i < 4 && got is null; i++) { GC.Collect(); GC.WaitForPendingFinalizers(); Jobs(); }
            if (got is null) throw new InvalidOperationException("The job of the finalizer did not run");
            gone.Add(new(got));
            IsItself(got);
        }),
        ("bindings of an element a finalizer keeps", static gone =>
        {
            var source = new Border { Width = 3, Tag = "kept" };
            Bind(source);
            GC.Collect();
            GC.WaitForPendingFinalizers();
            Jobs();
            if (Late.Found is not { } found) throw new InvalidOperationException("The finalizer did not run");
            Late.Found = null;
            gone.Add(new(found));
            source.Width = 9;
            if (found.Width != 9) throw new InvalidOperationException($"The binding of the element ended: {found.Width}");
            // Others take their place: the first ones end, once.
            source.Height = 4;
            found.Bind(Layoutable.WidthProperty, new Binding("Height") { Source = source });
            found.Bind(Control.TagProperty, new Binding("Height") { Source = source, StringFormat = "{0}" });
            source.Width = 11;
            if (found.Width != 4) throw new InvalidOperationException($"The first binding goes on: {found.Width}");
            IsItself(source, 11);

            [MethodImpl(MethodImplOptions.NoInlining)]
            static void Bind(Border source)
            {
                var late = new Late(static late => Late.Found = late.Kept) { Kept = new Border() };
                late.Kept.Bind(Layoutable.WidthProperty, new Binding("Width") { Source = source });
                late.Kept.Bind(Control.TagProperty, new Binding("Tag") { Source = source, StringFormat = "{0}" });
            }
        }),
        ("what a class of an application overrides", static gone =>
        {
            var one = new Overriding { Width = 20 };
            gone.Add(new(one));
            // A child without overrides is below one that has some, and one of a class derived from it.
            var derived = new Derived { Child = one };
            var drawing = new Drawing { Width = 20, Height = 20 };
            var window = Show(new StackPanel { Children = { derived, drawing } });
            window.UpdateLayout();
            one.Width = 30;
            window.UpdateLayout();
            AvaloniaHeadlessPlatform.ForceRenderTimerTick(2);
            foreach (var (name, count) in new[] { ("MeasureOverride", one.Measured), ("ArrangeOverride", one.Arranged), ("Render", drawing.Drawn), ("OnPropertyChanged", one.Heard), ("OnSizeChanged", one.Sized), ("the members of a base class", derived.Measured) })
                if (count == 0) throw new InvalidOperationException($"{name} was not called");
            window.Close();
        }),
        ("an element another thread touches", static gone =>
        {
            var b = new Border { Width = 4 };
            gone.Add(new(b));
            Exception? write = null;
            var thread = new Thread(() => { try { b.Width = 6; } catch (Exception e) { write = e; } });
            thread.Start();
            thread.Join();
            if (write is not InvalidOperationException) throw new InvalidOperationException($"A write from another thread gave {write?.GetType().Name ?? "no error"}");
            if (b.Width != 4) throw new InvalidOperationException("The write of another thread is there");
        }),
    ];

    private static Border? s_leaf;
    private static readonly ListBox s_source = new();
    private static readonly string[] s_items = ["a", "b", "c"];

    public static int Check(string? only)
    {
        int failed = 0;
        foreach (var (name, tell) in s_histories.Where(h => only is null || h.Name.Contains(only, StringComparison.OrdinalIgnoreCase)))
            Run(name, () =>
            {
                long[]? before = null;
                for (int i = 0; i < 3; i++)
                {
                    var gone = new List<WeakReference>();
                    Tell(tell, gone);
                    Alive.Settle();
                    if (gone.Count(static g => g.IsAlive) is > 1 and var left) return $"{left} of {gone.Count} objects live";
                    var now = Alive.Now();
                    // The first time makes what lives as long as the process; some objects are made in advance.
                    if (before != null && Alive.More(before, now) is { Length: > 0 } more) return $"left by one more round: {more}";
                    before = now;
                }
                return null;
            });
        Run("one leaf that is held does not hold the window it was in", static () =>
        {
            var gone = new List<WeakReference>();
            Hold(gone);
            Alive.Settle();
            int left = gone.Count(static g => g.IsAlive);
            s_leaf!.Width = 3;
            s_leaf = null;
            return left == 0 ? null : $"{left} of {gone.Count} others live with it";

            [MethodImpl(MethodImplOptions.NoInlining)]
            static void Hold(List<WeakReference> gone)
            {
                var panel = new StackPanel();
                for (int i = 0; i < 20; i++) { var b = new Border { Width = 5 }; gone.Add(new(b)); panel.Children.Add(b); }
                s_leaf = new Border { Width = 1 };
                panel.Children.Add(s_leaf);
                var window = Show(panel);
                gone.Add(new(window));
                panel.Children.Remove(s_leaf);
                window.Close();
            }
        });
        Console.WriteLine(failed == 0 ? "nothing is left" : $"{failed} histories leave something");
        return failed == 0 ? 0 : 1;

        void Run(string name, Func<string?> check)
        {
            string? wrong;
            try { wrong = check(); }
            catch (Exception e) { wrong = $"{e.GetType().Name}: {e.Message}"; }
            if (wrong != null) failed++;
            Console.WriteLine($"  [{(wrong is null ? "PASS" : "FAIL")}] {name}{(wrong is null ? "" : $": {wrong}")}");
        }

        [MethodImpl(MethodImplOptions.NoInlining)] static void Tell(Action<List<WeakReference>> tell, List<WeakReference> gone) => tell(gone);
    }
}
