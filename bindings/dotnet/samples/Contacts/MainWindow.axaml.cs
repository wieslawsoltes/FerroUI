global using MainWindow = Contacts.MainWindow;

using System.Linq;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Interactivity;
using Avalonia.Markup.Xaml;
using Avalonia.VisualTree;

namespace Contacts;

/// <summary>A window as most applications have one: a menu, a list with a search, and fields for what is selected.</summary>
public partial class MainWindow : Window
{
    private readonly ContactBook _book = new();
    private int _sizes;

    public MainWindow()
    {
        AvaloniaXamlLoader.Load(this);
        DataContext = _book;
        App.CloseAfter(this, Shown);
    }

    protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
    {
        base.OnPropertyChanged(change);
        if (change.Property == BoundsProperty) _sizes++;
    }

    private async void OnNew(object? sender, RoutedEventArgs e)
    {
        if (await new ContactDialog().ShowDialog<Contact?>(this) is { } contact) _book.Add(contact);
    }

    private void OnQuit(object? sender, RoutedEventArgs e) => Close();

    /// <summary>For the check: searches, edits what is selected, opens the dialog, and says what came of it.</summary>
    private string Shown()
    {
        var list = this.GetVisualDescendants().OfType<ListBox>().First();
        var name = this.GetVisualDescendants().OfType<TextBox>().First(box => box.Text == _book.Selected!.Name);
        var picture = this.GetVisualDescendants().OfType<Image>().First();
        var edited = _book.Selected!;
        name.Text = "Somebody";
        _book.Search = "9";
        OnNew(this, new RoutedEventArgs());
        return $"{_book.Status}, {list.ItemCount} in the list, renamed to {edited.Name}, a picture of {picture.Source?.Size}, {(Icon is null ? "no" : "an")} icon, {OwnedWindows.Count} dialog, {(_sizes > 0 ? "heard" : "did not hear")} of its size";
    }
}
