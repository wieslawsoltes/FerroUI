using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using Avalonia;
using Avalonia.Animation;
using Avalonia.Controls;
using Avalonia.Headless;
using Avalonia.Layout;
using Avalonia.Threading;

namespace FerroUI.Avalonia.Tests;

/// <summary>A transition goes on with frames that are played by hand, and tells its values: a program with the official packages says the same.</summary>
internal static class GivenFrames
{
    public const string Expected = "Opacity: begins with 1, falls, told at each frame, told when nobody reads; Width: begins with 20, rises, told at each frame, told when nobody reads";

    public static string Say()
    {
        List<string> said = [];
        foreach (var (property, last) in new (StyledProperty<double>, double)[] { (Visual.OpacityProperty, 0), (Layoutable.WidthProperty, 1020) })
        {
            var border = new Border { Width = 20, Height = 20 };
            var window = new Window { Width = 300, Height = 300, Content = new StackPanel { Children = { border } } };
            window.Show();
            Frame();
            List<double> told = [], seen = [];
            border.Transitions = [new DoubleTransition { Property = property, Duration = TimeSpan.FromHours(1) }];
            border.SetValue(property, last);
            border.PropertyChanged += (_, e) => { if (e.Property == property) told.Add(e.GetNewValue<double>()); };
            for (int i = 0; i < 5; i++) { Frame(); seen.Add(border.GetValue(property)); Thread.Sleep(20); }
            var steps = seen.Zip(seen.Skip(1), (one, next) => Math.Sign(next - one)).Distinct().ToArray();
            int before = told.Count;
            for (int i = 0; i < 3; i++) { Frame(); Thread.Sleep(20); }
            said.Add($"{property.Name}: begins with {Math.Round(seen[0], 2)}, {(steps is [1] ? "rises" : steps is [-1] ? "falls" : "stands still")}, "
                + $"{(before >= 4 ? "told" : "not told")} at each frame, {(told.Count >= before + 3 ? "told" : "not told")} when nobody reads");
            window.Close();
        }
        return string.Join("; ", said);
    }

    private static void Frame() { Dispatcher.UIThread.RunJobs(); AvaloniaHeadlessPlatform.ForceRenderTimerTick(); }
}
