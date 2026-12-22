#nullable enable
// Events FerroUI raises whose members .NET calls, and the classes of their arguments.

namespace Avalonia.Controls
{
    internal static class PlainEvents
    {
        [ModuleInitializer]
        internal static void Register()
        {
            ValueKind<GridLength>.Given = ValueKind<GridLength>.Length;
        }
    }

    public partial class TextBox
    {
        /// <summary>FerroUI raises the event before it reports the text.</summary>
        internal static Interactive? WithText(Visual? source)
        {
            if (source is TextBox box) TextProperty.ReadBack(box);
            return source as Interactive;
        }
    }
}
