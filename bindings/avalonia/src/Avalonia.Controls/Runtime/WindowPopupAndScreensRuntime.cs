#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Avalonia.Platform;
using FerroUI.Avalonia.Interop;
using FerroAbi = global::FerroUI.Abi.Avalonia_Controls.FerroAbi;

namespace Avalonia.Controls
{
    public partial class ContentPage
    {
        [global::Avalonia.Metadata.Content]
        [global::Avalonia.Metadata.DependsOn("ContentTemplate")]
        public object? Content
        {
            get => GetValue(ContentProperty);
            set
            {
                if (value is Page)
                    throw new InvalidOperationException(
                        "A Page cannot be used as the content of a ContentPage. Use a MultiPage subclass such as NavigationPage, TabbedPage, DrawerPage, or CarouselPage to host child pages.");
                SetValue(ContentProperty, value);
            }
        }
    }

    /// <summary>A screen as FerroUI has it now.</summary>
    internal sealed class FerroScreen : Screen
    {
        private readonly FerroScreenRow _row;

        public FerroScreen(in FerroScreenRow row)
        {
            _row = row;
            Bounds = new PixelRect(row.X, row.Y, row.Width, row.Height);
            WorkingArea = new PixelRect(row.WorkingX, row.WorkingY, row.WorkingWidth, row.WorkingHeight);
            (Scaling, CurrentOrientation, IsPrimary) = (row.Scaling, (ScreenOrientation)row.Orientation, row.IsPrimary != 0);
        }

        public override bool Equals(Screen? other) => other is FerroScreen { _row: var row } && row.Equals(_row);
        public override int GetHashCode() => _row.GetHashCode();
    }

    /// <summary>The screens of a platform of .NET, or those of FerroUI.</summary>
    public partial class Screens
    {
        private readonly IScreenImpl? _impl;
        private readonly TopLevel? _owner;

        protected internal Screens() { }
        public Screens(IScreenImpl iScreenImpl) => _impl = iScreenImpl;
        internal Screens(TopLevel owner) => _owner = owner;

        private EventHandler? _changed;
        private bool _isWatched;

        public event EventHandler? Changed
        {
            add
            {
                _changed += value;
                if (_isWatched) return;
                _isWatched = true;
                if (_impl != null) _impl.Changed += RaiseChanged;
                else if (_owner != null) FerroNative.Check(FerroImports.WatchScreens(_owner.EnsureElement()));
            }
            remove => _changed -= value;
        }

        internal void RaiseChanged() => _changed?.Invoke(this, EventArgs.Empty);

        /// <summary>The screens that were read last: one that is as it was is the same object.</summary>
        private static Screen[] s_known = [];

        public IReadOnlyList<Screen> All => _impl?.AllScreens ?? Read(_owner, out _);
        public Screen? Primary => All.FirstOrDefault(static screen => screen.IsPrimary);
        public int ScreenCount => All.Count;

        public Task<bool> RequestScreenDetails() => _impl?.RequestScreenDetails() ?? Task.FromResult(true);
        public Screen? ScreenFromBounds(PixelRect bounds) => _impl is null ? ScreenHelper.ScreenFromRect(bounds, All) : _impl.ScreenFromRect(bounds);
        public Screen? ScreenFromPoint(PixelPoint point) => _impl is null ? ScreenHelper.ScreenFromPoint(point, All) : _impl.ScreenFromPoint(point);

        public Screen? ScreenFromTopLevel(TopLevel topLevel)
        {
            ArgumentNullException.ThrowIfNull(topLevel);
            if (_impl != null && topLevel.PlatformImpl is { } impl) return _impl.ScreenFromTopLevel(impl);
            return Read(topLevel, out int current) is var all && current >= 0 ? all[current] : null;
        }

        public Screen? ScreenFromWindow(WindowBase window) => ScreenFromTopLevel(window);

        public Screen? ScreenFromVisual(Visual visual)
        {
            ArgumentNullException.ThrowIfNull(visual);
            return TopLevel.GetTopLevel(visual) is { } root ? ScreenFromTopLevel(root) : null;
        }

        private static unsafe Screen[] Read(TopLevel? window, out int current)
        {
            current = -1;
            if (window is null || window.FerroHandle == 0 || !FerroNative.IsAvailable) return [];
            var rows = stackalloc FerroScreenRow[16];
            int at, count = Math.Min(16, FerroImports.Screens(window.FerroHandle, rows, 16, &at));
            var screens = new Screen[count];
            for (int i = 0; i < count; i++)
            {
                var screen = new FerroScreen(rows[i]);
                screens[i] = Array.Find(s_known, screen.Equals) ?? screen;
            }
            s_known = screens;
            current = count > 0 ? at : -1;
            return screens;
        }
    }

    public partial class WindowBase
    {
        public new Screens Screens => base.Screens;
    }
}

namespace Avalonia.Controls.Primitives
{
    /// <summary>The window of a popup, which FerroUI opens: the root of the elements in it.</summary>
    public sealed partial class PopupRoot
    {
        internal PopupRoot() { }

        public void SetChild(Control? control) => Content = control;
    }

    /// <summary>The layers over the content of a window, which FerroUI makes: those of its tree hold them.</summary>
    public partial class AdornerLayer
    {
        public static AdornerLayer? GetAdornerLayer(Visual visual) => Of(visual, 0, static () => new AdornerLayer());

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == DefaultFocusAdornerProperty) SetPartTemplate(4, DefaultFocusAdorner, 1);
        }

        internal static T? Of<T>(Visual visual, int kind, Func<T> make) where T : Visual
        {
            ArgumentNullException.ThrowIfNull(visual);
            var layer = Existing(FerroImports.Layer(visual.FerroHandle, kind), make, hasLook: false);
            if (layer != null) (visual.VisualRoot as Visual ?? visual).ShowOwn(layer);
            return layer;
        }
    }

    public partial class VisualLayerManager
    {
        /// <summary>Whether popups open in a layer here.</summary>
        internal bool EnablePopupOverlayLayer { set => FerroAbi.Check(FerroAbi.ferro_visual_layer_manager_set_enable_popup_overlay_layer(FerroHandle, value ? (byte)1 : (byte)0)); }
    }

    public partial class OverlayLayer
    {
        public static OverlayLayer? GetOverlayLayer(Visual visual) => AdornerLayer.Of(visual, 1, static () => new OverlayLayer());
    }

    public partial class TextSelectorLayer
    {
        public void Add(Control control) => Children.Add(control);
        public void Remove(Control control) => Children.Remove(control);
        public static TextSelectorLayer? GetTextSelectorLayer(Visual visual) => AdornerLayer.Of(visual, 2, static () => new TextSelectorLayer());
    }

    /// <summary>FerroUI opens, places and closes the popup.</summary>
    [global::FerroUI.Avalonia.Interop.FerroHears("IsOpen")]
    public partial class Popup
    {
        static Popup()
        {
            Visual.RootOf = static handle => Existing(FerroElementBridge.Retain(handle), static () => new PopupRoot());
            Visual.HostOf = static handle => Existing(handle, static () => new OverlayPopupHost());
        }

        private protected override unsafe void OnTaken()
        {
            base.OnTaken();
            ulong child;
            FerroAbi.Check(FerroAbi.ferro_popup_child(FerroHandle, &child));
            using (Adopting(ChildProperty)) SetCurrentValue(ChildProperty, FerroObjects.Take<Control>(child));
        }

        /// <summary>The popup FerroUI has made for a flyout.</summary>
        internal static Popup Of(ulong handle) => Existing(handle, static () => new Popup())!;

        /// <summary>The element whose data, resources and styles what is in the popup has.</summary>
        internal void SetPopupParent(Control? parent)
        {
            if (ReferenceEquals(Parent, parent)) return;
            using (new AdoptionScope())
            {
                ((ISetLogicalParent)this).SetParent(null);
                if (parent != null) ((ISetLogicalParent)this).SetParent(parent);
            }
        }

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == IsOpenProperty)
            {
                bool isOpen = change.GetNewValue<bool>();
                var opened = (TopLevel.GetTopLevel(PlacementTarget) ?? TopLevel.GetTopLevel(this))?._openedPopups;
                if (isOpen) opened?.Add(this);
                else opened?.Remove(this);
                if (isOpen) Opened?.Invoke(this, EventArgs.Empty);
                else Closed?.Invoke(this, EventArgs.Empty);
            }
            else if (change.Property == ChildProperty)
            {
                // What is in a popup is in the tree of its window, not under the popup.
                if (change.OldValue is Control before) ReleaseLogicalChild(before);
                if (change.NewValue is Control { Parent: null } after) AdoptLogicalChild(after);
            }
        }
    }
}
