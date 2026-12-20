namespace Avalonia.Dialogs
{
    /// <summary>The loader the linked classes of this package name: their documents are in it.</summary>
    internal static class AvaloniaXamlLoader
    {
        public static void Load(object root) => Markup.Xaml.OwnMarkup.Load(root);
    }
}
