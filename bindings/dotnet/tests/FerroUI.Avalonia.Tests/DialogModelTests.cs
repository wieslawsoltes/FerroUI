using System;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.ComponentModel;
using System.IO;
using System.Linq;
using Avalonia.Dialogs;
using Avalonia.Dialogs.Internal;
using Avalonia.Platform.Storage;
using Avalonia.Threading;

namespace FerroUI.Avalonia.Tests;

/// <summary>The view models of the file dialog, which are FerroUI's.</summary>
internal static partial class Program
{
    /// <summary>A view model of an application over the class of the package.</summary>
    private sealed class CountingModel : AvaloniaDialogsInternalViewModelBase
    {
        private int _count;
        public int Count { get => _count; set => RaiseAndSetIfChanged(ref _count, value); }
        public void All() => RaisePropertyChanged(null);
    }

    private static void TestDialogModels()
    {
        var folder = Directory.CreateTempSubdirectory("ferroui-dialogs").FullName;
        try
        {
            Directory.CreateDirectory(Path.Combine(folder, "inner"));
            foreach (var file in new[] { "b.txt", "a.txt", "c.png", ".hidden.txt" }) File.WriteAllText(Path.Combine(folder, file), "text");

            var texts = new FilePickerFileType("Texts") { Patterns = ["*.txt"] };
            var model = new ManagedFileChooserViewModel(new FilePickerOpenOptions { Title = "Choose", AllowMultiple = true, FileTypeFilter = [texts, new("All") { Patterns = ["*.*"] }] }, new ManagedFileDialogOptions());
            Assert(model is { Title: "Choose", ShowFilters: true, SelectingFolder: false, SelectionMode: global::Avalonia.Controls.SelectionMode.Multiple }, $"The options reach the model, got {model.Title}, {model.ShowFilters}, {model.SelectionMode}");
            Assert(model.Filters.Count == 2 && ReferenceEquals(model.SelectedFilter, model.Filters[0]) && model.Filters[0].Match("A.TXT") && !model.Filters[0].Match("a.png") && model.Filters[1].Match("a.png"), "The types of files are one object each");

            var (names, changes) = (new List<string?>(), new List<NotifyCollectionChangedAction>());
            model.PropertyChanged += (_, e) => names.Add(e.PropertyName);
            var items = model.Items;
            items.CollectionChanged += (_, e) => changes.Add(e.Action);
            model.Navigate(folder);
            Assert(model.Location == folder && names.Contains("Location"), $"The model says where it is, got {model.Location}: {string.Join(", ", names)}");
            Assert(ReferenceEquals(items, model.Items) && string.Join(", ", items.Select(static item => item.DisplayName)) == "inner, a.txt, b.txt", $"The list has the entries of the folder, got {string.Join(", ", items.Select(static item => item.DisplayName))}");
            Assert(changes[^1] == NotifyCollectionChangedAction.Add, $"The list tells its changes, got {string.Join(", ", changes)}");
            var first = items[1];
            Assert(first is { ItemType: ManagedFileChooserItemType.File, Size: 4, Type: ".txt", IconKey: "Icon_File" } && Math.Abs((first.Modified - DateTime.Now).TotalHours) < 1, $"An entry says what it is, got {first.ItemType}, {first.Size}, {first.Type}, {first.Modified}");

            // .NET selects, and FerroUI says what that means for the name of the file.
            Assert(!model.CanOk(model), "Nothing is chosen");
            model.SelectedItems.Add(first);
            Dispatcher.UIThread.RunJobs();
            Assert(model.FileName == "a.txt" && model.CanOk(model), $"The entry selected gives the name, got {model.FileName}");
            model.SelectedItems.Add(items[2]);
            Dispatcher.UIThread.RunJobs();
            Assert(model.FileName == "\"a.txt\" \"b.txt\"", $"Two entries give both names, got {model.FileName}");
            // A folder is none of what the dialog opens: FerroUI takes it out of the list of .NET.
            model.SelectedItems.Add(items[0]);
            Dispatcher.UIThread.RunJobs();
            Assert(model.SelectedItems.SequenceEqual([first, items[2]]), $"A folder is not selected, got {string.Join(", ", model.SelectedItems.Select(static item => item.DisplayName))}");

            string[]? chosen = null;
            int cancelled = 0;
            model.CompleteRequested += paths => chosen = paths;
            model.CancelRequested += () => cancelled++;
            model.Ok();
            Assert(chosen != null && chosen.SequenceEqual([first.Path!, items[2].Path!]), $"The paths that were chosen come back, got {string.Join(", ", chosen ?? [])}");
            model.Cancel();
            model.Cancel();
            Assert(cancelled == 1, $"The dialog is cancelled once, got {cancelled}");
            model.ShowHiddenFiles = true;
            Assert(items.Any(static item => item.DisplayName == ".hidden.txt"), "Hidden files show");
            model.QuickLinks.Add(new(new ManagedFileChooserNavigationItem { ItemType = ManagedFileChooserItemType.Volume, DisplayName = "Mine", Path = folder }));
            Assert(model.QuickLinksSelectedIndex == model.QuickLinks.Count - 1 && model.QuickLinks[^1].IconKey == "Icon_Volume", $"A place of the application is one of the dialog, got {model.QuickLinksSelectedIndex}");

            var save = new ManagedFileChooserViewModel(new FilePickerSaveOptions { DefaultExtension = "txt", SuggestedFileName = "a" }, new ManagedFileDialogOptions());
            string? over = null;
            save.OverwritePrompt += path => over = path;
            save.Navigate(folder);
            save.Ok();
            Assert(over == Path.Combine(folder, "a.txt") && save.FileName == "a.txt", $"A file that is there is asked for, got {over}, {save.FileName}");
        }
        finally { Directory.Delete(folder, true); }

        var (own, heard) = (new CountingModel(), new List<string?>());
        PropertyChangedEventHandler hears = (_, e) => heard.Add(e.PropertyName);
        own.PropertyChanged += hears;
        own.Count = 1;
        own.Count = 1;
        own.PropertyChanged -= hears;
        own.Count = 2;
        Assert(heard.SequenceEqual(["Count"]), $"The class of the package tells what changed, got {string.Join(", ", heard)}");
        var size = new FileSizeStringConverter();
        Assert((string?)size.Convert(1000L, typeof(string), null, null!) == "1KB" && (string?)size.Convert(0L, typeof(string), null, null!) == "", $"A size is a text, got {size.Convert(1000L, typeof(string), null, null!)}");
    }
}
