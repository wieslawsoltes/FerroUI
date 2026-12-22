using System;
using System.Collections.Generic;
using Avalonia.Controls;
using Avalonia.Controls.Platform;
using Avalonia.Headless;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Threading;

namespace FerroUI.Avalonia.Tests;

/// <summary>The handler of the input of a menu: FerroUI has it, and an application gives a menu another or overrides its members.</summary>
internal static partial class Program
{
    /// <summary>A handler that says what it is called for, and leaves a key of its own to nobody.</summary>
    private sealed class NotingHandler(bool isContextMenu, Action<Action, TimeSpan> delay) : DefaultMenuInteractionHandler(isContextMenu, null, delay)
    {
        public readonly List<string> Seen = [];
        public Key Kept = Key.None;

        protected override void KeyDown(object? sender, KeyEventArgs e)
        {
            Seen.Add($"key {e.Key} at {(sender as Control)?.Name}");
            if (e.Key == Kept) e.Handled = true;
            else base.KeyDown(sender, e);
        }

        protected override void PointerEntered(object? sender, RoutedEventArgs e)
        {
            Seen.Add($"entered {((e.Source as MenuItem)?.Header)}");
            base.PointerEntered(sender, e);
        }

        protected override void RootPointerPressed(object? sender, PointerPressedEventArgs e)
        {
            Seen.Add($"pressed at {sender?.GetType().Name}");
            base.RootPointerPressed(sender, e);
        }

        public void Press(Key key, Interactive source) => KeyDown(source, new KeyEventArgs { RoutedEvent = InputElement.KeyDownEvent, Key = key, Source = source });
    }

    /// <summary>A handler that is none of FerroUI.</summary>
    private sealed class PlainHandler : IMenuInteractionHandler
    {
        public MenuBase? Attached;
        public int Detached;
        public void Attach(MenuBase menu) => Attached = menu;
        public void Detach(MenuBase menu) { if (ReferenceEquals(menu, Attached)) Detached++; }
    }

    private sealed class HandledMenu(IMenuInteractionHandler handler) : Menu(handler)
    {
        protected override Type StyleKeyOverride => typeof(Menu);
        public IMenuInteractionHandler Handler => InteractionHandler;
    }

    private static void TestHandlersOfMenus()
    {
        var delayed = new List<(Action Run, TimeSpan After)>();
        var handler = new NotingHandler(false, (run, after) => delayed.Add((run, after)));
        var inner = new MenuItem { Header = "Deep", Items = { new MenuItem { Header = "Last" } } };
        var item = new MenuItem { Header = "File", Items = { new MenuItem { Header = "New" }, inner } };
        var menu = new HandledMenu(handler) { Name = "bar", Items = { item } };
        var window = new Window { Width = 300, Height = 200, Content = menu };
        Assert(ReferenceEquals(menu.Handler, handler), "The menu has the handler it was made with");
        window.Show();
        Dispatcher.UIThread.RunJobs();

        item.Focus();
        handler.Kept = Key.Down;
        window.KeyPress(Key.Down, RawInputModifiers.None, PhysicalKey.ArrowDown, null);
        Assert(!item.IsSubMenuOpen && handler.Seen.Contains("key Down at bar"), $"An override that takes the key keeps the menu closed, got {string.Join(", ", handler.Seen)}");
        handler.Kept = Key.None;
        window.KeyPress(Key.Down, RawInputModifiers.None, PhysicalKey.ArrowDown, null);
        Assert(item.IsSubMenuOpen, "base opens the menu of the item");

        // What is over an item for a while opens its menu: the function of the application has it run.
        var previous = DefaultMenuInteractionHandler.MenuShowDelay;
        DefaultMenuInteractionHandler.MenuShowDelay = TimeSpan.FromMilliseconds(125);
        Assert(DefaultMenuInteractionHandler.MenuShowDelay == TimeSpan.FromMilliseconds(125), $"The delay is {DefaultMenuInteractionHandler.MenuShowDelay}");
        inner.RaiseEvent(new RoutedEventArgs(MenuItem.PointerEnteredItemEvent));
        Assert(handler.Seen.Contains("entered Deep") && delayed is [{ After.TotalMilliseconds: 125 }], $"The function gets what opens the menu, got {delayed.Count} of {string.Join(", ", handler.Seen)}");
        Assert(!inner.IsSubMenuOpen, "The menu waits for the function");
        delayed[0].Run();
        Assert(inner.IsSubMenuOpen, "What the function runs opens the menu");
        DefaultMenuInteractionHandler.MenuShowDelay = previous;

        // An event an application makes itself.
        handler.Press(Key.Escape, inner);
        Assert(!item.IsSubMenuOpen, "Escape closes the menu of the parent");

        bool isRefused = false;
        try { handler.Attach(new Menu()); }
        catch (NotSupportedException) { isRefused = true; }
        Assert(isRefused, "A handler has one menu");
        try { _ = new Menu(null!); isRefused = false; }
        catch (ArgumentNullException e) { isRefused = e.ParamName == "interactionHandler"; }
        Assert(isRefused, "A menu needs a handler");

        window.Content = null;
        handler.Seen.Clear();
        window.Content = menu;
        Dispatcher.UIThread.RunJobs();
        window.MouseDown(new global::Avalonia.Point(150, 150), MouseButton.Left);
        Assert(handler.Seen.Contains("pressed at Window"), $"The handler hears the window again, got {string.Join(", ", handler.Seen)}");

        var plain = new PlainHandler();
        window.Content = new HandledMenu(plain) { Items = { new MenuItem { Header = "One" } } };
        Assert(plain is { Attached: { } attached, Detached: 0 } && ReferenceEquals(attached, window.Content), "A handler of any class is attached");
        window.Content = null;
        Assert(plain.Detached == 1, $"and detached once, not {plain.Detached} times");
        window.Close();
    }
}
