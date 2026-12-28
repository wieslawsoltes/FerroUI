using System.Collections.Generic;
using System.Linq;
using Avalonia;
using Avalonia.Controls;

namespace FerroUI.Avalonia.Tests;

/// <summary>What is not valid any more is measured in the order in which it became so: a program with the official packages says the same. A panel hears of the first element whose size
/// is another one, and asks for the others then.</summary>
internal static class GivenHeights
{
    /// <summary>The panel and its elements as they are measured after some of them got another height, in several orders.</summary>
    public const string Expected = """
        0 1 2 3: 0 (15 10 10 10: 1 2 3 )
        3 2 1 0: 3 (10 10 10 15: 0 1 2 )
        2 0 3: 2 (10 10 15 10: 0 3 )
        1 3 1: 1 (10 20 10 10: 3 )
        3: 3 (10 10 10 15: )
        measured, for 0: 1 (10 15 10 10: 0 2 )
        not valid, for 0: 1 (10 15 10 10: 0 2 )
        measured, for 3: 1 (10 15 10 10: 2 3 )
        not valid, for 3: 1 (10 15 10 10: 2 3 )
        """;

    private static readonly List<string> s_measured = [];

    /// <summary>What an element does with the panel when it is measured, or hears that it has to be: once.</summary>
    private static (int Number, bool IsMeasured, System.Action<Panel> Does)? s_does;

    private sealed class Element(int number) : Canvas
    {
        protected override Size MeasureOverride(Size availableSize)
        {
            s_measured.Add($"{number}");
            Does(true);
            return base.MeasureOverride(availableSize);
        }

        protected override void OnMeasureInvalidated()
        {
            base.OnMeasureInvalidated();
            Does(false);
        }

        private void Does(bool isMeasured)
        {
            if (s_does is not { } does || does.Number != number || does.IsMeasured != isMeasured) return;
            s_does = null;
            does.Does((Panel)Parent!);
        }
    }

    private sealed class Elements : StackPanel
    {
        protected override Size MeasureOverride(Size availableSize)
        {
            s_measured.Add($"({string.Join(" ", Children.Select(static child => child.DesiredSize.Height))}:");
            var size = base.MeasureOverride(availableSize);
            s_measured.Add(")");
            return size;
        }
    }

    public static string Say()
    {
        List<string> said = [];
        foreach (int[] order in new int[][] { [0, 1, 2, 3], [3, 2, 1, 0], [2, 0, 3], [1, 3, 1], [3] }) Say($"{string.Join(" ", order)}", order, null);
        // One that is measured, or has to be, gives another one its height: one before it, or one behind it.
        foreach (int other in new[] { 0, 3 })
        {
            foreach (bool isMeasured in new[] { true, false }) Say($"{(isMeasured ? "measured" : "not valid")}, for {other}", [1, 2], (1, isMeasured, panel => panel.Children[other].Height += 5));
        }
        return string.Join("\n", said);

        void Say(string name, int[] order, (int, bool, System.Action<Panel>)? does)
        {
            var panel = new Elements();
            for (int at = 0; at < 4; at++) panel.Children.Add(new Element(at) { Width = 10, Height = 10 });
            var window = new Window { Width = 100, Height = 200, Content = panel };
            window.Show();
            window.UpdateLayout();
            s_measured.Clear();
            s_does = does;
            foreach (int at in order) panel.Children[at].Height += 5;
            window.UpdateLayout();
            said.Add($"{name}: {string.Join(" ", s_measured)}");
            window.Close();
        }
    }
}
