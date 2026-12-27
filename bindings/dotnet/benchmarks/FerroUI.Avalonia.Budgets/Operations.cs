using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Linq;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Documents;
using Avalonia.Data;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Styling;
using Avalonia.Threading;
using Avalonia.VisualTree;

namespace FerroUI.Avalonia.Budgets;

/// <summary>Something an application does to <c>n</c> things. The same operation is counted for the budgets and timed for the benchmarks.</summary>
/// <param name="Make">Makes what it is done to: the action, which may run many times, and what ends it.</param>
/// <param name="Per">How many times the thing is done for each of the <c>n</c>.</param>
internal sealed record Operation(string Name, Func<int, Case> Make, double Per = 1)
{
    /// <summary>Whether it is done with Skia (<c>--drawn</c>). The renderer of the headless platform makes no pixels, neither here nor in the official packages.</summary>
    public bool IsDrawn { get; init; }

    /// <summary>Whether it is timed in a process of its own (<c>--alone</c>), because it changes what later ones take: after a window of 100,000 elements every frame of the official packages takes longer.</summary>
    public bool IsAlone { get; init; }
}

/// <summary>What is counted and timed, and what ends it.</summary>
internal sealed record Case(Action Run, Action End)
{
    /// <summary>What has to be done before each time, and is no part of it.</summary>
    public Action Before { get; init; } = static () => { };

    public static implicit operator Case((Action Run, Action End) made) => new(made.Run, made.End);
}

internal static partial class Operations
{
    private static double s_sink;
    private static int s_value;

    private sealed class Model : INotifyPropertyChanged
    {
        private string _name = "a";
        private double _size = 10;
        public event PropertyChangedEventHandler? PropertyChanged;
        public string Name { get => _name; set { _name = value; PropertyChanged?.Invoke(this, new(nameof(Name))); } }
        public double Size { get => _size; set { _size = value; PropertyChanged?.Invoke(this, new(nameof(Size))); } }
    }

    /// <summary>A shown window with a panel of <paramref name="children"/>, laid out.</summary>
    private static (Window Window, StackPanel Panel) Show(IEnumerable<Control> children)
    {
        var panel = new StackPanel();
        foreach (var child in children) panel.Children.Add(child);
        var window = new Window { Width = 800, Height = 600, Content = panel };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        return (window, panel);
    }

    private static Border[] Borders(int n) => Enumerable.Range(0, n).Select(static _ => new Border { Width = 10, Height = 5 }).ToArray();

    /// <summary>A panel as an application writes one: its children one under the other.</summary>
    private sealed class Pile : Panel
    {
        protected override Size MeasureOverride(Size availableSize)
        {
            double height = 0;
            foreach (var child in Children)
            {
                child.Measure(new Size(availableSize.Width, double.PositiveInfinity));
                height += child.DesiredSize.Height;
            }
            return new Size(10, height);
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

    /// <summary>A cell as an application writes one, whose class hears all of its properties.</summary>
    private sealed class Cell : Border
    {
        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == DataContextProperty) s_sink++;
        }
    }

    /// <summary>What an application shows in a row.</summary>
    private sealed record Named(string Name);

    /// <summary>Rows of cells that get another model, each row its own. One that is used again has none in between.</summary>
    private static Case Rows(int n, int cells, bool isUsedAgain, params object[] models)
    {
        var rows = Enumerable.Range(0, n / cells).Select(static _ => new StackPanel { Orientation = Orientation.Horizontal }).ToArray();
        foreach (var row in rows)
            for (int i = 0; i < cells; i++) row.Children.Add(new Cell { Width = 10, Height = 5 });
        var (window, _) = Show(rows);
        return new(() =>
        {
            s_value++;
            foreach (var row in rows)
            {
                if (isUsedAgain) row.DataContext = null;
                row.DataContext = models[s_value & 1];
            }
        }, window.Close);
    }

    private static Case Texts(int n, Action<TextBlock, string> set)
    {
        var texts = Enumerable.Range(0, n).Select(static _ => new TextBlock { Width = 10, Height = 5 }).ToArray();
        var (window, _) = Show(texts);
        return new(() => { s_value++; foreach (var text in texts) set(text, (s_value & 1) == 0 ? "one" : "two"); }, window.Close);
    }

    private static (Action, Action) InWindow(int n, Func<Window, StackPanel, Border[], Action> run)
    {
        var borders = Borders(n);
        var (window, panel) = Show(borders);
        return (run(window, panel, borders), () => { window.Close(); Dispatcher.UIThread.RunJobs(); });
    }

    /// <summary>Has the borders of a window take their brush from a resource, through a style.</summary>
    private static void Follow(Window window)
        => window.Styles.Add(new Style(static x => x.OfType<Border>()) { Setters = { new Setter(Border.BackgroundProperty, new global::Avalonia.Markup.Xaml.MarkupExtensions.DynamicResourceExtension("paint")) } });

    /// <summary>What gives all borders the white brush and the black one in turns, once it was seen to do so: where the brush does not come, a time is
    /// one of a walk past all of them.</summary>
    private static Action Painted(Border[] borders, Action turn)
    {
        for (int i = 0; i < 2; i++)
        {
            turn();
            var color = (s_value & 1) == 0 ? Colors.White : Colors.Black;
            if (borders.Any(border => (border.Background as ISolidColorBrush)?.Color != color)) throw new InvalidOperationException("The brush did not come to every border.");
        }
        return turn;
    }

    /// <summary>Elements that come into a window whose style gives them values, and leave it.</summary>
    private static (Action, Action) Attach(int n, params Setter[] setters)
    {
        var borders = Enumerable.Range(0, n).Select(static _ => new Border()).ToArray();
        var (window, panel) = Show([]);
        if (setters.Length > 0)
        {
            var style = new Style(static x => x.OfType<Border>());
            foreach (var setter in setters) style.Setters.Add(setter);
            window.Styles.Add(style);
        }
        return (() => { foreach (var b in borders) panel.Children.Add(b); panel.Children.Clear(); }, window.Close);
    }

    public static readonly Operation[] All =
    [
        new("make an element", static n => { var made = new Border[n]; return (() => { for (int i = 0; i < n; i++) made[i] = new Border(); }, () => Array.Clear(made)); }),
        new("make a brush", static n => { var made = new SolidColorBrush[n]; return (() => { for (int i = 0; i < n; i++) made[i] = new SolidColorBrush(Colors.Red); }, () => Array.Clear(made)); }),
        new("make a panel of so many elements, and let go of it", static n => { StackPanel? panel = null; return (() => { panel = new StackPanel(); for (int i = 0; i < n; i++) panel.Children.Add(new Border()); }, () => panel = null); }),
        new("make an element with five values", static n =>
        {
            var made = new Border[n];
            return (() => { for (int i = 0; i < n; i++) made[i] = new Border { Width = 10, Height = 5, MinWidth = 1, MinHeight = 1, Margin = new Thickness(1) }; }, () => Array.Clear(made));
        }),
        new("set a value nobody hears", static n => InWindow(n, static (_, _, borders) => () => { s_value++; foreach (var b in borders) b.Width = 10 + s_value % 50; })),
        new("set the same value", static n => InWindow(n, static (_, _, borders) => () => { foreach (var b in borders) b.Height = 5; })),
        new("set a value a listener hears", static n => InWindow(n, static (_, _, borders) =>
        {
            foreach (var b in borders) b.PropertyChanged += static (_, _) => s_sink++;
            return () => { s_value++; foreach (var b in borders) b.Width = 10 + s_value % 50; };
        })),
        new("set an enumeration", static n => InWindow(n, static (_, _, borders) => () => { s_value++; foreach (var b in borders) b.HorizontalAlignment = (s_value & 1) == 0 ? HorizontalAlignment.Left : HorizontalAlignment.Right; })),
        new("set a brush", static n => InWindow(n, static (_, _, borders) => () => { s_value++; foreach (var b in borders) b.Background = (s_value & 1) == 0 ? Brushes.Red : Brushes.Blue; })),
        new("set a text", static n => Texts(n, static (text, value) => text.Text = value)),
        new("set a value, and take it away", static n => InWindow(n, static (_, _, borders) => () => { foreach (var b in borders) { b.MinWidth = 1; b.ClearValue(Layoutable.MinWidthProperty); } })),
        new("set a brush, and take it away", static n => InWindow(n, static (_, _, borders) => () => { foreach (var b in borders) { b.Background = Brushes.Red; b.ClearValue(Border.BackgroundProperty); } })),
        new("set a text, and take it away", static n => Texts(n, static (text, value) => { text.Text = value; text.ClearValue(TextBlock.TextProperty); })),
        new("set a brush as a current value", static n => InWindow(n, static (_, _, borders) => () => { s_value++; foreach (var b in borders) b.SetCurrentValue(Border.BackgroundProperty, (s_value & 1) == 0 ? Brushes.Red : Brushes.Blue); })),
        new("a state of the theme, where the application has set the value it gives", static n =>
        {
            var buttons = Enumerable.Range(0, n).Select(static _ => new Button { Width = 10, Height = 5, RenderTransform = new ScaleTransform(1, 1) }).ToArray();
            var (window, _) = Show(buttons);
            foreach (var b in buttons) b.PropertyChanged += static (_, _) => s_sink++;
            return (() => { s_value++; foreach (var b in buttons) ((IPseudoClasses)b.Classes).Set(":pressed", (s_value & 1) == 0); }, window.Close);
        }),
        new("read a value that is set", static n => InWindow(n, static (_, _, borders) => () => { foreach (var b in borders) s_sink += b.Width; })),
        new("read a value that is not set", static n => InWindow(n, static (_, _, borders) => () => { foreach (var b in borders) s_sink += b.MinHeight; })),
        new("read a value that is inherited", static n => InWindow(n, static (window, _, borders) => { window.FontSize = 15; return () => { foreach (var b in borders) s_sink += TextElement.GetFontSize(b); }; })),
        new("read the bounds", static n => InWindow(n, static (_, _, borders) => () => { foreach (var b in borders) s_sink += b.Bounds.Width; })),
        new("inherit a value", static n => InWindow(n, static (window, _, _) => () => { s_value++; window.FontSize = 12 + s_value % 20; })),
        new("an item more in a row of a tree, where as many others are selected", static n =>
        {
            var (selected, other) = (new TreeViewItem { ItemsSource = Enumerable.Range(0, n).Select(static i => $"{i}").ToArray(), IsExpanded = true }, new TreeViewItem());
            var tree = new TreeView { SelectionMode = SelectionMode.Multiple, Items = { selected, other } };
            var (window, _) = Show([tree]);
            foreach (var one in selected.ItemsSource!) tree.SelectedItems.Add(one);
            var items = new System.Collections.ObjectModel.ObservableCollection<string>();
            other.ItemsSource = items;
            return new(() => { for (int i = 0; i < n; i++) items.Add("more"); }, window.Close) { Before = items.Clear };
        }),
        new("an item more that a tree selects, where as many others are selected", static n =>
        {
            var all = Enumerable.Range(0, 2 * n).Select(static i => $"{i}").ToArray();
            var tree = new TreeView { SelectionMode = SelectionMode.Multiple, Items = { new TreeViewItem { ItemsSource = all, IsExpanded = true } } };
            var (window, _) = Show([tree]);
            void Select(int from) { for (int i = from; i < from + n; i++) tree.SelectedItems.Add(all[i]); }
            return new(() => Select(n), window.Close) { Before = () => { tree.SelectedItems.Clear(); Select(0); } };
        }),
        new("use a row again, for each of its cells", static n => Rows(n, 10, true, new Named("one"), new Named("other"))),
        new("another data context, for each who hears it", static n => Rows(n, n, false, new Named("one"), new Named("other"))),
        new("a text as another data context, for each who hears it", static n => Rows(n, n, false, "one", "other")),
        new("a class that turns three values on or off", static n => InWindow(n, static (window, _, borders) =>
        {
            window.Styles.Add(new Style(static x => x.OfType<Border>().Class("big")) { Setters = { new Setter(Layoutable.MinWidthProperty, 20d), new Setter(Layoutable.MinHeightProperty, 20d), new Setter(Visual.OpacityProperty, .5) } });
            Dispatcher.UIThread.RunJobs();
            return () => { s_value++; foreach (var b in borders) b.Classes.Set("big", (s_value & 1) == 0); };
        })),
        new("attach an element, and take it away", static n => Attach(n)),
        new("attach an element a style gives two values, and take it away", static n => Attach(n, new Setter(Layoutable.WidthProperty, 20d), new Setter(Layoutable.HeightProperty, 20d))),
        new("attach an element a style gives a brush, and take it away", static n => Attach(n, new Setter(Border.BackgroundProperty, Brushes.Red))),
        new("find a resource of the window from an element", static n => InWindow(n, static (window, _, borders) =>
        {
            window.Resources["there"] = Brushes.Red;
            return () => { foreach (var b in borders) if (b.TryFindResource("there", b.ActualThemeVariant, out object? found)) s_sink++; };
        })),
        new("a brush from the variant, at another one", static n => InWindow(n, static (window, _, borders) =>
        {
            Follow(window);
            window.Resources.ThemeDictionaries[ThemeVariant.Light] = new ResourceDictionary { ["paint"] = Brushes.White };
            window.Resources.ThemeDictionaries[ThemeVariant.Dark] = new ResourceDictionary { ["paint"] = Brushes.Black };
            Dispatcher.UIThread.RunJobs();
            return Painted(borders, () => { s_value++; window.RequestedThemeVariant = (s_value & 1) == 0 ? ThemeVariant.Light : ThemeVariant.Dark; });
        })),
        new("a brush that is a resource, replaced", static n => InWindow(n, static (window, _, borders) =>
        {
            window.Resources["paint"] = Brushes.Red;
            Follow(window);
            Dispatcher.UIThread.RunJobs();
            return Painted(borders, () => { s_value++; window.Resources["paint"] = (s_value & 1) == 0 ? Brushes.White : Brushes.Black; });
        })),
        new("a binding to a number, updated", static n => InWindow(n, static (_, _, borders) =>
        {
            var models = borders.Select(static _ => new Model()).ToArray();
            for (int i = 0; i < borders.Length; i++) { borders[i].DataContext = models[i]; borders[i].Bind(Layoutable.WidthProperty, new Binding("Size")); }
            Dispatcher.UIThread.RunJobs();
            return () => { s_value++; foreach (var m in models) m.Size = 10 + s_value % 50; };
        })),
        new("a binding to a text, updated", static n =>
        {
            var models = Enumerable.Range(0, n).Select(static _ => new Model()).ToArray();
            var (window, _) = Show(models.Select(static m => { var t = new TextBlock { DataContext = m }; t.Bind(TextBlock.TextProperty, new Binding("Name")); return t; }));
            return (() => { s_value++; foreach (var m in models) m.Name = (s_value & 1) == 0 ? "one" : "two"; }, window.Close);
        }),
        new("lay out after one of a hundred changed", static n => InWindow(n, static (window, _, borders) => () => { s_value++; for (int i = 0; i < borders.Length; i += 100) borders[i].Height = 5 + s_value % 7; window.UpdateLayout(); })),
        new("lay out after all changed", static n => InWindow(n, static (window, _, borders) => () => { s_value++; foreach (var b in borders) b.Height = 5 + s_value % 7; window.UpdateLayout(); })),
        new("lay out a panel of an application after one of a hundred changed", static n =>
        {
            var borders = Borders(n);
            var panel = new Pile();
            panel.Children.AddRange(borders);
            var window = new Window { Width = 800, Height = 600, Content = panel };
            window.Show();
            Dispatcher.UIThread.RunJobs();
            return (() => { s_value++; for (int i = 50; i < n; i += 100) borders[i].Height = 5 + s_value % 7; window.UpdateLayout(); }, window.Close);
        }),
        new("post jobs to the thread of the interface, and run them", static n => new Case(() =>
        {
            for (int i = 0; i < n; i++) Dispatcher.UIThread.Post(static () => s_value++);
            Dispatcher.UIThread.RunJobs();
        }, static () => { })),
        new("post jobs of two priorities in turns, and run them", static n => new Case(() =>
        {
            for (int i = 0; i < n; i++) Dispatcher.UIThread.Post(static () => s_value++, i % 2 == 0 ? DispatcherPriority.Normal : DispatcherPriority.Background);
            Dispatcher.UIThread.RunJobs();
        }, static () => { })),
        new("a timer ticks", static n =>
        {
            int left = 0;
            var timer = new DispatcherTimer(DispatcherPriority.Normal);
            timer.Tick += (_, _) => { if (--left == 0) timer.Stop(); };
            return (() => { left = n; timer.Start(); Dispatcher.UIThread.RunJobs(); if (left != 0) throw new InvalidOperationException("The timer did not tick."); }, timer.Stop);
        }),
        new("start a timer again, and stop it", static n =>
        {
            var timer = new DispatcherTimer(DispatcherPriority.Normal) { Interval = TimeSpan.FromMinutes(1) };
            return (() => { for (int i = 0; i < n; i++) { timer.Start(); timer.Stop(); } }, timer.Stop);
        }),
        new("await a job on the thread of the interface", static n => new Case(() =>
        {
            static async Task Wait(int times) { for (int i = 0; i < times; i++) await Dispatcher.UIThread.InvokeAsync(static () => s_value++); }
            var work = Wait(n);
            Dispatcher.UIThread.RunJobs();
            if (!work.IsCompletedSuccessfully) throw new InvalidOperationException("The jobs did not run.");
        }, static () => { })),
        new("bring an item of a list into view", static n =>
        {
            var list = new ListBox { ItemsSource = Enumerable.Range(0, 100 * n).Select(static i => $"item {i}").ToList(), Width = 300, Height = 300 };
            var (window, _) = Show([list]);
            return (() => { for (int i = 0; i < n / 10; i++) { s_value++; list.ScrollIntoView(s_value % n * 10); window.UpdateLayout(); } }, window.Close);
        }, .1),
        new("select an item of a list", static n =>
        {
            var list = new ListBox { ItemsSource = Enumerable.Range(0, 100 * n).Select(static i => $"item {i}").ToList() };
            return (() => { for (int i = 0; i < n; i++) list.SelectedIndex = ++s_value % (100 * n); }, static () => { });
        }),
        new("a window of 100,000 elements appears", static n =>
        {
            Window? shown = null;
            return new Case(() =>
            {
                var rows = Enumerable.Range(0, n / 10).Select(row =>
                {
                    var panel = new StackPanel { Orientation = Orientation.Horizontal };
                    for (int i = 0; i < 500; i++) panel.Children.Add(new Border { Width = 40, Height = 12, Background = Brushes.Gray, Child = new TextBlock { Text = "tile" } });
                    return panel;
                });
                (shown, _) = Show(rows);
            }, () => shown?.Close()) { Before = () => { shown?.Close(); shown = null; Dispatcher.UIThread.RunJobs(); GC.Collect(); GC.WaitForPendingFinalizers(); GC.Collect(); } };
        }, 100) { IsAlone = true },
        new("show a window and close it", static n =>
        {
            return (() => { for (int i = 0; i < n / 10; i++) { var (window, _) = Show(Borders(10)); window.Close(); Dispatcher.UIThread.RunJobs(); } }, static () => { });
        }, .1),
    ];
}
