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
using System.Linq;
using FerroAbi = FerroUI.Abi.Avalonia_Controls.FerroAbi;

namespace Avalonia.Controls
{
    public partial class Control
    {
        private Avalonia.Controls.Templates.DataTemplates? _dataTemplates;

        public Avalonia.Controls.Templates.DataTemplates DataTemplates
            => _dataTemplates ??= new Avalonia.Controls.Templates.DataTemplates();

        bool Avalonia.Controls.Templates.IDataTemplateHost.IsDataTemplatesInitialized => _dataTemplates != null;
    }

    public partial class ReversibleStackPanel
    {
        public ReversibleStackPanel() { }

        public bool ReverseOrder
        {
            get => GetValue(ReverseOrderProperty);
            set => SetValue(ReverseOrderProperty, value);
        }
    }

    public partial class NativeMenuItem
    {
        private bool _canExecute = true;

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

        [global::Avalonia.Metadata.Content]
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

    }

    /// <summary>FerroUI makes room for the input pane.</summary>
    public partial class InputPaneAwareDecorator
    {
        private InputPaneAwareBehavior _behavior;

        public InputPaneAwareDecorator() { }

        public InputPaneAwareBehavior Behavior
        {
            get => _behavior;
            set => SetAndRaise(BehaviorProperty, ref _behavior, value);
        }
    }
}

namespace Avalonia.Controls.Platform
{
    public abstract partial class InputPaneBase
    {
        public event EventHandler<InputPaneStateEventArgs>? StateChanged;
        protected void OnStateChanged(InputPaneStateEventArgs eventArgs) => StateChanged?.Invoke(this, eventArgs);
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
    /// <summary>The items of a container that shows a part of a tree: its data template says which they are.</summary>
    internal struct TreeItems
    {
        private IDisposable? _binding;
        private ItemsControl? _waiting;

        public void Prepare(Control container, ItemsControl parent, object? item, Avalonia.Controls.Templates.IDataTemplate? headerTemplate, AvaloniaProperty itemsSource)
        {
            _binding?.Dispose();
            _binding = null;
            _waiting = null;
            if (item == null) return;
            var template = headerTemplate ?? parent.ItemTemplate;
            if (template == null)
            {
                if (((ILogical)container).IsAttachedToLogicalTree) template = Avalonia.Controls.Presenters.ContentPresenter.FindDataTemplate(container, item);
                else _waiting = parent;
            }
            if (template is Avalonia.Controls.Templates.ITreeDataTemplate tree && tree.Match(item)) _binding = tree.BindChildren(container, itemsSource, item);
        }

        public void Attached(Control container, object? item, Avalonia.Controls.Templates.IDataTemplate? headerTemplate, AvaloniaProperty itemsSource)
        {
            if (_waiting is { } parent) Prepare(container, parent, item, headerTemplate, itemsSource);
        }
    }

    public partial class HeaderedSelectingItemsControl
    {
        private Avalonia.Controls.ContentSlot? _headerSlot;
        private TreeItems _treeItems;

        private void BuildHeader()
            => Avalonia.Controls.ContentSlot.Update(ref _headerSlot, this, HeaderProperty, FerroUI.Avalonia.Interop.FerroIds.Properties.Header, Header, HeaderTemplate, Template == null);

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == HeaderProperty)
            {
                if (change.OldValue is Control before) ReleaseLogicalChild(before);
                if (change.NewValue is Control { Parent: null } after) AdoptLogicalChild(after);
            }
            if (change.Property == HeaderProperty || change.Property == HeaderTemplateProperty || change.Property == TemplateProperty) BuildHeader();
        }

        private protected override void OnOwnAttachedToLogicalTree()
        {
            base.OnOwnAttachedToLogicalTree();
            BuildHeader();
            _treeItems.Attached(this, Header, HeaderTemplate, ItemsSourceProperty);
        }

        internal void PrepareItemContainer(ItemsControl parent) => _treeItems.Prepare(this, parent, Header, HeaderTemplate, ItemsSourceProperty);
    }

    public partial class HeaderedContentControl
    {
        private Avalonia.Controls.ContentSlot? _headerSlot;

        private void BuildHeader()
            => Avalonia.Controls.ContentSlot.Update(ref _headerSlot, this, HeaderProperty, FerroUI.Avalonia.Interop.FerroIds.Properties.Header, Header, HeaderTemplate, Template == null);

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == HeaderProperty)
            {
                if (change.OldValue is Control before) ReleaseLogicalChild(before);
                if (change.NewValue is Control { Parent: null } after) AdoptLogicalChild(after);
            }
            if (change.Property == HeaderProperty || change.Property == HeaderTemplateProperty || change.Property == TemplateProperty) BuildHeader();
        }

        private protected override void OnOwnAttachedToLogicalTree()
        {
            base.OnOwnAttachedToLogicalTree();
            BuildHeader();
        }
    }

    public partial class HeaderedItemsControl
    {
        private Avalonia.Controls.Presenters.ContentPresenter? _headerPresenter;

        public Avalonia.Controls.Presenters.ContentPresenter? HeaderPresenter => _headerPresenter;

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == HeaderProperty)
            {
                if (change.OldValue is ILogical oldLogical)
                    LogicalChildren.Remove(oldLogical);
                if (change.NewValue is ILogical newLogical && !LogicalChildren.Contains(newLogical))
                    LogicalChildren.Add(newLogical);
            }
            if (change.Property == HeaderProperty || change.Property == HeaderTemplateProperty || change.Property == TemplateProperty) BuildHeader();
        }

        private Avalonia.Controls.ContentSlot? _headerSlot;
        private TreeItems _treeItems;

        private void BuildHeader()
            => Avalonia.Controls.ContentSlot.Update(ref _headerSlot, this, HeaderProperty, FerroUI.Avalonia.Interop.FerroIds.Properties.Header, Header, HeaderTemplate, Template == null);

        private protected override void OnOwnAttachedToLogicalTree()
        {
            base.OnOwnAttachedToLogicalTree();
            BuildHeader();
            _treeItems.Attached(this, Header, HeaderTemplate, ItemsSourceProperty);
        }

        internal void PrepareItemContainer(ItemsControl parent) => _treeItems.Prepare(this, parent, Header, HeaderTemplate, ItemsSourceProperty);

        private protected override void OnOwnTemplateApplied(TemplateAppliedEventArgs e)
        {
            base.OnOwnTemplateApplied(e);
            if (e.NameScope.Find<Avalonia.Controls.Presenters.ContentPresenter>("PART_HeaderPresenter") is { } hp)
                RegisterContentPresenter(hp);
        }

        protected virtual bool RegisterContentPresenter(Avalonia.Controls.Presenters.ContentPresenter presenter)
        {
            if (presenter == null) return false;
            if (presenter.Name == "PART_HeaderPresenter" || ReferenceEquals(presenter, _headerPresenter) || _headerPresenter == null)
            {
                _headerPresenter = presenter;
                return true;
            }
            return false;
        }
    }
}

namespace Avalonia.Controls.Primitives.PopupPositioning
{
    /// <summary>Places a popup of .NET where FerroUI places its own.</summary>
    public unsafe partial class ManagedPopupPositioner
    {
        private readonly IManagedPopupPositionerPopup? _popup;
        public ManagedPopupPositioner(IManagedPopupPositionerPopup popup) => _popup = popup;

        public void Update(PopupPositionerParameters parameters)
        {
            if (_popup is null) return;
            var screens = _popup.Screens?.Select(static screen => screen._held).ToArray() ?? [];
            Rect place;
            fixed (ManagedPopupPositionerScreenInfo.Held* first = screens)
                FerroAbi.Check(FerroAbi.ferro_managed_popup_positioner_place_by_value(parameters.Size, parameters.Deflate, parameters.AnchorRectangle, (int)parameters.Anchor, (int)parameters.Gravity,
                    (int)parameters.ConstraintAdjustment, parameters.Offset, _popup.ParentClientAreaScreenGeometry, _popup.Scaling, first, screens.Length, &place));
            _popup.MoveAndResize(place.Position, place.Size);
        }
    }
}
