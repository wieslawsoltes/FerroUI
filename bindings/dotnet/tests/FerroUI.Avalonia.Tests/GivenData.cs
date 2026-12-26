using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.CompilerServices;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Data;

namespace FerroUI.Avalonia.Tests;

/// <summary>What controls and bindings make of the data context of an element above them, which may be any object: a program with the official packages says the same.</summary>
internal static class GivenData
{
    /// <summary>For each data context: the headers of three tabs, a text bound to it, one bound to its name, and who heard of it.</summary>
    public const string Expected = """
        thing first: thing first | "own" | thing first | thing first | first | root tab text
        thing second: thing second | "own" | thing second | thing second | second | root tab text
        thing second: thing second | "own" | thing second | thing second | second | 
        "a text": "a text" | "own" | "a text" | a text | no name | root tab text
        12: 12 | "own" | 12 | 12 | no name | root tab text
        [one two]: [one two] | "own" | [one two] | System.String[] | no name | root tab text
        null: null | "own" | null | null | no name | root tab text
        thing first: thing first | "own" | thing first | thing first | first | root tab text
        null: null | "own" | null | null | no name | root tab text
        "its own": thing second | "own" | thing first | thing first | first | root tab text tab
        "none of its own": thing first | "own" | thing first | thing first | first | tab
        "a header": "another" | "own" | thing second | thing second | second | root tab text
        "none": "another" | "own" | null | null | no name | root tab text
        window, thing first: thing first | "own" | thing first | thing first | first | root tab text
        window, thing second: thing second | "own" | thing second | thing second | second | root tab text
        window, thing second: thing second | "own" | thing second | thing second | second | 
        window, "a text": "a text" | "own" | "a text" | a text | no name | root tab text
        window, 12: 12 | "own" | 12 | 12 | no name | root tab text
        window, [one two]: [one two] | "own" | [one two] | System.String[] | no name | root tab text
        window, null: null | "own" | null | null | no name | root tab text
        window, thing first: thing first | "own" | thing first | thing first | first | root tab text
        window, null: null | "own" | null | null | no name | root tab text
        window, "its own": thing second | "own" | thing first | thing first | first | root tab text tab
        window, "none of its own": thing first | "own" | thing first | thing first | first | tab
        window, "a header": "another" | "own" | thing second | thing second | second | root tab text
        window, "none": "another" | "own" | null | null | no name | root tab text
        held: False False False
        """;

    private sealed class Thing(string name)
    {
        public string Name { get; } = name;
        public override string ToString() => $"thing {Name}";
    }

    public static string Say()
    {
        List<string> said = [];
        Thing first = new("first"), second = new("second");
        // A tab without a header shows its data context, and follows it. One with a header keeps it.
        foreach (bool isInWindow in new[] { false, true })
        {
            var tabs = new[] { new TabItem(), new TabItem { Header = "own" }, new TabItem { Header = first } };
            var text = new TextBlock { [!TextBlock.TextProperty] = new Binding() };
            var name = new TextBlock { [!TextBlock.TextProperty] = new Binding("Name") { FallbackValue = "no name" } };
            var control = new TabControl();
            foreach (var tab in tabs) control.Items.Add(tab);
            var root = new StackPanel { Children = { control, text, name } };
            var window = isInWindow ? new Window { Width = 300, Height = 300, Content = root } : null;
            window?.Show();
            List<string> heard = [];
            root.DataContextChanged += (_, _) => heard.Add("root");
            tabs[0].DataContextChanged += (_, _) => heard.Add("tab");
            text.DataContextChanged += (_, _) => heard.Add("text");
            foreach (var data in new object?[] { first, second, second, "a text", 12, new[] { "one", "two" }, null, first, null })
            {
                root.DataContext = data;
                Tell(data);
            }
            root.DataContext = first;
            tabs[0].DataContext = second;
            Tell("its own");
            tabs[0].ClearValue(StyledElement.DataContextProperty);
            Tell("none of its own");
            tabs[0].Header = "another";
            root.DataContext = second;
            Tell("a header");
            root.ClearValue(StyledElement.DataContextProperty);
            Tell("none");
            window?.Close();

            void Tell(object? what)
            {
                window?.UpdateLayout();
                said.Add($"{(isInWindow ? "window, " : "")}{Text(what)}: {string.Join(" | ", tabs.Select(static tab => Text(tab.Header)))} | {text.Text ?? "null"} | {name.Text ?? "null"} | {string.Join(" ", heard)}");
                heard.Clear();
            }
        }
        // The data context of an element is often the element itself, or one below or above it: that holds nothing.
        var (own, above, below) = Make();
        for (int at = 0; at < 10 && (own.IsAlive || above.IsAlive || below.IsAlive); at++)
        {
            GC.Collect();
            GC.WaitForPendingFinalizers();
            global::Avalonia.Threading.Dispatcher.UIThread.RunJobs();
        }
        said.Add($"held: {own.IsAlive} {above.IsAlive} {below.IsAlive}");
        return string.Join("\n", said);
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    private static (WeakReference, WeakReference, WeakReference) Make()
    {
        var own = new Border { Child = new TextBlock() };
        own.DataContext = own;
        var (above, below) = (new Border { Child = new TextBlock() }, new Border { Child = new Border() });
        above.Child!.DataContext = above;
        below.DataContext = below.Child;
        return (new(own), new(above), new(below));
    }

    private static string Text(object? value) => value switch { null => "null", string text => $"\"{text}\"", string[] texts => $"[{string.Join(" ", texts)}]", _ => value.ToString()! };
}
