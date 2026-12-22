#nullable enable
using System.Reflection;
using System.Windows.Input;
using Avalonia.Platform.Storage;

namespace Avalonia.Diagnostics
{
    public static partial class AvaloniaObjectExtensions
    {
        public static AvaloniaPropertyValue GetDiagnostic(this AvaloniaObject o, AvaloniaProperty property)
        {
            if (o is null) throw new ArgumentNullException(nameof(o));
            if (property is null) throw new ArgumentNullException(nameof(property));
            return o.GetDiagnosticCore(property);
        }
    }
}
