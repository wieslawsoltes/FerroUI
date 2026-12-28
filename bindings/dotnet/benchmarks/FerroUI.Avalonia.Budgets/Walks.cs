using System;
using System.Linq;
using Avalonia;
using Avalonia.Collections;
using Avalonia.Controls;
using Avalonia.Controls.Presenters;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.LogicalTree;
using Avalonia.Threading;
using Avalonia.VisualTree;

namespace FerroUI.Avalonia.Budgets;

/// <summary>What an application reads of the trees of a window: the ways up and down, and what holds for an element and those above it. And what it makes, from
/// one element to the window of a whole program.</summary>
internal static partial class Operations
{
    /// <summary>A window with rows of ten borders, and in the last place what is looked for. All are laid out.</summary>
    private static (Window Window, Border[] Borders) Rows(int n)
    {
        var borders = Borders(n);
        var (window, _) = Show(Enumerable.Range(0, n / 10).Select(row =>
        {
            var panel = new StackPanel();
            for (int i = 0; i < 10; i++) panel.Children.Add(borders[row * 10 + i]);
            return new Border { Child = panel };
        }).Append<Control>(new Canvas()));
        return (window, borders);
    }

    private static Case InRows(int n, Func<Window, Border[], Action> run)
    {
        var (window, borders) = Rows(n);
        return new(run(window, borders), Close(window));
    }

    /// <summary>Reads what controls of a class found out themselves.</summary>
    private static Case Reading<T>(int n, Action<T> read) where T : Control, new()
    {
        var controls = Enumerable.Range(0, n).Select(static _ => new T()).ToArray();
        var (window, _) = Show(controls);
        return new(() => { foreach (var control in controls) read(control); }, Close(window));
    }

    /// <summary>A window nobody went through yet, each time another one: a page of controls, whose templates have parts no program made.</summary>
    private static Case InNewWindow(int n, Action<Window> run, Func<int, Control>? make = null)
    {
        Window? window = null;
        void End() { window?.Close(); window = null; Dispatcher.UIThread.RunJobs(); }
        return new(() => run(window!), End) { Before = () => { End(); (window, _) = Show(Made(n / 10, make ?? OfPage)); } };
    }

    /// <summary>All a program does that reads its page: it makes the controls and shows them, and goes through them once.</summary>
    private static Case OpenAndRead(int n)
    {
        Window? window = null;
        void End() { window?.Close(); window = null; Dispatcher.UIThread.RunJobs(); }
        return new(() => { (window, _) = Show(Made(n / 10, OfPage)); foreach (var below in window.GetVisualDescendants()) s_sink++; }, End) { Before = End };
    }

    /// <summary>Goes down each page of a new window, which has ten controls each, and stops before the end.</summary>
    private static Case InNewPages(int n, Action<Control> run)
        => InNewWindow(n, window => { foreach (var page in ((Panel)window.Content!).Children) run(page); }, static _ => { var page = new StackPanel(); page.Children.AddRange(Made(10, OfPage)); return page; });

    /// <summary>Elements nobody shows, which a collection finds.</summary>
    private static Case New<T>(int n, Func<T> make) where T : Control
    {
        var made = new T[n];
        return new(() => { for (int i = 0; i < n; i++) made[i] = make(); }, () => Array.Clear(made));
    }

    /// <summary>The window of a program as many are: a menu, a list with a search, and fields for what is selected.</summary>
    private static Window OfProgram(Model[] all)
    {
        var menu = new Menu { ItemsSource = (Control[])[new MenuItem { Header = "_File", ItemsSource = (Control[])[new MenuItem { Header = "_New..." }, new MenuItem { Header = "_Remove" }, new Separator(), new MenuItem { Header = "_Quit" }] }] };
        var status = new TextBlock { Margin = new Thickness(12, 4), FontSize = 12, Opacity = .7, Text = "200 of 200" };
        var search = new TextBox { Margin = new Thickness(0, 0, 0, 8) };
        var list = new ListBox
        {
            ItemsSource = all,
            SelectedIndex = 0,
            ItemTemplate = new FuncDataTemplate<Model>(static (_, _) => new StackPanel
            {
                Children = { new TextBlock { [!TextBlock.TextProperty] = new Binding("Name") }, new TextBlock { FontSize = 12, Opacity = .7, [!TextBlock.TextProperty] = new Binding("Name") } },
            }),
        };
        var fields = new StackPanel { Margin = new Thickness(12), Spacing = 8, DataContext = all[0] };
        fields.Children.Add(new Border { Width = 96, Height = 96, CornerRadius = new CornerRadius(48), ClipToBounds = true, HorizontalAlignment = HorizontalAlignment.Left });
        foreach (var name in (string[])["Name", "Mail", "Phone"])
        {
            fields.Children.Add(new TextBlock { Text = name });
            fields.Children.Add(new TextBox { [!TextBox.TextProperty] = new Binding("Name") });
        }
        fields.Children.Add(new CheckBox { Content = "Favorite" });
        Grid.SetColumn(fields, 1);
        DockPanel.SetDock(menu, Dock.Top);
        DockPanel.SetDock(status, Dock.Bottom);
        DockPanel.SetDock(search, Dock.Top);
        var content = new Grid { ColumnDefinitions = new ColumnDefinitions("260,*"), Children = { new DockPanel { Margin = new Thickness(12), Children = { search, list } }, fields } };
        return new Window { Width = 760, Height = 480, Content = new DockPanel { Children = { menu, status, content } } };
    }

    /// <summary>Elements whose value comes from a model, at the priority of a style.</summary>
    private static Case Bound(int n, Func<Model, Border[], Action> run) => InRows(n, (_, borders) =>
    {
        var model = new Model();
        foreach (var b in borders) b.Bind(Layoutable.MinWidthProperty, new Binding("Size") { Source = model, Priority = BindingPriority.Style });
        return run(model, borders);
    });

    /// <summary>All operations, some of which are in more than one group.</summary>
    public static Operation[] Every => [.. new[] { All, Styles, s_walks, s_uses, s_media }.SelectMany(static group => group).DistinctBy(static one => one.Name)];

    /// <summary>Whether the program draws with Skia: it does the operations that need that then, and no others.</summary>
    public static bool IsDrawn { get; set; }

    /// <summary>Those with a text in their name, which is the whole name where the text ends with <c>$</c>; with <c>|</c> between several texts, those of each.</summary>
    public static Operation[] Find(string? text) => [.. Every.Where(one => one.IsDrawn == IsDrawn && (text is null || text.Split('|').Any(part => IsNamed(one.Name, part))))];

    private static bool IsNamed(string name, string text) =>
        name.Contains(text, StringComparison.OrdinalIgnoreCase) || text.EndsWith('$') && name.Equals(text[..^1], StringComparison.OrdinalIgnoreCase);

    private static readonly Operation[] s_walks =
    [
        new("walk: the visual parent", static n => InRows(n, static (_, borders) => () => { foreach (var b in borders) if (b.GetVisualParent() != null) s_sink++; })),
        new("walk: the parent", static n => InRows(n, static (_, borders) => () => { foreach (var b in borders) if (b.Parent != null) s_sink++; })),
        new("walk: the window of an element", static n => InRows(n, static (_, borders) => () => { foreach (var b in borders) if (TopLevel.GetTopLevel(b) != null) s_sink++; })),
        new("walk: up to the window, all above", static n => InRows(n, static (_, borders) => () => { foreach (var b in borders) foreach (var above in b.GetVisualAncestors()) s_sink++; })),
        new("walk: up to the window, by type", static n => InRows(n, static (_, borders) => () => { foreach (var b in borders) if (b.FindAncestorOfType<Window>() != null) s_sink++; })),
        new("walk: up to the window, by type in the logical tree", static n => InRows(n, static (_, borders) => () => { foreach (var b in borders) if (b.FindLogicalAncestorOfType<Window>() != null) s_sink++; })),
        new("walk: down a page for the first time, for each control", static n => InNewWindow(n, static window => { foreach (var below in window.GetVisualDescendants()) s_sink++; }), .1),
        new("walk: a page is made, shown and gone through, for each control", static n => OpenAndRead(n), .1),
        new("walk: ten elements down a page for the first time", static n => InNewPages(n, static page => { int left = 10; foreach (var below in page.GetVisualDescendants()) { s_sink++; if (--left == 0) break; } }), .1),
        new("walk: down a page for the first time, to the first of a type", static n => InNewPages(n, static page => { if (page.GetVisualDescendants().OfType<ContentPresenter>().FirstOrDefault() != null) s_sink++; }), .1),
        new("walk: down a window again", static n => InRows(n, static (window, _) => () => { foreach (var below in window.GetVisualDescendants()) s_sink++; })),
        new("walk: down a window again, in the logical tree", static n => InRows(n, static (window, _) => () => { foreach (var below in window.GetLogicalDescendants()) s_sink++; })),
        new("walk: the children of an element", static n => InRows(n, static (_, borders) => () => { foreach (var b in borders) foreach (var child in b.GetVisualChildren()) s_sink++; })),
        new("walk: down a page for the first time, by type, for each control", static n => InNewWindow(n, static window => { if (window.FindDescendantOfType<Canvas>() != null) s_sink++; }), .1),
        new("walk: down a window, by type", static n => InRows(n, static (window, _) => () => { if (window.FindDescendantOfType<Canvas>() != null) s_sink++; })),
        new("walk: effectively visible", static n => InRows(n, static (_, borders) => () => { foreach (var b in borders) if (b.IsEffectivelyVisible) s_sink++; })),
        new("walk: effectively enabled", static n => InRows(n, static (_, borders) => () => { foreach (var b in borders) if (b.IsEffectivelyEnabled) s_sink++; })),
        new("walk: the pointer is over it", static n => InRows(n, static (_, borders) => () => { foreach (var b in borders) if (b.IsPointerOver) s_sink++; })),
        new("walk: whether the window is above", static n => InRows(n, static (window, borders) => () => { foreach (var b in borders) if (window.IsVisualAncestorOf(b)) s_sink++; })),
        new("walk: what has two elements in it", static n => InRows(n, static (_, borders) => () => { var last = borders[^1]; foreach (var b in borders) if (b.FindCommonVisualAncestor(last) != null) s_sink++; })),
        new("items that are controls leave in another order than they came", static n =>
        {
            var (items, borders) = (new AvaloniaList<Border>(), Borders(n));
            var (window, _) = Show([new ItemsControl { ItemsSource = items }]);
            return new(() => { items.AddRange(borders[(n / 2)..]); items.InsertRange(0, borders[..(n / 2)]); items.RemoveRange(0, n); }, Close(window));
        }),
        new("make a control", static n => New(n, static () => new Control())),
        new("make a text block", static n => New(n, static () => new TextBlock())),
        new("make a button", static n => New(n, static () => new Button())),
        new("make the window of a program, show it and close it", static n =>
        {
            var all = Enumerable.Range(1, 200).Select(static i => new Model { Name = $"Person {i:000}" }).ToArray();
            return new(() => { for (int i = 0; i < n / 100; i++) { var window = OfProgram(all); window.Show(); window.UpdateLayout(); Close(window)(); } }, static () => { });
        }, .01),
        new("bind: a stronger value over a bound one, and away again", static n => Bound(n, static (_, borders) => () => { foreach (var b in borders) b.SetValue(Layoutable.MinWidthProperty, 20d, BindingPriority.StyleTrigger)!.Dispose(); })),
        new("bind: the model changes under a stronger value", static n => Bound(n, static (model, borders) =>
        {
            foreach (var b in borders) b.SetValue(Layoutable.MinWidthProperty, 20d, BindingPriority.StyleTrigger);
            return () => model.Size = ++s_value % 50;
        })),
        new("read: what a scroll viewer shows", static n => Reading<ScrollViewer>(n, static viewer => { if (viewer.Viewport.Width <= viewer.Extent.Width) s_sink++; })),
        new("read: whether a button is pressed", static n => Reading<Button>(n, static button => { if (!button.IsPressed) s_sink++; })),
    ];
}
