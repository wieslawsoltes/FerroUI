using System;
using System.Collections.Generic;
using System.ComponentModel;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Data;
using Avalonia.Styling;

namespace FerroUI.Avalonia.Tests;

/// <summary>What elements hear of a data context that equals the one before and is another object: nothing, also not that an update of it begins, whoever gives it. The official packages
/// 12.2.2 say the same.</summary>
internal static class GivenEqual
{
    public const string Expected = """
        own: [1, over none], one begins, below begins, one 1, below 1, text 1, below ends, one ends, = none 1 1 "1", [the same 1, over 1], = none 1 1 "1", [another 1, over 1], = none 1 1 "1", [2, over 1], one begins, below begins, one 2, below 2, text 2, below ends, one ends, = none 2 2 "2", [the same 2, over 2], = none 2 2 "2", [none, over 2], one begins, below begins, one none, below none, text none, below ends, one ends, = none none none "", [none again, over none], = none none none "", [cleared, over none], = none none none ""
        current: [1 at the top, over none], top begins, one begins, below begins, top 1, one 1, below 1, text 1, below ends, one ends, top ends, = 1 1 1 "1", [current 1, over 1], = 1 1 1 "1", [current 1 again, over 1], = 1 1 1 "1", [2 at the top, over 1], top begins, top 2, top ends, = 2 1 1 "1", [current 2, over 1], one begins, below begins, one 2, below 2, text 2, below ends, one ends, = 2 2 2 "2", [cleared, over 2], = 2 2 2 "2"
        bound: [1, over none], one begins, below begins, one 1, below 1, text 1, below ends, one ends, = none 1 1 "1", [another 1, over 1], = none 1 1 "1", [2, over 1], one begins, below begins, one 2, below 2, text 2, below ends, one ends, = none 2 2 "2", [2 at the top, over 2], top begins, top 2, top ends, = 2 2 2 "2", [another 2, over 2], = 2 2 2 "2", [none, over 2], one begins, below begins, one none, below none, text none, below ends, one ends, = 2 none none ""
        bound in a style: [1, over none], one begins, below begins, one 1, below 1, text 1, below ends, one ends, = none 1 1 "1", [another 1, over 1], = none 1 1 "1", [2, over 1], one begins, below begins, one 2, below 2, text 2, below ends, one ends, = none 2 2 "2", [2 at the top, over 2], top begins, top 2, top ends, = 2 2 2 "2", [another 2, over 2], = 2 2 2 "2", [none, over 2], one begins, below begins, one none, below none, text none, below ends, one ends, = 2 none none "", one 2, below begins, below 2, text 2, below ends
        above: [1 at the top, over none], top begins, one begins, below begins, top 1, one 1, below 1, text 1, below ends, one ends, top ends, = 1 1 1 "1", [the same 1, over 1], = 1 1 1 "1", [cleared, over 1], = 1 1 1 "1", [another 1, over 1], = 1 1 1 "1", [2 at the top, over 1], top begins, top 2, top ends, = 2 1 1 "1", [2, over 1], one begins, below begins, one 2, below 2, text 2, below ends, one ends, = 2 2 2 "2", [3 at the top, over 2], top begins, top 3, top ends, = 3 2 2 "2", [3, over 2], one begins, below begins, one 3, below 3, text 3, below ends, one ends, = 3 3 3 "3", [cleared, over 3], = 3 3 3 "3", [4 at the top, over 3], top begins, one begins, below begins, top 4, one 4, below 4, text 4, below ends, one ends, top ends, = 4 4 4 "4", [elsewhere, over 4], one begins, below begins, one none, below none, text none, below ends, one ends, one begins, below begins, one 4, below 4, text 4, below ends, one ends, = 4 4 4 "4", [back, over 4], = 4 4 4 "4"
        a source: [1 at the top, over none], top begins, one begins, below begins, top 1, one 1, below 1, text 1, below ends, one ends, top ends, = 1 1 1 "1", [1 from the source, over 1], = 1 1 1 "1", [it ends, over 1], = 1 1 1 "1", [another 1, over 1], = 1 1 1 "1", [it is taken away, over 1], = 1 1 1 "1", [2 from the source, over 1], one begins, below begins, one 2, below 2, text 2, below ends, one ends, = 1 2 2 "2", [it is taken away, over 2], one 1, below begins, below 1, text 1, below ends, = 1 1 1 "1"
        an item: [a list, over none], = none none none "", [the same, over 1], = none 1 none "", [another one, over 1], = none 1 none "", [2, over 1], the item 2, = none 2 none ""
        gone: [1 at the top, over none], top begins, one begins, below begins, top 1, one 1, below 1, text 1, below ends, one ends, top ends, = 1 1 1 "1", [gone, over 1], one begins, below begins, one none, below none, text none, below ends, one ends, = 1 none none "", [2 at the top, over none], top begins, top 2, top ends, = 2 none none "", [back, over none], one begins, below begins, one 2, below 2, text 2, below ends, one ends, = 2 2 2 "2", [none at the top, over 2], top begins, one begins, below begins, top none, one none, below none, text none, below ends, one ends, top ends, = none none none "", [gone, over none], one begins, below begins, below ends, one ends, = none none none ""
        """;

    /// <summary>A number in an object of its own: two of them are equal, and not the same.</summary>
    private sealed record Number(int Value)
    {
        public override string ToString() => $"{Value}";
    }

    private sealed class Model : INotifyPropertyChanged
    {
        public event PropertyChangedEventHandler? PropertyChanged;
        public Number? Current { get; private set; }

        public void Give(int? value)
        {
            Current = value is { } number ? new(number) : null;
            PropertyChanged?.Invoke(this, new(nameof(Current)));
        }
    }

    private sealed class Values : IObservable<object?>, IDisposable
    {
        private IObserver<object?>? _observer;

        public IDisposable Subscribe(IObserver<object?> observer)
        {
            _observer = observer;
            return this;
        }

        public void Give(object? value) => _observer?.OnNext(value);

        public void End() => _observer?.OnCompleted();

        public void Dispose() => _observer = null;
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

    public static string Say() => string.Join("\n", Say("own"), Say("current"), Say("bound"), Say("bound in a style"), Say("above"), Say("a source"), Say("an item"), Say("gone"));

    /// <summary>What is heard when a data context is given in one way. "two styles" is not among those above yet: a style engine that takes a step from one setter to another tells their values
    /// apart as the objects they are.</summary>
    internal static string Say(string how)
    {
        List<string> said = [];
        var (top, one, below) = (new Updated(said) { Name = "top" }, new Updated(said) { Name = "one" }, new Updated(said) { Name = "below" });
        var text = new TextBlock { [!TextBlock.TextProperty] = new Binding("Value") };
        below.Children.Add(text);
        one.Children.Add(below);
        top.Children.Add(one);
        foreach (var element in new Control[] { top, one, below, text })
            element.DataContextChanged += (_, _) => said.Add($"{element.Name ?? "text"} {element.DataContext ?? "none"}");
        var model = new Model();
        void Adds(string name, object? value) => top.Styles.Add(new Style(x => x.OfType<Updated>().Class(name)) { Setters = { new Setter(StyledElement.DataContextProperty, value) } });
        if (how == "bound in a style") Adds("one", new Binding(nameof(Model.Current)) { Source = model });
        if (how == "two styles")
        {
            Adds("first", new Number(1));
            Adds("second", new Number(1));
        }

        one.Classes.Add("one");
        var window = new Window { Width = 300, Height = 300, Content = top };
        window.Show();
        Control to = one;
        void Does(string what, Action act)
        {
            // What the element reads before each step shows that the one before gave it anything at all.
            said.Add($"[{what}, over {to.DataContext ?? "none"}]");
            act();
            said.Add($"= {top.DataContext ?? "none"} {to.DataContext ?? "none"} {below.DataContext ?? "none"} \"{text.Text}\"");
        }

        var given = new Number(1);
        switch (how)
        {
            case "own":
                Does("1", () => one.DataContext = given);
                Does("the same 1", () => one.DataContext = given);
                Does("another 1", () => one.DataContext = new Number(1));
                Does("2", () => one.DataContext = new Number(2));
                Does("the same 2", () => one.DataContext = one.DataContext);
                Does("none", () => one.DataContext = null);
                Does("none again", () => one.DataContext = null);
                Does("cleared", () => one.ClearValue(StyledElement.DataContextProperty));
                break;
            case "current":
                Does("1 at the top", () => top.DataContext = new Number(1));
                Does("current 1", () => one.SetCurrentValue(StyledElement.DataContextProperty, new Number(1)));
                Does("current 1 again", () => one.SetCurrentValue(StyledElement.DataContextProperty, new Number(1)));
                Does("2 at the top", () => top.DataContext = new Number(2));
                Does("current 2", () => one.SetCurrentValue(StyledElement.DataContextProperty, new Number(2)));
                Does("cleared", () => one.ClearValue(StyledElement.DataContextProperty));
                break;
            case "bound" or "bound in a style":
                if (how == "bound") one.Bind(StyledElement.DataContextProperty, new Binding(nameof(Model.Current)) { Source = model });
                Does("1", () => model.Give(1));
                Does("another 1", () => model.Give(1));
                Does("2", () => model.Give(2));
                Does("2 at the top", () => top.DataContext = new Number(2));
                Does("another 2", () => model.Give(2));
                Does("none", () => model.Give(null));
                break;
            case "a source":
                Does("1 at the top", () => top.DataContext = new Number(1));
                var values = new Values();
                IDisposable source = one.Bind(StyledElement.DataContextProperty, values);
                Does("1 from the source", () => values.Give(new Number(1)));
                Does("it ends", () => values.End());
                source = one.Bind(StyledElement.DataContextProperty, values);
                Does("another 1", () => values.Give(new Number(1)));
                Does("it is taken away", () => source.Dispose());
                source = one.Bind(StyledElement.DataContextProperty, values);
                Does("2 from the source", () => values.Give(new Number(2)));
                Does("it is taken away", () => source.Dispose());
                break;
            case "gone":
                Does("1 at the top", () => top.DataContext = given);
                Does("gone", () => top.Children.Remove(one));
                Does("2 at the top", () => top.DataContext = new Number(2));
                Does("back", () => top.Children.Add(one));
                Does("none at the top", () => top.DataContext = null);
                Does("gone", () => top.Children.Remove(one));
                break;
            case "two styles":
                Does("the first", () => one.Classes.Add("first"));
                Does("the second", () => one.Classes.Add("second"));
                Does("the first again", () => one.Classes.Remove("second"));
                Does("none", () => one.Classes.Remove("first"));
                break;
            case "above":
                Does("1 at the top", () => top.DataContext = given);
                Does("the same 1", () => one.DataContext = given);
                Does("cleared", () => one.ClearValue(StyledElement.DataContextProperty));
                Does("another 1", () => one.DataContext = new Number(1));
                Does("2 at the top", () => top.DataContext = new Number(2));
                Does("2", () => one.DataContext = new Number(2));
                Does("3 at the top", () => top.DataContext = new Number(3));
                Does("3", () => one.DataContext = new Number(3));
                Does("cleared", () => one.ClearValue(StyledElement.DataContextProperty));
                Does("4 at the top", () => top.DataContext = new Number(4));
                Does("elsewhere", () => { top.Children.Remove(one); one.DataContext = new Number(4); });
                Does("back", () => top.Children.Add(one));
                break;
            default:
                var list = new ItemsControl { ItemsSource = new[] { given } };
                Does("a list", () => top.Children.Add(list));
                window.UpdateLayout();
                var container = list.ContainerFromIndex(0)!;
                to = container;
                container.DataContextChanged += (_, _) => said.Add($"the item {container.DataContext}");
                Does("the same", () => container.DataContext = given);
                Does("another one", () => container.DataContext = new Number(1));
                Does("2", () => container.DataContext = new Number(2));
                break;
        }

        window.Close();
        return $"{how}: {string.Join(", ", said)}";
    }
}
