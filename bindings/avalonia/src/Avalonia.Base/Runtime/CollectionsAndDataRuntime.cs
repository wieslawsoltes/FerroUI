#nullable enable
using System.Collections.Specialized;

namespace Avalonia.Controls
{
    /// <summary>The classes of an element are FerroUI's too, which goes by them.</summary>
    public partial class Classes
    {
        /// <summary>The one FerroUI gives or takes now: it knows that.</summary>
        private string? _adopted;

        internal Classes(StyledElement owner) => CollectionChanged += (_, change) =>
        {
            foreach (string name in change.OldItems ?? Array.Empty<string>()) if (name != _adopted) Give(owner.FerroHandle, name, false);
            foreach (string name in change.NewItems ?? Array.Empty<string>()) if (name != _adopted) Give(owner.FerroHandle, name, true);
        };

        private static void Give(ulong element, string name, bool has)
        {
            if (element == 0) return;
            if (name.StartsWith(':')) FerroNative.SetPseudoClass(element, name, has);
            else if (has) FerroNative.AddStyleClass(element, name);
            else FerroNative.RemoveStyleClass(element, name);
        }

        /// <summary>FerroUI has given the element a pseudo class, or taken one away.</summary>
        internal void Adopt(string name, bool has)
        {
            var before = _adopted;
            _adopted = name;
            try { ((IPseudoClasses)this).Set(name, has); }
            finally { _adopted = before; }
        }
    }
}
