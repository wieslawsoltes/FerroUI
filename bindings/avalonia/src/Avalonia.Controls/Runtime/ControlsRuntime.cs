#nullable enable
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

    /// <summary>
    /// A content or a header that is data, in a control with a template of FerroUI: a data template of .NET makes
    /// the control that shows it, and FerroUI is given that. (A presenter in a template of .NET builds it itself.)
    /// </summary>
    internal sealed class ContentSlot
    {
        private Control? _built;
        internal Control? Built => _built;
        private object? _content;
        private Templates.IDataTemplate? _template;

        public static void Update(ref ContentSlot? slot, Control owner, AvaloniaProperty property, long id, object? content, Templates.IDataTemplate? template, bool hasTemplateOfFerro)
        {
            bool data = hasTemplateOfFerro && content != null && (template != null || content is not (string or Control));
            if (!data && slot == null) return;
            (slot ??= new ContentSlot()).Update(owner, property, id, content, template, data);
        }

        private void Update(Control owner, AvaloniaProperty property, long id, object? content, Templates.IDataTemplate? template, bool data)
        {
            var h = owner.FerroHandle;
            if (h == 0 || !FerroNative.IsAvailable) return;
            if (_built != null && data && ReferenceEquals(content, _content) && ReferenceEquals(template, _template)) return;
            if (data && template == null && !((ILogical)owner).IsAttachedToLogicalTree)
            {
                // The data templates are those of the ancestors.
                owner.WaitForTree();
                return;
            }
            (_content, _template) = (content, template);
            var before = _built;
            _built = data ? ContentPresenter.Build(owner, content, template) : null;
            if (_built != null) FerroNative.SetHandle(h, id, _built.FerroHandle);
            else if (before != null) property.SyncTo(owner, content);
        }
    }

    public partial class ContentControl : IContentControl
    {
        private ContentPresenter? _presenter;

        public ContentPresenter? Presenter => _presenter ?? OwnPresenter();

        /// <summary>The presenter in a template of FerroUI, as a window has one.</summary>
        private ContentPresenter? OwnPresenter()
        {
            if (Template is not null || FerroHandle is not (not 0 and var handle) || !FerroNative.IsAvailable) return null;
            _presenter = FerroObjects.Take<ContentPresenter>(FerroImports.Part(handle, "PART_ContentPresenter"u8));
            _presenter?.Presents(this);
            return _presenter;
        }

        private protected override void OnTaken()
        {
            base.OnTaken();
            WatchContent();
        }

        /// <summary>FerroUI gives the control a text, and goes on to.</summary>
        internal void WatchContent()
        {
            FerroImports.WatchContent(FerroHandle);
            ElementMade(2);
        }

        internal override void ElementMade(int what)
        {
            base.ElementMade(what);
            if (what == 2) using (Adopting(ContentProperty)) SetCurrentValue(ContentProperty, FerroNative.GetString(FerroHandle, ContentProperty.FerroPropertyId));
        }

        protected virtual bool RegisterContentPresenter(ContentPresenter presenter)
        {
            if (presenter != null && presenter.Name == "PART_ContentPresenter")
            {
                _presenter = presenter;
                return true;
            }
            return false;
        }

        internal override bool RegisterPresenter(ContentPresenter presenter) => RegisterContentPresenter(presenter);

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == ContentProperty || change.Property == ContentTemplateProperty || change.Property == TemplateProperty) BuildContent();
        }

        private ContentSlot? _contentSlot;

        /// <summary>The element the content is shown by in a template of FerroUI.</summary>
        internal Control? Shown => _contentSlot?.Built ?? Content as Control;

        private void BuildContent()
        {
            ContentSlot.Update(ref _contentSlot, this, ContentProperty, FerroIds.Properties.Content, Content, ContentTemplate, Template == null);
            if (Template == null) _presenter?.Presents(this);
        }

        private protected override void BuildWaiting()
        {
            base.BuildWaiting();
            BuildContent();
        }
    }

    public partial class Panel
    {
        // FerroUI may ask for the children as soon as the object is made, before the body of a constructor.
        private readonly Controls _children = new();
        private readonly ChildrenLink<Control> _link;
        private bool _isFollowing;

        public Panel() => _link = new(this, FerroBelow.Panel, _children);

        /// <summary>The children, which are in both trees in FerroUI. Of a panel FerroUI fills, as that of the items, they are read when somebody asks for them.</summary>
        [global::Avalonia.Metadata.Content]
        public Controls Children
        {
            get
            {
                if (IsFilledByFerro && !_isFollowing)
                {
                    _isFollowing = true;
                    _link.Follow();
                }
                return _children;
            }
        }

        /// <summary>FerroUI puts the children here, not who has the panel.</summary>
        internal bool IsFilledByFerro { get; set; }

        private protected override void OnTaken()
        {
            base.OnTaken();
            IsFilledByFerro = true;
        }

        internal override void ElementChildrenChanged(int which, int at, int removed, int added)
        {
            if (which == (int)FerroBelow.Panel) _link.Told(at, removed, added);
            else base.ElementChildrenChanged(which, at, removed, added);
        }

        protected static void AffectsParentArrange<TPanel>(params AvaloniaProperty[] properties) where TPanel : Panel
            => AffectsParent<TPanel>(properties, static panel => panel.InvalidateArrange());

        protected static void AffectsParentMeasure<TPanel>(params AvaloniaProperty[] properties) where TPanel : Panel
            => AffectsParent<TPanel>(properties, static panel => panel.InvalidateMeasure());

        private static void AffectsParent<TPanel>(AvaloniaProperty[] properties, Action<Panel> invalidate) where TPanel : Panel
        {
            var observer = new Avalonia.Reactive.AnonymousObserver<AvaloniaPropertyChangedEventArgs>(e => { if ((e.Sender as Control)?.VisualParent is TPanel panel) invalidate(panel); });
            foreach (var property in properties) property.Changed.Subscribe(observer);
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
        private ColumnDefinitions? _columns;
        private RowDefinitions? _rows;

        public ColumnDefinitions ColumnDefinitions
        {
            get
            {
                if (_columns is null || TemplatedParent != null) ReadList(ref _columns, rows: false);
                return _columns!;
            }
            set
            {
                if (Have(ref _columns, value)) SendDefinitions(value);
            }
        }

        public RowDefinitions RowDefinitions
        {
            get
            {
                if (_rows is null || TemplatedParent != null) ReadList(ref _rows, rows: true);
                return _rows!;
            }
            set
            {
                if (Have(ref _rows, value)) SendDefinitions(value);
            }
        }

        /// <summary>The list of FerroUI, where it is not the one of .NET: a control fills that of a grid in its template.</summary>
        private void ReadList<TList>(ref TList? known, bool rows) where TList : class, System.Collections.IList, INotifyCollectionChanged, new()
        {
            int count = FerroHandle == 0 || !FerroNative.IsAvailable ? 0 : FerroImports.GridDefinitionsOf(FerroHandle, rows, default);
            if (count == 0 && known is { Count: 0 }) return;
            Span<ulong> handles = count <= 32 ? stackalloc ulong[count] : new ulong[count];
            if (count > 0) FerroImports.GridDefinitionsOf(FerroHandle, rows, handles);
            var list = new TList();
            foreach (var handle in handles) list.Add(rows ? FerroObjects.Take<RowDefinition>(handle) : FerroObjects.Take<ColumnDefinition>(handle));
            bool isKnown = known?.Count == count;
            for (int i = 0; isKnown && i < count; i++) isKnown = ReferenceEquals(known![i], list[i]);
            if (!isKnown) Have(ref known, list);
        }

        private bool Have<T>(ref T? current, T? value) where T : class, INotifyCollectionChanged
        {
            if (ReferenceEquals(current, value)) return false;
            if (current != null) current.CollectionChanged -= OnDefinitionsChanged;
            current = value;
            if (value is null) return false;
            value.CollectionChanged += OnDefinitionsChanged;
            return true;
        }

        private void OnDefinitionsChanged(object? sender, NotifyCollectionChangedEventArgs e) => SendDefinitions((System.Collections.IList)sender!);

        private void SendDefinitions(System.Collections.IList definitions)
        {
            if (FerroHandle is not (not 0 and var handle) || !FerroNative.IsAvailable) return;
            Span<ulong> handles = definitions.Count <= 32 ? stackalloc ulong[definitions.Count] : new ulong[definitions.Count];
            for (int i = 0; i < handles.Length; i++) handles[i] = ((DefinitionBase)definitions[i]!).FerroHandle;
            FerroImports.GridDefinitions(handle, definitions is RowDefinitions, handles);
        }

        /// <summary>A splitter has changed the sizes.</summary>
        internal unsafe void ReadDefinitions()
        {
            double* sizes = stackalloc double[64];
            int* units = stackalloc int[64];
            int columns = FerroImports.GridSizes(FerroHandle, false, sizes, units, 64);
            for (int i = 0; i < columns && i < _columns?.Count; i++) _columns[i].SetCurrentValue(ColumnDefinition.WidthProperty, new GridLength(sizes[i], (GridUnitType)units[i]));
            int rows = FerroImports.GridSizes(FerroHandle, true, sizes, units, 64);
            for (int i = 0; i < rows && i < _rows?.Count; i++) _rows[i].SetCurrentValue(RowDefinition.HeightProperty, new GridLength(sizes[i], (GridUnitType)units[i]));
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

    /// <summary>FerroUI makes the containers of the items, places them and uses them again. What an item is, is known here: FerroUI knows the items by their places.</summary>
    public partial class ItemsControl
    {
        private static readonly System.Runtime.CompilerServices.ConditionalWeakTable<object, System.Runtime.CompilerServices.StrongBox<long>> s_recycleKeys = new();
        private static long s_nextRecycleKey;
        /// <summary>What a template built last for FerroUI, which puts it into the tree next: until then nobody else refers to it.</summary>
        private static Control? s_built;

        /// <summary>How many virtualizing panels were built, and how many when this control looked at its own last.</summary>
        private static int s_panels;
        private int _panels;
        private VirtualizingPanel? _panel;
        private ItemsPresenter? _presenter;
        /// <summary>The items that leave with the change FerroUI is being told: it names them by their places among them.</summary>
        private IList? _leaving;
        /// <summary>How many items FerroUI knows of.</summary>
        private int _told;
        private bool _isSourceNew, _isSourceChanging, _isAhead;

        static ItemsControl()
        {
            foreach (var (type, build) in new (Type, Func<Panel?>)[]
            {
                (typeof(ItemsControl), static () => new StackPanel()), (typeof(ListBox), static () => new VirtualizingStackPanel()), (typeof(ComboBox), static () => new VirtualizingStackPanel()),
                (typeof(TabControl), static () => new WrapPanel()), (typeof(TabStrip), static () => new WrapPanel()), (typeof(Carousel), static () => new VirtualizingCarouselPanel()),
                (typeof(Menu), static () => new StackPanel { Orientation = Orientation.Horizontal }),
            }) ItemsPanelProperty.OverrideDefaultValue(type, new Templates.FuncTemplate<Panel?>(build)!);
            FerroElementBridge.PanelBuilder = static template =>
            {
                s_built = (template as ITemplate<Panel>)?.Build() ?? (template as ITemplate<Control>)?.Build();
                if (s_built is VirtualizingPanel) s_panels++;
                if (s_built is Panel { Children.Count: 0 } panel) panel.IsFilledByFerro = panel is not VirtualizingPanel || OwnAssemblies.Contains(panel.GetType());
                return s_built?.FerroHandle ?? 0;
            };
        }

        public int ItemCount => _items.Count;

        /// <summary>The presenter and the panel where .NET has them. Those of a template of FerroUI are its own.</summary>
        public ItemsPresenter? Presenter
        {
            get => _presenter ?? (Template is null ? this.GetVisualDescendants().OfType<ItemsPresenter>().FirstOrDefault(part => ReferenceEquals(part.TemplatedParent, this)) : null);
            internal set
            {
                _presenter = value;
                _childIndexChanged?.Invoke(this, ChildIndexChangedEventArgs.ChildIndexesReset);
            }
        }

        public Panel? ItemsPanelRoot => FerroNative.IsAvailable ? FerroElementBridge.PanelOf(FerroHandle) as Panel : null;

        /// <summary>A panel that virtualizes knows its control.</summary>
        internal void AttachPanel()
        {
            if (_panels == s_panels) return;
            _panels = s_panels;
            var panel = ItemsPanelRoot as VirtualizingPanel;
            if (panel == _panel) return;
            _panel?.Detach();
            _panel = panel;
            panel?.Attach(this);
        }

        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers() | FerroHooks.Items;

        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            if (FerroObjects.IsTaking) return;
            FerroElementBridge.SetPartTemplate(handle, 1, ItemsPanelProperty.GetDefaultValue(GetType()));
            _items.CollectionChanged += OnItemsViewCollectionChanged;
            _items.SourceChanged += (_, _) =>
            {
                _isSourceNew = true;
                OnItemsViewSourceChanged();
            };
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == ItemsSourceProperty)
            {
                _isSourceChanging = true;
                try { _items.SetItemsSource(ItemsSource); }
                finally { _isSourceChanging = false; }
            }
            else if (change.Property == ItemsPanelProperty) FerroElementBridge.SetPartTemplate(FerroHandle, 1, ItemsPanel);
            else if (change.Property == ItemTemplateProperty || change.Property == ItemContainerThemeProperty || change.Property == DisplayMemberBindingProperty)
            {
                if (ItemTemplate != null && DisplayMemberBinding != null) throw new InvalidOperationException("Cannot set both DisplayMemberBinding and ItemTemplate.");
                _displayMemberItemTemplate = null;
                FerroElementBridge.SetItemsTemplated(FerroHandle, GetEffectiveItemTemplate() != null);
                RefreshContainers();
            }
        }

        /// <summary>The list of the items is another one. An empty one that gets its first items next is told with them.</summary>
        private protected virtual void OnItemsViewSourceChanged()
        {
            if (_items.IsReadOnly || _items.Count > 0 || _told > 0) TellSource();
        }

        /// <summary>Gives FerroUI the items: how many there are, or that there are none to select from.</summary>
        internal void TellSource()
        {
            if (!_isSourceNew) return;
            (_isSourceNew, _isAhead, _told) = (false, false, _items.Count);
            FerroElementBridge.ItemsReset(FerroHandle, _items.TryGetInitializedSource() is null ? -1 : _told);
        }

        /// <summary>Who hears of a change of the items first may select one at once: FerroUI has to know of the items by then.</summary>
        private protected void TellItems()
        {
            if (_isSourceNew && !_isSourceChanging) TellSource();
            if (_isSourceNew || _items.Count == _told) return;
            (_isAhead, _told) = (true, _items.Count);
            TellChange(CollectionUtils.ResetEventArgs);
        }

        private protected virtual void TellChange(NotifyCollectionChangedEventArgs e)
        {
            var before = _leaving;
            _leaving = e.OldItems;
            try { FerroElementBridge.ItemsChanged(FerroHandle, FerroItemsChange.Of(e, _told)); }
            finally { _leaving = before; }
        }

        private void OnItemsViewCollectionChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            if (!_items.IsReadOnly && e.Action != NotifyCollectionChangedAction.Move) ParentItems(e.OldItems, e.Action == NotifyCollectionChangedAction.Reset ? _items : e.NewItems);
            if (_isSourceNew)
            {
                if (!_isSourceChanging) TellSource();
            }
            else
            {
                bool isKnown = _isAhead && _told == _items.Count;
                (_isAhead, _told) = (false, _items.Count);
                if (!isKnown) TellChange(e);
            }
            RaisePropertyChanged(ItemCountProperty, -1, _items.Count);
            _childIndexChanged?.Invoke(this, ChildIndexChangedEventArgs.TotalCountChanged);
        }

        /// <summary>An item that is a control is a logical child whether it is shown or not.</summary>
        private void ParentItems(IEnumerable? removed, IEnumerable? added)
        {
            var gone = removed?.OfType<Control>().Where(item => item.Parent == this).ToArray();
            var came = added?.OfType<Control>().Where(static item => item.Parent is null).ToArray();
            if (gone?.Length > 0 || came?.Length > 0) ChangeBelow(FerroBelow.Logical, gone?.Length > 0 ? -1 : int.MaxValue, gone, came);
        }

        /// <summary>The item at an index, or for -1 - n the n-th of those that leave.</summary>
        internal object? ItemAt(int place) => ItemOf(_items, _leaving, place);

        internal static object? ItemOf(IList? items, IList? leaving, int place)
        {
            var (among, index) = place >= 0 ? (items, place) : (leaving, -1 - place);
            return index < among?.Count ? among[index] : null;
        }

        internal override int ElementItemText(int index, Span<byte> text)
        {
            var item = ItemAt(index);
            using var evaluator = Utils.BindingEvaluator<string?>.TryCreate(TextSearch.GetTextBinding(this) ?? DisplayMemberBinding);
            return FerroElementBridge.Write(TextSearch.GetEffectiveText(item is HeaderedItemsControl { Header: { } header } headered && TextSearch.GetText(headered) is null ? header : item, evaluator), text);
        }

        internal override ulong ElementBuildItem(int index) => BuildItem(GetEffectiveItemTemplate(), index);

        private protected ulong BuildItem(Templates.IDataTemplate? template, int index)
        {
            if (template?.Build(ItemAt(index)) is not { } built) return 0;
            built.DataContext = ItemAt(index);
            Keep(built);
            return built.FerroHandle;
        }

        internal override ulong ElementItemControl(int index) => (ItemAt(index) as Control)?.FerroHandle ?? 0;

        internal override bool ElementNeedsContainer(int index, out long recycleKey)
        {
            bool needs = NeedsContainerOverride(ItemAt(index), index, out var key);
            recycleKey = key is null ? 0 : s_recycleKeys.GetValue(key, static _ => new(System.Threading.Interlocked.Increment(ref s_nextRecycleKey))).Value;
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

        internal override void ElementPrepareContainer(nint place, int index)
        {
            if (At(place) is not Control container) return;
            if (container.IsRecycledContainer) container.AdoptVisibility(true);
            PrepareItemContainer(container, ItemAt(index), index);
        }

        internal override void ElementContainerPrepared(nint place, int index)
        {
            if (At(place) is not Control container) return;
            AttachPanel();
            ItemContainerPrepared(container, ItemAt(index), index);
        }

        internal override void ElementContainerIndexChanged(nint place, int oldIndex, int newIndex)
        {
            if (At(place) is Control container) ItemContainerIndexChanged(container, oldIndex, newIndex);
        }

        internal override void ElementClearContainer(nint place)
        {
            if (At(place) is not Control container) return;
            if (container.IsOwnContainer) ContainerClearing?.Invoke(this, new(container));
            else ClearItemContainer(container);
            if (container.IsRecycledContainer && _panel != null) container.AdoptVisibility(false);
            else LetGo(container);
            FerroElements.Weigh();
        }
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

        private protected override void OnTaken()
        {
            base.OnTaken();
            using (Adopting(TextProperty)) SetCurrentValue(TextProperty, FerroNative.GetString(FerroHandle, FerroIds.Properties.Text));
        }

        [global::Avalonia.Metadata.Content]
        public InlineCollection? Inlines
        {
            get => _inlines ?? CreateInlines();
            set
            {
                if (ReferenceEquals(_inlines, value)) return;
                _inlines?.SetHost(null);
                _inlines = value;
                SetDirectStoreValue(InlinesProperty, value);
                if (value != null) value.SetHost(this);
                else InlineCollection.Send(this, null);
            }
        }

        private InlineCollection CreateInlines()
        {
            _inlines = new InlineCollection();
            SetDirectStoreValue(InlinesProperty, _inlines);
            _inlines.SetHost(this);
            return _inlines;
        }
    }

}

namespace Avalonia.Controls.Documents
{
    /// <summary>What a text block or a span has: FerroUI gets the inlines, .NET keeps them as children of it.</summary>
    public partial class InlineCollection
    {
        private StyledElement? _host;

        public InlineCollection()
        {
            ResetBehavior = ResetBehavior.Remove;
            CollectionChanged += OnInlinesChanged;
        }

        /// <summary>The block whose text is all it shows.</summary>
        private TextBlock? Simple => Count == 0 ? _host as TextBlock : null;

        public override void Add(Inline inline)
        {
            if (Simple is { Text: { Length: > 0 } text } block)
            {
                block.SetCurrentValue(TextBlock.TextProperty, null!);
                base.Add(new Run(text));
            }
            base.Add(inline);
        }

        public void Add(string text)
        {
            if (Simple is { } block) block.Text += text;
            else Add(new Run(text));
        }
        public string? Text => Count == 0 ? null : string.Concat(this.Select(TextOf));

        private static string? TextOf(Inline inline) => inline switch { Run run => run.Text, LineBreak => Environment.NewLine, Span span => span.Inlines?.Text, _ => null };

        internal void SetHost(StyledElement? host)
        {
            _host = host;
            if (host != null && Count != 0) Send(host, this);
        }

        private void OnInlinesChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            if (_host is not { } host) return;
            Send(host, this);
        }

        internal static void Send(StyledElement host, InlineCollection? inlines)
        {
            var handle = host.FerroHandle;
            if (handle == 0 || !FerroNative.IsAvailable) return;
            int count = inlines?.Count ?? 0;
            Span<ulong> handles = count <= 64 ? stackalloc ulong[count] : new ulong[count];
            for (int i = 0; i < count; i++) handles[i] = inlines![i].FerroHandle;
            FerroNative.SetInlines(handle, handles);
        }
    }

    public partial class Span
    {

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property != InlinesProperty) return;
            (change.OldValue as InlineCollection)?.SetHost(null);
            (change.NewValue as InlineCollection)?.SetHost(this);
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
            public object? Find(string name) => owner.GetVisualDescendants().FirstOrDefault(part => part.Name == name && ReferenceEquals(part.TemplatedParent, owner));
        }

        public sealed override void ApplyTemplate()
        {
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable) FerroElementBridge.ApplyTemplate(h);
        }

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property != TemplateProperty) return;
            SyncTemplate();
            OnTemplateChanged(change);
        }

        internal override void SendDefault(AvaloniaProperty property, object? value)
        {
            if (property == TemplateProperty) SyncTemplate();
            else base.SendDefault(property, value);
        }

        private void SyncTemplate()
        {
            var h = FerroHandle;
            if (h == 0 || !FerroNative.IsAvailable) return;
            var template = Template;
            if (template != null) RequestHooks(h, FerroHooks.Template);
            FerroElementBridge.SetControlTemplate(h, template, useTheme: template == null && !IsSet(TemplateProperty));
        }

        internal override ulong ElementBuildTemplate(object? template, long scope)
        {
            (_templateChild, _templateScope) = (null, null);
            var result = (template as Templates.IControlTemplate)?.Build(this);
            if (result?.Result is not { } child) return 0;
            _templateChild = child;
            _templateScope = result.NameScope;
            foreach (var (name, element) in NameScope.NamesOf(result.NameScope))
            {
                if (element is AvaloniaObject { FerroHandle: not 0 } named) FerroElementBridge.RegisterName(scope, name, named.FerroHandle);
                // A control of FerroUI writes to its parts.
                if (element is TextBlock part && name.StartsWith("PART_", StringComparison.Ordinal)) TextBlock.TextProperty.ReportOf(part);
            }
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

        /// <summary>A presenter in the template tells whose it is: whether the control shows its content there.</summary>
        internal virtual bool RegisterPresenter(ContentPresenter presenter) => false;

        /// <summary>As <c>OnOwnPropertyChanged</c>, for <see cref="OnApplyTemplate"/>.</summary>
        private protected virtual void OnOwnTemplateApplied(TemplateAppliedEventArgs e) { }
    }
}

namespace Avalonia.Controls.Presenters
{
    /// <summary>FerroUI measures, places and draws the content; a data template of .NET makes the control it is shown by.</summary>
    public partial class ContentPresenter
    {

        private Control? _presentedChild;

        /// <summary>The control that shows the content: in a template of FerroUI it made that for a text.</summary>
        public Control? Child => _presentedChild is null && _isOfFerro ? Below(FerroBelow.Visual, 0, 1) is [Control child] ? child : null : _presentedChild;

        private object? _presentedContent;
        private Templates.IDataTemplate? _presentedTemplate;
        private Templates.IRecyclingDataTemplate? _recycling;

        private bool _isShown;

        public sealed override void ApplyTemplate()
        {
            if (!_isShown && ((ILogical)this).IsAttachedToLogicalTree) UpdateChild();
        }

        protected override void OnAttachedToLogicalTree(LogicalTreeAttachmentEventArgs e)
        {
            base.OnAttachedToLogicalTree(e);
            (_isShown, _recycling, _presentedContent, _presentedTemplate) = (false, null, null, null);
            ApplyTemplate();
        }

        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers() | FerroHooks.Trees | FerroHooks.Places;

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == ContentProperty || change.Property == ContentTemplateProperty)
            {
                _isShown = false;
                if (((ILogical)this).IsAttachedToLogicalTree) UpdateChild();
                else if (_presentedChild != null) Show(null);
                PseudoClasses.Set(":empty", Content is null);
            }
            else if (change.Property == TemplatedParentProperty) (change.NewValue as TemplatedControl)?.RegisterPresenter(this);
            else if (change.Property == RecognizesAccessKeyProperty && _presentedChild is TextBlock && _presentedContent is not Control)
            {
                _presentedContent = null;
                UpdateChild();
            }
        }

        /// <summary>The control that shows <paramref name="content"/> in <paramref name="host"/>.</summary>
        internal static Control? Build(StyledElement host, object? content, Templates.IDataTemplate? template)
        {
            Templates.IRecyclingDataTemplate? recycling = null;
            var built = Build(host, content, template, null, ref recycling);
            if (built != null && !ReferenceEquals(built, content)) built.DataContext = content;
            return built;
        }

        private static Control? Build(StyledElement host, object? content, Templates.IDataTemplate? template, Control? before, ref Templates.IRecyclingDataTemplate? recycling)
        {
            var last = recycling;
            recycling = null;
            if (template == null && content is null or Control) return (Control?)content;
            if (template?.Match(content!) != true) template = FindDataTemplate(host, content!);
            if (template is Templates.IRecyclingDataTemplate reusing) return (recycling = reusing).Build(content!, ReferenceEquals(reusing, last) ? before : null);
            if (template != null) return template.Build(content!);
            var text = host is ContentPresenter { RecognizesAccessKey: true } ? new AccessText() : new TextBlock();
            text.Text = content?.ToString() ?? string.Empty;
            return text;
        }

        /// <summary>FerroUI shows the content of <paramref name="owner"/> here.</summary>
        internal void Presents(ContentControl owner)
        {
            if (_isOfFerro) _presentedChild = owner.Shown;
        }

        public void UpdateChild()
        {
            if (_isOfFerro)
            {
                FerroElementBridge.UpdateContent(FerroHandle);
                return;
            }
            var (content, template) = (Content, ContentTemplate);
            _isShown = true;
            if (_presentedChild != null && ReferenceEquals(content, _presentedContent) && ReferenceEquals(template, _presentedTemplate)) return;
            (_presentedContent, _presentedTemplate) = (content, template);
            var next = Build(this, content, template, _presentedChild, ref _recycling);
            // What is shown inherits its data from here, unless it is a control that was given.
            if (template != null || content is not Control) DataContext = content;
            else ClearValue(DataContextProperty);
            Show(next);
        }

        private void Show(Control? next)
        {
            var oldChild = _presentedChild;
            if (ReferenceEquals(oldChild, next)) return;
            _presentedChild = next;
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable)
            {
                FerroSharedRing.FlushIfPending();
                if (next != null) FerroNative.SetHandle(h, FerroIds.Properties.Content, next.FerroHandle);
                else FerroNative.Clear(h, FerroIds.Properties.Content);
                FerroElementBridge.UpdateContent(h);
            }
            RaisePropertyChanged(ChildProperty, oldChild!, _presentedChild!);
        }

        internal static Templates.IDataTemplate? FindDataTemplate(StyledElement start, object data)
        {
            for (StyledElement? cur = start; cur != null; cur = cur.Parent ?? (cur is Visual v ? v.VisualParent as StyledElement : null))
            {
                if (cur is Control c && c.DataTemplates is { Count: > 0 } templates)
                {
                    for (int i = 0; i < templates.Count; i++)
                    {
                        var t = templates[i];
                        if (t != null && t.Match(data))
                            return t;
                    }
                }
            }
            if (Application.Current?.DataTemplates is { Count: > 0 } appTemplates)
            {
                for (int i = 0; i < appTemplates.Count; i++)
                {
                    var t = appTemplates[i];
                    if (t != null && t.Match(data))
                        return t;
                }
            }
            return null;
        }
    }
}

