using System;
using System.Collections.Generic;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Headless;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.Threading;

namespace FerroUI.Avalonia.Tests;

/// <summary>What is thrown and refused below calls into FerroUI.</summary>
internal static partial class Program
{
    private sealed class ThrowingControl : Control
    {
        public string? Throws;
        protected override Size MeasureOverride(Size availableSize) => Throws is null ? new Size(20, 20) : throw new InvalidOperationException(Throws);
    }

    private static string? Thrown<T>(Action action) where T : Exception
    {
        try { action(); return null; }
        catch (T e) { return e.Message; }
    }

    /// <summary>An exception is thrown again by the innermost call of FerroUI around it, once, and FerroUI has finished its work by then.</summary>
    private static void TestExceptionsBelowCalls()
    {
        // A handler catches what its own call threw, and the call around it goes on.
        Border outer = new(), inner = new();
        string? caught = null;
        inner.PropertyChanged += (_, e) => { if (e.Property == Layoutable.WidthProperty) throw new InvalidOperationException("inner"); };
        outer.PropertyChanged += (_, e) => { if (e.Property == Layoutable.WidthProperty) caught = Thrown<InvalidOperationException>(() => inner.Width = 5); };
        outer.Width = 3;
        Assert(caught == "inner" && outer.Width == 3 && inner.Width == 5, $"The handler caught it, and both values are there: {caught}, {outer.Width}, {inner.Width}");

        // What a handler does not catch goes on to the call around it, and only there.
        outer.PropertyChanged += (_, e) => { if (e.Property == Layoutable.HeightProperty) inner.Width = outer.Height; };
        Assert(Thrown<InvalidOperationException>(() => outer.Height = 7) == "inner" && outer.Height == 7 && inner.Width == 7, "It leaves both calls");
        Assert(Thrown<InvalidOperationException>(() => outer.MinWidth = 1) is null, "And is thrown once");

        // A pass of the layout ends with every other element laid out.
        var (bad, good) = (new ThrowingControl(), new Border { Width = 30, Height = 30 });
        var window = new Window { Width = 100, Height = 100, Content = new StackPanel { Children = { bad, good } } };
        window.Show();
        Exception? seen = null;
        DispatcherUnhandledExceptionEventHandler handler = (_, e) => { seen = e.Exception; e.Handled = true; };
        Dispatcher.UIThread.UnhandledException += handler;
        bad.Throws = "measure";
        bad.InvalidateMeasure();
        string? thrown = Thrown<InvalidOperationException>(window.UpdateLayout);
        Dispatcher.UIThread.RunJobs();
        Dispatcher.UIThread.UnhandledException -= handler;
        Assert((thrown ?? seen?.Message) == "measure" && good.Bounds.Width == 30, $"The layout throws and is complete: {thrown}, {seen?.Message}, {good.Bounds}");
        bad.Throws = null;
        bad.InvalidateMeasure();
        window.UpdateLayout();
        Assert(bad.Bounds.Height == 20 && good.Bounds.Y == 20, $"The next one is as if nothing had been: {bad.Bounds}, {good.Bounds}");

        // An exception ends the route of an event.
        var button = new Button();
        var panel = new StackPanel { Children = { button } };
        window.Content = panel;
        var route = new List<string>();
        bool fails = true;
        button.AddHandler(Button.ClickEvent, (_, _) => { route.Add("button"); if (fails) throw new InvalidOperationException("handler"); });
        panel.AddHandler(Button.ClickEvent, (_, _) => route.Add("panel"));
        Assert(Thrown<InvalidOperationException>(() => button.RaiseEvent(new RoutedEventArgs(Button.ClickEvent))) == "handler" && string.Join(" ", route) == "button", $"The route ended: {string.Join(" ", route)}");
        fails = false;
        button.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Assert(string.Join(" ", route) == "button button panel", $"The next event has a route of its own: {string.Join(" ", route)}");

        // A refusal of FerroUI below a handler belongs to the call in the handler.
        var child = new Border();
        var (first, second) = (new Border { Child = child }, new Canvas());
        string? refused = null;
        second.PropertyChanged += (_, e) => { if (e.Property == Layoutable.WidthProperty) refused = Thrown<InvalidOperationException>(() => second.Children.Add(child)); };
        second.Width = 9;
        Assert(refused is not null && second.Width == 9 && child.Parent == first && ReferenceEquals(first.Child, child), $"FerroUI refuses a second parent and nothing has changed: {refused}, {child.Parent}");
        window.Close();
        Dispatcher.UIThread.RunJobs();
    }
}
