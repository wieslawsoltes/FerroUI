#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Avalonia.Controls.Documents;
using Avalonia.Controls.Presenters;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.LogicalTree;
using Avalonia.Media;
using Avalonia.Platform;
using Avalonia.Threading;

namespace Avalonia.Platform
{
#pragma warning disable CS8714
    public abstract partial class ScreensBase<TKey, TScreen> where TScreen : PlatformScreen
    {
        private readonly Dictionary<TKey, TScreen> _cache;
        private IReadOnlyList<Screen> _allScreens = Array.Empty<Screen>();
        private int _pendingChange;

        protected ScreensBase() : this(EqualityComparer<TKey>.Default) { }

        protected ScreensBase(IEqualityComparer<TKey> screenKeyComparer)
        {
            _cache = new Dictionary<TKey, TScreen>(screenKeyComparer ?? EqualityComparer<TKey>.Default);
        }

        public Action? Changed { get; set; }

        public int ScreenCount => GetScreenCount();

        public IReadOnlyList<Screen> AllScreens
        {
            get
            {
                if (_cache.Count == 0)
                    UpdateScreens();
                return _allScreens;
            }
        }

        protected virtual int GetScreenCount() => AllScreens.Count;

        protected bool TryGetScreen(TKey key, out TScreen screen)
        {
            if (_cache.Count == 0)
                UpdateScreens();
            return _cache.TryGetValue(key, out screen!);
        }

        public void OnChanged()
        {
            if (Interlocked.Exchange(ref _pendingChange, 1) == 0)
            {
                Dispatcher.UIThread.Post(() =>
                {
                    Interlocked.Exchange(ref _pendingChange, 0);
                    UpdateScreens();
                    Changed?.Invoke();
                });
            }
        }

        private void UpdateScreens()
        {
            var keys = GetAllScreenKeys() ?? Array.Empty<TKey>();
            var activeKeys = new HashSet<TKey>(_cache.Comparer);
            var list = new List<Screen>(keys.Count);

            for (int i = 0; i < keys.Count; i++)
            {
                var key = keys[i];
                if (!activeKeys.Add(key)) continue;

                if (_cache.TryGetValue(key, out var existing))
                {
                    ScreenChanged(existing);
                    list.Add(existing);
                }
                else
                {
                    var created = CreateScreenFromKey(key);
                    _cache[key] = created;
                    ScreenAdded(created);
                    ScreenChanged(created);
                    list.Add(created);
                }
            }

            List<TKey>? removedKeys = null;
            foreach (var kv in _cache)
            {
                if (!activeKeys.Contains(kv.Key))
                {
                    removedKeys ??= new List<TKey>();
                    removedKeys.Add(kv.Key);
                }
            }

            if (removedKeys != null)
            {
                for (int i = 0; i < removedKeys.Count; i++)
                {
                    var key = removedKeys[i];
                    if (_cache.Remove(key, out var oldScreen))
                        ScreenRemoved(oldScreen);
                }
            }

            _allScreens = list;
        }

        protected virtual void ScreenAdded(TScreen screen) { }
        protected virtual void ScreenChanged(TScreen screen) { }
        protected virtual void ScreenRemoved(TScreen screen) { }

        public Task<bool> RequestScreenDetails() => RequestScreenDetailsCore();
        protected virtual Task<bool> RequestScreenDetailsCore() => Task.FromResult(true);

        public Screen? ScreenFromPoint(PixelPoint point) => ScreenFromPointCore(point);
        protected virtual Screen? ScreenFromPointCore(PixelPoint point)
            => AllScreens.FirstOrDefault(s => s.Bounds.Contains(point));

        public Screen? ScreenFromRect(PixelRect rect) => ScreenFromRectCore(rect);
        protected virtual Screen? ScreenFromRectCore(PixelRect rect)
            => AllScreens.FirstOrDefault(s => s.Bounds.Intersects(rect)) ?? AllScreens.FirstOrDefault();

        public Screen? ScreenFromTopLevel(ITopLevelImpl topLevel) => ScreenFromTopLevelCore(topLevel);
        protected virtual Screen? ScreenFromTopLevelCore(ITopLevelImpl topLevel) => AllScreens.FirstOrDefault();

        public Screen? ScreenFromWindow(IWindowBaseImpl window)
            => window != null ? ScreenFromTopLevel(window) : null;
    }
}

namespace Avalonia.Controls
{
    public partial class DrawerClosingEventArgs
    {
        internal override bool IsCanceled => Cancel;
        public DrawerClosingEventArgs(RoutedEvent routedEvent) : base(routedEvent) { }
        protected internal DrawerClosingEventArgs() { }
        public bool Cancel { get; set; }
    }

    public abstract partial class Page
    {
        static Page()
        {
            PageNavigationSystemBackButtonPressedEvent.AddClassHandler<Page>((sender, e) =>
            {
                if (!e.Handled && sender.OnSystemBackButtonPressed())
                    e.Handled = true;
            });
        }

        public event EventHandler<NavigatedFromEventArgs>? NavigatedFrom;
        public event EventHandler<NavigatedToEventArgs>? NavigatedTo;
        public event Func<NavigatingFromEventArgs, Task>? Navigating;

        internal void SendNavigatedTo(NavigatedToEventArgs args)
        {
            OnNavigatedTo(args);
            NavigatedTo?.Invoke(this, args);
        }

        internal void SendNavigatedFrom(NavigatedFromEventArgs args)
        {
            OnNavigatedFrom(args);
            NavigatedFrom?.Invoke(this, args);
        }

        internal async Task<bool> SendNavigatingFromAsync(NavigatingFromEventArgs args)
        {
            OnNavigatingFrom(args);
            if (args.Cancel) return false;
            var handler = Navigating;
            if (handler != null)
            {
                foreach (Func<NavigatingFromEventArgs, Task> sub in handler.GetInvocationList())
                {
                    await sub(args);
                    if (args.Cancel) return false;
                }
            }
            return true;
        }

        protected virtual void OnNavigatedTo(NavigatedToEventArgs args) { }
        protected virtual void OnNavigatedFrom(NavigatedFromEventArgs args) { }
        protected virtual void OnNavigatingFrom(NavigatingFromEventArgs args) { }

        protected override void OnLoaded(RoutedEventArgs e)
        {
            base.OnLoaded(e);
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == SafeAreaPaddingProperty || change.Property == PaddingProperty)
                UpdateContentSafeAreaPadding();
        }

        protected virtual bool OnSystemBackButtonPressed() => false;
        protected virtual void UpdateActivePage() { }
        protected virtual void UpdateContentSafeAreaPadding() { }
    }

    public partial class PageNavigationHost
    {
        private TopLevel? _topLevel;
        private Platform.IInsetsManager? _insetManager;
        private ContentPresenter? _contentPresenter;

        protected override Type StyleKeyOverride => typeof(ContentControl);

        protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnAttachedToVisualTree(e);
            CleanUpSubscriptions();
            _topLevel = TopLevel.GetTopLevel(this);
            _insetManager = _topLevel?.InsetsManager;
            if (_insetManager != null)
            {
                _insetManager.SafeAreaChanged += InsetManager_SafeAreaChanged;
                _insetManager.DisplayEdgeToEdgePreference = true;
            }
            if (_topLevel != null)
                _topLevel.BackRequested += TopLevel_BackRequested;
            AttachContentPresenter();
        }

        protected override void OnDetachedFromVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnDetachedFromVisualTree(e);
            CleanUpSubscriptions();
            if (_contentPresenter != null)
                _contentPresenter.PropertyChanged -= ContentPresenter_PropertyChanged;
        }

        private void CleanUpSubscriptions()
        {
            if (_insetManager != null)
            {
                _insetManager.SafeAreaChanged -= InsetManager_SafeAreaChanged;
                _insetManager = null;
            }
            if (_topLevel != null)
            {
                _topLevel.BackRequested -= TopLevel_BackRequested;
                _topLevel = null;
            }
        }

        protected override void OnApplyTemplate(TemplateAppliedEventArgs e)
        {
            base.OnApplyTemplate(e);
            if (_contentPresenter != null)
                _contentPresenter.PropertyChanged -= ContentPresenter_PropertyChanged;
            _contentPresenter = e.NameScope.Find<ContentPresenter>("PART_ContentPresenter");
            AttachContentPresenter();
        }

        private void AttachContentPresenter()
        {
            if (_contentPresenter == null) return;
            if (_insetManager != null && _contentPresenter.Child is Page page)
                page.SafeAreaPadding = _insetManager.SafeAreaPadding;
            if (VisualRoot != null)
                _contentPresenter.PropertyChanged += ContentPresenter_PropertyChanged;
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == PageProperty)
            {
                var oldPage = change.OldValue as Page;
                var newPage = change.NewValue as Page;
                SetCurrentValue(ContentProperty, newPage);
                if (_insetManager != null && newPage != null)
                    newPage.SafeAreaPadding = _insetManager.SafeAreaPadding;
                oldPage?.SendNavigatedFrom(new NavigatedFromEventArgs(newPage, NavigationType.Replace));
                newPage?.SendNavigatedTo(new NavigatedToEventArgs(oldPage, NavigationType.Replace));
            }
        }

        private void ContentPresenter_PropertyChanged(object? sender, AvaloniaPropertyChangedEventArgs e)
        {
            if (e.Property != ContentPresenter.ChildProperty) return;
            if (e.OldValue is Page oldPage) oldPage.SafeAreaPadding = default;
            if (e.NewValue is Page newPage && _insetManager != null) newPage.SafeAreaPadding = _insetManager.SafeAreaPadding;
        }

        private void InsetManager_SafeAreaChanged(object? sender, Platform.SafeAreaChangedArgs e)
        {
            if (_contentPresenter?.Child is Page page)
                page.SafeAreaPadding = e.SafeAreaPadding;
            else if (Page != null)
                Page.SafeAreaPadding = e.SafeAreaPadding;
        }

        private void TopLevel_BackRequested(object? sender, RoutedEventArgs e)
        {
            if (e.Handled) return;
            if ((Presenter?.Child as Page ?? Page) is Page page)
            {
                var forwarded = new RoutedEventArgs(Page.PageNavigationSystemBackButtonPressedEvent);
                page.RaiseEvent(forwarded);
                if (forwarded.Handled) e.Handled = true;
            }
        }
    }

    public partial class ContentPage
    {
        private ContentPresenter? _contentPresenter;
        private ContentPresenter? _topCommandBarPresenter;
        private ContentPresenter? _bottomCommandBarPresenter;

        protected override Type StyleKeyOverride => typeof(ContentPage);

        protected override void OnApplyTemplate(TemplateAppliedEventArgs e)
        {
            base.OnApplyTemplate(e);
            _contentPresenter = e.NameScope.Find<ContentPresenter>("PART_ContentPresenter");
            _topCommandBarPresenter = e.NameScope.Find<ContentPresenter>("PART_TopCommandBar");
            _bottomCommandBarPresenter = e.NameScope.Find<ContentPresenter>("PART_BottomCommandBar");
            UpdateCommandBars();
            UpdateContentSafeAreaPadding();
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == ContentProperty)
            {
                if (change.OldValue is ILogical oldChild) LogicalChildren.Remove(oldChild);
                if (change.NewValue is ILogical newChild) LogicalChildren.Add(newChild);
                UpdateContentSafeAreaPadding();
            }
            else if (change.Property == AutomaticallyApplySafeAreaPaddingProperty)
            {
                UpdateContentSafeAreaPadding();
            }
            else if (change.Property == TopCommandBarProperty || change.Property == BottomCommandBarProperty)
            {
                if (change.OldValue is ILogical oldBar) LogicalChildren.Remove(oldBar);
                if (change.NewValue is ILogical newBar) LogicalChildren.Add(newBar);
                UpdateCommandBars();
                UpdateContentSafeAreaPadding();
            }
        }

        private void UpdateCommandBars()
        {
            if (_topCommandBarPresenter != null)
            {
                _topCommandBarPresenter.Content = TopCommandBar;
                _topCommandBarPresenter.IsVisible = TopCommandBar != null;
            }
            if (_bottomCommandBarPresenter != null)
            {
                _bottomCommandBarPresenter.Content = BottomCommandBar;
                _bottomCommandBarPresenter.IsVisible = BottomCommandBar != null;
            }
        }

        protected override void UpdateContentSafeAreaPadding()
        {
            var safeArea = AutomaticallyApplySafeAreaPadding ? SafeAreaPadding : default;
            var topAbsorbed = TopCommandBar is not null && _topCommandBarPresenter is not null;
            var bottomAbsorbed = BottomCommandBar is not null && _bottomCommandBarPresenter is not null;

            if (_topCommandBarPresenter != null)
                _topCommandBarPresenter.Padding = topAbsorbed ? new Thickness(safeArea.Left, safeArea.Top, safeArea.Right, 0) : default;
            if (_bottomCommandBarPresenter != null)
                _bottomCommandBarPresenter.Padding = bottomAbsorbed ? new Thickness(safeArea.Left, 0, safeArea.Right, safeArea.Bottom) : default;

            if (_contentPresenter != null)
            {
                var contentSafeArea = new Thickness(
                    safeArea.Left,
                    topAbsorbed ? 0 : safeArea.Top,
                    safeArea.Right,
                    bottomAbsorbed ? 0 : safeArea.Bottom);

                var p = Padding;
                _contentPresenter.Padding = AutomaticallyApplySafeAreaPadding
                    ? new Thickness(
                        Math.Max(p.Left, contentSafeArea.Left),
                        Math.Max(p.Top, contentSafeArea.Top),
                        Math.Max(p.Right, contentSafeArea.Right),
                        Math.Max(p.Bottom, contentSafeArea.Bottom))
                    : p;
                _contentPresenter.InvalidateMeasure();
            }
        }
    }

    public partial class ToolTip
    {

        public static int GetBetweenShowDelay(Control element) => element.GetValue(BetweenShowDelayProperty);
        public static void SetBetweenShowDelay(Control element, int value) => element.SetValue(BetweenShowDelayProperty, value);
        public static Primitives.PopupPositioning.CustomPopupPlacementCallback GetCustomPopupPlacementCallback(Control element) => element.GetValue(CustomPopupPlacementCallbackProperty);
        public static void SetCustomPopupPlacementCallback(Control element, Primitives.PopupPositioning.CustomPopupPlacementCallback value) => element.SetValue(CustomPopupPlacementCallbackProperty, value);
        public static double GetHorizontalOffset(Control element) => element.GetValue(HorizontalOffsetProperty);
        public static void SetHorizontalOffset(Control element, double value) => element.SetValue(HorizontalOffsetProperty, value);
        public static bool GetIsOpen(Control element) => element.GetValue(IsOpenProperty);
        public static void SetIsOpen(Control element, bool value)
        {
            if (value && element.TemplatedParent != null && GetTip(element) is StyledElement tipSe && tipSe.TemplatedParent == null)
                tipSe.TemplatedParent = element.TemplatedParent;
            element.SetValue(IsOpenProperty, value);
        }
        public static PlacementMode GetPlacement(Control element) => element.GetValue(PlacementProperty);
        public static void SetPlacement(Control element, PlacementMode value) => element.SetValue(PlacementProperty, value);
        public static bool GetServiceEnabled(Control element) => element.GetValue(ServiceEnabledProperty);
        public static void SetServiceEnabled(Control element, bool value) => element.SetValue(ServiceEnabledProperty, value);
        public static bool GetShouldUseOverlayLayer(Control element) => element.GetValue(ShouldUseOverlayLayerProperty);
        public static void SetShouldUseOverlayLayer(Control element, bool value) => element.SetValue(ShouldUseOverlayLayerProperty, value);
        public static int GetShowDelay(Control element) => element.GetValue(ShowDelayProperty);
        public static void SetShowDelay(Control element, int value) => element.SetValue(ShowDelayProperty, value);
        public static bool GetShowOnDisabled(Control element) => element.GetValue(ShowOnDisabledProperty);
        public static void SetShowOnDisabled(Control element, bool value) => element.SetValue(ShowOnDisabledProperty, value);
        public static object? GetTip(Control element) => element.GetValue(TipProperty);
        public static void SetTip(Control element, object? value) => element.SetValue(TipProperty, value!);
        public static double GetVerticalOffset(Control element) => element.GetValue(VerticalOffsetProperty);
        public static void SetVerticalOffset(Control element, double value) => element.SetValue(VerticalOffsetProperty, value);
    }

    public readonly partial struct WindowTransparencyLevel
    {
        private readonly string? _name;
        private WindowTransparencyLevel(string name) { _name = name; }

        public static WindowTransparencyLevel None { get; } = new("None");
        public static WindowTransparencyLevel Transparent { get; } = new("Transparent");
        public static WindowTransparencyLevel Blur { get; } = new("Blur");
        public static WindowTransparencyLevel AcrylicBlur { get; } = new("AcrylicBlur");
        public static WindowTransparencyLevel Mica { get; } = new("Mica");

        public bool Equals(WindowTransparencyLevel other) => string.Equals(_name ?? "None", other._name ?? "None", StringComparison.Ordinal);
        public override bool Equals(object? obj) => obj is WindowTransparencyLevel other && Equals(other);
        public override int GetHashCode() => (_name ?? "None").GetHashCode(StringComparison.Ordinal);
        public override string ToString() => _name ?? "None";
        public static bool operator ==(WindowTransparencyLevel left, WindowTransparencyLevel right) => left.Equals(right);
        public static bool operator !=(WindowTransparencyLevel left, WindowTransparencyLevel right) => !left.Equals(right);
    }

    public partial class WindowTransparencyLevelCollection
    {
        public WindowTransparencyLevelCollection(IList<WindowTransparencyLevel> list) : base(list ?? Array.Empty<WindowTransparencyLevel>()) { }
        protected internal WindowTransparencyLevelCollection() : base(Array.Empty<WindowTransparencyLevel>()) { }
    }
}

namespace Avalonia.Controls.Templates
{
    public partial class FuncDataTemplate
    {
        public static readonly FuncDataTemplate Default = new(
            typeof(object),
            static (data, _) => data is Control c ? c : (data != null ? new TextBlock { Text = data.ToString() } : null!),
            supportsRecycling: true);

        public static readonly FuncDataTemplate Access = new(
            typeof(object),
            static (data, _) => data is Control c ? c : (data != null ? new Primitives.AccessText { Text = data.ToString() } : null!),
            supportsRecycling: true);

        private readonly Func<object?, bool> _match;
        private readonly bool _supportsRecycling;

        public FuncDataTemplate(Type type, Func<object?, INameScope, Control?> build, bool supportsRecycling = false)
            : this(o => type != null && type.IsInstanceOfType(o), build, supportsRecycling)
        {
        }

        public FuncDataTemplate(Func<object?, bool> match, Func<object?, INameScope, Control?> build, bool supportsRecycling = false)
            : base((param, scope) => build(param, scope)!)
        {
            _match = match ?? throw new ArgumentNullException(nameof(match));
            _supportsRecycling = supportsRecycling;
        }

        protected internal FuncDataTemplate()
            : base((_, _) => null!)
        {
            _match = static _ => false;
        }

        public Control? Build(object? data, Control? existing)
        {
            if (_supportsRecycling && existing != null)
            {
                existing.DataContext = data;
                return existing;
            }
            return Build(data!);
        }

        public bool Match(object? data) => _match(data);
    }

    public partial class FuncDataTemplate<T>
    {
        public FuncDataTemplate(Func<T, INameScope, Control?> build, bool supportsRecycling = false)
            : base(
                o => o is T,
                (o, ns) => build((T)o!, ns),
                supportsRecycling)
        {
        }

        public FuncDataTemplate(Func<T, bool> match, Func<T, INameScope, Control?> build, bool supportsRecycling = false)
            : base(
                o => o is T t && match(t),
                (o, ns) => build((T)o!, ns),
                supportsRecycling)
        {
        }

        public FuncDataTemplate(Func<T, bool> match, Func<T, Control?> build, bool supportsRecycling = false)
            : base(
                o => o is T t && match(t),
                (o, _) => build((T)o!),
                supportsRecycling)
        {
        }

        protected internal FuncDataTemplate() : base() { }
    }
}
