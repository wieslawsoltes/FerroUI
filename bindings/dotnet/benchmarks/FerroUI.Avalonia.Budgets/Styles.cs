using System;
using System.Collections.Generic;
using System.Linq;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Headless;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Styling;
using Avalonia.Threading;
using Avalonia.VisualTree;
using DynamicResource = Avalonia.Markup.Xaml.MarkupExtensions.DynamicResourceExtension;

namespace FerroUI.Avalonia.Budgets;

/// <summary>What styles do in an application with a theme. The engine of FerroUI has cases of the same names.</summary>
internal static partial class Operations
{
    /// <summary>The controls of a page: ten kinds in turn, as many of each as a form has.</summary>
    private static Control OfPage(int i) => (i % 10) switch
    {
        0 => new Border { Padding = new Thickness(2) },
        1 => new StackPanel(),
        2 or 3 or 4 => new TextBlock { Text = "A label" },
        5 or 6 => new Button { Content = "Press" },
        7 => new CheckBox { Content = "Choose" },
        8 => new TextBox { Text = "Some text" },
        _ => new ListBoxItem { Content = "An item" },
    };

    private static Control[] Made(int n, Func<int, Control> make) => Enumerable.Range(0, n).Select(make).ToArray();

    /// <summary>New controls that come into a window, or leave it.</summary>
    private static Case Come(int n, Func<int, Control> make, bool isLeaving)
    {
        var (window, panel) = Show([]);
        Control[] controls = [];
        void Attach() { panel.Children.AddRange(controls); window.UpdateLayout(); }
        void Clear() { panel.Children.Clear(); window.UpdateLayout(); }
        return isLeaving
            ? new(Clear, Close(window)) { Before = () => { controls = Made(n, make); Attach(); } }
            : new(Attach, Close(window)) { Before = () => { Clear(); controls = Made(n, make); } };
    }

    private static Action Close(Window window) => () => { window.Close(); Dispatcher.UIThread.RunJobs(); };

    /// <summary>A panel with a hundred small controls that are all seen, four panels deep.</summary>
    private static (Window Window, T[] Controls, Point[] Middles) Deep<T>() where T : Control, new()
    {
        var controls = Enumerable.Range(0, 100).Select(static _ => new T { Width = 60, Height = 40, MinWidth = 0, MinHeight = 0 }).ToArray();
        var wrap = new WrapPanel { Width = 600 };
        wrap.Children.AddRange(controls);
        var (window, _) = Show([new StackPanel { Children = { new Grid { Children = { new StackPanel { Children = { wrap } } } } } }]);
        return (window, controls, controls.Select(control => control.TranslatePoint(new Point(30, 20), window)!.Value).ToArray());
    }

    /// <summary>Something that turns on or off: the turn back is not timed.</summary>
    private static Case Turn(Action on, Action off, Action end, bool isOn) => new(isOn ? on : off, end) { Before = isOn ? off : on };

    private static Case Class(int n, bool isAdded)
    {
        var borders = Borders(n);
        var (window, _) = Show(borders);
        window.Styles.Add(new Style(static x => x.OfType<Border>().Class("big")) { Setters = { new Setter(Layoutable.MinWidthProperty, 20d), new Setter(Layoutable.MinHeightProperty, 20d), new Setter(Visual.OpacityProperty, .5) } });
        Dispatcher.UIThread.RunJobs();
        return Turn(() => { foreach (var b in borders) b.Classes.Add("big"); }, () => { foreach (var b in borders) b.Classes.Remove("big"); }, Close(window), isAdded);
    }

    private static Case Disable(int n, bool isEnabled)
    {
        var (window, panel) = Show(Made(n, static i => i % 2 == 0 ? new Button { Content = "Press" } : new TextBox { Text = "Some text" }));
        return Turn(() => panel.IsEnabled = true, () => panel.IsEnabled = false, Close(window), isEnabled);
    }

    private static Case WholeStyle(int n, bool isAdded)
    {
        var (window, _) = Show(Made(n, static _ => new Border()));
        var style = new Style(static x => x.OfType<Border>()) { Setters = { new Setter(Layoutable.WidthProperty, 20d), new Setter(Layoutable.HeightProperty, 5d) } };
        return Turn(() => { window.Styles.Add(style); window.UpdateLayout(); }, () => { window.Styles.Remove(style); window.UpdateLayout(); }, Close(window), isAdded);
    }

    private static Case Local(int n, bool isSet)
    {
        var borders = Made(n, static _ => new Border());
        var (window, _) = Show(borders);
        window.Styles.Add(new Style(static x => x.OfType<Border>()) { Setters = { new Setter(Layoutable.WidthProperty, 20d), new Setter(Layoutable.HeightProperty, 5d) } });
        window.UpdateLayout();
        return Turn(() => { foreach (var b in borders) b.Width = 30; }, () => { foreach (var b in borders) b.ClearValue(Layoutable.WidthProperty); }, Close(window), isSet);
    }

    /// <summary>The page goes from one variant of the theme to the other, and is laid out.</summary>
    private static Case Variant(int n)
    {
        var (window, _) = Show(Made(n, OfPage));
        bool isDark = false;
        return new(() => { isDark = !isDark; window.RequestedThemeVariant = isDark ? ThemeVariant.Dark : ThemeVariant.Light; window.UpdateLayout(); }, Close(window));
    }

    /// <summary>Elements that come into a window whose style gives them something.</summary>
    private static Case Given(int n, params Setter[] setters)
    {
        var (window, panel) = Show([]);
        window.DataContext = new Model();
        window.Resources["paint"] = Brushes.Red;
        var style = new Style(static x => x.OfType<Border>());
        foreach (var setter in setters) style.Setters.Add(setter);
        window.Styles.Add(style);
        Control[] borders = [];
        return new(() => { panel.Children.AddRange(borders); window.UpdateLayout(); }, Close(window)) { Before = () => { panel.Children.Clear(); borders = Made(n, static _ => new Border()); } };
    }

    private static IEnumerable<Operation> Kind(string name, Func<Control> make)
    {
        yield return new("attach: " + name, n => Come(n / 10, _ => make(), isLeaving: false), .1);
        yield return new("detach: " + name, n => Come(n / 10, _ => make(), isLeaving: true), .1);
    }

    /// <summary>The cases of styles.</summary>
    public static readonly Operation[] Styles =
    [
        .. Kind("Border", static () => new Border()),
        .. Kind("TextBlock", static () => new TextBlock { Text = "A label" }),
        .. Kind("Button", static () => new Button { Content = "Press" }),
        .. Kind("TextBox", static () => new TextBox { Text = "Some text" }),
        .. Kind("CheckBox", static () => new CheckBox { Content = "Choose" }),
        .. Kind("Slider", static () => new Slider()),
        .. Kind("ComboBox", static () => new ComboBox()),
        new("attach: a page of 1,000", static n => Come(n, OfPage, isLeaving: false)),
        new("detach: a page of 1,000", static n => Come(n, OfPage, isLeaving: true)),
        new("pointer: over a button", static n =>
        {
            var (window, _, middles) = Deep<Button>();
            return new(() => { for (int i = 0; i < n / 10; i++) window.MouseMove(middles[++s_value % 100]); }, Close(window));
        }, .1),
        new("pointer: press and release a button", static n =>
        {
            var (window, _, middles) = Deep<Button>();
            window.MouseMove(middles[0]);
            return new(() => { for (int i = 0; i < n / 10; i++) { window.MouseDown(middles[0], MouseButton.Left); window.MouseUp(middles[0], MouseButton.Left); } }, Close(window));
        }, .1),
        new("focus: the next text box", static n =>
        {
            var (window, boxes, _) = Deep<TextBox>();
            return new(() => { for (int i = 0; i < n / 10; i++) boxes[++s_value % 100].Focus(); }, Close(window));
        }, .1),
        new("select: the next item", static n =>
        {
            var list = new ListBox { ItemsSource = Enumerable.Range(0, 100).Select(static i => $"item {i}").ToList(), Width = 300, Height = 400 };
            var (window, _) = Show([list]);
            return new(() => { for (int i = 0; i < n / 10; i++) { list.SelectedIndex = ++s_value % 8; window.UpdateLayout(); } }, Close(window));
        }, .1),
        new("disable: a panel of 1000", static n => Disable(n, isEnabled: false)),
        new("enable: a panel of 1000", static n => Disable(n, isEnabled: true)),
        new("class: added", static n => Class(n, isAdded: true)),
        new("class: removed", static n => Class(n, isAdded: false)),
        new("recycle: a page of a list", static n =>
        {
            var list = new ListBox { ItemsSource = Enumerable.Range(0, 100_000).Select(static i => $"item {i}").ToList(), Width = 300, Height = 400 };
            var (window, _) = Show([list]);
            var scroll = list.GetVisualDescendants().OfType<ScrollViewer>().First();
            int page = 0;
            // Ten containers for each page, about as many as are seen.
            return new(() => { for (int i = 0; i < n / 100; i++) { scroll.Offset = new Vector(0, 400 * (++page % 1000)); window.UpdateLayout(); } }, Close(window));
        }, .1),
        new("variant: light to dark, 1,000", static n => Variant(n)),
        new("variant: light to dark, 10,000", static n => Variant(10 * n), 10),
        new("style: added to the window", static n => WholeStyle(n, isAdded: true)),
        new("style: removed from the window", static n => WholeStyle(n, isAdded: false)),
        new("value: by two numbers", static n => Given(n, new Setter(Layoutable.WidthProperty, 20d), new Setter(Layoutable.HeightProperty, 5d))),
        new("value: by a binding", static n => Given(n, new Setter(Layoutable.WidthProperty, new Binding("Size")))),
        new("value: by a template", static n => Given(n, new Setter(Decorator.ChildProperty, new FuncTemplate<Control>(static () => new Panel())))),
        new("value: by a brush", static n => Given(n, new Setter(Border.BackgroundProperty, Brushes.Red))),
        new("value: by a dynamic resource", static n => Given(n, new Setter(Border.BackgroundProperty, new DynamicResource("paint")))),
        new("local: a value over a style", static n => Local(n, isSet: true)),
        new("local: cleared", static n => Local(n, isSet: false)),
    ];
}
