using System.Collections.Generic;
using System.Linq;
using Avalonia.Controls;
using Avalonia.Controls.Presenters;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Media;
using Avalonia.Threading;
using Avalonia.VisualTree;

namespace FerroUI.Avalonia.Tests;

/// <summary>None that an application gives a property hides what a theme gives it, as a value of its own and as a current one: a program with the official packages says the same.</summary>
internal static class GivenNone
{
    /// <summary>What the button has, what the part of its template has that shows it, and what was heard: with the template of the theme, and with one of the application.</summary>
    public static string Expected(bool isWhole) => isWhole ? $"{Shown}; {Followed}" : Shown;

    private const string Shown = "shown: of the theme, of the theme (); current none: none, none (of the theme to none); cleared: of the theme, of the theme (none to of the theme); none: none, none (of the theme to none); cleared: of the theme, of the theme (none to of the theme); current red: red, red (of the theme to red); current none: none, none (red to none); cleared: of the theme, of the theme (none to of the theme)";
    private const string Followed = "followed: of the theme, of the theme (); current none: none, none (of the theme to none); cleared: of the theme, of the theme (none to of the theme); none: none, none (of the theme to none); cleared: of the theme, of the theme (none to of the theme); current red: red, red (of the theme to red); current none: none, none (red to none); cleared: of the theme, of the theme (none to of the theme)";

    /// <summary>Both parts, or only the one with the template of the theme. The test is not complete without the other one: the part of a template of the application does not show what
    /// the theme gives its control yet.</summary>
    public static string Say(bool isWhole = true)
    {
        List<string> said = [];
        foreach (bool isFollowed in isWhole ? [false, true] : new[] { false })
        {
            var button = new Button { Content = "button" };
            if (isFollowed) button.Template = new FuncControlTemplate<Button>(static (_, _) => new Border { Name = "part", [!Border.BackgroundProperty] = new TemplateBinding(TemplatedControl.BackgroundProperty) });
            var window = new Window { Width = 300, Height = 300, Content = button };
            window.Show();
            Dispatcher.UIThread.RunJobs();
            static string Name(object? brush) => brush is null ? "none" : ReferenceEquals(brush, Brushes.Red) ? "red" : "of the theme";
            List<string> heard = [];
            button.PropertyChanged += (_, e) => { if (e.Property == TemplatedControl.BackgroundProperty) heard.Add($"{Name(e.OldValue)} to {Name(e.NewValue)}"); };
            void Look(string what)
            {
                Dispatcher.UIThread.RunJobs();
                var part = isFollowed ? button.GetVisualDescendants().OfType<Border>().First(static one => one.Name == "part").Background
                    : button.GetVisualDescendants().OfType<ContentPresenter>().First().Background;
                said.Add($"{what}: {Name(button.Background)}, {Name(part)} ({string.Join(", ", heard)})");
                heard.Clear();
            }

            Look(isFollowed ? "followed" : "shown");
            button.SetCurrentValue(TemplatedControl.BackgroundProperty, null);
            Look("current none");
            button.ClearValue(TemplatedControl.BackgroundProperty);
            Look("cleared");
            button.Background = null;
            Look("none");
            button.ClearValue(TemplatedControl.BackgroundProperty);
            Look("cleared");
            button.SetCurrentValue(TemplatedControl.BackgroundProperty, Brushes.Red);
            Look("current red");
            button.SetCurrentValue(TemplatedControl.BackgroundProperty, null);
            Look("current none");
            button.ClearValue(TemplatedControl.BackgroundProperty);
            Look("cleared");
            window.Close();
        }
        return string.Join("; ", said);
    }
}
