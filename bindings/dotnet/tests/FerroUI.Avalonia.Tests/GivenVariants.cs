using System;
using System.Collections.Generic;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Styling;
using Avalonia.Threading;

namespace FerroUI.Avalonia.Tests;

/// <summary>What a window and an element in it hear of the variant of their theme, with the old and the new one, and what the property says then. A program with the official packages hears the same.</summary>
internal static class GivenVariants
{
    public const string Expected = "dark: window Light-Dark LocalValue, inner Light-Dark Inherited, has Dark Dark | default: window Dark-Light Template, inner Dark-Light Inherited, has Light Light | " +
        "own: window Light-own LocalValue, inner Light-own Inherited, has own own | own again: has own own | clear: window own-Light Template, inner own-Light Inherited, has Light Light | " +
        "scope: inner Light-Dark Inherited, has Light Dark";

    public static string Say()
    {
        List<string> said = [], steps = [];
        var inner = new Border();
        var scope = new ThemeVariantScope { Child = inner };
        var window = new Window { Width = 200, Height = 200, Content = scope, RequestedThemeVariant = ThemeVariant.Light };
        window.Show();
        foreach (var (name, element) in new (string, Control)[] { ("window", window), ("inner", inner) })
            element.PropertyChanged += (_, e) => { if (e.Property == ThemeVariantScope.ActualThemeVariantProperty) said.Add($"{name} {e.OldValue ?? "none"}-{e.NewValue ?? "none"} {e.Priority}"); };
        Step("dark", () => window.RequestedThemeVariant = ThemeVariant.Dark);
        Step("default", () => window.RequestedThemeVariant = ThemeVariant.Default);
        Step("own", () => window.RequestedThemeVariant = new ThemeVariant("own", ThemeVariant.Light));
        Step("own again", () => window.RequestedThemeVariant = new ThemeVariant("own", ThemeVariant.Light));
        Step("clear", () => window.ClearValue(TopLevel.RequestedThemeVariantProperty));
        Step("scope", () => scope.RequestedThemeVariant = ThemeVariant.Dark);
        window.Close();
        return string.Join(" | ", steps);

        void Step(string name, Action what)
        {
            what();
            Dispatcher.UIThread.RunJobs();
            steps.Add($"{name}: {string.Join(", ", [.. said, $"has {window.GetValue(TopLevel.ActualThemeVariantProperty)} {inner.GetValue(ThemeVariantScope.ActualThemeVariantProperty)}"])}");
            said.Clear();
        }
    }
}
