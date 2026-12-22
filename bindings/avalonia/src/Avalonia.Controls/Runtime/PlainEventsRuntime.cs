#nullable enable
namespace Avalonia.Controls
{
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
