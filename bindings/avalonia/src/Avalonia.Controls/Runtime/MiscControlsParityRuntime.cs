#nullable enable
using System;
using System.Collections.Generic;
using System.Windows.Input;
using Avalonia.Animation.Easings;
using Avalonia.Controls.Platform;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.LogicalTree;
using Avalonia.Platform;
using Avalonia.VisualTree;

namespace Avalonia.Controls
{
    public partial class Control
    {
        private Avalonia.Controls.Templates.DataTemplates? _dataTemplates;

        public Avalonia.Controls.Templates.DataTemplates DataTemplates
            => _dataTemplates ??= new Avalonia.Controls.Templates.DataTemplates();

        bool Avalonia.Controls.Templates.IDataTemplateHost.IsDataTemplatesInitialized => _dataTemplates != null;

        protected override void OnPointerReleased(PointerReleasedEventArgs e)
        {
            base.OnPointerReleased(e);
            if (ReferenceEquals(e.Source, this) && !e.Handled && e.InitialPressMouseButton == MouseButton.Right)
            {
                var args = new ContextRequestedEventArgs(e);
                RaiseEvent(args);
                e.Handled = args.Handled;
            }
        }
    }

    public partial class RadioButton
    {
        private static readonly List<WeakReference<RadioButton>> s_grouped = new();

        public RadioButton() { }

        public string? GroupName
        {
            get => GetValue(GroupNameProperty);
            set => SetValue(GroupNameProperty, value!);
        }

        protected override void Toggle()
        {
            if (IsChecked != true)
                SetCurrentValue(IsCheckedProperty, true);
        }

        protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnAttachedToVisualTree(e);
            if (!string.IsNullOrEmpty(GroupName))
                RegisterInGroup(this);
            if (IsChecked == true)
                UncheckGroupSiblings();
        }

        protected override void OnDetachedFromVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnDetachedFromVisualTree(e);
            UnregisterFromGroup(this);
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == GroupNameProperty)
            {
                var oldName = change.GetOldValue<string?>();
                var newName = change.GetNewValue<string?>();
                if (!string.IsNullOrEmpty(oldName)) UnregisterFromGroup(this);
                if (!string.IsNullOrEmpty(newName)) RegisterInGroup(this);
                if (IsChecked == true) UncheckGroupSiblings();
            }
            else if (change.Property == IsCheckedProperty && change.GetNewValue<bool?>() == true)
            {
                UncheckGroupSiblings();
            }
            else if (change.Property == ParentProperty && change.NewValue != null && IsChecked == true)
            {
                UncheckGroupSiblings();
            }
        }

        private void UncheckGroupSiblings()
        {
            var group = GroupName;
            if (!string.IsNullOrEmpty(group))
            {
                lock (s_grouped)
                {
                    for (int i = s_grouped.Count - 1; i >= 0; i--)
                    {
                        if (!s_grouped[i].TryGetTarget(out var other))
                        {
                            s_grouped.RemoveAt(i);
                            continue;
                        }
                        if (!ReferenceEquals(other, this)
                            && string.Equals(other.GroupName, group, StringComparison.Ordinal)
                            && other.IsChecked == true)
                        {
                            other.SetCurrentValue(IsCheckedProperty, false);
                        }
                    }
                }
                return;
            }

            // Empty/null GroupName: uncheck only sibling RadioButtons in the same parent that ALSO have null/empty GroupName.
            if (Parent is Panel p)
            {
                for (int i = 0; i < p.Children.Count; i++)
                {
                    if (p.Children[i] is RadioButton rb
                        && !ReferenceEquals(rb, this)
                        && string.IsNullOrEmpty(rb.GroupName)
                        && rb.IsChecked == true)
                    {
                        rb.SetCurrentValue(IsCheckedProperty, false);
                    }
                }
            }
            else if (Parent is ILogical parentLogical)
            {
                var lc = parentLogical.LogicalChildren;
                for (int i = 0; i < lc.Count; i++)
                {
                    if (lc[i] is RadioButton rb
                        && !ReferenceEquals(rb, this)
                        && string.IsNullOrEmpty(rb.GroupName)
                        && rb.IsChecked == true)
                    {
                        rb.SetCurrentValue(IsCheckedProperty, false);
                    }
                }
            }
        }

        private static void RegisterInGroup(RadioButton rb)
        {
            lock (s_grouped)
            {
                for (int i = s_grouped.Count - 1; i >= 0; i--)
                {
                    if (!s_grouped[i].TryGetTarget(out var existing))
                        s_grouped.RemoveAt(i);
                    else if (ReferenceEquals(existing, rb))
                        return;
                }
                s_grouped.Add(new WeakReference<RadioButton>(rb));
            }
        }

        private static void UnregisterFromGroup(RadioButton rb)
        {
            lock (s_grouped)
            {
                for (int i = s_grouped.Count - 1; i >= 0; i--)
                {
                    if (!s_grouped[i].TryGetTarget(out var existing) || ReferenceEquals(existing, rb))
                        s_grouped.RemoveAt(i);
                }
            }
        }
    }

    public partial class ReversibleStackPanel
    {
        static ReversibleStackPanel()
        {
            AffectsArrange<ReversibleStackPanel>(ReverseOrderProperty);
        }

        public ReversibleStackPanel() { }

        public bool ReverseOrder
        {
            get => GetValue(ReverseOrderProperty);
            set => SetValue(ReverseOrderProperty, value);
        }

        protected override Size ArrangeOverride(Size finalSize)
        {
            if (!ReverseOrder)
                return base.ArrangeOverride(finalSize);

            bool horiz = Orientation == Orientation.Horizontal;
            double spacing = Spacing;
            double offset = 0;
            bool anyVisible = false;

            for (int i = Children.Count - 1; i >= 0; i--)
            {
                var child = Children[i];
                if (!child.IsVisible) continue;
                if (anyVisible) offset += spacing;
                anyVisible = true;
                var d = child.DesiredSize;
                if (horiz)
                {
                    child.Arrange(new Rect(offset, 0, d.Width, finalSize.Height));
                    offset += d.Width;
                }
                else
                {
                    child.Arrange(new Rect(0, offset, finalSize.Width, d.Height));
                    offset += d.Height;
                }
            }
            return finalSize;
        }
    }

    public partial class NativeMenuItem
    {
        private bool _canExecute = true;

        static NativeMenuItem()
        {
            IsEnabledProperty.OverrideDefaultValue<NativeMenuItem>(true);
            IsVisibleProperty.OverrideDefaultValue<NativeMenuItem>(true);
        }

        public NativeMenuItem() { }

        public NativeMenuItem(string header)
        {
            Header = header;
        }

        public ICommand? Command
        {
            get => GetValue(CommandProperty);
            set => SetValue(CommandProperty, value!);
        }

        public object? CommandParameter
        {
            get => GetValue(CommandParameterProperty);
            set => SetValue(CommandParameterProperty, value!);
        }

        public Input.KeyGesture? Gesture
        {
            get => GetValue(GestureProperty);
            set => SetValue(GestureProperty, value!);
        }

        public bool HasClickHandlers => Click != null;

        public string? Header
        {
            get => GetValue(HeaderProperty);
            set => SetValue(HeaderProperty, value!);
        }

        public Media.Imaging.Bitmap? Icon
        {
            get => GetValue(IconProperty);
            set => SetValue(IconProperty, value!);
        }

        public bool IsChecked
        {
            get => GetValue(IsCheckedProperty);
            set => SetValue(IsCheckedProperty, value);
        }

        public bool IsEnabled
        {
            get => GetValue(IsEnabledProperty) && _canExecute;
            set => SetValue(IsEnabledProperty, value);
        }

        public bool IsVisible
        {
            get => GetValue(IsVisibleProperty);
            set => SetValue(IsVisibleProperty, value);
        }

        public NativeMenu? Menu
        {
            get => GetValue(MenuProperty);
            set => SetValue(MenuProperty, value!);
        }

        public MenuItemToggleType ToggleType
        {
            get => GetValue(ToggleTypeProperty);
            set => SetValue(ToggleTypeProperty, value);
        }

        public string? ToolTip
        {
            get => GetValue(ToolTipProperty);
            set => SetValue(ToolTipProperty, value!);
        }

        public event EventHandler? Click;

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == CommandProperty)
            {
                if (change.OldValue is ICommand oldCmd)
                    oldCmd.CanExecuteChanged -= OnCanExecuteChanged;
                if (change.NewValue is ICommand newCmd)
                    newCmd.CanExecuteChanged += OnCanExecuteChanged;
                UpdateCanExecute();
            }
            else if (change.Property == CommandParameterProperty)
            {
                if (Command != null)
                    UpdateCanExecute();
            }
        }

        private void OnCanExecuteChanged(object? sender, EventArgs e) => UpdateCanExecute();

        private void UpdateCanExecute()
        {
            var cmd = Command;
            bool next = cmd == null || cmd.CanExecute(CommandParameter);
            _canExecute = next;
            SetCurrentValue(IsEnabledProperty, next);
        }

        void INativeMenuItemExporterEventsImplBridge.RaiseClicked()
        {
            Click?.Invoke(this, EventArgs.Empty);
            var cmd = Command;
            if (cmd != null && cmd.CanExecute(CommandParameter))
                cmd.Execute(CommandParameter);
        }
    }

    public static partial class WaylandProperties
    {
        static WaylandProperties()
        {
            AppIdProperty.Changed.AddClassHandler<Window>((w, e) =>
            {
                var appId = e.GetNewValue<string?>();
                w.PlatformImpl?.TryGetFeature<IWaylandOptionsToplevelImplFeature>()?.SetAppId(appId!);
            });
        }

        public static string? GetAppId(Window obj)
        {
            if (obj is null) throw new ArgumentNullException(nameof(obj));
            return obj.GetValue(AppIdProperty);
        }

        public static void SetAppId(Window obj, string? value)
        {
            if (obj is null) throw new ArgumentNullException(nameof(obj));
            obj.SetValue(AppIdProperty, value!);
        }
    }

    public partial class InputPaneAwareDecorator
    {
        private InputPaneAwareBehavior _behavior;
        private IInputPane? _inputPane;
        private Rect _occludedRect;

        public InputPaneAwareDecorator() { }

        public InputPaneAwareBehavior Behavior
        {
            get => _behavior;
            set
            {
                if (_behavior == value) return;
                var old = _behavior;
                _behavior = value;
                RaisePropertyChanged(BehaviorProperty, old, value);
                InvalidateMeasure();
                InvalidateArrange();
            }
        }

        protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnAttachedToVisualTree(e);
            AttachInputPane();
        }

        protected override void OnDetachedFromVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnDetachedFromVisualTree(e);
            DetachInputPane();
        }

        private void AttachInputPane()
        {
            DetachInputPane();
            var top = TopLevel.GetTopLevel(this);
            _inputPane = top?.InputPane;
            if (_inputPane != null)
            {
                _inputPane.StateChanged += OnInputPaneStateChanged;
                _occludedRect = _inputPane.State == InputPaneState.Open ? _inputPane.OccludedRect : default;
            }
        }

        private void DetachInputPane()
        {
            if (_inputPane != null)
            {
                _inputPane.StateChanged -= OnInputPaneStateChanged;
                _inputPane = null;
            }
            _occludedRect = default;
        }

        private void OnInputPaneStateChanged(object? sender, InputPaneStateEventArgs e)
        {
            _occludedRect = e.NewState == InputPaneState.Open ? e.EndRect : default;
            InvalidateMeasure();
            InvalidateArrange();
        }

        protected override Size MeasureOverride(Size availableSize)
        {
            if (Behavior == InputPaneAwareBehavior.Resize && _occludedRect.Height > 0)
            {
                var h = Math.Max(0, availableSize.Height - _occludedRect.Height);
                var measured = base.MeasureOverride(new Size(availableSize.Width, h));
                return new Size(measured.Width, Math.Min(measured.Height, h));
            }
            return base.MeasureOverride(availableSize);
        }

        protected override Size ArrangeOverride(Size finalSize)
        {
            if (Child == null) return finalSize;
            if (Behavior == InputPaneAwareBehavior.Resize && _occludedRect.Height > 0)
            {
                var h = Math.Max(0, finalSize.Height - _occludedRect.Height);
                Child.Arrange(new Rect(0, 0, finalSize.Width, h));
                return finalSize;
            }
            if (Behavior == InputPaneAwareBehavior.Pan && _occludedRect.Height > 0)
            {
                Child.Arrange(new Rect(0, -_occludedRect.Height, finalSize.Width, finalSize.Height));
                return finalSize;
            }
            return base.ArrangeOverride(finalSize);
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
        }
    }
}

namespace Avalonia.Controls.Platform
{
    public abstract partial class InputPaneBase
    {
        protected InputPaneBase() { }
        public virtual Rect OccludedRect { get; protected set; }
        public virtual InputPaneState State { get; protected set; }
        public event EventHandler<InputPaneStateEventArgs>? StateChanged;
        protected void OnStateChanged(InputPaneStateEventArgs eventArgs) => StateChanged?.Invoke(this, eventArgs);
    }

    public sealed partial class InputPaneStateEventArgs
    {
        public InputPaneStateEventArgs(InputPaneState newState, Rect? startRect, Rect endRect)
            : this(newState, startRect, endRect, TimeSpan.Zero, null!) { }

        public InputPaneStateEventArgs(InputPaneState newState, Rect? startRect, Rect endRect, TimeSpan animationDuration, IEasing easing)
        {
            NewState = newState;
            StartRect = startRect;
            EndRect = endRect;
            AnimationDuration = animationDuration;
            Easing = easing;
        }

        internal InputPaneStateEventArgs() { }

        public TimeSpan AnimationDuration { get; }
        public IEasing Easing { get; } = null!;
        public Rect EndRect { get; }
        public InputPaneState NewState { get; }
        public Rect? StartRect { get; }
    }
}

namespace Avalonia.Controls.Utils
{
    public static partial class AncestorFinder
    {
        public static IObservable<T?> Create<T>(StyledElement control) where T : StyledElement
            => new TypedAncestorObservable<T>(control);

        public static IObservable<StyledElement?> Create(StyledElement control, Type ancestorType)
        {
            if (control is null) throw new ArgumentNullException(nameof(control));
            if (ancestorType is null) throw new ArgumentNullException(nameof(ancestorType));
            return new AncestorObservable(control, ancestorType);
        }

        private sealed class TypedAncestorObservable<T>(StyledElement control) : IObservable<T?> where T : StyledElement
        {
            private readonly AncestorObservable _inner = new(control, typeof(T));
            public IDisposable Subscribe(IObserver<T?> observer)
                => _inner.Subscribe(new ProjectObserver(observer));

            private sealed class ProjectObserver(IObserver<T?> target) : IObserver<StyledElement?>
            {
                public void OnCompleted() => target.OnCompleted();
                public void OnError(Exception error) => target.OnError(error);
                public void OnNext(StyledElement? value) => target.OnNext(value as T);
            }
        }

        private sealed class AncestorObservable(StyledElement control, Type ancestorType) : IObservable<StyledElement?>
        {
            public IDisposable Subscribe(IObserver<StyledElement?> observer)
                => new Subscription(control, ancestorType, observer);

            private sealed class Subscription : IDisposable
            {
                private readonly StyledElement _root;
                private readonly Type _ancestorType;
                private readonly IObserver<StyledElement?> _observer;
                private readonly List<StyledElement> _watched = new();
                private StyledElement? _lastSent;
                private bool _hasSent;
                private bool _disposed;

                public Subscription(StyledElement root, Type ancestorType, IObserver<StyledElement?> observer)
                {
                    _root = root;
                    _ancestorType = ancestorType;
                    _observer = observer;
                    RewireAndEmit();
                }

                private void RewireAndEmit()
                {
                    if (_disposed) return;
                    UnwatchAll();

                    StyledElement? found = null;
                    for (StyledElement? cur = _root; cur != null; cur = cur.Parent)
                    {
                        cur.PropertyChanged += OnAncestorParentChanged;
                        _watched.Add(cur);
                        if (!ReferenceEquals(cur, _root) && _ancestorType.IsInstanceOfType(cur))
                        {
                            found = cur;
                            break;
                        }
                    }

                    if (!_hasSent || !ReferenceEquals(_lastSent, found))
                    {
                        _hasSent = true;
                        _lastSent = found;
                        _observer.OnNext(found);
                    }
                }

                private void OnAncestorParentChanged(object? sender, AvaloniaPropertyChangedEventArgs e)
                {
                    if (e.Property == StyledElement.ParentProperty)
                        RewireAndEmit();
                }

                private void UnwatchAll()
                {
                    for (int i = 0; i < _watched.Count; i++)
                        _watched[i].PropertyChanged -= OnAncestorParentChanged;
                    _watched.Clear();
                }

                public void Dispose()
                {
                    if (_disposed) return;
                    _disposed = true;
                    UnwatchAll();
                }
            }
        }
    }
}

namespace Avalonia.Platform
{
    public partial class PlatformScreen
    {
        private readonly IPlatformHandle? _platformHandle;

        public PlatformScreen(IPlatformHandle platformHandle)
        {
            _platformHandle = platformHandle;
        }

        protected internal PlatformScreen() { }

        public override IPlatformHandle? TryGetPlatformHandle() => _platformHandle;

        public override bool Equals(Screen? obj)
        {
            if (ReferenceEquals(this, obj)) return true;
            if (obj is PlatformScreen ps)
                return Equals(_platformHandle, ps._platformHandle);
            return false;
        }

        public override int GetHashCode() => _platformHandle?.GetHashCode() ?? 0;
    }
}

namespace Avalonia.Controls.Primitives
{
    public partial class HeaderedItemsControl
    {
        private Avalonia.Controls.Presenters.ContentPresenter? _headerPresenter;

        public Avalonia.Controls.Presenters.ContentPresenter? HeaderPresenter => _headerPresenter;

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == HeaderProperty)
            {
                if (change.OldValue is ILogical oldLogical)
                    LogicalChildren.Remove(oldLogical);
                if (change.NewValue is ILogical newLogical && !LogicalChildren.Contains(newLogical))
                    LogicalChildren.Add(newLogical);
            }
        }

        protected override void OnApplyTemplate(TemplateAppliedEventArgs e)
        {
            base.OnApplyTemplate(e);
            if (e.NameScope.Find<Avalonia.Controls.Presenters.ContentPresenter>("PART_HeaderPresenter") is { } hp)
                RegisterContentPresenter(hp);
        }

        protected virtual bool RegisterContentPresenter(Avalonia.Controls.Presenters.ContentPresenter presenter)
        {
            if (presenter == null) return false;
            if (presenter.Name == "PART_HeaderPresenter" || ReferenceEquals(presenter, _headerPresenter) || _headerPresenter == null)
            {
                if (_headerPresenter != null)
                    _headerPresenter.PropertyChanged -= OnHeaderPresenterPropertyChanged;
                _headerPresenter = presenter;
                _headerPresenter.PropertyChanged += OnHeaderPresenterPropertyChanged;
                SyncHeaderPresenterChild(_headerPresenter.Child);
                return true;
            }
            return false;
        }

        private void OnHeaderPresenterPropertyChanged(object? sender, AvaloniaPropertyChangedEventArgs e)
        {
            if (e.Property == Avalonia.Controls.Presenters.ContentPresenter.ChildProperty)
            {
                if (e.OldValue is ILogical oldChild && !ReferenceEquals(oldChild, Header))
                    LogicalChildren.Remove(oldChild);
                SyncHeaderPresenterChild(e.NewValue as Control);
            }
        }

        private void SyncHeaderPresenterChild(Control? child)
        {
            if (child != null && !LogicalChildren.Contains(child))
                LogicalChildren.Add(child);
        }
    }
}

namespace Avalonia.Controls.Primitives.PopupPositioning
{
    public partial class ManagedPopupPositionerScreenInfo
    {
        public ManagedPopupPositionerScreenInfo(Rect bounds, Rect workingArea)
        {
            Bounds = bounds;
            WorkingArea = workingArea;
        }

        protected internal ManagedPopupPositionerScreenInfo() { }

        public Rect Bounds { get; }
        public Rect WorkingArea { get; }
    }

    public partial class ManagedPopupPositioner
    {
        private readonly IManagedPopupPositionerPopup? _popup;

        public ManagedPopupPositioner(IManagedPopupPositionerPopup popup)
        {
            _popup = popup;
        }

        protected internal ManagedPopupPositioner() { }

        private static Point GetAnchorPoint(Rect anchorRect, PopupAnchor edge)
        {
            double x = (edge & PopupAnchor.HorizontalMask) switch
            {
                PopupAnchor.Left => anchorRect.X,
                PopupAnchor.Right => anchorRect.Right,
                _ => anchorRect.X + anchorRect.Width / 2.0,
            };
            double y = (edge & PopupAnchor.VerticalMask) switch
            {
                PopupAnchor.Top => anchorRect.Y,
                PopupAnchor.Bottom => anchorRect.Bottom,
                _ => anchorRect.Y + anchorRect.Height / 2.0,
            };
            return new Point(x, y);
        }

        private const PopupGravity HorizontalGravityMask = PopupGravity.Left | PopupGravity.Right;
        private const PopupGravity VerticalGravityMask = PopupGravity.Top | PopupGravity.Bottom;

        private static Point Gravitate(Point anchorPoint, Size size, PopupGravity gravity)
        {
            double x = (gravity & HorizontalGravityMask) switch
            {
                PopupGravity.Left => anchorPoint.X - size.Width,
                PopupGravity.Right => anchorPoint.X,
                _ => anchorPoint.X - size.Width / 2.0,
            };
            double y = (gravity & VerticalGravityMask) switch
            {
                PopupGravity.Top => anchorPoint.Y - size.Height,
                PopupGravity.Bottom => anchorPoint.Y,
                _ => anchorPoint.Y - size.Height / 2.0,
            };
            return new Point(x, y);
        }

        public void Update(PopupPositionerParameters parameters)
        {
            if (_popup == null) return;

            var anchorRect = parameters.AnchorRectangle;
            var size = parameters.Size;
            var anchorPoint = GetAnchorPoint(anchorRect, parameters.Anchor);
            var pos = Gravitate(anchorPoint, size, parameters.Gravity) + parameters.Offset;
            var geo = new Rect(pos, size);

            Rect bounds = default;
            var screens = _popup.Screens;
            if (screens != null && screens.Count > 0)
            {
                ManagedPopupPositionerScreenInfo? matched = null;
                for (int i = 0; i < screens.Count; i++)
                {
                    var s = screens[i];
                    if (anchorPoint.X >= s.Bounds.X && anchorPoint.X < s.Bounds.Right &&
                        anchorPoint.Y >= s.Bounds.Y && anchorPoint.Y < s.Bounds.Bottom)
                    {
                        matched = s;
                        break;
                    }
                }
                if (matched == null)
                {
                    for (int i = 0; i < screens.Count; i++)
                    {
                        if (screens[i].Bounds.Contains(anchorPoint))
                        {
                            matched = screens[i];
                            break;
                        }
                    }
                }
                matched ??= screens[0];
                bounds = matched.WorkingArea.Width > 0 && matched.WorkingArea.Height > 0 ? matched.WorkingArea : matched.Bounds;
            }
            else
            {
                bounds = _popup.ParentClientAreaScreenGeometry;
            }

            if (bounds.Width > 0 && bounds.Height > 0)
            {
                var adj = parameters.ConstraintAdjustment;
                if (adj.HasFlag(PopupPositionerConstraintAdjustment.FlipX))
                {
                    if (geo.X < bounds.X || geo.Right > bounds.Right)
                    {
                        var flippedAnchor = parameters.Anchor ^ ((parameters.Anchor & PopupAnchor.HorizontalMask) != 0 ? PopupAnchor.HorizontalMask : 0);
                        var flippedGravity = parameters.Gravity ^ ((parameters.Gravity & HorizontalGravityMask) != 0 ? HorizontalGravityMask : 0);
                        var altPt = GetAnchorPoint(anchorRect, flippedAnchor);
                        var altX = Gravitate(altPt, size, flippedGravity).X + parameters.Offset.X;
                        if (altX >= bounds.X && altX + size.Width <= bounds.Right)
                            geo = new Rect(altX, geo.Y, geo.Width, geo.Height);
                    }
                }
                if (adj.HasFlag(PopupPositionerConstraintAdjustment.FlipY))
                {
                    if (geo.Y < bounds.Y || geo.Bottom > bounds.Bottom)
                    {
                        var flippedAnchor = parameters.Anchor ^ ((parameters.Anchor & PopupAnchor.VerticalMask) != 0 ? PopupAnchor.VerticalMask : 0);
                        var flippedGravity = parameters.Gravity ^ ((parameters.Gravity & VerticalGravityMask) != 0 ? VerticalGravityMask : 0);
                        var altPt = GetAnchorPoint(anchorRect, flippedAnchor);
                        var altY = Gravitate(altPt, size, flippedGravity).Y + parameters.Offset.Y;
                        if (altY >= bounds.Y && altY + size.Height <= bounds.Bottom)
                            geo = new Rect(geo.X, altY, geo.Width, geo.Height);
                    }
                }
                if (adj.HasFlag(PopupPositionerConstraintAdjustment.SlideX))
                {
                    double x = geo.X;
                    if (x + geo.Width > bounds.Right) x = bounds.Right - geo.Width;
                    if (x < bounds.X) x = bounds.X;
                    geo = new Rect(x, geo.Y, geo.Width, geo.Height);
                }
                if (adj.HasFlag(PopupPositionerConstraintAdjustment.SlideY))
                {
                    double y = geo.Y;
                    if (y + geo.Height > bounds.Bottom) y = bounds.Bottom - geo.Height;
                    if (y < bounds.Y) y = bounds.Y;
                    geo = new Rect(geo.X, y, geo.Width, geo.Height);
                }
                if (adj.HasFlag(PopupPositionerConstraintAdjustment.ResizeX))
                {
                    double w = Math.Min(geo.Width, bounds.Width);
                    geo = new Rect(geo.X, geo.Y, w, geo.Height);
                }
                if (adj.HasFlag(PopupPositionerConstraintAdjustment.ResizeY))
                {
                    double h = Math.Min(geo.Height, bounds.Height);
                    geo = new Rect(geo.X, geo.Y, geo.Width, h);
                }
            }

            double scale = _popup.Scaling > 0 ? _popup.Scaling : 1.0;
            _popup.MoveAndResize(new Point(geo.X * scale, geo.Y * scale), geo.Size);
        }
    }
}
