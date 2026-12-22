using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Threading;

namespace FerroUI.Avalonia.Tests;

/// <summary>The events FerroUI raises are told from their first handler on, or where a class overrides the member that raises them.</summary>
internal static partial class Program
{
    /// <summary>A window that notes what is raised, before its handlers hear it.</summary>
    private sealed class NotingWindow : Window
    {
        public readonly List<string> Noted = [];
        public bool Stays;
        protected override Type StyleKeyOverride => typeof(Window);

        protected override void OnOpened(EventArgs e)
        {
            Noted.Add("opened");
            base.OnOpened(e);
        }

        protected override void OnResized(WindowResizedEventArgs e)
        {
            Noted.Add($"resized {e.ClientSize}");
            base.OnResized(e);
        }

        protected override void OnClosing(WindowClosingEventArgs e)
        {
            Noted.Add("closing");
            base.OnClosing(e);
            e.Cancel |= Stays;
        }

        protected override void OnClosed(EventArgs e)
        {
            Noted.Add("closed");
            base.OnClosed(e);
        }
    }

    /// <summary>A handler hears an event once whoever added one before, none after it is taken away, and what a class overrides runs without one.</summary>
    private static void TestEventsFromTheirFirstHandler()
    {
        var heard = new List<string>();
        void Heard(string expected, string when)
        {
            Assert(string.Join(", ", heard) == expected, $"{when}: {string.Join(", ", heard)} instead of {expected}");
            heard.Clear();
        }

        // Nobody hears it; one does; two do; the first no longer does; none does.
        var popup = new Popup { Child = new Border { Width = 20, Height = 20 } };
        var window = new Window { Width = 200, Height = 200, Content = new Panel { Children = { popup } } };
        EventHandler opened = (sender, _) => heard.Add(ReferenceEquals(sender, popup) ? "first" : "another sender"), second = (_, _) => heard.Add("second");
        EventHandler<EventArgs> closed = (_, _) => heard.Add($"closed {popup.IsOpen}");
        window.Opened += (_, _) => heard.Add("window");
        window.Show();
        Heard("window", "a window that is shown");
        void Toggle()
        {
            popup.IsOpen = true;
            popup.IsOpen = false;
        }

        Toggle();
        Heard("", "a popup nobody hears");
        popup.Opened += opened;
        popup.Closed += closed;
        Toggle();
        Heard("first, closed False", "one handler");
        popup.Opened += second;
        Toggle();
        Heard("first, second, closed False", "two handlers");
        popup.Opened -= opened;
        popup.Closed -= closed;
        Toggle();
        Heard("second", "the first is taken away");
        popup.Opened -= second;
        Toggle();
        Heard("", "none is left");
        popup.Opened += opened;
        Toggle();
        Heard("first", "one again");

        // A window without a handler closes; one whose handler says no stays.
        var stays = true;
        window.Closing += (_, e) =>
        {
            heard.Add($"closing {e.CloseReason}");
            e.Cancel = stays;
        };
        window.Close();
        Heard($"closing {WindowCloseReason.WindowClosing}", "a window that stays");
        Assert(window.IsVisible, "a window whose handler says no is still there");
        stays = false;
        window.Closed += (_, _) => heard.Add("closed");
        window.Close();
        Heard($"closing {WindowCloseReason.WindowClosing}, closed", "a window that closes");

        // What a class overrides is called without a handler, and before those there are.
        var noting = new NotingWindow { Width = 120, Height = 90 };
        noting.Show();
        Assert(noting.Noted.Contains("opened"), $"a class that overrides OnOpened: {string.Join(", ", noting.Noted)}");
        noting.Resized += (_, _) => noting.Noted.Add("a handler");
        noting.Noted.Clear();
        noting.Width = 150;
        noting.UpdateLayout();
        // The platform resizes a window from the queue.
        Dispatcher.UIThread.RunJobs();
        Assert(noting.Noted.Count > 0 && noting.Noted.Count % 2 == 0, $"a class and a handler each hear a new size: {string.Join(", ", noting.Noted)}");
        for (var i = 0; i < noting.Noted.Count; i += 2)
            Assert(noting.Noted[i].StartsWith("resized") && noting.Noted[i + 1] == "a handler", $"the class comes first: {string.Join(", ", noting.Noted)}");
        noting.Noted.Clear();
        noting.Stays = true;
        noting.Close();
        Assert(noting.IsVisible && string.Join(", ", noting.Noted) == "closing", $"a class that keeps its window: {string.Join(", ", noting.Noted)}");
        noting.Stays = false;
        noting.Close();
        Assert(string.Join(", ", noting.Noted) == "closing, closing, closed", $"a class that lets it go: {string.Join(", ", noting.Noted)}");
        window = new Window();
        window.Show();
        window.Close();
        Assert(!window.IsVisible, "a window nobody asks about closes");

        // An open window lives without anybody who refers to it, however it was shown, and a closed one does not.
        var open = new[] { Shown(byProperty: false, thenClosed: false), Shown(byProperty: true, thenClosed: false) };
        var gone = new[] { Shown(byProperty: false, thenClosed: true), Shown(byProperty: true, thenClosed: true) };
        for (var i = 0; i < 20 && Array.Exists(gone, static one => one.IsAlive); i++)
        {
            GC.Collect();
            GC.WaitForPendingFinalizers();
            Dispatcher.UIThread.RunJobs();
        }

        Assert(Array.TrueForAll(open, static one => one.IsAlive), "an open window lives");
        Assert(!Array.Exists(gone, static one => one.IsAlive), "a closed window goes");
        foreach (var one in open) ((Window?)one.Target)?.Close();

        // A dialog that closes ends its task, after its handlers heard that.
        var owner = new Window { Width = 200, Height = 200 };
        owner.Show();
        var dialog = new Window { Width = 100, Height = 100 };
        var result = dialog.ShowDialog<int>(owner);
        dialog.Closed += (_, _) => heard.Add($"dialog {result.IsCompleted} {ReferenceEquals(dialog.Owner, owner)}");
        dialog.Close(7);
        Dispatcher.UIThread.RunJobs();
        Heard("dialog False True", "a dialog that closes");
        Assert(result.IsCompletedSuccessfully && result.Result == 7, "a dialog gives its result");
        owner.Close();

        [MethodImpl(MethodImplOptions.NoInlining)]
        static WeakReference Shown(bool byProperty, bool thenClosed)
        {
            var one = new Window { Width = 50, Height = 50 };
            if (byProperty) one.IsVisible = true;
            else one.Show();
            Assert(one.IsVisible, "a window is shown");
            if (thenClosed) one.Close();
            return new(one);
        }
    }

    /// <summary>The arguments of an event are there until the last handler is done and go with its route, also where a handler throws after it took the element away.</summary>
    private static void TestRoutesThatEnd()
    {
        var (seen, order) = (new List<WeakReference>(), new List<string>());
        Raise();
        Assert(string.Join(", ", order) == "first, clicked, second, around second", $"the handlers of the events: {string.Join(", ", order)}");
        for (var i = 0; i < 20 && seen.Exists(static one => one.IsAlive); i++)
        {
            GC.Collect();
            GC.WaitForPendingFinalizers();
            Dispatcher.UIThread.RunJobs();
        }

        Assert(seen.Count == 3 && !seen.Exists(static one => one.IsAlive), "the arguments of an event live longer than its route");

        [MethodImpl(MethodImplOptions.NoInlining)]
        void Raise()
        {
            var (first, second) = (new Button(), new Button());
            var panel = new StackPanel { Children = { first, second } };
            var window = new Window { Width = 100, Height = 100, Content = panel };
            window.Show();
            first.GotFocus += (_, e) =>
            {
                seen.Add(new(e));
                order.Add("first");
                panel.Children.Remove(first);
                throw new InvalidOperationException("first");
            };
            second.Click += (_, e) => { seen.Add(new(e)); order.Add("clicked"); };
            second.GotFocus += (_, e) =>
            {
                seen.Add(new(e));
                // An event that begins and ends on the way of this one.
                second.RaiseEvent(new global::Avalonia.Interactivity.RoutedEventArgs(Button.ClickEvent));
                order.Add("second");
            };
            panel.GotFocus += (_, e) => { if (ReferenceEquals(e.Source, second)) order.Add("around second"); };
            Assert(Thrown<InvalidOperationException>(() => first.Focus()) == "first", "what a handler throws comes to the call around the event");
            second.Focus();
            window.Close();
        }
    }
}
