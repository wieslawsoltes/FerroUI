using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.CompilerServices;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Markup.Xaml;
using Avalonia.Markup.Xaml.Styling;
using Avalonia.Media;
using Avalonia.Platform;
using Avalonia.Threading;

namespace FerroUI.Avalonia.Tests;

/// <summary>A control with a document, as an application has it.</summary>
public class Card : UserControl
{
    public Card() => AvaloniaXamlLoader.Load(this);
}

/// <summary>One with a document of its own beside that of the class it derives from. Its file has another name.</summary>
public class WideCard : Card
{
    public WideCard() => AvaloniaXamlLoader.Load(this);
}

/// <summary>One that does not ask for its document.</summary>
public class PlainCard : UserControl;

internal static partial class Program
{
    private static void TestDocuments()
    {
        const string Documents = "avares://FerroUI.Avalonia.Tests/Documents/";
        static bool Has(IResourceProvider all, object key, object expected) => all.TryGetResource(key, null, out var found) && Equals(found is ISolidColorBrush brush ? brush.Color : found, expected);
        var accent = Color.FromRgb(0x11, 0x22, 0x33);

        // A document by its address, with one it includes by a relative address and one that is merged into it.
        Assert(AssetLoader.Exists(new Uri(Documents + "Colors.axaml")), "A document is an asset of the project");
        var merged = (ResourceDictionary)AvaloniaXamlLoader.Load(new Uri(Documents + "Merged.axaml"));
        Assert(Has(merged, "Own", 3.0) && Has(merged, "Accent", accent) && Has(merged, "Gap", 7.0), "A document has its resources and those of its includes");
        Assert(merged.MergedDictionaries[0] is ResourceDictionary, $"A document has the place of the include, not {merged.MergedDictionaries[0]}");
        var include = new ResourceInclude(new Uri(Documents)) { Source = new Uri("Merged.axaml", UriKind.Relative) };
        var around = new ResourceDictionary { MergedDictionaries = { include } };
        Assert(Has(around, "Gap", 7.0) && ReferenceEquals(include.Loaded, include.Loaded), "An include in a merged dictionary has the resources of its document");

        // Without the document it is the exception of the official packages.
        static string? Refusal(Action load)
        {
            try { load(); }
            catch (XamlLoadException refused) { return refused.Message; }
            return null;
        }
        foreach (var told in new[]
        {
            Refusal(() => AvaloniaXamlLoader.Load(new Uri(Documents + "None.axaml"))),
            Refusal(() => _ = new ResourceInclude(new Uri(Documents)) { Source = new Uri("None.axaml", UriKind.Relative) }.Loaded),
            Refusal(() => AvaloniaXamlLoader.Load(new Border())),
        }) Assert(told?.StartsWith("No precompiled XAML found for ", StringComparison.Ordinal) == true, $"A document that is not there throws \"{told}\"");

        var text = new TextBlock { Classes = { "big" } };
        var window = new Window { Content = text, Styles = { new StyleInclude(new Uri(Documents)) { Source = new Uri("/Documents/Look.axaml", UriKind.Relative) } } };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        Assert(text.FontSize == 31, $"The styles of a document give the size {text.FontSize}");
        window.Close();

        // A class loads its document, by its name and by its address.
        var model = new TestVm { Title = "A title" };
        foreach (var card in new[] { new Card { DataContext = model }, new Card { DataContext = model }, (Card)AvaloniaXamlLoader.Load(new Uri(Documents + "Card.axaml")) })
        {
            card.DataContext = model;
            var title = card.FindControl<TextBlock>("Title");
            Assert(card.Tag is "document" && ReferenceEquals(title, card.Content) && title is { Text: "A title", Foreground: ISolidColorBrush { Color: var color } } && color == accent, $"A card shows \"{title?.Text}\"");
        }
        Assert(new WideCard() is { Tag: "document", Width: 400, Content: TextBlock }, "A class has the document of the one it derives from, and its own");
        Assert(AvaloniaXamlLoader.Load(new Uri(Documents + "TheWideCard.axaml")) is WideCard { Tag: "document", Width: 400 }, "The same by its address");
        Assert(AvaloniaXamlLoader.Load(new Uri(Documents + "PlainCard.axaml")) is PlainCard { Width: 50 }, "A class that does not ask gets its document by the address");
        var other = AvaloniaRuntimeXamlLoader.Parse("<UserControl xmlns='https://github.com/avaloniaui' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml' x:Class='FerroUI.Avalonia.Tests.Card' Tag='text' />");
        Assert(other is Card { Tag: "text", Content: null }, "Another text takes the place of the document");
        Assert(new Card() is { Tag: "document" }, "It does so for one object");

        // What is kept of a document holds none of its objects.
        [MethodImpl(MethodImplOptions.NoInlining)]
        static List<WeakReference> Make() => Enumerable.Range(0, 50).Select(static _ => new WeakReference(new Card())).ToList();
        var made = Make();
        GC.Collect();
        GC.WaitForPendingFinalizers();
        Dispatcher.UIThread.RunJobs();
        GC.Collect();
        Assert(made.Count(static one => one.IsAlive) <= 1, $"{made.Count(static one => one.IsAlive)} of {made.Count} cards live on");
    }
}
