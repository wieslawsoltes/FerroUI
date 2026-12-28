using System;
using System.Collections.Generic;
using System.Linq;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.LogicalTree;
using Avalonia.Markup.Xaml.Styling;
using Avalonia.Threading;
using Avalonia.VisualTree;

namespace FerroUI.Avalonia.Tests;

/// <summary>What an application finds of the items a theme gives, those of the menu of a text box and the tabs in the template of a view, and what becomes of the ones it puts in and takes out: a program with
/// the official packages says the same.</summary>
internal static class ItemsOfATheme
{
    /// <summary>The items .NET has at each step, and those that are shown.</summary>
    public const string Expected = """
        the menu before it is open: no header, no header, no header
        one put in: no header, Own, no header, no header
        another before all: Other, no header, Own, no header, no header
        open: Other, Cut, Own, Copy, Paste; shown: Other, Cut, Own, Copy, Paste
        one taken out: Cut, Own, Copy, Paste; shown: Cut, Own, Copy, Paste
        at another place: Cut, Copy, Paste, Own; shown: Cut, Copy, Paste, Own
        with a text: "said", Cut, Copy, Paste, Own; shown: said, Cut, Copy, Paste, Own
        beside the text: "said", Own, Cut, Copy, Paste; shown: said, Own, Cut, Copy, Paste
        both taken out: Cut, Copy, Paste; shown: Cut, Copy, Paste
        the tabs of a view: Border, Border, Border; 3 there, 3 shown, the same; selected 0, the same
        the second selected: Border, Border, Border; 3 there, 3 shown, the same; selected 1, the same
        one put in: Border, Border, Border, Own; 4 there, 4 shown, the same; selected 1, the same
        that one selected: Border, Border, Border, Own; 4 there, 4 shown, the same; selected 3, the same
        that one taken out: Border, Border, Border; 3 there, 3 shown, the same; selected 0, the same; without a parent
        """;

    public static string Say()
    {
        List<string> said = [];
        var box = new TextBox { Text = "text", Width = 200 };
        var window = new Window { Width = 600, Height = 500, Content = box };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        OfTheMenu(said, box, (MenuFlyout)box.ContextFlyout!);

        window.Styles.Add(new StyleInclude((Uri?)null) { Source = new Uri("avares://Avalonia.Controls.ColorPicker/Themes/Fluent/Fluent.xaml") });
        var view = new ColorView();
        window.Content = view;
        window.UpdateLayout();
        OfTheTabs(said, window, window.GetVisualDescendants().OfType<TabControl>().First(static part => part.Name == "PART_TabControl"));
        window.Close();
        return string.Join("\n", said);
    }

    private static void OfTheMenu(List<string> said, TextBox box, MenuFlyout menu)
    {
        void Say(string when)
        {
            Dispatcher.UIThread.RunJobs();
            string shown = "";
            if (menu.IsOpen)
            {
                var presenter = menu.Items.OfType<MenuItem>().Select(static item => item.FindLogicalAncestorOfType<MenuFlyoutPresenter>()).First(static found => found != null)!;
                presenter.UpdateLayout();
                shown = $"; shown: {Of(presenter.GetRealizedContainers())}";
            }
            said.Add($"{when}: {Of(menu.Items)}{shown}");
        }

        var (own, other) = (new MenuItem { Header = "Own" }, new MenuItem { Header = "Other" });
        Say("the menu before it is open");
        menu.Items.Insert(1, own);
        Say("one put in");
        menu.Items.Insert(0, other);
        Say("another before all");
        box.RaiseEvent(new ContextRequestedEventArgs());
        Say("open");
        menu.Items.Remove(other);
        Say("one taken out");
        menu.Items.RemoveAt(1);
        menu.Items.Add(own);
        Say("at another place");
        menu.Items.Insert(0, "said");
        Say("with a text");
        menu.Items.RemoveAt(4);
        menu.Items.Insert(1, own);
        Say("beside the text");
        menu.Items.RemoveAt(0);
        menu.Items.Remove(own);
        Say("both taken out");
        menu.Hide();
    }

    private static void OfTheTabs(List<string> said, Window window, TabControl tabs)
    {
        void Say(string when, string more = "")
        {
            window.UpdateLayout();
            var shown = tabs.GetRealizedContainers().ToArray();
            string isShown = shown.SequenceEqual(tabs.Items) ? "the same" : $"others: {Of(shown)}";
            string selected = tabs.SelectedIndex < 0 || !ReferenceEquals(tabs.SelectedItem, tabs.Items[tabs.SelectedIndex]) ? $"{Of([tabs.SelectedItem])}" : "the same";
            said.Add($"{when}: {Of(tabs.Items)}; {tabs.ItemCount} there, {shown.Length} shown, {isShown}; selected {tabs.SelectedIndex}, {selected}{more}");
        }

        Say("the tabs of a view");
        tabs.SelectedIndex = 1;
        Say("the second selected");
        var own = new TabItem { Header = "Own", Content = "own" };
        tabs.Items.Add(own);
        Say("one put in");
        tabs.SelectedItem = own;
        Say("that one selected", own.IsSelected ? "" : ", but not by itself");
        tabs.Items.Remove(own);
        Say("that one taken out", own.Parent is null ? "; without a parent" : "; still with a parent");
    }

    /// <summary>The items by what they show: text in quotes is an item by itself.</summary>
    private static string Of(IEnumerable<object?> items) => string.Join(", ", items.Select(static item => item switch
    {
        HeaderedSelectingItemsControl { Header: var header } => header?.ToString() ?? "no header",
        HeaderedContentControl { Header: var header } => header is Control ? header.GetType().Name : header?.ToString() ?? "no header",
        _ => item is null ? "none" : $"\"{item}\"",
    }));
}
