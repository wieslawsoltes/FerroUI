using System;
using System.Collections.Generic;
using System.Linq;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Documents;
using Avalonia.Controls.Primitives;
using Avalonia.Data;
using Avalonia.Media;
using Avalonia.Styling;
using Avalonia.Threading;

namespace FerroUI.Avalonia.Tests;

/// <summary>A brush is given over another one, and who hears it writes the property again meanwhile: the property has the value that was written last, as the kind that is, an own or a
/// current one. A program with the official packages says the same.</summary>
internal static class GivenMeanwhile
{
    /// <summary>For each of <see cref="Does"/>, which the handler does: what was heard, what the element has then, and what it has when a style gives the property gold, which only a value of
    /// its own hides. One property is inherited, blue from above: FerroUI tells its change at once. The change of the other one waits for the end of the write.</summary>
    public const string Expected = """
        Foreground, Lime as its own value over its own one: Red>Lime = Lime, Lime | Red>Lime Lime>Pink = Pink, Pink | Red>Lime Lime>none = none, none | Red>Lime Lime>Blue = Blue, Gold | Red>Lime Lime>Pink = Pink, Pink | Red>Lime Lime>none = none, none
        Foreground, none as its own value over its own one: Red>none = none, none | Red>none none>Pink = Pink, Pink | Red>none = none, none | Red>none none>Blue = Blue, Gold | Red>none none>Pink = Pink, Pink | Red>none = none, none
        Foreground, Lime as a current value over its own one: Red>Lime = Lime, Lime | Red>Lime Lime>Pink = Pink, Pink | Red>Lime Lime>none = none, none | Red>Lime Lime>Blue = Blue, Gold | Red>Lime Lime>Pink = Pink, Pink | Red>Lime Lime>none = none, none
        Foreground, none as a current value over its own one: Red>none = none, none | Red>none none>Pink = Pink, Pink | Red>none = none, none | Red>none none>Blue = Blue, Gold | Red>none none>Pink = Pink, Pink | Red>none = none, none
        Foreground, Lime as its own value over a current one: Red>Lime = Lime, Lime | Red>Lime Lime>Pink = Pink, Pink | Red>Lime Lime>none = none, none | Red>Lime Lime>Blue = Blue, Gold | Red>Lime Lime>Pink = Pink, Pink | Red>Lime Lime>none = none, none
        Foreground, none as its own value over a current one: Red>none = none, none | Red>none none>Pink = Pink, Pink | Red>none = none, none | Red>none none>Blue = Blue, Gold | Red>none none>Pink = Pink, Pink | Red>none = none, none
        Foreground, Lime as a current value over a current one: Red>Lime = Lime, Gold | Red>Lime Lime>Pink = Pink, Pink | Red>Lime Lime>none = none, none | Red>Lime Lime>Blue = Blue, Gold | Red>Lime Lime>Pink = Pink, Gold | Red>Lime Lime>none = none, Gold
        Foreground, none as a current value over a current one: Red>none = none, Gold | Red>none none>Pink = Pink, Pink | Red>none = none, none | Red>none none>Blue = Blue, Gold | Red>none none>Pink = Pink, Gold | Red>none = none, Gold
        BorderBrush, Lime as its own value over its own one: Red>Lime = Lime, Lime | Red>Lime Lime>Pink = Pink, Pink | Red>Lime Lime>none = none, none | Red>Lime Lime>none = none, Gold | Red>Lime Lime>Pink = Pink, Pink | Red>Lime Lime>none = none, none
        BorderBrush, none as its own value over its own one: Red>none = none, none | Red>none none>Pink = Pink, Pink | Red>none = none, none | Red>none = none, Gold | Red>none none>Pink = Pink, Pink | Red>none = none, none
        BorderBrush, Lime as a current value over its own one: Red>Lime = Lime, Lime | Red>Lime Lime>Pink = Pink, Pink | Red>Lime Lime>none = none, none | Red>Lime Lime>none = none, Gold | Red>Lime Lime>Pink = Pink, Pink | Red>Lime Lime>none = none, none
        BorderBrush, none as a current value over its own one: Red>none = none, none | Red>none none>Pink = Pink, Pink | Red>none = none, none | Red>none = none, Gold | Red>none none>Pink = Pink, Pink | Red>none = none, none
        BorderBrush, Lime as its own value over a current one: Red>Lime = Lime, Lime | Red>Lime Lime>Pink = Pink, Pink | Red>Lime Lime>none = none, none | Red>Lime Lime>none = none, Gold | Red>Lime Lime>Pink = Pink, Pink | Red>Lime Lime>none = none, none
        BorderBrush, none as its own value over a current one: Red>none = none, none | Red>none none>Pink = Pink, Pink | Red>none = none, none | Red>none = none, Gold | Red>none none>Pink = Pink, Pink | Red>none = none, none
        BorderBrush, Lime as a current value over a current one: Red>Lime = Lime, Gold | Red>Lime Lime>Pink = Pink, Pink | Red>Lime Lime>none = none, none | Red>Lime Lime>none = none, Gold | Red>Lime Lime>Pink = Pink, Gold | Red>Lime Lime>none = none, Gold
        BorderBrush, none as a current value over a current one: Red>none = none, Gold | Red>none none>Pink = Pink, Pink | Red>none = none, none | Red>none = none, Gold | Red>none none>Pink = Pink, Gold | Red>none = none, Gold
        """;

    private static readonly string[] Does = ["nothing", "own", "own none", "taken away", "current", "current none"];

    /// <summary><paramref name="drawn"/> says what FerroUI draws with: the same.</summary>
    public static string Say(Func<AvaloniaObject, AvaloniaProperty, object?>? drawn = null)
    {
        var panel = new StackPanel();
        TextElement.SetForeground(panel, Brushes.Blue);
        List<(string What, List<Func<string>> Says)> lines = [];
        foreach (var property in new[] { TemplatedControl.ForegroundProperty, TemplatedControl.BorderBrushProperty })
        {
            foreach (var (isOverCurrent, isCurrent) in new[] { (false, false), (false, true), (true, false), (true, true) })
            {
                foreach (var brush in new[] { Brushes.Lime, null })
                {
                    static string Kind(bool isCurrent) => isCurrent ? "a current" : "its own";
                    lines.Add(($"{property.Name}, {Name(brush)} as {Kind(isCurrent)} value over {Kind(isOverCurrent)} one", Does.Select(does =>
                    {
                        // FerroUI hears a property itself that a binding follows, and is told its change at once then.
                        var (alone, followed) = (new ContentControl(), new ContentControl());
                        var follower = new Border { [!Border.BackgroundProperty] = new Binding(property.Name) { Source = followed } };
                        panel.Children.AddRange([alone, followed, follower]);
                        return (Func<string>)(() =>
                        {
                            string Says(ContentControl one) => Case(one, property, isOverCurrent, isCurrent, brush, does, drawn);
                            var (says, saysFollowed) = (Says(alone), Says(followed));
                            string follows = Name(follower.Background), has = Name(followed.GetValue(property));
                            return says + (saysFollowed == says ? "" : $" (followed: {saysFollowed})") + (follows == has ? "" : $" (the follower has {follows})");
                        });
                    }).ToList()));
                }
            }
        }

        var window = new Window { Width = 300, Height = 300, Content = panel };
        window.Styles.Add(new Style(static x => x.OfType<ContentControl>().Class("on"))
        {
            Setters = { new Setter(TemplatedControl.ForegroundProperty, Brushes.Gold), new Setter(TemplatedControl.BorderBrushProperty, Brushes.Gold) },
        });
        window.Show();
        Dispatcher.UIThread.RunJobs();
        string said = string.Join("\n", lines.Select(static line => $"{line.What}: {string.Join(" | ", line.Says.Select(static says => says()))}"));
        window.Close();
        return said;
    }

    private static string Case(ContentControl one, StyledProperty<IBrush?> property, bool isOverCurrent, bool isCurrent, IBrush? brush, string does, Func<AvaloniaObject, AvaloniaProperty, object?>? drawn)
    {
        void Give(IBrush? value, bool isCurrentOne)
        {
            if (isCurrentOne) one.SetCurrentValue(property, value);
            else one.SetValue(property, value);
        }

        string Shows()
        {
            string shown = Name(one.GetValue(property)), draws = drawn is null ? shown : Name(drawn(one, property));
            return draws == shown ? shown : $"{shown} (drawn {draws})";
        }

        List<string> heard = [];
        var (isHeard, acts) = (false, true);
        one.PropertyChanged += (_, e) =>
        {
            if (!isHeard || e.Property != property) return;
            heard.Add($"{Name(e.OldValue)}>{Name(e.NewValue)}");
            if (!acts) return;
            acts = false;
            if (does == "taken away") one.ClearValue(property);
            else if (does != "nothing") Give(does.EndsWith("none") ? null : Brushes.Pink, does.StartsWith("current"));
        };
        Give(Brushes.Red, isOverCurrent);
        isHeard = true;
        Give(brush, isCurrent);
        isHeard = false;
        string shows = Shows();
        one.Classes.Add("on");
        return $"{string.Join(" ", heard)} = {shows}, {Shows()}";
    }

    private static string Name(object? brush) => (brush as ISolidColorBrush)?.Color.ToString() ?? "none";
}
