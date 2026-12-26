using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.Interactivity;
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

    private sealed class OrderArgs(RoutedEvent of, int number) : RoutedEventArgs(of)
    {
        public int Number { get; } = number;
    }

    /// <summary>A class with events of its own, which gives their routes out.</summary>
    private sealed class OrderedPanel : StackPanel
    {
        public static readonly RoutedEvent<OrderArgs> OrderedEvent = RoutedEvent.Register<OrderedPanel, OrderArgs>("Ordered", RoutingStrategies.Tunnel | RoutingStrategies.Bubble);
        public static readonly RoutedEvent<OrderArgs> QuietEvent = RoutedEvent.Register<OrderedPanel, OrderArgs>("Quiet", RoutingStrategies.Bubble);
        public EventRoute RouteOf(RoutedEvent of) => BuildEventRoute(of);
    }

    /// <summary>The events of an application go the way of FerroUI's own, with the arguments they were raised with, and a route it builds is one of FerroUI.</summary>
    private static void TestRoutesOfAnApplication()
    {
        var (ordered, quiet, order) = (OrderedPanel.OrderedEvent, OrderedPanel.QuietEvent, new List<string>());
        var (child, parent) = (new OrderedPanel { Name = "child" }, new OrderedPanel { Name = "parent" });
        parent.Children.Add(child);
        parent.AddHandler(ordered, Hear, RoutingStrategies.Tunnel | RoutingStrategies.Bubble);
        child.AddHandler(ordered, Hear, RoutingStrategies.Tunnel | RoutingStrategies.Bubble);
        child.RaiseEvent(new OrderArgs(ordered, 1));
        Is("parent Tunnel 1, child Tunnel 1, child Bubble 1, parent Bubble 1", "the handlers of an event of an application");

        using (ordered.RouteFinished.Subscribe(new ActionObserver<RoutedEventArgs>(e => order.Add($"end of {e.Route}"))))
        using (ordered.AddClassHandler<OrderedPanel>((panel, e) => { order.Add($"class {panel.Name}"); e.Handled = true; }))
        {
            var handled = new OrderArgs(ordered, 2);
            child.RaiseEvent(handled);
            Is("parent Tunnel 2, child Tunnel 2, end of Tunnel, class child, end of Bubble", "a class handler ends the event for the others");
            Assert(handled.Handled && ReferenceEquals(handled.Source, child), "who raised the event sees that it is handled, and where it began");
        }

        using (var route = child.RouteOf(ordered))
        {
            Assert(route.HasHandlers, "a route with handlers says so");
            route.Add(parent, (EventHandler<OrderArgs>)((_, e) => order.Add($"added {e.Number}")), RoutingStrategies.Bubble);
            route.RaiseEvent(child, new OrderArgs(ordered, 3));
            Is("parent Tunnel 3, child Tunnel 3, child Bubble 3, parent Bubble 3, added 3", "a route with a handler of its own");
        }

        using (var route = child.RouteOf(quiet)) Assert(!route.HasHandlers, "a route nobody hears has no handlers");
        using (var route = new EventRoute(quiet))
        {
            route.Add(child, (EventHandler<OrderArgs>)Hear, RoutingStrategies.Bubble, false, (handler, sender, e) => ((EventHandler<OrderArgs>)handler)(sender, (OrderArgs)e));
            route.RaiseEvent(child, new OrderArgs(quiet, 4));
            Is("child Bubble 4", "a route an application makes by itself");
        }

        var other = new RoutedEventArgs(InputElement.PointerPressedEvent);
        RoutedEventArgs? heard = null;
        parent.AddHandler(InputElement.PointerPressedEvent, (Delegate)(EventHandler<RoutedEventArgs>)((_, e) => heard = e));
        child.RaiseEvent(other);
        Assert(ReferenceEquals(heard, other), "an event with arguments of another class than its own reaches the handlers that take them");

        child.AddHandler(quiet, (_, _) => throw new InvalidOperationException("quiet"));
        Assert(Thrown<InvalidOperationException>(() => child.RaiseEvent(new OrderArgs(quiet, 5))) == "quiet", "what a handler throws comes to who raised the event");
        Assert(RoutedEventRegistry.Instance.GetRegistered(typeof(OrderedPanel)) is [var first, var second] && first == ordered && second == quiet, "the events of a class in their order");
        Assert(RoutedEventRegistry.Instance.GetRegistered<OrderedPanel>().Count == 2 && RoutedEventRegistry.Instance.GetRegistered(typeof(Program)).Count == 0, "a class has its own events only");
        Assert(new List<RoutedEvent>(RoutedEventRegistry.Instance.GetAllRegistered()) is var all && all.Contains(Button.ClickEvent) && all.IndexOf(quiet) == all.IndexOf(ordered) + 1, "all events there are");

        void Hear(object? sender, OrderArgs e) => order.Add($"{((Control)sender!).Name} {e.Route} {e.Number}");
        void Is(string expected, string what)
        {
            Assert(string.Join(", ", order) == expected, $"{what}: {string.Join(", ", order)}");
            order.Clear();
        }
    }

    /// <summary>What an application observes by an observable: each observer gets the value there is, and the others until it leaves.</summary>
    private static void TestWhatIsObserved()
    {
        List<string?> seen = [], others = [];
        var text = new TextBlock { Text = "one" };
        var values = text.GetObservable(TextBlock.TextProperty);
        var first = values.Subscribe(new ActionObserver<string?>(seen.Add));
        text.Text = "two";
        using (values.Subscribe(new ActionObserver<string?>(others.Add))) text.Text = "three";
        first.Dispose();
        text.Text = "four";
        Assert(string.Join(' ', seen) == "one two three" && string.Join(' ', others) == "two three", $"the values of a property: {string.Join(' ', seen)}; {string.Join(' ', others)}");

        seen.Clear();
        var key = new object();
        var (host, resources) = (new Border { Resources = { [key] = "a" } }, new ResourceDictionary { [key] = "own" });
        using (host.GetResourceObservable(key).Subscribe(new ActionObserver<object?>(value => seen.Add(value as string))))
        using (resources.GetResourceObservable(key, static value => value is string known ? known + "!" : value).Subscribe(new ActionObserver<object?>(value => others.Add(value as string))))
        {
            others.Clear();
            host.Resources[key] = "b";
            host.Resources = resources;
        }
        host.Resources[key] = "c";
        Assert(seen is ["a", "b", .., "own"] && others is ["own!", ..] && !others.Contains("c!"), $"a resource of a host and of what comes to one: {string.Join(' ', seen)}; {string.Join(' ', others)}");

        seen.Clear();
        var list = new global::System.Collections.ObjectModel.ObservableCollection<string>();
        var hears = global::Avalonia.Collections.NotifyCollectionChangedExtensions.WeakSubscribe(list, e => seen.Add((string?)e.NewItems?[0]));
        list.Add("came");
        hears.Dispose();
        list.Add("later");
        Assert(seen is ["came"], $"the changes of a collection: {string.Join(' ', seen)}");

        seen.Clear();
        var scope = new NameScope();
        NameScopeLocator.Track(scope, "named").Subscribe(new ActionObserver<object?>(found => seen.Add((found as Control)?.Name)));
        scope.Register("named", new Control { Name = "named" });
        NameScopeLocator.Track(scope, "named").Subscribe(new ActionObserver<object?>(found => seen.Add((found as Control)?.Name)));
        Assert(seen is ["named", "named"], "a name before and after it is given");
    }
}
