#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Avalonia.Controls.Primitives;
using Avalonia.Layout;
using Avalonia.Platform;
using FerroUI.Avalonia.Interop;
using Avalonia.VisualTree;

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

    internal sealed class FerroHeadlessScreen : Screen
    {
        public FerroHeadlessScreen()
        {
            Scaling = 1.0;
            Bounds = new PixelRect(0, 0, 1920, 1080);
            WorkingArea = new PixelRect(0, 0, 1920, 1080);
            IsPrimary = true;
        }

        public override bool Equals(Screen? other) => ReferenceEquals(this, other);
        public override int GetHashCode() => System.Runtime.CompilerServices.RuntimeHelpers.GetHashCode(this);
    }

    public partial class Screens
    {
        private static readonly Screen s_defaultScreen = new FerroHeadlessScreen();
        private readonly IScreenImpl? _impl;

        public Screens(IScreenImpl iScreenImpl)
        {
            _impl = iScreenImpl;
        }

        protected internal Screens() { }

        public IReadOnlyList<Screen> All => _impl?.AllScreens ?? new[] { s_defaultScreen };
        public Screen? Primary => All.FirstOrDefault(s => s.IsPrimary) ?? All.FirstOrDefault();
        public int ScreenCount => All.Count;
        public event EventHandler? Changed;

        public Task<bool> RequestScreenDetails() => Task.FromResult(true);

        public Screen? ScreenFromBounds(PixelRect bounds)
            => _impl?.ScreenFromRect(bounds) ?? Primary;

        public Screen? ScreenFromPoint(PixelPoint point)
            => _impl?.ScreenFromPoint(point) ?? Primary;

        public Screen? ScreenFromTopLevel(TopLevel topLevel)
        {
            if (topLevel is null) throw new ArgumentNullException(nameof(topLevel));
            return Primary;
        }

        public Screen? ScreenFromVisual(Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            return Primary;
        }

        public Screen? ScreenFromWindow(WindowBase window)
        {
            if (window is null) throw new ArgumentNullException(nameof(window));
            return Primary;
        }
    }

    public partial class WindowBase
    {
        internal PixelPoint PositionInternal;

        internal PixelPoint EffectivePosition =>
            (this is not PopupRoot && TopLevel.SupportsWindowPositioningProvider?.Invoke() == false) ? PixelPoint.Origin : PositionInternal;

        public double DesktopScaling =>
            (TopLevel.UseLogicalDesktopCoordinatesProvider?.Invoke() == true) ? 1.0 : RenderScaling;

        public new Screens Screens => base.Screens;

        internal void RaisePositionChanged(PixelPoint pos)
            => PositionChanged?.Invoke(this, new PixelPointEventArgs(pos));

        internal override PixelPoint PointToScreenCore(Point point)
        {
            var scale = DesktopScaling;
            return new PixelPoint(
                EffectivePosition.X + (int)Math.Round(point.X * scale),
                EffectivePosition.Y + (int)Math.Round(point.Y * scale));
        }

        internal override Point PointToClientCore(PixelPoint point)
        {
            var scale = DesktopScaling;
            if (scale <= 0) scale = 1.0;
            return new Point(
                (point.X - EffectivePosition.X) / scale,
                (point.Y - EffectivePosition.Y) / scale);
        }
    }
}

namespace Avalonia.Controls.Primitives
{
    /// <summary>The window of a popup, which FerroUI opens: the root of the elements in it.</summary>
    public sealed partial class PopupRoot
    {
        internal PopupRoot() { }

        public TopLevel? ParentTopLevel => null;
        public void SetChild(Control? control) => Content = control;
        public void Dispose() { }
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

    public partial class OverlayLayer
    {
        public Size AvailableSize => Bounds.Size;
        public static OverlayLayer? GetOverlayLayer(Visual visual) => AdornerLayer.Of(visual, 1, static () => new OverlayLayer());
    }

    public partial class TextSelectorLayer
    {
        public Size AvailableSize => Bounds.Size;
        public void Add(Control control) => Children.Add(control);
        public void Remove(Control control) => Children.Remove(control);
        public static TextSelectorLayer? GetTextSelectorLayer(Visual visual) => AdornerLayer.Of(visual, 2, static () => new TextSelectorLayer());
    }

    /// <summary>FerroUI opens, places and closes the popup.</summary>
    public partial class Popup
    {
        static Popup()
        {
            Visual.RootOf = static handle => Existing(FerroElementBridge.Retain(handle), static () => new PopupRoot());
            Visual.HostOf = static handle => Existing(handle, static () => new OverlayPopupHost());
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

        public event EventHandler<EventArgs>? Closed;
        public event EventHandler? Opened;

        public bool IsOpen
        {
            get => GetValue(IsOpenProperty);
            set => SetValue(IsOpenProperty, value);
        }

        public IReadOnlyList<Popup> OpenedPopups => _opened;
        private readonly List<Popup> _opened = new();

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

        public void Open() => SetCurrentValue(IsOpenProperty, true);
        public void Close() => SetCurrentValue(IsOpenProperty, false);

        public bool IsInsidePopup(Visual? visual)
        {
            for (StyledElement? element = visual; element != null; element = (element as Visual)?.VisualParent ?? element.Parent)
                if (ReferenceEquals(element, this) || ReferenceEquals(element, Child)) return true;
            return false;
        }
    }
}
