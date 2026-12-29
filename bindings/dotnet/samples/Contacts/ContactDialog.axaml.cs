using FerroUI.Controls;
using FerroUI.Interactivity;
using FerroUI.Markup.Xaml;

namespace Contacts;

/// <summary>Asks for a new contact, and is closed with it.</summary>
public partial class ContactDialog : Window
{
    private readonly Contact _contact = new();

    public ContactDialog()
    {
        FerroXamlLoader.Load(this);
        DataContext = _contact;
    }

    private void OnAdd(object? sender, RoutedEventArgs e) => Close(_contact);

    private void OnCancel(object? sender, RoutedEventArgs e) => Close(null);
}
