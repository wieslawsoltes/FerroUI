#nullable enable
using System.Runtime.InteropServices;
using Avalonia.Controls.Documents;
using Avalonia.Controls.Presenters;

namespace Avalonia.Controls
{
    public partial class Control
    {
        /// <summary>A container its items control uses again for another item: it stays in the panel.</summary>
        internal bool IsRecycledContainer;

        /// <summary>An item that is its own container: its items control gives it nothing to show.</summary>
        internal bool IsOwnContainer;

        /// <summary>The theme its items control gave it.</summary>
        internal Styling.ControlTheme? GivenTheme;

        public bool IsLoaded => (FerroImports.InputState(FerroHandle) & 16) != 0;

        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            if (this is ILogicalScrollable && !OwnAssemblies.Contains(GetType())) RequestHooks(handle, FerroHooks.Scroll);
        }

        /// <summary>This control scrolls itself: FerroUI asks it what it would ask one of its own.</summary>
        internal override long ElementScroll(int member, Span<double> values, Visual? target)
        {
            if (this is not ILogicalScrollable scrollable) return 0;
            switch ((FerroScrollMember)member)
            {
                case FerroScrollMember.Extent: (values[0], values[1]) = (scrollable.Extent.Width, scrollable.Extent.Height); return 1;
                case FerroScrollMember.Viewport: (values[0], values[1]) = (scrollable.Viewport.Width, scrollable.Viewport.Height); return 1;
                case FerroScrollMember.Offset: (values[0], values[1]) = (scrollable.Offset.X, scrollable.Offset.Y); return 1;
                case FerroScrollMember.SetOffset: scrollable.Offset = new Vector(values[0], values[1]); return 1;
                case FerroScrollMember.CanScroll: return (scrollable.CanHorizontallyScroll ? 1 : 0) | (scrollable.CanVerticallyScroll ? 2 : 0);
                case FerroScrollMember.SetCanHorizontally: scrollable.CanHorizontallyScroll = values[0] != 0; return 1;
                case FerroScrollMember.SetCanVertically: scrollable.CanVerticallyScroll = values[0] != 0; return 1;
                case FerroScrollMember.IsEnabled: return scrollable.IsLogicalScrollEnabled ? 1 : 0;
                case FerroScrollMember.ScrollSize: (values[0], values[1]) = (scrollable.ScrollSize.Width, scrollable.ScrollSize.Height); return 1;
                case FerroScrollMember.PageScrollSize: (values[0], values[1]) = (scrollable.PageScrollSize.Width, scrollable.PageScrollSize.Height); return 1;
                case FerroScrollMember.BringIntoView: return target is Control shown && scrollable.BringIntoView(shown, new Rect(values[0], values[1], values[2], values[3])) ? 1 : 0;
                case FerroScrollMember.ControlInDirection: return (long)(scrollable.GetControlInDirection((Avalonia.Input.NavigationDirection)(int)values[0], target as Control)?.FerroHandle ?? 0);
                case FerroScrollMember.RaiseInvalidated: scrollable.RaiseScrollInvalidated(EventArgs.Empty); return 1;
                case FerroScrollMember.Listen: scrollable.ScrollInvalidated += (_, _) => FerroElementBridge.ScrollInvalidated(FerroHandle); return 1;
                default: return 0;
            }
        }

        /// <summary><see cref="SizeChanged"/> follows the bounds, which FerroUI tells an object somebody asked for.</summary>
        private void OnBoundsChanged(AvaloniaPropertyChangedEventArgs change)
        {
            var (before, after) = (((Rect)change.OldValue!).Size, ((Rect)change.NewValue!).Size);
            if (before == after) return;
            var args = new SizeChangedEventArgs(SizeChangedEvent, this, before, after);
            OnSizeChanged(args);
            RaiseEvent(args);
        }

        private protected override void OnHandlerAdded(RoutedEvent routedEvent)
        {
            base.OnHandlerAdded(routedEvent);
            if (routedEvent == SizeChangedEvent) OnBoundsRequested();
        }
    }

    public partial class ContentControl : IContentControl
    {
        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers() | (IsOfApplication((Func<ContentPresenter, bool>)RegisterContentPresenter) ? FerroHooks.Presenters : 0);
        internal override bool ElementRegisterPresenter(nint presenter) => RegisterContentPresenter((ContentPresenter)At(presenter)!);
        protected virtual bool RegisterContentPresenter(ContentPresenter presenter) => Templates.NativeContent.Register(this, presenter);
    }

    public partial class Panel
    {
        // FerroUI may ask for the children as soon as the object is made, before the body of a constructor.
        private readonly Controls _children = new();
        private readonly ChildrenLink<Control> _link;

        public Panel() => _link = new(this, FerroBelow.Panel, _children);

        /// <summary>The children, which are in both trees in FerroUI. Of a panel FerroUI may fill, as that of the items and one in a template, they are
        /// read when somebody asks for them.</summary>
        [global::Avalonia.Metadata.Content]
        public Controls Children
        {
            get
            {
                if (IsFilledByFerro || IsOfTemplate) _link.Follow();
                return _children;
            }
        }

        /// <summary>FerroUI puts the children here, not who has the panel.</summary>
        internal bool IsFilledByFerro { get; set; }

        internal override void ElementChildrenChanged(int which, int at, int removed, int added)
        {
            if (which == (int)FerroBelow.Panel) _link.Told(at, removed, added);
            else base.ElementChildrenChanged(which, at, removed, added);
        }
    }

    public abstract partial class DefinitionBase
    {
        internal int Index { get; set; }
        internal void OnEnterParentTree() { }
        internal void OnExitParentTree() { }
    }

    public partial class Grid
    {
        private ChildrenLink<ColumnDefinition>? _columns;
        private ChildrenLink<RowDefinition>? _rows;

        public ColumnDefinitions ColumnDefinitions
        {
            get => ChildrenLink<ColumnDefinition>.Of<ColumnDefinitions>(ref _columns, this, FerroBelow.Columns);
            set => ChildrenLink<ColumnDefinition>.Put(ref _columns, this, FerroBelow.Columns, value);
        }

        public RowDefinitions RowDefinitions
        {
            get => ChildrenLink<RowDefinition>.Of<RowDefinitions>(ref _rows, this, FerroBelow.Rows);
            set => ChildrenLink<RowDefinition>.Put(ref _rows, this, FerroBelow.Rows, value);
        }
    }

    /// <summary>FerroUI scrolls; its offset, extent and viewport are the values of the properties.</summary>
    public partial class ScrollViewer
    {
        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            if (handle != 0 && FerroNative.IsAvailable) FerroImports.ScrollReport(handle);
        }

        internal override void ElementScrollChanged(double x, double y, double width, double height, double viewportWidth, double viewportHeight)
        {
            var args = new ScrollChangedEventArgs(ScrollChangedEvent, new(width, height), new(x, y), new(viewportWidth, viewportHeight));
            OnScrollChanged(args);
            RaiseEvent(args);
        }
    }

    public partial class ItemsControl
    {
        private static readonly object s_defaultRecycleKey = new();
        private static readonly System.Runtime.CompilerServices.ConditionalWeakTable<object, System.Runtime.CompilerServices.StrongBox<long>> s_recycleKeys = new();
        private static long s_nextRecycleKey;

        private ItemCollection? _items;
        private Templates.IDataTemplate? _displayTemplate;
        private ItemsSourceView? _itemsView;
        private ItemsSourceView? _shownView;

        static ItemsControl()
        {
            ItemsPanelProperty.OverrideDefaultValue<ItemsControl>(new Templates.FuncTemplate<Panel>(static () => new StackPanel()));
            var virtualizing = new Templates.FuncTemplate<Panel>(static () => new VirtualizingStackPanel());
            ItemsPanelProperty.OverrideDefaultValue(typeof(ListBox), virtualizing);
            ItemsPanelProperty.OverrideDefaultValue(typeof(ComboBox), virtualizing);
            var wrapping = new Templates.FuncTemplate<Panel>(static () => new WrapPanel());
            ItemsPanelProperty.OverrideDefaultValue(typeof(TabControl), wrapping);
            ItemsPanelProperty.OverrideDefaultValue(typeof(TabStrip), wrapping);
            ItemsPanelProperty.OverrideDefaultValue(typeof(Menu), new Templates.FuncTemplate<Panel>(static () => new StackPanel { Orientation = Orientation.Horizontal }));
            ItemsPanelProperty.OverrideDefaultValue(typeof(Carousel), new Templates.FuncTemplate<Panel>(static () => new VirtualizingCarouselPanel()));
            FerroElementBridge.PanelBuilder = static template =>
            {
                s_built = (template as ITemplate<Panel>)?.Build() ?? (template as ITemplate<Control>)?.Build();
                if (s_built is Panel { Children.Count: 0 } panel) panel.IsFilledByFerro = panel is not VirtualizingPanel || OwnAssemblies.Contains(panel.GetType());
                return s_built?.FerroHandle ?? 0;
            };
        }

        protected static object DefaultRecycleKey => s_defaultRecycleKey;

        /// <summary>What a template built last for FerroUI, which puts it into the tree next: until then nobody else refers to it.</summary>
        private static Control? s_built;

        [global::Avalonia.Metadata.Content]
        public ItemCollection Items
        {
            get
            {
                if (_items != null) return _items;
                _items = new ItemCollection();
                if (ItemsSource is { } source) _items.SetItemsSource(source);
                return _items;
            }
        }

        public int ItemCount => ItemsView.Count;

        public ItemsSourceView ItemsView
        {
            get
            {
                var source = ItemsSource ?? (IEnumerable?)Items;
                if (_itemsView == null || !ReferenceEquals(_itemsView.Source, source))
                    _itemsView = ItemsSourceView.GetOrCreate(source);
                return _itemsView;
            }
        }

        /// <summary>The presenter and the panel where .NET has them. Those of a template of FerroUI are its own.</summary>
        public ItemsPresenter? Presenter
        {
            get => _presenter ?? (Template is null ? this.GetVisualDescendants().OfType<ItemsPresenter>().FirstOrDefault(part => ReferenceEquals(part.TemplatedParent, this)) : null);
            internal set => _presenter = value;
        }

        private ItemsPresenter? _presenter;
        public Panel? ItemsPanelRoot => FerroNative.IsAvailable ? FerroElementBridge.PanelOf(FerroHandle) as Panel : null;

        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers() | FerroHooks.Items;

        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            if (FerroObjects.IsTaking) return;
            FerroElementBridge.SetPartTemplate(handle, 1, ItemsPanelProperty.GetDefaultValue(GetType()));
            ShowItems(handle);
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            var h = FerroHandle;
            if (h == 0 || !FerroNative.IsAvailable) return;
            if (change.Property == ItemsSourceProperty)
            {
                // That the list of before is another one now is no change of the items for FerroUI.
                if (_shownView != null) _shownView.CollectionChanged -= OnItemsViewChanged;
                _items?.SetItemsSource(ItemsSource);
                ShowItems(h);
            }
            else if (change.Property == ItemsPanelProperty) FerroElementBridge.SetPartTemplate(h, 1, ItemsPanel);
            else if (change.Property == ItemTemplateProperty || change.Property == ItemContainerThemeProperty || change.Property == DisplayMemberBindingProperty)
            {
                if (ItemTemplate != null && DisplayMemberBinding != null) throw new InvalidOperationException("Cannot set both DisplayMemberBinding and ItemTemplate.");
                _displayTemplate = null;
                FerroElementBridge.SetItemsTemplated(h, EffectiveItemTemplate != null);
                RefreshContainers();
            }
        }

        /// <summary>Gives FerroUI the items: how many there are and how they change. What an item is stays here.</summary>
        private void ShowItems(ulong handle)
        {
            if (_shownView != null) _shownView.CollectionChanged -= OnItemsViewChanged;
            _shownView = ItemsView;
            _shownView.CollectionChanged += OnItemsViewChanged;
            if (_shownView.Count > 0 && ItemsSource is null) ParentItems(null, _shownView);
            TellChange(null, isAll: true, () => ResetItems(handle));
            (ItemsPanelRoot as VirtualizingPanel)?.RefreshItems(_shownView, new(NotifyCollectionChangedAction.Reset));
            RaisePropertyChanged(ItemCountProperty, -1, _shownView.Count);
        }

        private bool _hasList, _isAhead;
        /// <summary>How many items FerroUI knows of.</summary>
        private int _told;

        /// <summary>Who hears of a change of the items first may select one at once: FerroUI has to know of the items by then.</summary>
        private protected void TellItems()
        {
            if (_shownView is not { } items || items.Count == _told || FerroHandle is not (not 0 and var handle) || !FerroNative.IsAvailable) return;
            _hasList = _isAhead = true;
            _told = items.Count;
            TellChange(null, isAll: true, () => FerroElementBridge.ItemsChanged(handle, FerroItemsChange.Of(new(NotifyCollectionChangedAction.Reset), _told)));
        }

        /// <summary>Whether FerroUI has items to select from: else it keeps what it is told to select until there are.</summary>
        private protected bool HasItems => ItemsSource != null || ItemsView.Count > 0;

        private protected virtual void ResetItems(ulong handle)
        {
            if (HasItems || _hasList) FerroElementBridge.ItemsReset(handle, HasItems ? ItemsView.Count : -1);
            (_hasList, _told, _isAhead) = (HasItems, ItemsView.Count, false);
        }

        /// <summary>Tells FerroUI a change of the items; those that leave with it have names for it meanwhile.</summary>
        private protected virtual void TellChange(IList? leaving, bool isAll, Action tell) => LeavingItems.Tell(leaving, tell);

        /// <summary>An item that is a control is a logical child whether it is shown or not.</summary>
        private void ParentItems(IEnumerable? removed, IEnumerable? added)
        {
            var gone = removed?.OfType<Control>().Where(item => item.Parent == this).ToArray();
            var came = added?.OfType<Control>().Where(static item => item.Parent is null).ToArray();
            if (gone?.Length > 0 || came?.Length > 0) ChangeBelow(FerroBelow.Logical, gone?.Length > 0 ? -1 : int.MaxValue, gone, came);
        }

        private void OnItemsViewChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            var h = FerroHandle;
            if (h == 0 || !FerroNative.IsAvailable) return;
            if (e.Action != NotifyCollectionChangedAction.Move && ItemsSource is null) ParentItems(e.OldItems, e.Action == NotifyCollectionChangedAction.Reset ? ItemsView : e.NewItems);
            var change = FerroItemsChange.Of(e, ItemsView.Count);
            bool isKnown = _isAhead && _told == ItemsView.Count;
            (_hasList, _isAhead, _told) = (true, false, ItemsView.Count);
            if (!isKnown) TellChange(e.OldItems, e.Action == NotifyCollectionChangedAction.Reset, () => FerroElementBridge.ItemsChanged(h, change));
            (ItemsPanelRoot as VirtualizingPanel)?.RefreshItems(ItemsView, e);
            RaisePropertyChanged(ItemCountProperty, -1, ItemsView.Count);
        }

        private protected Templates.IDataTemplate? EffectiveItemTemplate => ItemTemplate ?? (DisplayMemberBinding is { } display
            ? _displayTemplate ??= new Templates.FuncDataTemplate<object?>((_, _) => new TextBlock { [!TextBlock.TextProperty] = display }) : null);

        internal override int ElementItemText(int index, Span<byte> text) => FerroElementBridge.Write(TextOf(index), text);

        private string? TextOf(int index)
        {
            var item = ItemAt(index);
            using var evaluator = Utils.BindingEvaluator<string?>.TryCreate(Primitives.TextSearch.GetTextBinding(this) ?? DisplayMemberBinding);
            return Primitives.TextSearch.GetEffectiveText(item is HeaderedItemsControl { Header: { } header } headered && Primitives.TextSearch.GetText(headered) is null ? header : item, evaluator);
        }

        internal override ulong ElementBuildItem(int index) => BuildItem(EffectiveItemTemplate, index);

        private protected ulong BuildItem(Templates.IDataTemplate? template, int index)
        {
            if (template?.Build(ItemAt(index)) is not { } built) return 0;
            built.DataContext = ItemAt(index);
            Keep(built);
            return built.FerroHandle;
        }

        internal override ulong ElementItemControl(int index) => (ItemAt(index) as Control)?.FerroHandle ?? 0;

        private object? ItemAt(int index) => (uint)index < (uint)ItemsView.Count ? ItemsView[index] : null;

        protected internal virtual bool NeedsContainerOverride(object? item, int index, out object? recycleKey)
        {
            recycleKey = s_defaultRecycleKey;
            bool isContainer = this switch
            {
                ComboBox => item is ComboBoxItem,
                ListBox => item is ListBoxItem,
                TabControl => item is TabItem,
                Avalonia.Controls.Primitives.TabStrip => item is Avalonia.Controls.Primitives.TabStripItem or TabItem,
                TreeView or TreeViewItem => item is TreeViewItem,
                MenuBase or MenuItem or MenuFlyoutPresenter => item is MenuItem or Separator,
                _ => item is Control,
            };
            if (isContainer) recycleKey = null;
            return !isContainer;
        }

        protected bool NeedsContainer<T>(object? item, out object? recycleKey) where T : Control
        {
            recycleKey = item is T ? null : s_defaultRecycleKey;
            return item is not T;
        }

        protected internal virtual Control CreateContainerForItemOverride(object? item, int index, object? recycleKey) => this switch
        {
            ComboBox => new ComboBoxItem(),
            ListBox => new ListBoxItem(),
            TabControl => new TabItem(),
            Avalonia.Controls.Primitives.TabStrip => new Avalonia.Controls.Primitives.TabStripItem(),
            TreeView or TreeViewItem => new TreeViewItem(),
            MenuBase or MenuItem or MenuFlyoutPresenter => new MenuItem(),
            _ => new ContentPresenter(),
        };

        /// <summary>The properties of a container that show its item, and those that have the template for it.</summary>
        private static (AvaloniaProperty[] Item, AvaloniaProperty[] Template) ShowingOf(Control container) => container switch
        {
            HeaderedContentControl => ([ContentControl.ContentProperty, HeaderedContentControl.HeaderProperty], [HeaderedContentControl.HeaderTemplateProperty]),
            ContentControl => ([ContentControl.ContentProperty], [ContentControl.ContentTemplateProperty]),
            ContentPresenter => ([ContentPresenter.ContentProperty], [ContentPresenter.ContentTemplateProperty]),
            HeaderedItemsControl => ([HeaderedItemsControl.HeaderProperty], [HeaderedItemsControl.HeaderTemplateProperty, ItemTemplateProperty]),
            HeaderedSelectingItemsControl => ([HeaderedSelectingItemsControl.HeaderProperty], [HeaderedSelectingItemsControl.HeaderTemplateProperty, ItemTemplateProperty]),
            ItemsControl => ([], [ItemTemplateProperty]),
            _ => ([], []),
        };

        protected internal virtual void PrepareContainerForItemOverride(Control container, object? item, int index)
        {
            if (ReferenceEquals(container, item)) return;
            var (shows, templates) = ShowingOf(container);
            // The template before what it shows. The content of a control with a header is in it, but an element is in one place only.
            if (EffectiveItemTemplate is { } template) foreach (var property in templates) SetIfUnset(container, property, template);
            foreach (var property in shows) if (property != HeaderedContentControl.HeaderProperty || item is not Visual) SetIfUnset(container, property, item);
            if (container is ItemsControl && ItemContainerTheme is { } theme) SetIfUnset(container, ItemContainerThemeProperty, theme);
            (container as HeaderedItemsControl)?.PrepareItemContainer(this);
            (container as HeaderedSelectingItemsControl)?.PrepareItemContainer(this);
        }

        private static void SetIfUnset(Control container, AvaloniaProperty property, object? value)
        {
            if (!container.IsSet(property)) container.SetCurrentValue(property, value);
        }

        protected internal virtual void ClearContainerForItemOverride(Control container)
        {
            var (shows, templates) = ShowingOf(container);
            foreach (var property in shows) container.ClearValue(property);
            foreach (var property in templates) container.ClearValue(property);
            if (container is ItemsControl) container.ClearValue(ItemContainerThemeProperty);
        }
        internal void PrepareItemContainer(Control container, object? item, int index) => PrepareContainerForItemOverride(container, item, index);
        internal void ItemContainerPrepared(Control container, object? item, int index) => ContainerForItemPreparedOverride(container, item, index);
        internal void ItemContainerIndexChanged(Control container, int oldIndex, int newIndex) => ContainerIndexChangedOverride(container, oldIndex, newIndex);

        private static long RecycleKeyOf(object? key)
            => key is null ? 0 : s_recycleKeys.GetValue(key, static _ => new(System.Threading.Interlocked.Increment(ref s_nextRecycleKey))).Value;

        internal override bool ElementNeedsContainer(int index, out long recycleKey)
        {
            bool needs = NeedsContainerOverride(ItemAt(index), index, out var key);
            recycleKey = RecycleKeyOf(key);
            return needs;
        }

        internal override ulong ElementCreateContainer(int index, long recycleKey)
        {
            var item = ItemAt(index);
            var container = NeedsContainerOverride(item, index, out var key) ? CreateContainerForItemOverride(item, index, key) : (Control)item!;
            (container.IsRecycledContainer, container.IsOwnContainer) = (recycleKey != 0, ReferenceEquals(container, item));
            // It lives as long as FerroUI may use it again.
            if (!container.IsOwnContainer) Keep(container);
            return container.FerroHandle;
        }

        internal override void ElementPrepareContainer(Visual? element, int index)
        {
            if (element is not Control container) return;
            var item = ItemAt(index);
            if (container.IsRecycledContainer) container.AdoptVisibility(true);
            PreparingContainer?.Invoke(this, new ContainerPreparedEventArgs(container, index));
            if (!container.IsSet(ThemeProperty) || container.GivenTheme != null && container.GivenTheme == container.Theme)
            {
                container.GivenTheme = ItemContainerTheme is { } theme && theme.TargetType?.IsAssignableFrom(container.StyleKey) == true ? theme : null;
                if (container.GivenTheme != null) container.SetCurrentValue(ThemeProperty, container.GivenTheme);
                else container.ClearValue(ThemeProperty);
            }
            if (item is not Control) container.DataContext = item;
            PrepareContainerForItemOverride(container, item, index);
        }

        internal override void ElementContainerPrepared(Visual? element, int index)
        {
            if (element is not Control container) return;
            (ItemsPanelRoot as VirtualizingPanel)?.Attach(this);
            ContainerForItemPreparedOverride(container, ItemAt(index), index);
            ContainerPrepared?.Invoke(this, new ContainerPreparedEventArgs(container, index));
        }

        internal override void ElementContainerIndexChanged(Visual? element, int oldIndex, int newIndex)
        {
            if (element is not Control container) return;
            ContainerIndexChangedOverride(container, oldIndex, newIndex);
            ContainerIndexChanged?.Invoke(this, new ContainerIndexChangedEventArgs(container, oldIndex, newIndex));
        }

        internal override void ElementClearContainer(Visual? element)
        {
            if (element is not Control container) return;
            if (!container.IsOwnContainer) ClearContainerForItemOverride(container);
            ContainerClearing?.Invoke(this, new ContainerClearingEventArgs(container));
            if (container.IsRecycledContainer && ItemsPanelRoot is VirtualizingPanel) container.AdoptVisibility(false);
            else LetGo(container);
            FerroElements.Weigh();
        }
        public Control? ContainerFromItem(object item) => ContainerFromIndex(ItemsView.IndexOf(item));

        public object? ItemFromContainer(Control container) => ItemAt(IndexFromContainer(container));
    }

    public partial class TopLevel : Avalonia.Layout.ILayoutRoot
    {
        private readonly Avalonia.Platform.ITopLevelImpl? _platformImpl;
        private Avalonia.Layout.ILayoutManager? _layoutManager;
        internal readonly List<Avalonia.Controls.Primitives.Popup> _openedPopups = new();
        private Avalonia.Input.FocusManager? _focusManager;

        /// <summary>One in FerroUI is a root by its class.</summary>
        private protected override bool IsRootItself => false;

        /// <summary>The styles of the application are around those of every window.</summary>
        internal override Styling.IStyleHost? GetStylingParentCore() => base.GetStylingParentCore() ?? Application.Current;

        public TopLevel(Avalonia.Platform.ITopLevelImpl? impl)
        {
            _platformImpl = impl;
        }

        public Avalonia.Platform.ITopLevelImpl? PlatformImpl => _platformImpl;
        public Avalonia.Controls.Platform.IInputPane? InputPane => _platformImpl?.TryGetFeature(typeof(Avalonia.Controls.Platform.IInputPane)) as Avalonia.Controls.Platform.IInputPane;

        double Avalonia.Layout.ILayoutRoot.LayoutScaling => RenderScaling;
        Avalonia.Layout.ILayoutManager Avalonia.Layout.ILayoutRoot.LayoutManager => LayoutManager;
        Avalonia.Layout.Layoutable? Avalonia.Layout.ILayoutRoot.RootVisual => this;

        public Avalonia.Input.IFocusManager FocusManager => _focusManager ??= new Avalonia.Input.FocusManager(this);

        internal Avalonia.Layout.ILayoutManager LayoutManager =>
            _layoutManager ??= new Avalonia.Layout.FerroLayoutManager(this, () =>
            {
                if (this is Window win && win.SizeToContent != SizeToContent.Manual)
                {
                    return win.SizeToContent switch
                    {
                        SizeToContent.WidthAndHeight => Size.Infinity,
                        SizeToContent.Width => new Size(double.PositiveInfinity, ClientSize.Height),
                        SizeToContent.Height => new Size(ClientSize.Width, double.PositiveInfinity),
                        _ => ClientSize,
                    };
                }
                return ClientSize;
            });

        public virtual IReadOnlyList<Avalonia.Controls.Primitives.Popup> OpenedPopups => _openedPopups;

        public Screens Screens => _screens ??= _platformImpl?.TryGetFeature(typeof(Avalonia.Platform.IScreenImpl)) is Avalonia.Platform.IScreenImpl impl ? new Screens(impl) : new Screens(this);

        public double RenderScaling => _platformImpl is { RenderScaling: > 0 and var scaling } ? scaling : FerroHandle is not 0 and var handle && FerroNative.IsAvailable ? FerroNative.GetRenderScaling(handle) : 1;

        internal void SetRenderScalingInternal(double scaling)
        {
            if (!(scaling > 0 && double.IsFinite(scaling)) || FerroHandle is not (not 0 and var handle) || !FerroNative.IsAvailable) return;
            FerroElementBridge.SetWindowScaling(handle, scaling);
            ScalingChanged?.Invoke(this, EventArgs.Empty);
        }

        public void RequestAnimationFrame(Action<TimeSpan> action)
        {
            FerroSharedRing.FlushIfPending();
            FerroNative.RequestAnimationFrame(FerroHandle, action);
        }

        public static TopLevel? GetTopLevel(Visual? visual) => visual as TopLevel ?? visual?.VisualRoot as TopLevel ?? visual?.FindAncestorOfType<TopLevel>();

        internal override void ElementMade(int what)
        {
            base.ElementMade(what);
            if (what == 6) _screens?.RaiseChanged();
        }

        protected internal void RaiseOpened() => OnOpened(EventArgs.Empty);
        protected internal void RaiseClosed() => OnClosed(EventArgs.Empty);
    }

    public partial class WindowBase
    {
        public WindowBase(Avalonia.Platform.IWindowBaseImpl? impl) : base(impl) { }
        protected internal WindowBase() : base(null) { }
        private protected void RaisePositionChanged(PixelPoint place) => PositionChanged?.Invoke(this, new PixelPointEventArgs(place));
    }

    public partial class Window
    {
        public Window() : this(AvaloniaLocator.Current.GetService<Avalonia.Platform.IWindowingPlatform>()?.CreateWindow()) { }
        public Window(Avalonia.Platform.IWindowImpl? impl) : base(impl) { }

        public bool IsShown { get; private set; }

        public unsafe PixelPoint Position
        {
            get
            {
                int x = 0, y = 0;
                FerroImports.WindowPlace(FerroHandle, &x, &y);
                return new PixelPoint(x, y);
            }
            set
            {
                var before = Position;
                FerroImports.WindowMove(FerroHandle, value.X, value.Y);
                if (Position != before) RaisePositionChanged(Position);
            }
        }

        /// <summary>The windows that are open: one lives until it closes, whoever refers to it.</summary>
        private static readonly HashSet<Window> s_open = new();

        /// <summary>FerroUI shows the window, lays it out and says its size.</summary>
        internal void PrepareForDisplay(bool showWindowNow, Window? owner = null, bool isModal = false)
        {
            IsShown = true;
            s_open.Add(this);
            FerroSharedRing.FlushIfPending();
            if (owner != null) FerroNative.Check(FerroImports.WindowShowOver(FerroHandle, owner.FerroHandle, isModal));
            else if (showWindowNow) FerroElementBridge.ShowWindow(FerroHandle);
            FerroStart.Shown(FerroHandle);
            // What shows the focus comes from the style of this layer.
            if (Application.Current is { Styles.Count: > 0 }) Primitives.AdornerLayer.GetAdornerLayer(this);
            RaiseEvent(new RoutedEventArgs(WindowOpenedEvent));
            RaiseOpened();
        }

        public override void Show() => PrepareForDisplay(showWindowNow: true);

        public void Show(Window owner)
        {
            ArgumentNullException.ThrowIfNull(owner);
            Owner = owner;
            PrepareForDisplay(showWindowNow: true, owner);
        }

        /// <summary>Shows the window over its owner, which takes no input until the window closes.</summary>
        public Task<TResult> ShowDialog<TResult>(Window owner)
        {
            ArgumentNullException.ThrowIfNull(owner);
            if (IsShown) throw new InvalidOperationException("The window is already being shown.");
            var result = new TaskCompletionSource<TResult>();
            void End(object? sender, EventArgs e)
            {
                Closed -= End;
                Owner = null;
                result.TrySetResult(_dialogResult is TResult value ? value : default!);
            }
            Closed += End;
            _dialogResult = null;
            Owner = owner;
            PrepareForDisplay(showWindowNow: true, owner, isModal: true);
            return result.Task;
        }

        public void BeginMoveDrag(Avalonia.Input.PointerPressedEventArgs e) => FerroImports.WindowDrag(FerroHandle, -1);
        public void BeginResizeDrag(WindowEdge edge, Avalonia.Input.PointerPressedEventArgs e) => FerroImports.WindowDrag(FerroHandle, (int)edge);

        /// <summary>Closes the window of FerroUI, which asks <see cref="Closing"/> first and then tells it is closed.</summary>
        public void Close()
        {
            FerroSharedRing.FlushIfPending();
            FerroElementBridge.CloseWindow(FerroHandle);
        }

        public void Close(object? dialogResult)
        {
            _dialogResult = dialogResult;
            Close();
        }

        internal override bool ElementClosing(int reason, bool isProgrammatic)
        {
            var args = new WindowClosingEventArgs(_closeReason ?? (WindowCloseReason)reason, isProgrammatic);
            OnClosing(args);
            return args.Cancel && !_closesAnyway;
        }

        private WindowCloseReason? _closeReason;
        private bool _closesAnyway;

        /// <summary>Closes the window for the application, with <paramref name="anyway"/> also where a handler wants it to stay.</summary>
        internal void Close(WindowCloseReason reason, bool anyway)
        {
            (_closeReason, _closesAnyway) = (reason, anyway);
            try { Close(); }
            finally { (_closeReason, _closesAnyway) = (null, false); }
        }

        static Window()
        {
            WindowOpenedEvent.KeepManaged();
            WindowClosedEvent.KeepManaged();
        }

        internal override void ElementClosed()
        {
            IsShown = false;
            s_open.Remove(this);
            RaiseEvent(new RoutedEventArgs(WindowClosedEvent));
            RaiseClosed();
        }

        public override void Hide()
        {
            IsShown = false;
            FerroElementBridge.HideWindow(FerroHandle);
            SetCurrentValue(IsVisibleProperty, false);
        }
    }

    public partial class TextBlock
    {
        private ChildrenLink<Inline>? _link;

        [global::Avalonia.Metadata.Content]
        public InlineCollection? Inlines
        {
            get
            {
                _inlines = ChildrenLink<Inline>.Of<InlineCollection>(ref _link, this, FerroBelow.Inlines);
                _inlines.InlineHost = this;
                return _inlines;
            }
            set
            {
                if (_inlines != null) _inlines.InlineHost = null;
                if (value != null) value.InlineHost = this;
                ChildrenLink<Inline>.Put(ref _link, this, FerroBelow.Inlines, value);
                SetAndRaise(InlinesProperty, ref _inlines, value);
            }
        }

        internal override void ElementChildrenChanged(int which, int at, int removed, int added)
        {
            if (which == (int)FerroBelow.Inlines) _link?.Told(at, removed, added);
            else base.ElementChildrenChanged(which, at, removed, added);
        }
    }

}

namespace Avalonia.Controls.Documents
{
    public partial class InlineCollection
    {
        public InlineCollection() => ResetBehavior = ResetBehavior.Remove;

        /// <summary>The block whose text goes on in the inlines.</summary>
        internal TextBlock? InlineHost { get; set; }

        public override void Add(Inline inline)
        {
            if (InlineHost is { Text: { Length: > 0 } text } block)
            {
                // FerroUI has no inlines with a text.
                block.SetCurrentValue(TextBlock.TextProperty, null!);
                base.Add(new Run(text));
            }
            base.Add(inline);
        }
    }

    public partial class Span
    {
        private ChildrenLink<Inline>? _link;

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == InlinesProperty) ChildrenLink<Inline>.Put(ref _link, this, FerroBelow.Inlines, change.NewValue as InlineCollection);
        }
    }
}

namespace Avalonia.Controls.Primitives
{
    /// <summary>
    /// The template is applied by FerroUI (<c>Layoutable::apply_template</c>): one of .NET is built here when it asks
    /// for it, one of a theme of FerroUI is its own.
    /// </summary>
    public partial class TemplatedControl
    {
        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers() | (IsOfApplication((Action<TemplateAppliedEventArgs>)OnApplyTemplate) ? FerroHooks.Template : 0);

        private Control? _templateChild;
        private INameScope? _templateScope;

        /// <summary>The names in a template of FerroUI: its parts get objects when one is looked for.</summary>
        private sealed class PartScope(TemplatedControl owner) : INameScope
        {
            public bool IsCompleted => true;
            public void Complete() { }
            public void Register(string name, object element) => throw new InvalidOperationException("The template is complete.");
            public Avalonia.Utilities.SynchronousCompletionAsyncResult<object?> FindAsync(string name) => new(Find(name));
            public object? Find(string name) => FerroObjects.Take<AvaloniaObject>(FerroImports.Part(owner.FerroHandle, System.Text.Encoding.UTF8.GetBytes(name)));
        }

        public sealed override void ApplyTemplate() => FerroElementBridge.ApplyTemplate(FerroHandle);

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == TemplateProperty) OnTemplateChanged(change);
        }

        internal override unsafe ulong ElementBuildTemplate(object? template, long scope)
        {
            var result = (template as Templates.IControlTemplate)?.Build(this);
            (_templateChild, _templateScope) = (result?.Result, result?.NameScope);
            if (_templateChild is not { } child) return 0;
            var names = new System.Buffers.ArrayBufferWriter<byte>();
            var (lengths, places) = (new List<int>(), new List<nint>());
            foreach (var (name, element) in NameScope.NamesOf(_templateScope!))
            {
                if (element is not AvaloniaObject { NativeAddress: not 0 and var place }) continue;
                lengths.Add((int)System.Text.Encoding.UTF8.GetBytes(name, names));
                places.Add(place);
                // A control of FerroUI writes to its parts.
                if (element is TextBlock part && name.StartsWith("PART_", StringComparison.Ordinal)) TextBlock.TextProperty.ReportOf(part);
            }
            fixed (byte* first = names.WrittenSpan)
            fixed (int* counts = CollectionsMarshal.AsSpan(lengths))
            fixed (nint* elements = CollectionsMarshal.AsSpan(places)) FerroNative.Check(FerroImports.ScopeFill(scope, first, counts, (void**)elements, places.Count));
            return child.FerroHandle;
        }

        /// <summary>The template is applied.</summary>
        internal override void ElementTemplateApplied()
        {
            var args = new TemplateAppliedEventArgs(_templateScope ?? (Template is null ? new PartScope(this) : new NameScope()));
            // Controls of this package need no objects for the parts of FerroUI.
            OnOwnTemplateApplied(Template is null ? new TemplateAppliedEventArgs(new NameScope()) : args);
            OnApplyTemplate(args);
            RaiseEvent(args);
        }

        /// <summary>As <c>OnOwnPropertyChanged</c>, for <see cref="OnApplyTemplate"/>.</summary>
        private protected virtual void OnOwnTemplateApplied(TemplateAppliedEventArgs e) { }
    }
}

namespace Avalonia.Controls.Presenters
{
    /// <summary>FerroUI makes the child from the content, or has a template of .NET build it (<see cref="Templates.NativeContent"/>).</summary>
    public partial class ContentPresenter
    {
        public sealed override void ApplyTemplate() => FerroElementBridge.ApplyTemplate(FerroHandle);

        internal override void ElementTree(int what, nint one, nint other, nint source)
        {
            if (what == 8) RaisePropertyChanged(ChildProperty, At(one) as Control, At(other) as Control);
            else base.ElementTree(what, one, other, source);
        }
    }
}
