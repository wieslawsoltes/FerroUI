#nullable enable

namespace Avalonia.Controls
{
    /// <summary>The classes of an element are FerroUI's too, which goes by them.</summary>
    public partial class Classes
    {
        internal AvaloniaObject? Owner { get; set; }

        /// <summary>FerroUI has given the element a pseudo class, or taken one away.</summary>
        internal void Adopt(string name, bool has)
        {
            if (Contains(name) == has) return;
            if (has) base.Add(name);
            else base.Remove(name);
        }

        /// <summary>FerroUI has the classes its styles look for: it takes those that are others now.</summary>
        private unsafe void NotifyChanged()
        {
            if (Owner is not { } owner) return;
            Span<int> names = Count <= 32 ? stackalloc int[Count] : new int[Count];
            for (int i = 0; i < names.Length; i++)
            {
                names[i] = NativeResources.KeyOf(this[i]);
                // Another one had the place of this one.
                if (names[..i].IndexOf(names[i]) is >= 0 and var taken) NativeResources.Name(this[taken], names[taken] = NativeResources.Places + taken);
            }
            FerroCalls.ClassesSet((void*)owner.NativeAddress, names);
        }
    }
}
