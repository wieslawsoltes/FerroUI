using System.Collections.Generic;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Documents;
using Avalonia.Controls.Primitives;
using Avalonia.Media;
using Avalonia.Styling;
using Avalonia.Threading;

namespace FerroUI.Avalonia.Tests;

/// <summary>A current value is over when a style gives the property another one, whether somebody hears that or not: a program with the official packages says the same.</summary>
internal static class GivenThenStyled
{
    /// <summary>What an element has, what a text in it inherits, and what was heard: with nobody who hears it, with somebody at the element, and at the text.</summary>
    public const string Expected = """
        a tab, nobody, given: red, red, red ()
        a tab, nobody, styled: another, another, another ()
        a tab, nobody, given again: red, red, red ()
        a tab, nobody, not styled: red, red, red ()
        an element, nobody, given: red, red, red ()
        an element, nobody, styled: blue, blue, blue ()
        an element, nobody, given again: red, red, red ()
        an element, nobody, not styled: red, red, red ()
        a tab, the element, given: red, red, red (Background another to red, Foreground another to red)
        a tab, the element, styled: another, another, another (Background red to another, Foreground red to another)
        a tab, the element, given again: red, red, red (Background another to red, Foreground another to red)
        a tab, the element, not styled: red, red, red ()
        an element, the element, given: red, red, red (Background none to red, Foreground another to red)
        an element, the element, styled: blue, blue, blue (Background red to blue, Foreground red to blue)
        an element, the element, given again: red, red, red (Background blue to red, Foreground blue to red)
        an element, the element, not styled: red, red, red ()
        a tab, the text, given: red, red, red (Foreground another to red)
        a tab, the text, styled: another, another, another (Foreground red to another)
        a tab, the text, given again: red, red, red (Foreground another to red)
        a tab, the text, not styled: red, red, red ()
        an element, the text, given: red, red, red (Foreground another to red)
        an element, the text, styled: blue, blue, blue (Foreground red to blue)
        an element, the text, given again: red, red, red (Foreground blue to red)
        an element, the text, not styled: red, red, red ()
        """;

    public static string Say()
    {
        List<string> said = [];
        foreach (string who in new[] { "nobody", "the element", "the text" })
        {
            var (text, plain) = (new TextBlock { Text = "two" }, new TextBlock { Text = "plain" });
            var item = new TabItem { Header = text };
            var tabs = new TabControl { Items = { new TabItem { Header = "one" }, item } };
            // The theme gives a tab other brushes when it is selected.
            Say(said, $"a tab, {who}", item, text, tabs, who, isOn => tabs.SelectedIndex = isOn ? 1 : 0);
            // A style of the application gives an element its brushes with a class.
            var element = new ContentControl { Content = plain };
            element.Styles.Add(new Style(static x => x.OfType<ContentControl>().Class("on")) { Setters = { new Setter(TemplatedControl.BackgroundProperty, Brushes.Blue), new Setter(TemplatedControl.ForegroundProperty, Brushes.Blue) } });
            Say(said, $"an element, {who}", element, plain, element, who, isOn => { if (isOn) element.Classes.Add("on"); else element.Classes.Remove("on"); });
        }
        return string.Join("\n", said);
    }

    private static void Say(List<string> said, string what, TemplatedControl element, TextBlock text, Control content, string who, System.Action<bool> turn)
    {
        var window = new Window { Width = 300, Height = 300, Content = content };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        static string Name(object? brush) => brush is null ? "none" : ReferenceEquals(brush, Brushes.Red) ? "red" : ReferenceEquals(brush, Brushes.Blue) ? "blue" : "another";
        List<string> heard = [];
        void Hear(object? sender, AvaloniaPropertyChangedEventArgs e)
        {
            if (e.Property == TemplatedControl.BackgroundProperty || e.Property == TextElement.ForegroundProperty) heard.Add($"{e.Property.Name} {Name(e.OldValue)} to {Name(e.NewValue)}");
        }

        void Look(string when)
        {
            Dispatcher.UIThread.RunJobs();
            said.Add($"{what}, {when}: {Name(element.Background)}, {Name(element.Foreground)}, {Name(text.Foreground)} ({string.Join(", ", heard)})");
            heard.Clear();
        }

        if (who == "the element") element.PropertyChanged += Hear;
        if (who == "the text") text.PropertyChanged += Hear;
        void Give()
        {
            element.SetCurrentValue(TemplatedControl.BackgroundProperty, Brushes.Red);
            element.SetCurrentValue(TemplatedControl.ForegroundProperty, Brushes.Red);
        }

        Give();
        Look("given");
        turn(true);
        Look("styled");
        Give();
        Look("given again");
        turn(false);
        Look("not styled");
        window.Close();
    }
}
