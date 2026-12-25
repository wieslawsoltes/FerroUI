using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Threading;
using Avalonia;
using Avalonia.Animation;
using Avalonia.Controls;
using Avalonia.Controls.Presenters;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Diagnostics;
using Avalonia.Headless;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Styling;
using Avalonia.Threading;
using Avalonia.VisualTree;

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

        // One without a selector is for the element that has it, and one that sets nothing changes nothing.
        var around = new Border { Child = new Border(), Styles = { new Style { Setters = { new Setter(Layoutable.HeightProperty, 40d) } } } };
        ((Canvas)window.Content).Children.Add(around);
        window.UpdateLayout();
        Assert((around.Height, around.Child.Height) is (40, double.NaN), $"The style is for the element that has it: {around.Height}, {around.Child.Height}");
        window.Styles.Add(new Style(static x => x.OfType<Border>()));
        window.UpdateLayout();
        Assert((one.Width, around.Height) is (20, 40), $"A style without setters changes nothing: {one.Width}, {around.Height}");
        window.Styles.RemoveAt(3);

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
        var own = new Style(x => x.OfType<Counted>().Class("a")).Selector;
        Assert(own!.ToString() == "Counted.a", $"A class of an application has its name alone in it: {own}");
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
        window.Resources.MergedDictionaries.Add(new Making(typeof(Plain), () =>
        {
            made++;
            return new ControlTheme(typeof(Plain)) { Setters = { new Setter(Control.TagProperty, new object()) }, Children = { new Style(x => x.Nesting().Class("late")) { Setters = { new Setter(Control.TagProperty, new Version(1, 2)) } } } };
        }));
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

    /// <summary>What gives an element its values, as the original tells it: what is set on it, a theme and the styles with their setters, on or off, what a template
    /// gives, and an animation, the weakest first.</summary>
    private static void TestFramesOfValues()
    {
        Assert(new Border().GetValueStoreDiagnostic().AppliedFrames.Count == 0, "An element nobody gave a value has no frames");
        var theme = new ControlTheme(typeof(Border)) { Setters = { new Setter(Layoutable.MinWidthProperty, 5.0) } };
        var (plain, waiting) = (Wide(20), Wide(30, "on"));
        plain.Setters.Add(new Setter(Layoutable.HorizontalAlignmentProperty, HorizontalAlignment.Left));
        var element = new Border { Width = 100, VerticalAlignment = VerticalAlignment.Top, Tag = theme, Theme = theme };
        var window = new Window { Width = 200, Height = 200, Styles = { plain, waiting }, Content = element };
        window.Show();
        element.SetValue(Layoutable.MaxHeightProperty, 150.0, BindingPriority.Template);
        element.SetValue(Border.BackgroundProperty, Brushes.Red, BindingPriority.Template);
        string Frames() => string.Join("; ", element.GetValueStoreDiagnostic().AppliedFrames.Select(static frame =>
            $"{frame.Type} {frame.Priority} {frame.IsActive}: {string.Join(", ", frame.Values.Select(static entry => $"{entry.Property.Name} {(entry.Value is ControlTheme ? "theme" : Convert.ToString(entry.Value, CultureInfo.InvariantCulture))}").Order(StringComparer.Ordinal))}"));
        const string Set = "Local LocalValue True: Tag theme, Theme theme, VerticalAlignment Top, Width 100", Styled = "Theme Style True: MinWidth 5; Style Style True: HorizontalAlignment Left, Width 20",
            Given = "Template Template True: Background Red, MaxHeight 150";
        Assert(Frames() == $"{Set}; {Styled}; {Given}; Style StyleTrigger False: Width 30", $"The frames of an element: {Frames()}");
        object?[] sources = [null, theme, plain, element, waiting];
        Assert(element.GetValueStoreDiagnostic().AppliedFrames.Select(static frame => frame.Source).SequenceEqual(sources), "Where each frame is from");

        // A style that is turned on, a value that is taken away, and one of an animation.
        element.Classes.Add("on");
        element.ClearValue(Layoutable.WidthProperty);
        using var later = new CancellationTokenSource();
        var animation = new Animation { Duration = TimeSpan.FromMinutes(1), Children = { new KeyFrame { Cue = new Cue(0), Setters = { new Setter(Visual.OpacityProperty, 0.5) } }, new KeyFrame { Cue = new Cue(1), Setters = { new Setter(Visual.OpacityProperty, 0.5) } } } };
        _ = animation.RunAsync(element, later.Token);
        for (int i = 0; i < 200 && !element.IsAnimating(Visual.OpacityProperty); i++)
        {
            Dispatcher.UIThread.RunJobs();
            AvaloniaHeadlessPlatform.ForceRenderTimerTick();
        }
        Assert(Frames() == $"{Set[..^11]}; {Styled}; {Given}; Style StyleTrigger True: Width 30; Template Animation True: Opacity 0.5", $"The frames with an animation: {Frames()}");
        Assert(element.GetValueStoreDiagnostic().AppliedFrames[^1].Source == element, "An animation gives a value of the element");
        later.Cancel();
        window.Close();
    }

    private static void TestResources()
    {
        var (one, two) = (new Border(), new Border());
        var (inner, outer) = (new Canvas { Children = { one } }, new Canvas());
        outer.Children.AddRange([inner, two]);
        var window = new Window { Width = 400, Height = 300, Content = outer, RequestedThemeVariant = ThemeVariant.Light };
        window.Show();

        // Keys of every kind, and the object that was given.
        var (brush, immutable, number) = (new SolidColorBrush(Colors.Red), new global::Avalonia.Media.Immutable.ImmutableSolidColorBrush(Colors.Blue), (object)(1, "a"));
        window.Resources["brush"] = brush;
        window.Resources[typeof(string)] = immutable;
        window.Resources[(1, "a")] = "text";
        window.Resources["size"] = 12d;
        Assert(ReferenceEquals(one.FindResource("brush"), brush) && ReferenceEquals(one.FindResource(typeof(string)), immutable), "The objects are those that were given");
        Assert((string?)one.FindResource(number) == "text" && (double?)one.FindResource("size") == 12, "A key is one that is equal");
        Assert(window.Resources.Count == 4 && window.Resources.Keys.Contains((1, "a")), $"The keys: {string.Join(", ", window.Resources.Keys)}");
        bool refused = false;
        try { window.Resources.Add("size", 1d); }
        catch (ArgumentException) { refused = true; }
        Assert(refused, "A key is there once");

        // What is made later is made once, and may ask for the key it takes the place of.
        int made = 0;
        inner.Resources.AddOrThrow("later", () => { made++; return new SolidColorBrush(Colors.Green); });
        Assert(made == 0 && ReferenceEquals(one.FindResource("later"), one.FindResource("later")) && made == 1, $"Made {made} times");

        // Properties follow a resource: through a style, through a variant, and another one nearer to the element.
        var follows = new global::Avalonia.Markup.Xaml.MarkupExtensions.DynamicResourceExtension("paint");
        window.Styles.Add(new Style(x => x.OfType<Border>()) { Setters = { new Setter(Border.BackgroundProperty, follows), new Setter(Layoutable.WidthProperty, new global::Avalonia.Markup.Xaml.MarkupExtensions.DynamicResourceExtension("size")) } });
        var (light, dark) = (new ResourceDictionary { ["paint"] = Colors.White }, new ResourceDictionary { ["paint"] = Brushes.Black });
        window.Resources.ThemeDictionaries[ThemeVariant.Light] = light;
        window.Resources.ThemeDictionaries[ThemeVariant.Dark] = dark;
        window.UpdateLayout();
        Assert(one.Background is ISolidColorBrush { Color: var white } && white == Colors.White && one.Width == 12, $"A color is a brush: {one.Background}, {one.Width}");
        int variants = 0, changes = 0;
        one.ActualThemeVariantChanged += (_, _) => variants++;
        one.ResourcesChanged += (_, _) => changes++;
        window.RequestedThemeVariant = ThemeVariant.Dark;
        Assert(ReferenceEquals(one.Background, Brushes.Black) && ReferenceEquals(two.Background, Brushes.Black) && variants == 1, $"The other variant has its own: {one.Background}, told {variants} times");
        window.RequestedThemeVariant = new ThemeVariant("Night", ThemeVariant.Dark);
        Assert(ReferenceEquals(one.Background, Brushes.Black) && one.ActualThemeVariant.Key is "Night", $"One of an application inherits: {one.Background}, {one.ActualThemeVariant}");
        Assert(changes == 0, "A variant changes no resource");
        inner.Resources["paint"] = brush;
        Assert(ReferenceEquals(one.Background, brush) && ReferenceEquals(two.Background, Brushes.Black) && changes == 1, $"The nearer one counts: {one.Background}, {two.Background}, told {changes} times");
        inner.Resources.Remove("paint");
        window.Resources["size"] = 20d;
        Assert(ReferenceEquals(one.Background, Brushes.Black) && one.Width == 20, $"Without it the outer one: {one.Background}, {one.Width}");

        // One that is bound, and what ends it.
        var bound = one.Bind(Border.BorderBrushProperty, new global::Avalonia.Markup.Xaml.MarkupExtensions.DynamicResourceExtension("brush"));
        Assert(ReferenceEquals(one.BorderBrush, brush), "A bound one");
        window.Resources["brush"] = immutable;
        Assert(ReferenceEquals(one.BorderBrush, immutable), "Follows");
        bound.Dispose();
        Assert(one.BorderBrush is null, $"Until it ends: {one.BorderBrush}");

        // Owners.
        var merged = new ResourceDictionary { ["late"] = 5 };
        Assert(merged.Owner is null, "Nobody has it");
        window.Resources.MergedDictionaries.Add(merged);
        Assert(ReferenceEquals(merged.Owner, window) && (int?)one.FindResource("late") == 5, $"What merges it belongs to the window: {merged.Owner}");
        refused = false;
        try { inner.Resources.MergedDictionaries.Add(merged); }
        catch (InvalidOperationException) { refused = true; }
        Assert(refused, "A dictionary has one owner");
        window.Close();
    }

    private static void AddOrThrow(this IResourceDictionary dictionary, string key, Func<object> make) => ((ResourceDictionary)dictionary).AddDeferred(key, _ => make());

    /// <summary>A button with the theme of the class it derives from, which keeps the changes it is told.</summary>
    private sealed class ToldButton : Button
    {
        public readonly List<(AvaloniaProperty Property, object? Old, object? New)> Told = [];
        protected override Type StyleKeyOverride => typeof(Button);

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == BackgroundProperty || change.Property == TemplateProperty) Told.Add((change.Property, change.OldValue, change.NewValue));
        }
    }

    private static void TestThemesAreHeard()
    {
        static string Name(object? value) => value switch { ISolidColorBrush brush => brush.Color.ToString(), null => "none", _ => value.GetType().Name };
        var (button, block) = (new ToldButton { Content = "one" }, new TextBlock { Text = "two" });
        var (follows, bound) = (new Border { [!Border.BackgroundProperty] = button[!TemplatedControl.BackgroundProperty] }, new Border());
        bound.Bind(Border.BackgroundProperty, new Binding(nameof(Button.Background)) { Source = button });
        var same = new ContentControl { Content = "three", [!TemplatedControl.TemplateProperty] = button[!TemplatedControl.TemplateProperty] };
        var (paints, templates, below) = (new List<string>(), new List<(object? Old, object? New)>(), new List<string>());
        button.PropertyChanged += (_, change) =>
        {
            if (change.Property == TemplatedControl.BackgroundProperty) paints.Add($"{Name(change.OldValue)} to {Name(change.NewValue)}");
            if (change.Property == TemplatedControl.TemplateProperty) templates.Add((change.OldValue, change.NewValue));
        };
        block.PropertyChanged += (_, change) => { if (change.Property == TextBlock.ForegroundProperty) below.Add($"{Name(change.OldValue)} to {Name(change.NewValue)}"); };
        var window = new Window { Width = 200, Height = 200, RequestedThemeVariant = ThemeVariant.Light, Content = new StackPanel { Children = { button, block, follows, bound, same } } };

        // The override, the handler and the bindings, for one change.
        void Heard(string what, params string[] changes)
        {
            var overridden = button.Told.Where(static one => one.Property == TemplatedControl.BackgroundProperty).Select(static one => $"{Name(one.Old)} to {Name(one.New)}");
            Assert(paints.SequenceEqual(changes) && overridden.SequenceEqual(changes), $"{what}: a handler hears {string.Join(", ", paints)}; the class {string.Join(", ", overridden)}; it was {string.Join(", ", changes)}");
            Assert(Equals(follows.Background, button.Background) && Equals(bound.Background, button.Background), $"{what}: what is bound shows {Name(follows.Background)} and {Name(bound.Background)}");
            paints.Clear();
            button.Told.RemoveAll(static one => one.Property == TemplatedControl.BackgroundProperty);
        }

        window.Show();
        Dispatcher.UIThread.RunJobs();
        string light = Name(button.Background);
        Heard("The theme", $"none to {light}");
        var template = button.Template;
        Assert(template is not null && templates.Count == 1 && templates[0].Old is null && Equals(templates[0].New, template) && button.Told.Count == 1 && Equals(button.Told[0].New, template), $"The template of the theme is told once, got {templates.Count} and {button.Told.Count}");
        Assert(Equals(same.Template, template) && same.GetVisualChildren().Single().GetType() == button.GetVisualChildren().Single().GetType(), "Another control has it by a binding, and builds it");
        Assert(template!.Build(button) is { Result: ContentPresenter built, NameScope: var names } && ReferenceEquals(names.Find("PART_ContentPresenter"), built) && names.Find("other") is null, "An application may build it too");
        var presenter = button.GetVisualDescendants().OfType<ContentPresenter>().First();
        var parts = new List<string>();
        presenter.PropertyChanged += (_, change) => { if (change.Property == ContentPresenter.BackgroundProperty) parts.Add($"{Name(change.OldValue)} to {Name(change.NewValue)}"); };
        below.Clear();
        string text = Name(block.Foreground);

        window.RequestedThemeVariant = ThemeVariant.Dark;
        Dispatcher.UIThread.RunJobs();
        string dark = Name(button.Background);
        Assert(light != dark, $"The variants differ: {light}, {dark}");
        Heard("Another variant", $"{light} to {dark}");
        Assert(below.SequenceEqual([$"{text} to {Name(block.Foreground)}"]) && text != Name(block.Foreground), $"The colour of a text comes from the window, got {string.Join(", ", below)}");
        Assert(parts.SequenceEqual([$"{light} to {dark}"]), $"A part of the theme's template is told too, got {string.Join(", ", parts)}");
        Assert(templates.Count == 1 && button.Told.Count == 1 && Equals(button.Template, template), $"The template stays, got {templates.Count} and {button.Told.Count}");

        // A value of the application hides that of the theme, none does so too, and without one the theme has its say again.
        button.Background = Brushes.Red;
        Heard("A local value", $"{dark} to {Name(Brushes.Red)}");
        button.ClearValue(TemplatedControl.BackgroundProperty);
        Heard("None of its own", $"{Name(Brushes.Red)} to {dark}");
        button.Background = null;
        Heard("Nothing", $"{dark} to none");
        button.ClearValue(TemplatedControl.BackgroundProperty);
        Heard("Nothing no more", $"none to {dark}");
        var style = new Style(static x => x.OfType<Button>()) { Setters = { new Setter(TemplatedControl.BackgroundProperty, Brushes.Blue) } };
        window.Styles.Add(style);
        Dispatcher.UIThread.RunJobs();
        Heard("A style of the application", $"{dark} to {Name(Brushes.Blue)}");
        window.Styles.Remove(style);
        Dispatcher.UIThread.RunJobs();
        Heard("Without the style", $"{Name(Brushes.Blue)} to {dark}");

        var own = new FuncControlTemplate<Button>(static (_, _) => new Border());
        button.Template = own;
        button.ClearValue(TemplatedControl.TemplateProperty);
        Assert(templates.Count == 3 && Equals(templates[1], ((object?)template, (object?)own)) && ReferenceEquals(templates[2].Old, own) && Equals(templates[2].New, template), $"A template of the application comes and goes, got {templates.Count}");
        window.Close();
    }

    /// <summary>Resources with one that is made anew each time.</summary>
    private sealed class Making(object key, Func<object> make) : ResourceProvider
    {
        public override bool HasResources => true;

        public override bool TryGetResource(object asked, ThemeVariant? theme, out object? value)
        {
            value = Equals(asked, key) ? make() : null;
            return value is not null;
        }
    }
}
