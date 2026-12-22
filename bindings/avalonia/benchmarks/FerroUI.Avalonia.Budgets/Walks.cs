using System;
using System.Linq;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.LogicalTree;
using Avalonia.Threading;
using Avalonia.VisualTree;

namespace FerroUI.Avalonia.Budgets;

/// <summary>What an application reads of the trees of a window: the ways up and down, and what holds for an element and those above it.</summary>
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
    private static Case InNewWindow(int n, Action<Window> run)
    {
        Window? window = null;
        void End() { window?.Close(); window = null; Dispatcher.UIThread.RunJobs(); }
        return new(() => run(window!), End) { Before = () => { End(); (window, _) = Show(Made(n / 10, OfPage)); } };
    }

    /// <summary>All operations, some of which are in more than one group.</summary>
    public static Operation[] Every => [.. new[] { All, Styles, s_walks, s_uses, s_media }.SelectMany(static group => group).DistinctBy(static one => one.Name)];

    private static readonly Operation[] s_walks =
    [
        new("walk: the visual parent", static n => InRows(n, static (_, borders) => () => { foreach (var b in borders) if (b.GetVisualParent() != null) s_sink++; })),
        new("walk: the parent", static n => InRows(n, static (_, borders) => () => { foreach (var b in borders) if (b.Parent != null) s_sink++; })),
        new("walk: the window of an element", static n => InRows(n, static (_, borders) => () => { foreach (var b in borders) if (TopLevel.GetTopLevel(b) != null) s_sink++; })),
        new("walk: up to the window, all above", static n => InRows(n, static (_, borders) => () => { foreach (var b in borders) foreach (var above in b.GetVisualAncestors()) s_sink++; })),
        new("walk: up to the window, by type", static n => InRows(n, static (_, borders) => () => { foreach (var b in borders) if (b.FindAncestorOfType<Window>() != null) s_sink++; })),
        new("walk: up to the window, by type in the logical tree", static n => InRows(n, static (_, borders) => () => { foreach (var b in borders) if (b.FindLogicalAncestorOfType<Window>() != null) s_sink++; })),
        new("walk: down a page for the first time, for each control", static n => InNewWindow(n, static window => { foreach (var below in window.GetVisualDescendants()) s_sink++; }), .1),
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
        new("read: what a scroll viewer shows", static n => Reading<ScrollViewer>(n, static viewer => { if (viewer.Viewport.Width <= viewer.Extent.Width) s_sink++; })),
        new("read: whether a button is pressed", static n => Reading<Button>(n, static button => { if (!button.IsPressed) s_sink++; })),
    ];
}
