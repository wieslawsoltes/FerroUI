#nullable enable
using System;
using System.ComponentModel;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Layout;

namespace Avalonia.Controls.Primitives
{
    public partial class ScrollEventArgs
    {
        public ScrollEventArgs(ScrollEventType eventType, double newValue)
        {
            ScrollEventType = eventType;
            NewValue = newValue;
        }
        protected internal ScrollEventArgs() { }
        public ScrollEventType ScrollEventType { get; }
        public double NewValue { get; }
    }

    public partial class Track
    {
        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == ThumbProperty)
            {
                if (change.OldValue is Control oldC)
                {
                    LogicalChildren.Remove(oldC);
                    DetachVisualChild(oldC);
                }
                if (change.NewValue is Control newC)
                {
                    LogicalChildren.Add(newC);
                    AttachVisualChild(newC);
                }
                InvalidateMeasure();
            }
            else if (change.Property == DecreaseButtonProperty || change.Property == IncreaseButtonProperty)
            {
                if (change.OldValue is Control oldC)
                {
                    LogicalChildren.Remove(oldC);
                    DetachVisualChild(oldC);
                }
                if (change.NewValue is Control newC)
                {
                    LogicalChildren.Add(newC);
                    AttachVisualChild(newC);
                }
                InvalidateMeasure();
            }
            else if (change.Property == MinimumProperty || change.Property == MaximumProperty ||
                     change.Property == ValueProperty || change.Property == ViewportSizeProperty ||
                     change.Property == OrientationProperty || change.Property == IsDirectionReversedProperty)
            {
                InvalidateArrange();
            }
        }

        protected override Size MeasureOverride(Size availableSize)
        {
            var thumb = Thumb;
            if (thumb == null) return default;
            thumb.Measure(availableSize);
            return Orientation == Orientation.Horizontal
                ? new Size(0, thumb.DesiredSize.Height)
                : new Size(thumb.DesiredSize.Width, 0);
        }

        protected override Size ArrangeOverride(Size arrangeSize)
        {
            bool horiz = Orientation == Orientation.Horizontal;
            double totalLen = horiz ? arrangeSize.Width : arrangeSize.Height;
            double crossLen = horiz ? arrangeSize.Height : arrangeSize.Width;

            double min = Minimum;
            double max = Maximum;
            double range = Math.Max(0, max - min);
            double val = Math.Clamp(Value, min, Math.Max(min, max));
            double vp = ViewportSize;

            double thumbLen;
            double decLen;
            double incLen;

            if (range <= 0 || double.IsNaN(range) || double.IsInfinity(range))
            {
                thumbLen = 0;
                decLen = 0;
                incLen = totalLen;
            }
            else
            {
                double frac = (val - min) / range;
                if (IsDirectionReversed) frac = 1.0 - frac;

                if (!double.IsNaN(vp) && vp > 0)
                {
                    double rawThumb = totalLen * (vp / (range + vp));
                    double rawOffset = frac * (totalLen - rawThumb);
                    decLen = Math.Floor(rawOffset);
                    incLen = Math.Floor(totalLen - rawOffset - rawThumb);
                    thumbLen = Math.Max(0, totalLen - decLen - incLen);
                }
                else
                {
                    double desiredThumb = Thumb != null
                        ? (horiz ? Thumb.DesiredSize.Width : Thumb.DesiredSize.Height)
                        : 0;
                    thumbLen = Math.Min(totalLen, desiredThumb);
                    double remaining = Math.Max(0, totalLen - thumbLen);
                    decLen = Math.Floor(frac * remaining);
                    incLen = Math.Max(0, remaining - decLen);
                }
            }

            if (DecreaseButton != null)
            {
                var r = horiz ? new Rect(0, 0, decLen, crossLen) : new Rect(0, 0, crossLen, decLen);
                DecreaseButton.Arrange(r);
            }
            if (Thumb != null)
            {
                var r = horiz ? new Rect(decLen, 0, thumbLen, crossLen) : new Rect(0, decLen, crossLen, thumbLen);
                Thumb.Arrange(r);
            }
            if (IncreaseButton != null)
            {
                double start = decLen + thumbLen;
                var r = horiz ? new Rect(start, 0, incLen, crossLen) : new Rect(0, start, crossLen, incLen);
                IncreaseButton.Arrange(r);
            }

            return arrangeSize;
        }
    }

    public partial class ScrollBar
    {
        private Button? _lineUpButton;
        private Button? _lineDownButton;
        private Button? _pageUpButton;
        private Button? _pageDownButton;
        private Thumb? _thumb;

        static ScrollBar()
        {
            OrientationProperty.OverrideDefaultValue<ScrollBar>(Orientation.Vertical);
            Thumb.DragDeltaEvent.AddClassHandler<ScrollBar>((x, e) => x.OnThumbDragDelta(e));
            Thumb.DragCompletedEvent.AddClassHandler<ScrollBar>((x, e) => x.OnThumbDragCompleted(e));
            ContextRequestedEvent.AddClassHandler<ScrollBar>((x, e) => x.OnContextRequested(e));
        }

        private void OnContextRequested(ContextRequestedEventArgs e)
        {
            if (e.PointerType is PointerType.Touch or PointerType.Pen)
                e.Handled = true;
        }

        public ScrollBar()
        {
            UpdateOrientationPseudoClasses();
        }

        protected override void OnKeyDown(KeyEventArgs e)
        {
            base.OnKeyDown(e);
            if (e.Handled) return;
            bool horiz = Orientation == Orientation.Horizontal;
            switch (e.Key)
            {
                case Key.Up when !horiz:
                case Key.Left when horiz:
                    SmallDecrement();
                    e.Handled = true;
                    break;
                case Key.Down when !horiz:
                case Key.Right when horiz:
                    SmallIncrement();
                    e.Handled = true;
                    break;
                case Key.PageUp:
                    LargeDecrement();
                    e.Handled = true;
                    break;
                case Key.PageDown:
                    LargeIncrement();
                    e.Handled = true;
                    break;
                case Key.Home:
                    ScrollToHome();
                    e.Handled = true;
                    break;
                case Key.End:
                    ScrollToEnd();
                    e.Handled = true;
                    break;
            }
        }

        private void OnThumbDragDelta(VectorEventArgs e)
        {
            OnScroll(ScrollEventType.ThumbTrack);
        }

        private void OnThumbDragCompleted(VectorEventArgs e)
        {
            OnScroll(ScrollEventType.EndScroll);
        }

        protected override void OnApplyTemplate(TemplateAppliedEventArgs e)
        {
            base.OnApplyTemplate(e);
            if (_lineUpButton != null) _lineUpButton.Click -= OnLineUpClick;
            if (_lineDownButton != null) _lineDownButton.Click -= OnLineDownClick;
            if (_pageUpButton != null) _pageUpButton.Click -= OnPageUpClick;
            if (_pageDownButton != null) _pageDownButton.Click -= OnPageDownClick;

            _lineUpButton = e.NameScope.Find<Button>("PART_LineUpButton");
            _lineDownButton = e.NameScope.Find<Button>("PART_LineDownButton");
            _pageUpButton = e.NameScope.Find<Button>("PART_PageUpButton");
            _pageDownButton = e.NameScope.Find<Button>("PART_PageDownButton");

            if (_lineUpButton != null) _lineUpButton.Click += OnLineUpClick;
            if (_lineDownButton != null) _lineDownButton.Click += OnLineDownClick;
            if (_pageUpButton != null) _pageUpButton.Click += OnPageUpClick;
            if (_pageDownButton != null) _pageDownButton.Click += OnPageDownClick;

            _thumb = null;
            UpdateOrientationPseudoClasses();
            UpdateVisibilityState();
        }

        private void OnLineUpClick(object? s, RoutedEventArgs e) => SmallDecrement();
        private void OnLineDownClick(object? s, RoutedEventArgs e) => SmallIncrement();
        private void OnPageUpClick(object? s, RoutedEventArgs e) => LargeDecrement();
        private void OnPageDownClick(object? s, RoutedEventArgs e) => LargeIncrement();

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == OrientationProperty)
                UpdateOrientationPseudoClasses();
            else if (change.Property == VisibilityProperty || change.Property == MinimumProperty ||
                     change.Property == MaximumProperty || change.Property == ViewportSizeProperty)
                UpdateVisibilityState();
        }

        private void UpdateOrientationPseudoClasses()
        {
            PseudoClasses.Set(":horizontal", Orientation == Orientation.Horizontal);
            PseudoClasses.Set(":vertical", Orientation == Orientation.Vertical);
        }

        private void UpdateVisibilityState()
        {
            if (!IsSet(VisibilityProperty))
                return;

            bool vis = Visibility switch
            {
                ScrollBarVisibility.Visible => true,
                ScrollBarVisibility.Auto => Maximum > Minimum && (double.IsNaN(ViewportSize) || ViewportSize < Maximum - Minimum || Maximum > Minimum),
                _ => false,
            };
            if (Visibility == ScrollBarVisibility.Auto)
                vis = Maximum > Minimum;
            IsVisible = vis;
        }

        private void SmallIncrement()
        {
            Value = Math.Min(Maximum, Value + SmallChange);
            OnScroll(ScrollEventType.SmallIncrement);
        }

        private void SmallDecrement()
        {
            Value = Math.Max(Minimum, Value - SmallChange);
            OnScroll(ScrollEventType.SmallDecrement);
        }

        private void LargeIncrement()
        {
            Value = Math.Min(Maximum, Value + LargeChange);
            OnScroll(ScrollEventType.LargeIncrement);
        }

        private void LargeDecrement()
        {
            Value = Math.Max(Minimum, Value - LargeChange);
            OnScroll(ScrollEventType.LargeDecrement);
        }

        public void LineDown() => SmallIncrement();
        public void LineUp() => SmallDecrement();
        public void LineRight() => SmallIncrement();
        public void LineLeft() => SmallDecrement();
        public void PageDown() => LargeIncrement();
        public void PageUp() => LargeDecrement();
        public void PageRight() => LargeIncrement();
        public void PageLeft() => LargeDecrement();
        public void ScrollToHome() { Value = Minimum; OnScroll(ScrollEventType.LargeDecrement); }
        public void ScrollToEnd() { Value = Maximum; OnScroll(ScrollEventType.LargeIncrement); }

        protected void OnScroll(ScrollEventType scrollEventType)
        {
            Scroll?.Invoke(this, new ScrollEventArgs(scrollEventType, Value));
        }

        private object? _unused => _thumb;
    }

    public abstract partial class FlyoutBase
    {
        public bool IsOpen
        {
            get => GetValue(IsOpenProperty);
            protected set => SetValue(IsOpenProperty, value);
        }

        public Control? Target { get; protected set; }

        protected virtual void OnOpened() => Opened?.Invoke(this, EventArgs.Empty);
        protected virtual void OnClosed() => Closed?.Invoke(this, EventArgs.Empty);
    }

    public abstract partial class PopupFlyoutBase
    {
        private Popup? _popup;
        public Popup Popup => _popup ??= new Popup();

        public sealed override void ShowAt(Control placementTarget) => ShowAt(placementTarget, false);

        public void ShowAt(Control placementTarget, bool showAtPointer)
        {
            ShowAtCore(placementTarget, showAtPointer);
        }

        public sealed override void Hide()
        {
            HideCore(canCancel: true);
        }

        protected virtual bool ShowAtCore(Control placementTarget, bool showAtPointer = false)
        {
            if (placementTarget == null) throw new ArgumentNullException(nameof(placementTarget));
            if (IsOpen) return false;

            var cancelArgs = new CancelEventArgs();
            OnOpening(cancelArgs);
            Opening?.Invoke(this, EventArgs.Empty);
            if (cancelArgs.Cancel) return false;

            Target = placementTarget;
            var presenter = CreatePresenter();
            if (presenter != null)
            {
                if (placementTarget.TemplatedParent != null)
                {
                    if (presenter.TemplatedParent == null)
                        presenter.TemplatedParent = placementTarget.TemplatedParent;
                    if (this is Flyout flyout && flyout.Content is StyledElement contentSe && contentSe.TemplatedParent == null)
                        contentSe.TemplatedParent = placementTarget.TemplatedParent;
                }
                Popup.Child = presenter;
            }
            Popup.PlacementTarget = placementTarget;
            Popup.Placement = Placement;
            Popup.HorizontalOffset = HorizontalOffset;
            Popup.VerticalOffset = VerticalOffset;
            Popup.Open();
            IsOpen = true;
            OnOpened();
            return true;
        }

        protected virtual bool HideCore(bool canCancel = true)
        {
            if (!IsOpen) return false;
            if (canCancel)
            {
                var cancelArgs = new CancelEventArgs();
                OnClosing(cancelArgs);
                Closing?.Invoke(this, cancelArgs);
                if (cancelArgs.Cancel) return false;
            }
            Popup.Close();
            IsOpen = false;
            OnClosed();
            return true;
        }
    }
}

namespace Avalonia.Controls
{
    public partial class Flyout
    {
        private Classes? _flyoutPresenterClasses;
        public Classes FlyoutPresenterClasses => _flyoutPresenterClasses ??= new Classes();

        protected override Control CreatePresenter()
        {
            var presenter = new FlyoutPresenter
            {
                Content = Content,
                ContentTemplate = ContentTemplate,
            };
            if (_flyoutPresenterClasses != null)
            {
                foreach (var cls in _flyoutPresenterClasses)
                    presenter.Classes.Add(cls);
            }
            if (FlyoutPresenterTheme != null)
                presenter.Theme = FlyoutPresenterTheme;
            return presenter;
        }
    }
}
