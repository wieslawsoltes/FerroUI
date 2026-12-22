using System;
using System.Collections.Generic;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Primitives.PopupPositioning;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.Threading;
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
        var window = new Window { Width = 400, Height = 300, Content = button };
        window.Show();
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
        popup.IsOpen = true;
        Dispatcher.UIThread.RunJobs();
        Assert(seen.Count > 0 && seen[^1] is { Size: { Width: 30, Height: 25 }, Area: { Width: 60, Height: 20 } } last && ReferenceEquals(last.Target, button), $"The function gets the size, the target and its area, got {Told()}");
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
}
