#nullable enable
using System;
using System.Linq;
using FerroUI.Avalonia.Interop;

namespace Avalonia
{
    public partial class StyledElement
    {
        private protected override void OnTaken()
        {
            base.OnTaken();
            _name = FerroNative.GetString(FerroHandle, NameProperty.FerroPropertyId) is { Length: > 0 } name ? name : null;
        }
    }

    /// <summary>What a template of FerroUI made has no objects of .NET until somebody walks the tree: then each element that is asked for what
    /// it shows gets those of its own, and follows them.</summary>
    public partial class Visual
    {
        private bool _isAsked;

        /// <summary>FerroUI shows elements here that .NET does not know.</summary>
        private protected virtual bool ShowsUnknown => _isOfFerro;

        /// <summary>Whose template the elements FerroUI shows here are part of.</summary>
        private protected virtual AvaloniaObject? OwnerOfShown => TemplatedParent;

        private protected void AskForVisuals()
        {
            _isAsked = true;
            if (!ShowsUnknown || FerroHandle is not (not 0 and var handle) || !FerroNative.IsAvailable) return;
            if (!_isWatched) FerroImports.WatchVisuals(EnsureElement(handle));
            _isWatched = true;
            ReadVisuals();
        }

        private bool _isWatched;
        /// <summary>It is in the tree since somebody walked it.</summary>
        private bool _isFound;

        private protected override void OnTaken()
        {
            base.OnTaken();
            // Before, nobody knew that it is one of FerroUI.
            _isAsked = false;
        }

        /// <summary>The template is another one: who walks the tree next asks again.</summary>
        private protected void ForgetShown()
        {
            if (!_isAsked) return;
            _isAsked = false;
            if (_isWatched) ReadVisuals();
        }

        private void ReadVisuals()
        {
            int count = ShowsUnknown ? FerroImports.VisualChildren(FerroHandle, default) : 0;
            var handles = new ulong[count];
            if (count > 0) FerroImports.VisualChildren(FerroHandle, handles);
            var shown = Array.ConvertAll(handles, static handle => FerroObjects.Take<Visual>(handle));
            using var adoption = new AdoptionScope();
            var known = KnownVisuals;
            foreach (var gone in known.Where(child => child._isFound && !shown.Contains(child)).ToArray()) known.Remove(gone);
            for (int i = 0; i < count; i++)
            {
                // .NET puts what it made itself into the tree.
                if (shown[i] is not { _isOfFerro: true, VisualParent: null } child) continue;
                child.TemplatedParent ??= OwnerOfShown;
                child._isFound = true;
                known.Insert(Math.Min(i, known.Count), child);
            }
        }
    }
}
