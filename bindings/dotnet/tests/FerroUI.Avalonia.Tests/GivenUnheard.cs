using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Avalonia;
using Avalonia.Animation;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Data;
using Avalonia.Media;
using Avalonia.Styling;
using Avalonia.Threading;

namespace FerroUI.Avalonia.Tests;

/// <summary>What elements show and hear while values come and go by chance, some of which nobody hears: brushes and texts, over a style, a theme and an inherited value, and below an animation; on an element
/// that coerces them, one a style asks for its brush, and one another element is bound to. A program with the official packages says the same.</summary>
internal static class GivenUnheard
{
    public const int Count = 120, Steps = 50;

    /// <summary>A number of four digits for each run of steps, and what the elements with a transition, a value of FerroUI and a handler that comes later say.</summary>
    public const string Expected =
        "742835ddd81f312f0e87db2ff3dee00201686fe82e0c2d2f6b1236cf2fd47c849e2b86b75eefcce8ede747d7eb9da654ee12b46c563cbdf9d972021e998fbfb1050159219069225718aee78582bb0b5a" +
        "b0262ff524c699eb3836f12045fb8491960d576009430914cdeea0672feb25b1874fd73138ac908d03e1dce7a520b999eb5aa4d08344867ac2c83b6a8b25a7a3ce3e011b81c8fe675967cda26acfbb5f" +
        "5aafed19cb5c6079233268ae384dd758bcf9082603abf5ebd11907181de0fb13be60abc932e68c2b0436b59b3a2576817a33cb9ccf8e34f6950ab1da650e37888ff1a5b0aed647f5c0e863b0dd9a0327";

    /// <summary>A brush with a transition is the new one at once with FerroUI, and is heard once: FerroUI draws those on the way (`docs/porting/DEVIATIONS.md`). With the official packages such a
    /// line says the brush the transition begins with, which is what is drawn here.</summary>
    public const string ExpectedCases = """
        a brush, a transition, set: 0, 0 ()
        drawn -
        a brush, a transition, set again: 1, 1 ()
        drawn -
        a brush, a transition, current: 2, 2 ()
        a brush, a transition, current again: 0, 0 ()
        a brush, a transition, cleared: -, - ()
        a brush, a transition, current first: 1, 1 ()
        a brush, a transition, set over it: 2, 2 ()
        drawn 1
        a brush, a transition, set and cleared: 2, 2 ()
        a brush, a transition, set: 0, 0 (2-0)
        drawn 2
        a brush, a transition, set again: 1, 1 (0-1)
        drawn 2
        a brush, a transition, current: 2, 2 (1-2)
        a brush, a transition, current again: 0, 0 (2-0)
        a brush, a transition, cleared: 2, 2 (0-2)
        a brush, a transition, current first: 1, 1 (2-1)
        a brush, a transition, set over it: 2, 2 (1-2)
        drawn 1
        a brush, a transition, set and cleared: 2, 2 (2-1, 1-2)
        a brush, a handler that comes, set: 0, 0 ()
        a brush, a handler that comes, set again: 1, 1 ()
        a brush, a handler that comes, current: 2, 2 ()
        a brush, a handler that comes, current again: 0, 0 ()
        a brush, a handler that comes, cleared: -, - ()
        a brush, a handler that comes, current first: 1, 1 ()
        a brush, a handler that comes, set over it: 2, 2 ()
        a brush, a handler that comes, set and cleared: -, - ()
        a brush, a handler that comes, set: 0, 0 (--0)
        a brush, a handler that comes, set again: 1, 1 (0-1, later 0-1)
        a brush, a handler that comes, current: 2, 2 (1-2, later 1-2)
        a brush, a handler that comes, current again: 0, 0 (2-0, later 2-0)
        a brush, a handler that comes, cleared: -, - (0--, later 0--)
        a brush, a handler that comes, current first: 1, 1 (--1, later --1)
        a brush, a handler that comes, set over it: 2, 2 (1-2, later 1-2)
        a brush, a handler that comes, set and cleared: -, - (2-1, later 2-1, 1--, later 1--)
        a brush, a handler that clears, set: 0, 0 ()
        a brush, a handler that clears, set again: 1, 1 ()
        a brush, a handler that clears, current: 2, 2 ()
        a brush, a handler that clears, current again: 0, 0 ()
        a brush, a handler that clears, cleared: -, - ()
        a brush, a handler that clears, current first: 1, 1 ()
        a brush, a handler that clears, set over it: 2, 2 ()
        a brush, a handler that clears, set and cleared: -, - ()
        a brush, a handler that clears, set: -, - (--0, 0--)
        a brush, a handler that clears, set again: 1, 1 (--1)
        a brush, a handler that clears, current: 2, 2 (1-2)
        a brush, a handler that clears, current again: 0, 0 (2-0)
        a brush, a handler that clears, cleared: -, - (0--)
        a brush, a handler that clears, current first: 1, 1 (--1)
        a brush, a handler that clears, set over it: 2, 2 (1-2)
        a brush, a handler that clears, set and cleared: -, - (2-1, 1--)
        a brush, a handler that gives, set: 0, 0 ()
        a brush, a handler that gives, set again: 1, 1 ()
        a brush, a handler that gives, current: 2, 2 ()
        a brush, a handler that gives, current again: 0, 0 ()
        a brush, a handler that gives, cleared: -, - ()
        a brush, a handler that gives, current first: 1, 1 ()
        a brush, a handler that gives, set over it: 2, 2 ()
        a brush, a handler that gives, set and cleared: -, - ()
        a brush, a handler that gives, set: 3, 3 (--0, 0-3)
        a brush, a handler that gives, set again: 1, 1 (3-1)
        a brush, a handler that gives, current: 2, 2 (1-2)
        a brush, a handler that gives, current again: 0, 0 (2-0)
        a brush, a handler that gives, cleared: -, - (0--)
        a brush, a handler that gives, current first: 1, 1 (--1)
        a brush, a handler that gives, set over it: 2, 2 (1-2)
        a brush, a handler that gives, set and cleared: -, - (2-1, 1--)
        a text, a handler that comes, set: 0, 0 ()
        a text, a handler that comes, set again: 1, 1 ()
        a text, a handler that comes, current: 2, 2 ()
        a text, a handler that comes, current again: 0, 0 ()
        a text, a handler that comes, cleared: -, - ()
        a text, a handler that comes, current first: 1, 1 ()
        a text, a handler that comes, set over it: 2, 2 ()
        a text, a handler that comes, set and cleared: -, - ()
        a text, a handler that comes, set: 0, 0 (--0)
        a text, a handler that comes, set again: 1, 1 (0-1, later 0-1)
        a text, a handler that comes, current: 2, 2 (1-2, later 1-2)
        a text, a handler that comes, current again: 0, 0 (2-0, later 2-0)
        a text, a handler that comes, cleared: -, - (0--, later 0--)
        a text, a handler that comes, current first: 1, 1 (--1, later --1)
        a text, a handler that comes, set over it: 2, 2 (1-2, later 1-2)
        a text, a handler that comes, set and cleared: -, - (2-1, later 2-1, 1--, later 1--)
        a text, a handler that clears, set: 0, 0 ()
        a text, a handler that clears, set again: 1, 1 ()
        a text, a handler that clears, current: 2, 2 ()
        a text, a handler that clears, current again: 0, 0 ()
        a text, a handler that clears, cleared: -, - ()
        a text, a handler that clears, current first: 1, 1 ()
        a text, a handler that clears, set over it: 2, 2 ()
        a text, a handler that clears, set and cleared: -, - ()
        a text, a handler that clears, set: -, - (--0, 0--)
        a text, a handler that clears, set again: 1, 1 (--1)
        a text, a handler that clears, current: 2, 2 (1-2)
        a text, a handler that clears, current again: 0, 0 (2-0)
        a text, a handler that clears, cleared: -, - (0--)
        a text, a handler that clears, current first: 1, 1 (--1)
        a text, a handler that clears, set over it: 2, 2 (1-2)
        a text, a handler that clears, set and cleared: -, - (2-1, 1--)
        a text, a handler that gives, set: 0, 0 ()
        a text, a handler that gives, set again: 1, 1 ()
        a text, a handler that gives, current: 2, 2 ()
        a text, a handler that gives, current again: 0, 0 ()
        a text, a handler that gives, cleared: -, - ()
        a text, a handler that gives, current first: 1, 1 ()
        a text, a handler that gives, set over it: 2, 2 ()
        a text, a handler that gives, set and cleared: -, - ()
        a text, a handler that gives, set: 3, 3 (--0, 0-3)
        a text, a handler that gives, set again: 1, 1 (3-1)
        a text, a handler that gives, current: 2, 2 (1-2)
        a text, a handler that gives, current again: 0, 0 (2-0)
        a text, a handler that gives, cleared: -, - (0--)
        a text, a handler that gives, current first: 1, 1 (--1)
        a text, a handler that gives, set over it: 2, 2 (1-2)
        a text, a handler that gives, set and cleared: -, - (2-1, 1--)
        """;

    /// <summary>What FerroUI has in its own property, which is drawn: only a program with FerroUI asks.</summary>
    public static Func<AvaloniaObject, AvaloniaProperty, object?>? Drawn;

    public static string Say() => string.Concat(Enumerable.Range(0, Count).Select(static seed => Number(Say(seed))));

    /// <summary>The first run of steps with something else, and what was said there.</summary>
    public static string? Differs()
    {
        for (int seed = 0; seed < Count; seed++)
            if (Say(seed) is var said && Number(said) != Expected.Substring(seed * 4, 4)) return $"{seed}: {said}";
        return null;
    }

    private static string Number(string said)
    {
        uint number = 2166136261;
        foreach (char one in said) number = (number ^ one) * 16777619;
        return (number >> 16 ^ number & 0xffff).ToString("x4", CultureInfo.InvariantCulture);
    }

    private static readonly IBrush[] s_brushes = [Brushes.Red, Brushes.Green, Brushes.Blue, Brushes.Yellow];
    private static readonly string[] s_texts = ["one", "two", "three", "four"];

    private static string Name(object? value) => value switch
    {
        null => "-",
        string text => Array.IndexOf(s_texts, text) is >= 0 and var at ? $"{at}" : text.Length == 0 ? "-" : text,
        ISolidColorBrush brush => Array.FindIndex(s_brushes, one => ((ISolidColorBrush)one).Color == brush.Color) is >= 0 and var at ? $"{at}" : "t",
        _ => "?",
    };

    /// <summary>One whose class makes blue of red.</summary>
    private sealed class Coerced : Border
    {
        static Coerced() => BackgroundProperty.OverrideMetadata<Coerced>(new StyledPropertyMetadata<IBrush?>(coerce: static (_, value) => value == Brushes.Red ? Brushes.Blue : value));
    }

    public static string Say(int seed)
    {
        uint state = (uint)seed * 0x9E3779B9 + 0x6C078965;
        int Any(int most)
        {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            return (int)(state % (uint)most);
        }

        List<string> said = [];
        var asked = new Border();
        asked.Styles.Add(new Style(static x => x.OfType<Border>().PropertyEquals(Border.BackgroundProperty, Brushes.Red)) { Setters = { new Setter(Visual.OpacityProperty, 0.5) } });
        var (from, bound) = (new Border(), new Border());
        bound.Bind(Border.BackgroundProperty, new Binding("Background") { Source = from });
        (Control Element, AvaloniaProperty Property)[] all =
        [
            (new Border(), Border.BackgroundProperty), (new TextBlock(), TextBlock.TextProperty), (new Button(), TemplatedControl.BackgroundProperty),
            (new TextBlock { Text = "x" }, TextBlock.ForegroundProperty), (new Coerced(), Border.BackgroundProperty), (asked, Border.BackgroundProperty), (from, Border.BackgroundProperty),
        ];
        var panel = new StackPanel();
        panel.SetValue(TextBlock.ForegroundProperty, Brushes.Yellow);
        foreach (var (element, property) in all)
        {
            object given = property == TextBlock.TextProperty ? s_texts[3] : s_brushes[3];
            element.Styles.Add(new Style(static x => x.Is<Control>().Class("on")) { Setters = { new Setter(property, given) } });
            panel.Children.Add(element);
        }

        panel.Children.Add(bound);
        var window = new Window { Width = 300, Height = 300, Content = panel };
        window.Show();
        var (animated, hearers) = (new IDisposable?[all.Length], new EventHandler<AvaloniaPropertyChangedEventArgs>?[all.Length]);
        for (int step = 0; step < Steps; step++)
        {
            int at = Any(all.Length), value = Any(4);
            var (element, property) = all[at];
            object given = property == TextBlock.TextProperty ? s_texts[value] : s_brushes[value];
            switch (Any(12))
            {
                case 0 or 1 or 2: element.SetValue(property, given); break;
                case 3: element.SetValue(property, given); element.ClearValue(property); break;
                case 4 or 5: element.SetCurrentValue(property, given); break;
                case 6: element.ClearValue(property); break;
                case 7: if (!element.Classes.Remove("on")) element.Classes.Add("on"); break;
                case 8:
                    if (animated[at] is { } animation) animation.Dispose();
                    animated[at] = animated[at] is null ? element.SetValue(property, given, BindingPriority.Animation) : null;
                    break;
                case 9:
                    if (hearers[at] is { } hearer)
                    {
                        element.PropertyChanged -= hearer;
                        hearers[at] = null;
                    }
                    else element.PropertyChanged += hearers[at] = (_, e) => { if (e.Property == property) said.Add($"[{at} {Name(e.OldValue)}-{Name(e.NewValue)}]"); };
                    break;
                case 10:
                    Dispatcher.UIThread.RunJobs();
                    if (Drawn is not { } drawn) break;
                    for (int which = 0; which < all.Length; which++)
                        if (Name(drawn(all[which].Element, all[which].Property)) is var name && name != Name(all[which].Element.GetValue(all[which].Property))) said.Add($"{which} is drawn {name}");
                    break;
                default: element.SetValue(property, null); break;
            }

            said.Add($"{at} {Name(element.GetValue(property))}{(element.IsSet(property) ? "" : "'")} {element.Opacity.ToString(CultureInfo.InvariantCulture)} {Name(bound.Background)}");
        }

        window.Close();
        return string.Join(", ", said);
    }

    /// <summary>What a brush with a transition shows at once, and what is heard where a handler comes, or takes the value away, while the change is told.</summary>
    public static string SayCases()
    {
        List<string> said = [];
        foreach (bool isText in new[] { false, true })
        {
            foreach (string what in new[] { "a transition", "a handler that comes", "a handler that clears", "a handler that gives" })
            {
                if (isText && what == "a transition") continue;
                Control element = isText ? new TextBlock() : new Border();
                AvaloniaProperty property = isText ? TextBlock.TextProperty : Border.BackgroundProperty;
                object[] given = isText ? s_texts : s_brushes;
                if (what == "a transition") element.Transitions = [new BrushTransition { Property = Border.BackgroundProperty, Duration = TimeSpan.FromHours(1) }];
                var window = new Window { Width = 300, Height = 300, Content = element };
                window.Show();
                Dispatcher.UIThread.RunJobs();
                List<string> heard = [];
                void Later(object? sender, AvaloniaPropertyChangedEventArgs e) { if (e.Property == property) heard.Add($"later {Name(e.OldValue)}-{Name(e.NewValue)}"); }
                bool isOnce = true;
                void Hear(object? sender, AvaloniaPropertyChangedEventArgs e)
                {
                    if (e.Property != property) return;
                    heard.Add($"{Name(e.OldValue)}-{Name(e.NewValue)}");
                    if (!isOnce) return;
                    isOnce = false;
                    if (what == "a handler that comes") element.PropertyChanged += Later;
                    if (what == "a handler that clears") element.ClearValue(property);
                    if (what == "a handler that gives") element.SetCurrentValue(property, given[3]);
                }

                foreach (bool isHeard in new[] { false, true })
                {
                    if (isHeard) element.PropertyChanged += Hear;
                    foreach (var (step, does) in new (string, Action)[]
                    {
                        ("set", () => element.SetValue(property, given[0])), ("set again", () => element.SetValue(property, given[1])), ("current", () => element.SetCurrentValue(property, given[2])),
                        ("current again", () => element.SetCurrentValue(property, given[0])), ("cleared", () => element.ClearValue(property)), ("current first", () => element.SetCurrentValue(property, given[1])),
                        ("set over it", () => element.SetValue(property, given[2])), ("set and cleared", () => { element.SetValue(property, given[1]); element.ClearValue(property); }),
                    })
                    {
                        does();
                        var now = Name(element.GetValue(property));
                        Dispatcher.UIThread.RunJobs();
                        said.Add($"{(isText ? "a text" : "a brush")}, {what}, {step}: {now}, {Name(element.GetValue(property))} ({string.Join(", ", heard)})");
                        if (Drawn is { } drawn && Name(drawn(element, property)) is var name && name != Name(element.GetValue(property))) said.Add($"drawn {name}");
                        heard.Clear();
                    }
                }

                window.Close();
            }
        }
        return string.Join("\n", said);
    }
}
