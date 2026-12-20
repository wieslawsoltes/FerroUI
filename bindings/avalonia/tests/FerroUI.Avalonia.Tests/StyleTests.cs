using System;
using System.Linq;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Headless;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Styling;
using Avalonia.Threading;

namespace FerroUI.Avalonia.Tests;

/// <summary>The styles of .NET, which FerroUI matches and shares.</summary>
internal static partial class Program
{
    private static Style Wide(double width, string? name = null) => new(x => name is null ? x.OfType<Border>() : x.OfType<Border>().Class(name)) { Setters = { new Setter(Layoutable.WidthProperty, width) } };

    private sealed class Counted : Border
    {
        public static readonly DirectProperty<Counted, int> CountProperty = AvaloniaProperty.RegisterDirect<Counted, int>(nameof(Count), static o => o.Count, static (o, v) => o.Count = v);
        public int Count { get; set => SetAndRaise(CountProperty, ref field, value); }
    }

    private static void TestStyles()
    {
        var (one, two) = (new Border(), new Border());
        var window = new Window { Width = 400, Height = 300, Content = new Canvas { Children = { one, two } } };
        window.Show();

        // The order is that of the list, not that of time.
        window.Styles.Add(Wide(20));
        window.UpdateLayout();
        Assert(one.Width == 20, $"The style gives the value: {one.Width}");
        window.Styles.Insert(0, Wide(10));
        window.UpdateLayout();
        Assert(one.Width == 20, $"A style put before another one has not the last word: {one.Width}");
        window.Styles.Add(Wide(30));
        window.UpdateLayout();
        Assert(one.Width == 30, $"One put after it has: {one.Width}");
        window.Styles.RemoveAt(2);
        window.UpdateLayout();
        Assert(one.Width == 20, $"Without it the one before counts again: {one.Width}");

        // Each element has its own state of a style that both share.
        window.Styles.Add(Wide(50, "on"));
        window.UpdateLayout();
        one.Classes.Add("on");
        Assert((one.Width, two.Width) == (50, 20), $"A class turns it on at one element: {one.Width}, {two.Width}");

        // A current value lasts while the style it covers is the only one of its priority, also when that is turned off and on.
        one.SetCurrentValue(Layoutable.WidthProperty, 55d);
        one.Classes.Remove("on");
        one.Classes.Add("on");
        Assert(one.Width == 55, $"The current value outlives the turn: {one.Width}");
        one.Width = 70;
        one.Classes.Remove("on");
        Assert(one.Width == 70, $"A style does not reach a local value: {one.Width}");
        one.ClearValue(Layoutable.WidthProperty);

        // Objects belong to the style, which lives in the list alone.
        var (colored, brush) = Colored();
        window.Styles.Add(colored);
        colored = null;
        GC.Collect();
        GC.WaitForPendingFinalizers();
        window.UpdateLayout();
        Assert(ReferenceEquals(two.Tag, brush), $"Both elements have the object of the setter: {two.Tag}");
        window.Styles.RemoveAt(window.Styles.Count - 1);
        Assert(two.Tag is null, "It goes with the style");

        // A property .NET keeps, and objects that are equal.
        var counted = new Counted { Tag = string.Concat("a", "b") };
        ((Canvas)window.Content).Children.Add(counted);
        window.Styles.Add(new Style(x => x.OfType<Counted>().PropertyEquals(Counted.CountProperty, 3)) { Setters = { new Setter(Layoutable.HeightProperty, 33d) } });
        window.Styles.Add(new Style(x => x.OfType<Counted>().PropertyEquals(Control.TagProperty, "ab")) { Setters = { new Setter(Layoutable.WidthProperty, 44d) } });
        window.UpdateLayout();
        Assert(counted.Width == 44 && double.IsNaN(counted.Height), $"An equal object matches, another number does not: {counted.Width} x {counted.Height}");
        counted.Count = 3;
        Assert(counted.Height == 33, $"The number does when it comes: {counted.Height}");
        counted.Count = 4;
        Assert(double.IsNaN(counted.Height), $"And no more when it goes: {counted.Height}");

        var selector = new Style(x => x.OfType<Border>().Class("a").Class(":pointerover").Child().Is<Control>().Name("b")).Selector;
        Assert(selector!.ToString() == "Border.a:pointerover > :is(Control)#b", $"The text of a selector: {selector}");
        window.Close();

        static (Style?, object) Colored()
        {
            var value = new SolidColorBrush(Colors.Red);
            return (new Style(x => x.OfType<Border>()) { Setters = { new Setter(Control.TagProperty, value) } }, value);
        }
    }

    private static void TestStylesThatChange()
    {
        var panel = new Canvas();
        var window = new Window { Width = 400, Height = 300, Content = panel };
        window.Show();
        Border Add(params string[] classes)
        {
            var added = new Border();
            added.Classes.AddRange(classes);
            panel.Children.Add(added);
            window.UpdateLayout();
            return added;
        }

        // A setter that fails is an error at each element, and the style works when it is corrected.
        var wrong = new Setter(Layoutable.HeightProperty, "no number");
        window.Styles.Add(new Style(x => x.OfType<Border>().Class("bad")) { Setters = { wrong } });
        for (int i = 0; i < 2; i++)
        {
            bool refused = false;
            try { Add("bad"); }
            catch (InvalidCastException) { refused = true; }
            Assert(refused, $"A value of another type is refused at element {i}");
        }
        wrong.Value = 12d;
        Assert(Add("bad").Height == 12, "The corrected setter gives its value");

        // The next element gets the value a setter has then.
        var changing = new Setter(Layoutable.WidthProperty, 10d);
        window.Styles.Add(new Style(x => x.OfType<Border>().Class("next")) { Setters = { changing } });
        Assert(Add("next").Width == 10, "The first value");
        changing.Value = 20d;
        Assert(Add("next").Width == 20, "The next element has the next value");

        // A theme that is made for each question lives as long as FerroUI uses it, with what its setters have.
        int made = 0;
        window.Resources = new Making(typeof(Plain), () =>
        {
            made++;
            return new ControlTheme(typeof(Plain)) { Setters = { new Setter(Control.TagProperty, new object()) }, Children = { new Style(x => x.Nesting().Class("late")) { Setters = { new Setter(Control.TagProperty, new Version(1, 2)) } } } };
        });
        var themed = new Plain();
        panel.Children.Add(themed);
        window.UpdateLayout();
        Assert(made > 0 && themed.Tag is not null, "The theme gives an object");
        for (int i = 0; i < 2; i++) { GC.Collect(); GC.WaitForPendingFinalizers(); Dispatcher.UIThread.RunJobs(); }
        themed.Classes.Add("late");
        Assert(themed.Tag is Version, $"An object of the theme is there after a collection: {themed.Tag}");
        window.Close();
    }

    private sealed class Plain : Control;

    /// <summary>Resources with one that is made anew each time.</summary>
    private sealed class Making(object key, Func<object> make) : ResourceDictionary
    {
        public override bool TryGetResource(object asked, ThemeVariant? theme, out object? value)
        {
            value = Equals(asked, key) ? make() : null;
            return value is not null;
        }
    }
}
