using Avalonia.Controls;
using Avalonia.Interactivity;
using Avalonia.Markup.Xaml;

namespace Contacts;

/// <summary>Asks for a new contact, and is closed with it.</summary>
public partial class ContactDialog : Window
{
    private readonly Contact _contact = new();

    public ContactDialog()
    {
        AvaloniaXamlLoader.Load(this);
        DataContext = _contact;
    }

    private void OnAdd(object? sender, RoutedEventArgs e) => Close(_contact);

    private void OnCancel(object? sender, RoutedEventArgs e) => Close(null);
}
