#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Avalonia.Controls.Primitives;
using Avalonia.Layout;
using Avalonia.Platform;
using Avalonia.VisualTree;

namespace Avalonia.Controls
{
    public partial class ContentPage
    {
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
    public sealed partial class PopupRoot
    {
        private TopLevel? _parentTopLevel;
        internal Popup? OwnerPopup { get; set; }

        internal void InitializeForPopup(Popup owner, TopLevel? parentTopLevel)
        {
            OwnerPopup = owner;
            _parentTopLevel = parentTopLevel;
            if (parentTopLevel != null)
                OverrideRenderScaling = parentTopLevel.RenderScaling;
        }

        public override IReadOnlyList<Popup> OpenedPopups => _openedPopups;

        public TopLevel? ParentTopLevel => _parentTopLevel;

        public void SetChild(Control? control)
        {
            Content = control;
            if (control != null)
            {
                AttachAsVisualRoot();
                double maxW = OwnerPopup != null ? OwnerPopup.MaxWidth : double.PositiveInfinity;
                double maxH = OwnerPopup != null ? OwnerPopup.MaxHeight : double.PositiveInfinity;
                double minW = OwnerPopup != null ? OwnerPopup.MinWidth : 0;
                double minH = OwnerPopup != null ? OwnerPopup.MinHeight : 0;

                if (OwnerPopup != null)
                {
                    if (!double.IsNaN(OwnerPopup.Width)) maxW = minW = OwnerPopup.Width;
                    if (!double.IsNaN(OwnerPopup.Height)) maxH = minH = OwnerPopup.Height;
                }

                ApplyTemplatesRecursive(this);
                double availW = double.IsInfinity(maxW) ? 10000 : maxW;
                double availH = double.IsInfinity(maxH) ? 10000 : maxH;
                Measure(new Size(availW, availH));
                double w = Math.Max(minW, Math.Min(maxW, DesiredSize.Width > 0 ? DesiredSize.Width : (!double.IsNaN(control.Width) && control.Width > 0 ? control.Width : 100)));
                double h = Math.Max(minH, Math.Min(maxH, DesiredSize.Height > 0 ? DesiredSize.Height : (!double.IsNaN(control.Height) && control.Height > 0 ? control.Height : 100)));
                ClientSize = new Size(w, h);
                Bounds = new Rect(0, 0, w, h);
                Measure(ClientSize);
                Arrange(new Rect(ClientSize));
            }
            else
            {
                DetachAsVisualRoot();
            }
        }

        private static void ApplyTemplatesRecursive(Visual visual)
        {
            visual.EnsureStylingUpToDate();
            if (visual is Control ctrl)
                ctrl.ApplyTemplate();
            var vc = visual.VisualChildren;
            for (int i = 0; i < vc.Count; i++)
                ApplyTemplatesRecursive(vc[i]);
        }

        public void Dispose()
        {
            SetChild(null);
            RaiseClosed();
        }
    }

    public partial class Popup
    {
        private PopupRoot? _popupRoot;
        private TopLevel? _ownerTopLevel;
        private Popup? _parentPopup;
        private readonly List<Popup> _nestedPopups = new();
        private bool _updatingIsOpen;

        public IReadOnlyList<Popup> OpenedPopups => _nestedPopups;

        public event EventHandler<EventArgs>? Closed;
        public event EventHandler? Opened;

        public bool IsOpen
        {
            get => GetValue(IsOpenProperty);
            set => SetValue(IsOpenProperty, value);
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == IsOpenProperty && !_updatingIsOpen)
            {
                if (change.GetNewValue<bool>()) Open();
                else Close();
            }
            else if (change.Property == ChildProperty)
            {
                if (change.OldValue is Control oldChild)
                    LogicalChildren.Remove(oldChild);
                if (change.NewValue is Control newChild)
                {
                    if (_popupRoot != null)
                    {
                        _popupRoot.SetChild(newChild);
                    }
                    else if (!LogicalChildren.Contains(newChild))
                    {
                        LogicalChildren.Add(newChild);
                    }
                }
                else if (_popupRoot != null)
                {
                    _popupRoot.SetChild(null);
                }
            }
        }

        public void Open()
        {
            if (_popupRoot != null)
            {
                if (!GetValue(IsOpenProperty))
                {
                    _updatingIsOpen = true;
                    try { SetValue(IsOpenProperty, true); }
                    finally { _updatingIsOpen = false; }
                }
                return;
            }

            var anchor = PlacementTarget ?? (Parent as Control);
            var parentTopLevel = TopLevel.GetTopLevel(anchor) ?? TopLevel.GetTopLevel(this);

            _ownerTopLevel = parentTopLevel;
            _parentPopup = (parentTopLevel as PopupRoot)?.OwnerPopup;

            var child = Child;
            if (child != null)
                LogicalChildren.Remove(child);

            _popupRoot = new PopupRoot();
            _popupRoot.InitializeForPopup(this, parentTopLevel);
            if (!LogicalChildren.Contains(_popupRoot))
                LogicalChildren.Add(_popupRoot);
            _popupRoot.SetChild(child);

            if (_parentPopup != null)
            {
                if (!_parentPopup._nestedPopups.Contains(this))
                    _parentPopup._nestedPopups.Add(this);
            }
            if (parentTopLevel != null && !parentTopLevel._openedPopups.Contains(this))
                parentTopLevel._openedPopups.Add(this);

            UpdatePositionAndScaling();
            _updatingIsOpen = true;
            try { SetValue(IsOpenProperty, true); }
            finally { _updatingIsOpen = false; }
            Opened?.Invoke(this, EventArgs.Empty);
        }

        public void Close()
        {
            if (_popupRoot == null)
            {
                if (GetValue(IsOpenProperty))
                {
                    _updatingIsOpen = true;
                    try { SetValue(IsOpenProperty, false); }
                    finally { _updatingIsOpen = false; }
                }
                return;
            }

            foreach (var nested in _nestedPopups.ToArray())
                nested.Close();
            _nestedPopups.Clear();

            if (_parentPopup != null)
            {
                _parentPopup._nestedPopups.Remove(this);
                _parentPopup = null;
            }
            if (_ownerTopLevel != null)
            {
                _ownerTopLevel._openedPopups.Remove(this);
                _ownerTopLevel = null;
            }

            if (_popupRoot != null)
            {
                var root = _popupRoot;
                _popupRoot = null;
                root.Dispose();
                LogicalChildren.Remove(root);
            }

            var child = Child;
            if (child != null && !LogicalChildren.Contains(child))
                LogicalChildren.Add(child);

            _updatingIsOpen = true;
            try { SetValue(IsOpenProperty, false); }
            finally { _updatingIsOpen = false; }
            Closed?.Invoke(this, EventArgs.Empty);
        }

        internal void UpdatePositionAndScaling()
        {
            if (_popupRoot == null) return;
            var anchor = PlacementTarget ?? (Parent as Control);
            var parentTopLevel = _ownerTopLevel ?? TopLevel.GetTopLevel(anchor) ?? TopLevel.GetTopLevel(this);
            if (parentTopLevel != null)
                _popupRoot.OverrideRenderScaling = parentTopLevel.RenderScaling;

            PixelPoint pos = PixelPoint.Origin;
            if (anchor != null)
            {
                var scale = _popupRoot.DesktopScaling;
                Point localAnchor = Placement switch
                {
                    PlacementMode.Bottom or PlacementMode.BottomEdgeAlignedLeft or PlacementMode.BottomEdgeAlignedRight
                        => new Point(0, anchor.Bounds.Height),
                    PlacementMode.Right or PlacementMode.RightEdgeAlignedTop or PlacementMode.RightEdgeAlignedBottom
                        => new Point(anchor.Bounds.Width, 0),
                    PlacementMode.Top or PlacementMode.TopEdgeAlignedLeft or PlacementMode.TopEdgeAlignedRight
                        => new Point(0, -_popupRoot.ClientSize.Height),
                    PlacementMode.Left or PlacementMode.LeftEdgeAlignedTop or PlacementMode.LeftEdgeAlignedBottom
                        => new Point(-_popupRoot.ClientSize.Width, 0),
                    _ => new Point(0, anchor.Bounds.Height),
                };
                localAnchor = new Point(localAnchor.X + HorizontalOffset, localAnchor.Y + VerticalOffset);
                pos = anchor.PointToScreen(localAnchor);
                _ = scale;
            }

            _popupRoot.PositionInternal = pos;
            foreach (var nested in _nestedPopups.ToArray())
                nested.UpdatePositionAndScaling();
        }

        public bool IsInsidePopup(Visual? visual)
        {
            if (visual == null || _popupRoot == null) return false;
            return ReferenceEquals(TopLevel.GetTopLevel(visual), _popupRoot)
                || _nestedPopups.Any(p => p.IsInsidePopup(visual));
        }
    }
}
