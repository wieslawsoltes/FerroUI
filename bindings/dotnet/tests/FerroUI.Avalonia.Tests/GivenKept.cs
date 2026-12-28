using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using Avalonia.Controls;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Threading;
using Avalonia.VisualTree;

namespace FerroUI.Avalonia.Tests;

/// <summary>None for a property that has none already takes nothing of what a control has by another one: the member its items show, and the items put into it. And a
/// navigation page, which takes no pages, has the ones it had again. A program with the official packages says the same.</summary>
internal static class GivenKept
{
    public const string Expected = "the member: 3 5; then none: 3 5; none first: 3 5; none again: 3 5; none taken away: 3 5; a current none: 3 5; after a template: 3 5; then a template: named one named three; a refused template: 3 5; no source: one three; no source later: one three; no source taken away: one three; "
        + "none: refused, the one before with 0, told 0; a list: refused, the one before with 0, told 0; a list again: refused, the one before with 0, told 0; none again: refused, the one before with 0, told 0; its own: taken, the one before with 0, told 0; none: refused, the one before with 0, told 1; a list: refused, the one before with 0, told 1; a list again: refused, the one before with 0, told 1; none again: refused, the one before with 0, told 1; its own: taken, the one before with 0, told 0";

    public static string Say()
    {
        List<string> said = [];
        static Binding Length() => new("Length");
        static FuncDataTemplate<string> Named() => new(static (text, _) => new TextBlock { Text = $"named {text}" });
        Items("the member", static () => new() { DisplayMemberBinding = Length() });
        Items("then none", static () => new() { DisplayMemberBinding = Length(), ItemTemplate = null });
        Items("none first", static () => new() { ItemTemplate = null, DisplayMemberBinding = Length() });
        Items("none again", static () => new() { ItemTemplate = null, DisplayMemberBinding = Length() }, static items => items.ItemTemplate = null);
        Items("none taken away", static () => new() { ItemTemplate = null, DisplayMemberBinding = Length() }, static items => items.ClearValue(ItemsControl.ItemTemplateProperty));
        Items("a current none", static () => new() { DisplayMemberBinding = Length() }, static items => items.SetCurrentValue(ItemsControl.ItemTemplateProperty, null));
        Items("after a template", static () => new() { ItemTemplate = Named() }, static items => { items.ItemTemplate = null; items.DisplayMemberBinding = Length(); });
        Items("then a template", static () => new() { DisplayMemberBinding = Length() }, static items => { items.DisplayMemberBinding = null; items.ItemTemplate = Named(); });
        Items("a refused template", static () => new() { DisplayMemberBinding = Length() }, static items =>
        {
            try { items.ItemTemplate = Named(); } catch (InvalidOperationException) { items.ItemTemplate = null; }
        });
        Items("no source", static () => new() { ItemsSource = null });
        Items("no source later", static () => new(), static items => items.ItemsSource = null);
        Items("no source taken away", static () => new() { ItemsSource = null }, static items => items.ClearValue(ItemsControl.ItemsSourceProperty));

        foreach (bool isHeard in new[] { false, true })
        {
            var navigation = new NavigationPage();
            var other = new ObservableCollection<Page> { new ContentPage { Header = "other" } };
            int told = 0;
            if (isHeard) navigation.PropertyChanged += (_, e) => told += e.Property == MultiPage.PagesProperty ? 1 : 0;
            Pages("none", null);
            Pages("a list", other);
            other.Add(new ContentPage { Header = "more" });
            Pages("a list again", other);
            Pages("none again", null);
            Pages("its own", navigation.Pages);

            void Pages(string what, IEnumerable<Page>? pages)
            {
                var before = navigation.Pages;
                string how = "taken";
                try { navigation.Pages = pages; } catch (InvalidOperationException) { how = "refused"; }
                said.Add($"{what}: {how}, {(before is not null && ReferenceEquals(before, navigation.Pages) ? "the one before" : "another")} with {navigation.Pages?.Count()}, told {told}");
                told = 0;
            }
        }
        return string.Join("; ", said);

        void Items(string what, Func<ItemsControl> make, Action<ItemsControl>? then = null)
        {
            var items = make();
            foreach (string item in new[] { "one", "three" }) items.Items.Add(item);
            var window = new Window { Width = 200, Height = 200, Content = items };
            window.Show();
            then?.Invoke(items);
            Dispatcher.UIThread.RunJobs();
            said.Add($"{what}: {string.Join(" ", items.GetVisualDescendants().OfType<TextBlock>().Select(static text => text.Text))}");
            window.Close();
        }
    }
}
