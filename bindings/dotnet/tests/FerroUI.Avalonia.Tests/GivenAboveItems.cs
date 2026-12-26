using System;
using System.Collections.Generic;
using System.ComponentModel;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Data;

namespace FerroUI.Avalonia.Tests;

/// <summary>What is in an item of a list has the item as its data context: it hears nothing when the list or the window gets another one, no update begins there, and what is bound to the item
/// follows it afterwards. The official packages 12.2.2 say the same.</summary>
internal static class GivenAboveItems
{
    public const string Expected =
        "[shown], = none none item 20 1, [the list gets one], = none a item 20 1, [the item is 30], = none a item 30 2, " +
        "[the window gets one], outer begins, outer b, outer ends, = b a item 30 2, [the list has none], = b b item 30 2, [the item is 40], = b b item 40 0, " +
        "[the window gets another], outer begins, outer c, outer ends, = c c item 40 0, " +
        "[the element gets one], inner begins, inner item, slider item, inner ends, = c c item 50 1, " +
        "[the window gets a third], outer begins, outer d, outer ends, = d d item 50 1, [the element has none], inner item, slider item, = d d item 40 0, " +
        "[the item is 60], = d d item 60 2";

    private sealed class Item : INotifyPropertyChanged
    {
        public event PropertyChangedEventHandler? PropertyChanged;
        public double Value { get; private set; }
        public int Selected { get; private set; }
        public override string ToString() => "item";

        public Item Is(double value, int selected)
        {
            (Value, Selected) = (value, selected);
            PropertyChanged?.Invoke(this, new(null));
            return this;
        }
    }

    private sealed class Updated(List<string> said) : StackPanel
    {
        protected override void OnDataContextBeginUpdate()
        {
            base.OnDataContextBeginUpdate();
            said.Add($"{Name} begins");
        }

        protected override void OnDataContextEndUpdate()
        {
            base.OnDataContextEndUpdate();
            said.Add($"{Name} ends");
        }
    }

    public static string Say()
    {
        List<string> said = [];
        var item = new Item().Is(20, 1);
        var (outer, inner) = (new Updated(said) { Name = "outer" }, new Updated(said) { Name = "inner" });
        var slider = new Slider { Maximum = 100, [!RangeBase.ValueProperty] = new Binding("Value") };
        var choice = new ListBox { ItemsSource = new[] { "one", "two", "three" }, [!SelectingItemsControl.SelectedIndexProperty] = new Binding("Selected") };
        inner.Children.AddRange([slider, choice]);
        var list = new ItemsControl { ItemsSource = new[] { item }, ItemTemplate = new FuncDataTemplate<Item>((_, _) => inner) };
        outer.Children.Add(list);
        var window = new Window { Width = 300, Height = 300, Content = outer };
        window.Show();
        foreach (var element in new Control[] { outer, inner, slider })
            element.DataContextChanged += (_, _) => said.Add($"{element.Name ?? "slider"} {element.DataContext ?? "none"}");
        said.Clear();
        void Does(string what, Action act)
        {
            said.Add($"[{what}]");
            act();
            said.Add($"= {outer.DataContext ?? "none"} {list.DataContext ?? "none"} {inner.DataContext ?? "none"} {slider.Value} {choice.SelectedIndex}");
        }

        Does("shown", () => { });
        Does("the list gets one", () => list.DataContext = "a");
        Does("the item is 30", () => item.Is(30, 2));
        Does("the window gets one", () => window.DataContext = "b");
        Does("the list has none", () => list.ClearValue(StyledElement.DataContextProperty));
        Does("the item is 40", () => item.Is(40, 0));
        Does("the window gets another", () => window.DataContext = "c");
        Does("the element gets one", () => inner.DataContext = new Item().Is(50, 1));
        Does("the window gets a third", () => window.DataContext = "d");
        Does("the element has none", () => inner.ClearValue(StyledElement.DataContextProperty));
        Does("the item is 60", () => item.Is(60, 2));
        window.Close();
        return string.Join(", ", said);
    }
}
