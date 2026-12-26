using System;
using System.Collections.Generic;
using System.Linq;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Data.Converters;
using Avalonia.Headless;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.Threading;
using Avalonia.VisualTree;

namespace FerroUI.Avalonia.Budgets;

/// <summary>What somebody does with an application, whose view models hear of it: each is one turn of an input or of a control, with what follows from it.</summary>
internal static partial class Operations
{
    /// <summary>A window with one thing, which is done to it <c>n / 10</c> times, each time with the layout after it.</summary>
    private static Case Use<T>(int n, T control, Func<Window, T, Point, Action> make) where T : Control
    {
        var (window, _) = Show([control]);
        window.DataContext = new Model { Size = 20 };
        Dispatcher.UIThread.RunJobs();
        var once = make(window, control, control.TranslatePoint(new Point(control.Bounds.Width / 2, control.Bounds.Height / 2), window)!.Value);
        return new(() => { for (int i = 0; i < n / 10; i++) { s_value++; once(); window.UpdateLayout(); } }, Close(window));
    }

    /// <summary>What an application has in its window: a list of rows with a box, a name and a value, and beside it what the model has as well. <c>Turn</c> is
    /// one frame of it: the pointer moves over the rows, ten values the rows show change in the model, and the layout runs. In every fourth frame the wheel
    /// turns the list by a notch or back, in the next one a character is typed, then a button is pressed, and then another row is chosen.</summary>
    private static Case Frame(int n)
    {
        var models = Enumerable.Range(0, 1000).Select(static i => new Model { Name = $"row {i}", Size = i % 100 }).ToArray();
        var rows = new ListBox
        {
            ItemsSource = models,
            ItemTemplate = new FuncDataTemplate<Model>(static (_, _) => new StackPanel
            {
                Orientation = Orientation.Horizontal,
                Children =
                {
                    new CheckBox { [!Visual.IsVisibleProperty] = new Binding("Size") { Converter = s_isLarge } },
                    new TextBlock { Width = 120, [!TextBlock.TextProperty] = new Binding("Name") },
                    new ProgressBar { Width = 80, [!RangeBase.ValueProperty] = new Binding("Size") },
                },
            }, supportsRecycling: true),
        };
        var name = new TextBox { [!TextBox.TextProperty] = new Binding("Name") { Mode = BindingMode.TwoWay } };
        var button = new Button { Content = "Press" };
        button.Click += static (_, _) => s_sink++;
        var side = new StackPanel { Width = 200, Children = { button, name, new Slider { Maximum = 100, [!RangeBase.ValueProperty] = new Binding("Size") }, new TextBlock { [!TextBlock.TextProperty] = new Binding("Name") } } };
        DockPanel.SetDock(side, Dock.Right);
        var window = new Window { Width = 800, Height = 600, DataContext = new Model(), Content = new DockPanel { Children = { side, rows } } };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        name.Focus();
        var press = button.TranslatePoint(new Point(5, 5), window)!.Value;
        void Turn()
        {
            int at = s_value++;
            window.MouseMove(new Point(100 + at % 50, 50 + at * 7 % 500));
            for (int i = 0; i < 10; i++) models[(at + 2 * i) % 20].Size = (at + i) % 100;
            switch (at % 4)
            {
                case 0: window.MouseWheel(new Point(100, 300), new Vector(0, at % 8 == 0 ? -1 : 1)); break;
                case 1: if (at % 80 == 1) name.Clear(); window.KeyTextInput("a"); break;
                case 2: window.MouseDown(press, MouseButton.Left); window.MouseUp(press, MouseButton.Left); name.Focus(); break;
                default: rows.SelectedIndex = at / 4 % 20; break;
            }
            window.UpdateLayout();
        }
        return new(() => { for (int i = 0; i < n / 10; i++) Turn(); }, Close(window));
    }

    private static readonly FuncValueConverter<double, bool> s_isLarge = new(static size => size > 50);

    private static readonly Operation[] s_uses =
    [
        new("use: a frame of an application", Frame, .1),
        new("use: a character typed into a text of the model", static n => Use(n, new TextBox { Width = 200, [!TextBox.TextProperty] = new Binding("Name") { Mode = BindingMode.TwoWay } }, static (window, box, _) =>
        {
            box.Focus();
            return () => { if (s_value % 20 == 0) box.Clear(); window.KeyTextInput("a"); };
        }), .1),
        new("use: a button with a handler pressed", static n =>
        {
            var button = new Button { Content = "Press", Width = 100 };
            button.Click += static (_, _) => s_sink++;
            return Use(n, button, static (window, _, at) => () => { window.MouseDown(at, MouseButton.Left); window.MouseUp(at, MouseButton.Left); });
        }, .1),
        new("use: a press the window hears before and after the control", static n => Use(n, new Border { Width = 100, Height = 40, Background = global::Avalonia.Media.Brushes.Red }, static (window, _, at) =>
        {
            window.AddHandler(InputElement.PointerPressedEvent, static (_, e) => s_sink += e.GetPosition(null).X, RoutingStrategies.Tunnel | RoutingStrategies.Bubble);
            return () => { window.MouseDown(at, MouseButton.Left); window.MouseUp(at, MouseButton.Left); };
        }), .1),
        new("use: a choice of the model turned", static n =>
        {
            var box = new CheckBox { Content = "Choose", Width = 100 };
            box.IsCheckedChanged += static (_, _) => s_sink++;
            return Use(n, box, static (_, box, _) => () => box.IsChecked = (s_value & 1) == 0);
        }, .1),
        new("use: a slider of the model moved", static n => Use(n, new Slider { Width = 300, Maximum = 100, [!Slider.ValueProperty] = new Binding("Size") { Mode = BindingMode.TwoWay } }, static (window, _, at) =>
        {
            window.MouseDown(at, MouseButton.Left);
            return () => window.MouseMove(at + new Point(s_value % 100, 0));
        }), .1),
        new("use: a list turned by the wheel", static n =>
            Use(n, new ListBox { ItemsSource = Enumerable.Range(0, 100_000).Select(static i => $"item {i}").ToList(), Width = 300, Height = 400 }, static (window, _, at) =>
                () => window.MouseWheel(at, new Vector(0, s_value % 200 < 100 ? -1 : 1))), .1),
        new("use: a drop-down opened and closed", static n =>
            Use(n, new ComboBox { ItemsSource = Enumerable.Range(0, 8).Select(static i => $"item {i}").ToList(), Width = 200 }, static (_, box, _) =>
                () => { box.IsDropDownOpen = true; Dispatcher.UIThread.RunJobs(); box.IsDropDownOpen = false; Dispatcher.UIThread.RunJobs(); }), .1),
        new("use: another tab", static n =>
        {
            var tabs = new TabControl { Width = 400, Height = 300 };
            for (int i = 0; i < 3; i++) tabs.Items.Add(new TabItem { Header = $"tab {i}", Content = new StackPanel { Children = { new TextBlock { Text = "A label" }, new Button { Content = "Press" } } } });
            return Use(n, tabs, static (_, tabs, _) => () => tabs.SelectedIndex = s_value % 3);
        }, .1),
        new("use: an expander opened and closed", static n =>
            Use(n, new Expander { Header = "More", Width = 300, Content = new TextBlock { Text = "A label" } }, static (_, expander, _) => () => expander.IsExpanded = (s_value & 1) == 0), .1),
        new("use: an item added to a list and removed", static n =>
        {
            var items = new global::System.Collections.ObjectModel.ObservableCollection<string>(Enumerable.Range(0, 100).Select(static i => $"item {i}"));
            return Use(n, new ListBox { ItemsSource = items, Width = 300, Height = 400 }, (window, _, _) => () => { items.Insert(2, "new"); window.UpdateLayout(); items.RemoveAt(2); });
        }, .1),
    ];
}
