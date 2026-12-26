using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.RegularExpressions;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Documents;
using Avalonia.Media;
using Avalonia.Styling;
using Avalonia.Threading;

namespace FerroUI.Avalonia.Tests;

/// <summary>What those hear who inherit a value, when a handler of its change gives another one: a program with the official packages says the same.</summary>
internal static class GivenWhileTold
{
    /// <summary>What each one heard, in the order it was told in. The numbers are those of the elements: 0 is above all, 3 is below 2.</summary>
    public static string Expected => string.Join("\n", new[] { "brush", "brush without a style", "number", "object" }.Select(static what => Cases.Replace("*", what)));

    private const string Cases = """
        *, 0 gives 0: 0 green-red, 0 red-blue, 1 red-blue, 2 red-blue, 3 red-blue, 4 red-blue, 1 green-blue, 2 green-blue, 3 green-blue, 4 green-blue; now blue blue blue blue blue
        *, 1 gives 0: 0 green-red, 1 green-red, 0 red-blue, 1 red-blue, 2 red-blue, 3 red-blue, 4 red-blue, 2 green-red (blue), 3 green-red (blue), 4 green-red (blue); now blue blue blue blue blue
        *, 2 gives 2: 0 green-red, 1 green-red, 2 green-red, 2 red-blue, 3 red-blue, 3 green-red (blue), 4 green-red; now red red blue blue red
        *, 3 gives 0: 0 green-red, 1 green-red, 2 green-red, 3 green-red, 0 red-blue, 1 red-blue, 2 red-blue, 3 red-blue, 4 red-blue, 4 green-red (blue); now blue blue blue blue blue
        *, 2 gives 3: 0 green-red, 1 green-red, 2 green-red, 3 red-blue, 4 green-red; now red red red blue red
        """;

    /// <summary>What was heard without the values before. The test is not complete without them: who inherits a brush or an object hears of the second change with a value before that is
    /// not the one it had yet.</summary>
    public static string New(string said) => Regex.Replace(said, "(?<= [0-4] )[a-z]+-", "");

    public static string Say()
    {
        List<string> said = [];
        Say(said, "brush", TextElement.ForegroundProperty, Brushes.Green, Brushes.Red, Brushes.Blue, true);
        Say(said, "brush without a style", TextElement.ForegroundProperty, Brushes.Green, Brushes.Red, Brushes.Blue, false);
        Say(said, "number", TextElement.FontSizeProperty, 20d, 30d, 40d, true);
        Say(said, "object", StyledElement.DataContextProperty, "green", "red", "blue", false);
        return string.Join("\n", said);
    }

    /// <summary>A style gives the first of three values, or the application; then the application gives the second, and a handler of one of the elements the third: to the one above
    /// all, or to itself.</summary>
    private static void Say<T>(List<string> said, string what, StyledProperty<T> property, T green, T red, T blue, bool isStyled)
    {
        string Name(object? value) => Equals(value, green) ? "green" : Equals(value, red) ? "red" : Equals(value, blue) ? "blue" : "none";
        foreach (var (by, to) in new[] { (0, 0), (1, 0), (2, 2), (3, 0), (2, 3) })
        {
            var last = new Border { Name = "3" };
            var all = new Control[] { new StackPanel { Name = "0" }, new Border { Name = "1" }, new Border { Name = "2", Child = last }, last, new Border { Name = "4" } };
            ((StackPanel)all[0]).Children.AddRange([all[1], all[2], all[4]]);
            var window = new Window { Width = 300, Height = 300, Content = all[0] };
            if (isStyled) window.Styles.Add(new Style(static x => x.OfType<StackPanel>()) { Setters = { new Setter(property, green) } });
            else all[0].SetValue(property, green);
            window.Show();
            Dispatcher.UIThread.RunJobs();
            List<string> heard = [];
            bool isGiven = false;
            foreach (var one in all)
            {
                one.PropertyChanged += (_, e) =>
                {
                    if (e.Property != property) return;
                    heard.Add($"{one.Name} {Name(e.OldValue)}-{Name(e.NewValue)}{(Name(one.GetValue(property)) is var now && now != Name(e.NewValue) ? $" ({now})" : "")}");
                    if (one != all[by] || isGiven) return;
                    isGiven = true;
                    all[to].SetValue(property, blue);
                };
            }
            all[0].SetValue(property, red);
            Dispatcher.UIThread.RunJobs();
            said.Add($"{what}, {by} gives {to}: {string.Join(", ", heard)}; now {string.Join(" ", all.Select(one => Name(one.GetValue(property))))}");
            window.Close();
        }
    }
}
