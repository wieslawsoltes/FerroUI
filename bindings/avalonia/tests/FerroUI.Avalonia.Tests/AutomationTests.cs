using System;
using System.Collections.Generic;
using System.Linq;
using Avalonia.Automation;
using Avalonia.Automation.Peers;
using Avalonia.Automation.Provider;
using Avalonia.Controls;
using Avalonia.Controls.Selection;
using Avalonia.LogicalTree;
using Avalonia.VisualTree;

namespace FerroUI.Avalonia.Tests;

internal static partial class Program
{
    private sealed class Meter : Control
    {
        public double Level { get; set; } = 3;
        protected override AutomationPeer OnCreateAutomationPeer() => new MeterPeer(this);
    }

    /// <summary>A peer of an application: it overrides members and has a pattern of its own.</summary>
    private sealed class MeterPeer(Meter owner) : ControlAutomationPeer(owner), IRangeValueProvider
    {
        private Meter Meter => (Meter)Owner;
        protected override string? GetNameCore() => $"Meter {Meter.Level}";
        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Slider;
        public bool IsReadOnly => false;
        public double Minimum => 0;
        public double Maximum => 10;
        public double Value => Meter.Level;
        public double LargeChange => 2;
        public double SmallChange => 1;
        public void SetValue(double value) => Meter.Level = value;
    }

    private sealed class ListPeer(ListBox owner) : ListBoxAutomationPeer(owner)
    {
        public int Changes { get; private set; }
        protected override void OwnerSelectionChanged(object? sender, SelectionModelSelectionChangedEventArgs e) => Changes++;
    }

    private static void TestPeersAndWalks()
    {
        var (meter, button, list) = (new Meter(), new Button { Content = "OK" }, new ListBox { ItemsSource = new[] { "a", "b" } });
        var panel = new StackPanel { Children = { meter, button, list } };
        var window = new Window { Width = 200, Height = 200, Content = panel };
        window.Show();

        // FerroUI asks the peer of the application, and gives the one object there is.
        var peer = ControlAutomationPeer.CreatePeerForElement(meter);
        Assert(peer is MeterPeer && ReferenceEquals(peer, ControlAutomationPeer.CreatePeerForElement(meter)), $"A control has the peer its class makes: {peer}");
        Assert(peer.GetName() == "Meter 3" && peer.GetAutomationControlType() == AutomationControlType.Slider, $"Its members answer: {peer.GetName()}, {peer.GetAutomationControlType()}");
        Assert(peer.GetProvider<IRangeValueProvider>() is { Value: 3 } && peer.GetProvider<IToggleProvider>() is null, "It has the pattern of its class and no other");
        var above = ControlAutomationPeer.CreatePeerForElement(panel);
        Assert(above.GetChildren() is [MeterPeer child, ButtonAutomationPeer, ..] && ReferenceEquals(child, peer) && ReferenceEquals(peer.GetParent(), above), "It is among the children of the one above");

        // A change comes with the values it was raised with, once.
        var heard = new List<AutomationPropertyChangedEventArgs>();
        peer.PropertyChanged += (_, e) => heard.Add(e);
        peer.RaisePropertyChangedEvent(AutomationElementIdentifiers.NameProperty, "Meter 3", "Meter 4");
        Assert(heard is [{ OldValue: "Meter 3", NewValue: "Meter 4" } one] && ReferenceEquals(one.Property, AutomationElementIdentifiers.NameProperty), $"A change is heard once: {heard.Count}");

        // What a pattern refuses has the exception of the original.
        int clicks = 0;
        button.Click += (_, _) => clicks++;
        var press = ControlAutomationPeer.CreatePeerForElement(button).GetProvider<IInvokeProvider>()!;
        press.Invoke();
        button.IsEnabled = false;
        Assert(clicks == 1 && Refused<ElementNotEnabledException>(press.Invoke), $"A button that is not enabled refuses: {clicks}");
        var scroll = (IScrollProvider)new ScrollViewerAutomationPeer(new ScrollViewer());
        Assert(Refused<InvalidOperationException>(() => scroll.Scroll(ScrollAmount.LargeIncrement, ScrollAmount.NoAmount)), "What does not scroll refuses");

        // A peer of the application hears the selection the control has.
        var ofList = new ListPeer(list);
        list.SelectedIndex = 1;
        Assert(ofList.Changes == 1, $"The selection is heard once: {ofList.Changes}");

        // A class has its own name, without the namespace and the classes around it.
        Assert(peer.GetClassName() == nameof(Meter) && above.GetClassName() == nameof(StackPanel), $"The names of classes: {peer.GetClassName()}, {above.GetClassName()}");

        // Who reads the elements below one may take them out, and what comes below the one read last is read next.
        var many = new StackPanel();
        for (int i = 0; i < 30; i++) many.Children.Add(new Border { Name = $"b{i}" });
        var read = new List<string?>();
        foreach (var visual in many.GetVisualDescendants())
        {
            read.Add(((Control)visual).Name);
            if (visual is Border { Name: "b20" } border) border.Child = new Border { Name = "inner" };
            if (visual.GetVisualParent() == many) many.Children.Remove((Control)visual);
        }
        Assert(read.Count == 31 && read[21] == "inner" && read[30] == "b29" && many.Children.Count == 0, $"All were read while they went: {string.Join(' ', read)}");

        // The ways up and down give what is there, in its order.
        var (inner, middle) = (new Border(), new Decorator());
        middle.Child = inner;
        var outer = new Border { Child = middle };
        Assert(outer.GetVisualDescendants().SequenceEqual([middle, inner]) && inner.GetVisualAncestors().SequenceEqual([middle, outer]), "Each before those below it, the nearest first");
        Assert(inner.FindAncestorOfType<Border>() == outer && inner.FindAncestorOfType<Border>(true) == inner && outer.FindDescendantOfType<Border>() == inner, "The nearest of a type");
        Assert(inner.FindLogicalAncestorOfType<Decorator>() == middle && outer.IsVisualAncestorOf(inner) && !inner.IsVisualAncestorOf(outer), "And in the other tree");
        window.Close();

        static bool Refused<T>(Action call) where T : Exception
        {
            try { call(); }
            catch (T) { return true; }
            return false;
        }
    }
}
