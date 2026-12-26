using System;
using System.Linq;
using System.Threading;
using Avalonia;
using Avalonia.Controls;
using Avalonia.LogicalTree;
using Avalonia.VisualTree;

namespace FerroUI.Avalonia.Budgets;

/// <summary>What a question about an element answers on another thread than that of the interface: a value, or which exception. The rows of DEVIATIONS.md about it are from here.</summary>
internal static class Threads
{
    public static int Ask()
    {
        var child = new Border { Name = "child" };
        var beside = new TextBlock();
        var panel = new StackPanel { Children = { child, beside } };
        var top = new Border { Child = panel };
        (string, Func<object?>)[] asks =
        [
            ("Parent", () => child.Parent),
            ("GetVisualParent", () => child.GetVisualParent()),
            ("GetVisualParent, asked on the first thread twice before", () => panel.GetVisualParent()),
            ("GetLogicalParent", () => child.GetLogicalParent()),
            ("TemplatedParent", () => (object?)child.TemplatedParent ?? "none"),
            ("GetValue(ParentProperty)", () => child.GetValue(StyledElement.ParentProperty)),
            ("GetValue(ParentProperty), untyped", () => child.GetValue((AvaloniaProperty)StyledElement.ParentProperty)),
            ("CalculateDistanceFromAncestor", () => child.CalculateDistanceFromAncestor(top)),
            ("CalculateDistanceFromRoot", () => global::Avalonia.VisualTree.VisualExtensions.CalculateDistanceFromRoot(child)),
            ("FindCommonVisualAncestor", () => child.FindCommonVisualAncestor(beside)),
            ("FindDescendantOfType", () => top.FindDescendantOfType<TextBlock>()),
            ("FindDescendantOfType with a condition", () => top.FindDescendantOfType<TextBlock>(false, static _ => true)),
            ("FindAncestorOfType", () => child.FindAncestorOfType<StackPanel>()),
            ("FindLogicalAncestorOfType", () => child.FindLogicalAncestorOfType<StackPanel>()),
            ("FindLogicalDescendantOfType", () => top.FindLogicalDescendantOfType<TextBlock>()),
            ("IsVisualAncestorOf", () => top.IsVisualAncestorOf(child)),
            ("GetVisualAncestors", () => child.GetVisualAncestors().Count()),
            ("GetVisualDescendants", () => top.GetVisualDescendants().Count()),
            ("GetVisualChildren", () => panel.GetVisualChildren().Count()),
            ("GetLogicalSiblings", () => child.GetLogicalSiblings().Count()),
            ("GetLogicalDescendants", () => top.GetLogicalDescendants().Count()),
            ("GetLogicalChildren", () => panel.GetLogicalChildren().Count()),
            ("Children.Count", () => panel.Children.Count),
            ("Children[0]", () => panel.Children[0]),
            ("Child", () => top.Child),
            ("IsAttachedToVisualTree", () => child.IsAttachedToVisualTree()),
            ("IsEffectivelyVisible", () => child.IsEffectivelyVisible),
            ("IsEffectivelyEnabled", () => child.IsEffectivelyEnabled),
            ("IsVisible", () => child.IsVisible),
            ("Bounds", () => child.Bounds),
            ("Name", () => child.Name),
            ("Classes.Count", () => child.Classes.Count),
        ];
        for (int i = 0; i < 3; i++) _ = panel.GetVisualParent();
        var other = new Thread(() =>
        {
            foreach (var (name, ask) in asks)
            {
                string answer;
                try { answer = ask() switch { null => "null", StyledElement one => one.GetType().Name, var value => value.ToString()! }; }
                catch (Exception error) { answer = $"{error.GetType().Name}: {error.Message}"; }
                Console.WriteLine($"{name,-58} {answer}");
            }
        });
        other.Start();
        other.Join();
        GC.KeepAlive(top);
        return 0;
    }
}
