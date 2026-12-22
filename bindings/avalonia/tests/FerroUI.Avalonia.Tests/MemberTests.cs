using System;
using System.Collections.Generic;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Platform;
using Avalonia.Controls.Primitives;
using Avalonia.Platform;

namespace FerroUI.Avalonia.Tests;

/// <summary>Members that take values or answer with them, which FerroUI has and an application overrides.</summary>
internal static partial class Program
{
    private sealed class EvenNumber : NumericUpDown
    {
        protected override Type StyleKeyOverride => typeof(NumericUpDown);
        protected override decimal? OnCoerceValue(decimal? baseValue) => base.OnCoerceValue(baseValue) is { } value ? value - value % 2 : null;
        protected override decimal OnCoerceMaximum(decimal baseValue) => Math.Min(base.OnCoerceMaximum(baseValue), 100.5m);
    }

    private sealed class OpenExpander : Expander
    {
        public bool Stays = true;
        protected override Type StyleKeyOverride => typeof(Expander);
        protected override bool OnCoerceIsExpanded(bool value) => base.OnCoerceIsExpanded(value) || Stays;
    }

    private sealed class DoubledTrack : Track
    {
        public override double ValueFromDistance(double horizontal, double vertical) => 2 * base.ValueFromDistance(horizontal, vertical) + 1;
    }

    private sealed class NotingMenu : ContextMenu
    {
        public int Closed;
        protected override Type StyleKeyOverride => typeof(ContextMenu);
        public override void Close()
        {
            Closed++;
            base.Close();
        }
    }

    /// <summary>An override is asked with the value and answers with another, and <c>base</c> is what FerroUI does.</summary>
    private static void TestMembersWithValues()
    {
        var number = new EvenNumber { Minimum = -10, Maximum = 1000, Value = 7.5m };
        Assert(number.Value == 6m, $"the value is {number.Value}, not 6");
        number.Value = null;
        Assert(number.Value is null, $"no value is {number.Value}");
        Assert(number.Maximum == 100.5m, $"the maximum is {number.Maximum}, not 100.5");
        number.Value = 5000m;
        Assert(number.Value == 100m, $"the value is {number.Value}, not 100");

        var expander = new OpenExpander { IsExpanded = true };
        expander.IsExpanded = false;
        Assert(expander.IsExpanded, "an expander that stays open closed");
        expander.Stays = false;
        expander.IsExpanded = false;
        Assert(!expander.IsExpanded, "an expander that may close stayed open");

        Assert(new Track().ValueFromDistance(0, 0) * 2 + 1 == new DoubledTrack().ValueFromDistance(0, 0), "a track of an application answers as the one of FerroUI");

        var menu = new NotingMenu { Items = { new MenuItem { Header = "one" } } };
        var window = new Window { Width = 100, Height = 100, ContextMenu = menu };
        window.Show();
        menu.Open(window);
        Assert(menu.IsOpen, "the menu did not open");
        menu.Close();
        Assert(!menu.IsOpen && menu.Closed == 1, $"the menu is {(menu.IsOpen ? "open" : "closed")} after {menu.Closed} calls");
        window.Close();
    }

    private sealed class OwnHandle : INativeControlHostDestroyableControlHandle
    {
        public int Destroyed;
        public nint Handle => 42;
        public string? HandleDescriptor => "Own";
        public void Destroy() => Destroyed++;
    }

    private sealed class OwnHost : NativeControlHost
    {
        public readonly List<IPlatformHandle> Destroyed = [];
        public void Destroy(IPlatformHandle handle) => DestroyNativeControlCore(handle);

        protected override void DestroyNativeControlCore(IPlatformHandle control)
        {
            Destroyed.Add(control);
            base.DestroyNativeControlCore(control);
        }
    }

    /// <summary>A handle an application made is destroyed by FerroUI as the platform's own would be, and one that says no more than which control it is, is not.</summary>
    private static void TestHandlesOfNativeControls()
    {
        var host = new OwnHost();
        var handle = new OwnHandle();
        host.Destroy(handle);
        Assert(handle.Destroyed == 1 && ReferenceEquals(host.Destroyed[0], handle), $"the control was destroyed {handle.Destroyed} times");
        host.Destroy(new PlatformHandle(7, "Plain"));
        Assert(host.Destroyed.Count == 2, "a plain handle did not reach the host");
        Assert(!host.TryUpdateNativeControlPosition(), "a host without a window has a control to place");
    }
}
