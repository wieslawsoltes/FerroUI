#nullable enable
using System;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.ComponentModel;
using System.Globalization;
using System.Linq;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Threading.Tasks;
using System.Windows.Input;
using Avalonia.Data;
using Avalonia.Media.Imaging;
using Avalonia.Platform.Storage;

namespace Avalonia.Diagnostics
{
}

namespace Avalonia.Animation
{
}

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
