using System;
using System.Collections.Generic;
using System.Linq;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Documents;
using Avalonia.Controls.Presenters;
using Avalonia.Data;
using Avalonia.Media;
using Avalonia.Threading;
using Avalonia.VisualTree;

namespace FerroUI.Avalonia.Tests;

/// <summary>A part of a template of the theme tells who listens to it, and a binding to it, each value it inherits: a program with the official packages says the same.</summary>
internal static class GivenParts
{
    public const string Expected = "above (FontSize 14 to 31 Inherited, FontWeight Normal to Black Inherited, FlowDirection LeftToRight to RightToLeft Inherited); again (FontSize 31 to 32 Inherited, LetterSpacing 0 to 3 Inherited); nearer (FontSize 32 to 33 Inherited, LetterSpacing 3 to 5 Inherited); taken out (FlowDirection RightToLeft to LeftToRight Unset, FontWeight Black to Normal Unset); cleared (FontSize 33 to 12 Inherited); put back (FlowDirection LeftToRight to RightToLeft Inherited, FontSize 12 to 32 Inherited, FontWeight Normal to Black Inherited); "
        + "above (Tag is 31); again (Tag is 32); nearer (Tag is 33); taken out (); cleared (Tag is 12); put back (Tag is 32)";

    public static string Say()
    {
        List<string> said = [];
        AvaloniaProperty[] all = [TextElement.FontSizeProperty, TextElement.FontWeightProperty, TextElement.LetterSpacingProperty, StyledElement.DataContextProperty, Visual.FlowDirectionProperty];
        foreach (bool isBound in new[] { false, true })
        {
            var button = new Button { Content = "button" };
            var panel = new StackPanel { Children = { button } };
            var window = new Window { Width = 300, Height = 300, Content = panel };
            window.Show();
            Dispatcher.UIThread.RunJobs();
            var part = button.GetVisualDescendants().OfType<ContentPresenter>().First();
            List<string> heard = [];
            var bound = new TextBlock();
            if (isBound)
            {
                bound[!Control.TagProperty] = new Binding { Source = part, Path = "FontSize" };
                bound.PropertyChanged += (_, e) => heard.Add($"{e.Property.Name} is {e.NewValue}");
            }
            else part.PropertyChanged += (_, e) => { if (all.Contains(e.Property)) heard.Add($"{e.Property.Name} {e.OldValue ?? "none"} to {e.NewValue ?? "none"} {e.Priority}"); };
            void Then(string what, Action act)
            {
                heard.Clear();
                act();
                said.Add($"{what} ({string.Join(", ", heard)})");
            }

            Then("above", () => { TextElement.SetFontSize(panel, 31); TextElement.SetFontWeight(panel, FontWeight.Black); panel.DataContext = "one"; panel.FlowDirection = FlowDirection.RightToLeft; });
            Then("again", () => { TextElement.SetFontSize(panel, 32); TextElement.SetLetterSpacing(panel, 3); panel.DataContext = "two"; });
            Then("nearer", () => { TextElement.SetFontSize(button, 33); button.DataContext = "three"; TextElement.SetLetterSpacing(button, 5); });
            Then("taken out", () => panel.Children.Remove(button));
            Then("cleared", () => { button.ClearValue(TextElement.FontSizeProperty); button.ClearValue(StyledElement.DataContextProperty); });
            Then("put back", () => panel.Children.Add(button));
            window.Close();
        }
        return string.Join("; ", said);
    }
}
