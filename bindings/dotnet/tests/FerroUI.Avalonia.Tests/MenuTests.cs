using System;
using System.Collections.Generic;
using System.Linq;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Platform;
using Avalonia.Controls.Primitives;
using Avalonia.Headless;
using Avalonia.Input;
using Avalonia.Input.Raw;
using Avalonia.Interactivity;
using Avalonia.LogicalTree;
using Avalonia.Threading;
using FerroUI.Avalonia.Interop;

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

    /// <summary>The raw input of an application, which hears what it is given.</summary>
    private sealed class OwnInput : IInputManager, IObservable<RawInputEventArgs>
    {
        private sealed class Heard(Action end) : IDisposable { public void Dispose() => end(); }
        public sealed class Any : RawInputEventArgs;

        public readonly List<IObserver<RawInputEventArgs>> Observers = [];
        public IObservable<RawInputEventArgs> PreProcess => this;
        public IObservable<RawInputEventArgs> Process => this;
        public IObservable<RawInputEventArgs> PostProcess => this;
        public void ProcessInput(RawInputEventArgs e) { foreach (var one in Observers.ToArray()) one.OnNext(e); }
        public IDisposable Subscribe(IObserver<RawInputEventArgs> observer) { Observers.Add(observer); return new Heard(() => Observers.Remove(observer)); }
    }

    private sealed class HearingHandler(IInputManager input) : DefaultMenuInteractionHandler(false, input, static (run, _) => run())
    {
        public readonly List<RawInputEventArgs> Seen = [];
        protected override void RawInput(RawInputEventArgs e) { Seen.Add(e); base.RawInput(e); }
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

        // The raw input of an application, for as long as the handler has a menu.
        var (input, raw) = (new OwnInput(), new OwnInput.Any());
        var hearing = new HearingHandler(input);
        input.ProcessInput(raw);
        window.Content = new HandledMenu(hearing) { Items = { new MenuItem { Header = "One" } } };
        input.ProcessInput(raw);
        Assert(hearing.Seen is [var seen] && ReferenceEquals(seen, raw), $"The handler of a menu hears the raw input, {hearing.Seen.Count} times");
        window.Content = null;
        input.ProcessInput(raw);
        Assert(hearing.Seen.Count == 1 && input.Observers.Count == 0, $"and none without a menu, {hearing.Seen.Count} times");
        window.Close();
    }

    /// <summary>The items FerroUI has for an object it made.</summary>
    private static unsafe object?[] ItemsInFerro(AvaloniaObject of)
    {
        var children = stackalloc TreeChild[32];
        var found = new object?[FerroImports.TreeChildren(FerroImports.ObjectAddress(of.FerroHandle), (int)FerroBelow.OwnItems, 0, children, 32)];
        for (int i = 0; i < found.Length; i++) found[i] = FerroElementBridge.ElementOfData(children[i].Data);
        return found;
    }

    /// <summary>FerroUI puts one more there.</summary>
    private static unsafe void PutInFerro(AvaloniaObject of, int at, AvaloniaObject one)
    {
        void* place = FerroImports.ObjectAddress(one.FerroHandle);
        FerroNative.Check(FerroImports.TreeChange(FerroImports.ObjectAddress(of.FerroHandle), (int)FerroBelow.OwnItems, at, null, 0, &place, 1));
    }

    /// <summary>A menu and the items of a control that a theme gives are made by FerroUI: .NET has the same ones, and each side sees what the other one changes.</summary>
    private static void TestItemsOfATheme()
    {
        string said = ItemsOfATheme.Say();
        Assert(said == ItemsOfATheme.Expected, $"The items of a theme are other ones, it says\n{said}");

        // What FerroUI has at each step, and what it changes itself.
        var box = new TextBox { Text = "text", Width = 200 };
        var window = new Window { Width = 600, Height = 500, Content = box };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        var menu = (MenuFlyout)box.ContextFlyout!;
        void BothHave(int count, string when)
        {
            // What is no element is an item of .NET alone.
            var (ofFerro, elements) = (ItemsInFerro(menu), menu.Items.Where(static item => item is AvaloniaObject));
            Assert(menu.Items.Count == count && elements.SequenceEqual(ofFerro), $"{when} .NET has {menu.Items.Count} items, and FerroUI {ofFerro.Length}, or others");
        }
        BothHave(3, "At first");
        var (own, other) = (new MenuItem { Header = "Own" }, new MenuItem { Header = "Other" });
        menu.Items.Insert(1, own);
        BothHave(4, "After .NET put one in");
        PutInFerro(menu, 0, other);
        BothHave(5, "After FerroUI put one in");
        Assert(menu.Items[0] == other && menu.Items[2] == own, "Each is where it was put");
        box.RaiseEvent(new ContextRequestedEventArgs());
        Dispatcher.UIThread.RunJobs();
        var presenter = own.FindLogicalAncestorOfType<MenuFlyoutPresenter>();
        Assert(menu.IsOpen && presenter is not null && presenter.GetRealizedContainers().SequenceEqual(menu.Items), "The menu shows them all, in their order");
        menu.Items.Remove(other);
        menu.Items.Insert(0, "said");
        BothHave(5, "With a text");
        PutInFerro(menu, 1, other);
        BothHave(6, "With a text, and one more of FerroUI");
        Assert(menu.Items[2] == other && menu.Items[3] == own, "Beside a text one of FerroUI finds its place");
        menu.Items.RemoveAt(0);
        menu.Items.Remove(own);
        menu.Items.Remove(other);
        BothHave(3, "At last");
        menu.Hide();
        window.Close();
    }
}
