using System.Collections.Generic;
using System.Linq;
using Avalonia.Controls;
using Avalonia.Controls.Templates;
using Avalonia.Input;
using Avalonia.Threading;
using Avalonia.VisualTree;

namespace FerroUI.Avalonia.Tests;

/// <summary>What a class gives its own properties over the value of an application, and what the application gives after it: a program with the official packages says the same.</summary>
internal static class GivenOver
{
    /// <summary>What an item of a tree shows that has no template by its own value, and takes that of the tree when it comes below it.</summary>
    public const string ExpectedByItem = "none; none to tree; tree; shown one; tree to none; none; shown one; none to other; other; shown one";

    /// <summary>What a button has that is taken away and put back.</summary>
    public const string ExpectedByButton = "Ctrl+A; Ctrl+A to none; none; none to Ctrl+A; Ctrl+A; Ctrl+A to Ctrl+B; Ctrl+B; Ctrl+B to Ctrl+A; Ctrl+A; Ctrl+A to none";

    public static string ByItem()
    {
        static IDataTemplate Shown(string name) => new FuncDataTemplate<string>((text, _) => new TextBlock { Text = $"{name} {text}" });
        var (tree, other) = (Shown("shown"), Shown("other"));
        string Name(object? template) => template is null ? "none" : ReferenceEquals(template, tree) ? "tree" : ReferenceEquals(template, other) ? "other" : "another";
        List<string> said = [];
        var item = new TreeViewItem { Header = "item", ItemTemplate = null, ItemsSource = new[] { "one" }, IsExpanded = true };
        item.PropertyChanged += (_, e) => { if (e.Property == ItemsControl.ItemTemplateProperty) said.Add($"{Name(e.OldValue)} to {Name(e.NewValue)}"); };
        void Say()
        {
            Dispatcher.UIThread.RunJobs();
            said.Add(Name(item.ItemTemplate));
            said.AddRange(item.GetVisualDescendants().OfType<TreeViewItem>().SelectMany(static child => child.GetVisualDescendants().OfType<TextBlock>()).Select(static text => $"{text.Text}"));
        }

        Say();
        var window = new Window { Width = 300, Height = 300, Content = new TreeView { ItemTemplate = tree, Items = { item } } };
        window.Show();
        Say();
        item.ItemTemplate = null;
        Say();
        item.ItemTemplate = other;
        Say();
        window.Close();
        return string.Join("; ", said);
    }

    public static string ByButton()
    {
        List<string> said = [];
        var button = new Button { HotKey = new KeyGesture(Key.A, KeyModifiers.Control) };
        var first = button.HotKey;
        button.PropertyChanged += (_, e) => { if (e.Property == Button.HotKeyProperty) said.Add($"{e.OldValue ?? "none"} to {e.NewValue ?? "none"}"); };
        void Say() => said.Add($"{(object?)button.HotKey ?? "none"}");
        var panel = new StackPanel { Children = { button } };
        var window = new Window { Width = 300, Height = 300, Content = panel };
        window.Show();
        Say();
        // The button lets go of its key when it is taken away, and has it again when it comes back.
        panel.Children.Remove(button);
        Say();
        panel.Children.Add(button);
        Say();
        button.HotKey = new KeyGesture(Key.B, KeyModifiers.Control);
        Say();
        button.HotKey = first;
        Say();
        window.Close();
        return string.Join("; ", said);
    }
}
