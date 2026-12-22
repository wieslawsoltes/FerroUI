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

        /// <summary>What a template makes of an item, which lives as long as this.</summary>
        private protected ulong BuildItem(Templates.IDataTemplate? template, object? item)
        {
            if (template?.Build(item) is not { } built) return 0;
            built.DataContext = item;
            Keep(built);
            return built.FerroHandle;
        }

        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            if (this is ILogicalScrollable && !OwnAssemblies.Contains(GetType())) RequestHooks(handle, FerroHooks.Scroll);
        }

        /// <summary><see cref="SizeChanged"/> follows the bounds, which FerroUI tells an object somebody asked for.</summary>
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
                if (IsFilledByFerro || IsOfTemplate || this is Primitives.DateTimePickerPanel) _link.Follow();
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

    /// <summary>FerroUI makes the headers and the cells, and gives them what their columns have.</summary>
    public partial class TableView
    {
        private ChildrenLink<TableViewColumn>? _columns;

        /// <summary>FerroUI writes these, whether somebody in .NET has done so or not.</summary>
        static TableView() => _ = (ThemeProperty.Slot, ContentControl.ContentProperty.Slot, ContentControl.ContentTemplateProperty.Slot);

        [System.Diagnostics.CodeAnalysis.AllowNull]
        public AvaloniaList<TableViewColumn> Columns
        {
            get
            {
                var columns = ChildrenLink<TableViewColumn>.Of<AvaloniaList<TableViewColumn>>(ref _columns, this, FerroBelow.TableColumns);
                columns.ResetBehavior = ResetBehavior.Remove;
                return columns;
            }
            set
            {
                var before = _columns is null ? null : Columns;
                ChildrenLink<TableViewColumn>.Put(ref _columns, this, FerroBelow.TableColumns, value);
                if (!ReferenceEquals(before, value)) RaisePropertyChanged(ColumnsProperty, before!, value!);
            }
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

        /// <summary>The items that leave with the change FerroUI is being told: it names them by their places among them.</summary>
        private IList? _leaving;
        /// <summary>How many items FerroUI knows of.</summary>
        private int _told;
        private bool _isSourceNew, _isSourceChanging, _isAhead;

        static ItemsControl()
        {
            foreach (var (type, build) in new (Type, Func<Panel?>)[]
            {
                (typeof(ListBox), static () => new VirtualizingStackPanel()), (typeof(ComboBox), static () => new VirtualizingStackPanel()),
                (typeof(TabControl), static () => new WrapPanel()), (typeof(TabStrip), static () => new WrapPanel()), (typeof(Carousel), static () => new VirtualizingCarouselPanel()),
                (typeof(Menu), static () => new StackPanel { Orientation = Orientation.Horizontal }),
            }) ItemsPanelProperty.OverrideDefaultValue(type, new Templates.FuncTemplate<Panel?>(build)!);
            FerroElementBridge.PanelBuilder = static template =>
            {
                s_built = (template as ITemplate<Panel>)?.Build() ?? (template as ITemplate<Control>)?.Build();
                if (s_built is Panel { Children.Count: 0 } panel) panel.IsFilledByFerro = panel is not VirtualizingPanel || OwnAssemblies.Contains(panel.GetType());
                return s_built?.FerroHandle ?? 0;
            };
        }

        public int ItemCount => _items.Count;

        public ItemsPresenter? Presenter => Above(FerroTree.ItemsPresenter) as ItemsPresenter;
        public Panel? ItemsPanelRoot => Above(FerroTree.ItemsPanel) as Panel;
        internal void OnPresenterChanged() => _childIndexChanged?.Invoke(this, ChildIndexChangedEventArgs.ChildIndexesReset);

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
                // The collection tells the items that go and come before it says that its source is another one.
                _isSourceNew = _isSourceChanging = true;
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
            TellChange(Utils.CollectionUtils.ResetEventArgs);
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

        internal override ulong ElementBuildItem(int index) => BuildItem(GetEffectiveItemTemplate(), ItemAt(index));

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
            if (At(place) is Control container) ItemContainerPrepared(container, ItemAt(index), index);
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
            if (container.IsRecycledContainer && ItemsPanelRoot is VirtualizingPanel) container.AdoptVisibility(false);
            else LetGo(container);
            FerroElements.Weigh();
        }
    }

    public partial class TopLevel : Avalonia.Layout.ILayoutRoot
    {
        private Avalonia.Layout.ILayoutManager? _layoutManager;
        private Avalonia.Input.IFocusManager? _focusManager;
        private FerroScreens? _ownScreens;

        /// <summary>One in FerroUI is a root by its class.</summary>
        private protected override bool IsRootItself => false;

        /// <summary>The styles of the application are around those of every window.</summary>
        internal override Styling.IStyleHost? GetStylingParentCore() => base.GetStylingParentCore() ?? Application.Current;

        public TopLevel(Avalonia.Platform.ITopLevelImpl? impl) => PlatformImpl = impl;

        public Avalonia.Platform.ITopLevelImpl? PlatformImpl { get; }

        double Avalonia.Layout.ILayoutRoot.LayoutScaling => RenderScaling;
        Avalonia.Layout.ILayoutManager Avalonia.Layout.ILayoutRoot.LayoutManager => LayoutManager;
        Avalonia.Layout.Layoutable? Avalonia.Layout.ILayoutRoot.RootVisual => this;

        public Avalonia.Input.IFocusManager FocusManager => _focusManager ??= new Avalonia.Input.FocusManager(this);
        internal Avalonia.Layout.ILayoutManager LayoutManager => _layoutManager ??= new Avalonia.Layout.FerroLayoutManager(this);
        public virtual IReadOnlyList<Avalonia.Controls.Primitives.Popup> OpenedPopups => ListOf<Avalonia.Controls.Primitives.Popup>(5);
        public Screens Screens => _screens ??= new Screens(Feature<Avalonia.Platform.IScreenImpl>() ?? (_ownScreens = new FerroScreens(this)));
        public double RenderScaling => PlatformImpl is { RenderScaling: > 0 and var scaling } ? scaling : FerroNative.GetRenderScaling(FerroHandle);

        public void RequestAnimationFrame(Action<TimeSpan> action)
        {
            FerroSharedRing.FlushIfPending();
            FerroNative.RequestAnimationFrame(FerroHandle, action);
        }

        public static TopLevel? GetTopLevel(Visual? visual) => visual as TopLevel ?? visual?.VisualRoot as TopLevel ?? visual?.FindAncestorOfType<TopLevel>();

        internal override void ElementMade(int what)
        {
            base.ElementMade(what);
            if (what == 6) _ownScreens?.Changed?.Invoke();
        }
    }

    public partial class WindowBase
    {
        public WindowBase(Avalonia.Platform.IWindowBaseImpl? impl) : base(impl) { }
        protected internal WindowBase() : base(null) { }
    }

    /// <summary>FerroUI shows, moves and closes a window, and says when.</summary>
    public partial class Window
    {
        /// <summary>The windows that are open: one lives until it closes, whoever refers to it.</summary>
        private static readonly HashSet<Window> s_open = new();

        /// <summary>Ends the task of a dialog.</summary>
        private Action? _ended;

        public Window() : this(AvaloniaLocator.Current.GetService<Avalonia.Platform.IWindowingPlatform>()?.CreateWindow()) { }
        public Window(Avalonia.Platform.IWindowImpl? impl) : base(impl) { }

        public unsafe PixelPoint Position
        {
            get
            {
                int x = 0, y = 0;
                FerroImports.WindowPlace(FerroHandle, &x, &y);
                return new PixelPoint(x, y);
            }
            set => FerroImports.WindowMove(FerroHandle, value.X, value.Y);
        }

        private Task<TResult>? ShowCore<TResult>(Window? owner, bool modal)
        {
            if (modal) ArgumentNullException.ThrowIfNull(owner);
            var (before, result) = (_ended, modal ? new TaskCompletionSource<TResult>() : null);
            if (result != null) _ended = () => result.TrySetResult((TResult)(_dialogResult ?? default(TResult)!));
            try { FerroElementBridge.ShowWindow(FerroHandle, owner?.FerroHandle ?? 0, modal); }
            catch
            {
                _ended = before;
                throw;
            }
            FerroStart.Shown(FerroHandle);
            return result?.Task;
        }

        /// <summary>However it is shown, as by <see cref="Visual.IsVisible"/>.</summary>
        private void OnIsVisibleChanged(bool before, bool now)
        {
            if (now) s_open.Add(this);
        }

        /// <summary>FerroUI takes the owner of a dialog that hides, as with its owner, while the window is still visible: what waits for the dialog
        /// goes on afterwards.</summary>
        private void OnOwnerChanged(WindowBase? before, WindowBase? now)
        {
            if (now is null && _ended is { } ended) Dispatcher.Post(ended);
        }

        public override void Hide()
        {
            FerroElementBridge.HideWindow(FerroHandle);
            _ended?.Invoke();
        }

        public void BeginMoveDrag(Avalonia.Input.PointerPressedEventArgs e) => FerroImports.WindowDrag(FerroHandle, -1);
        public void BeginResizeDrag(WindowEdge edge, Avalonia.Input.PointerPressedEventArgs e) => FerroImports.WindowDrag(FerroHandle, (int)edge);

        internal override bool ElementClosing(int reason, bool isProgrammatic)
        {
            var args = new WindowClosingEventArgs((WindowCloseReason)reason, isProgrammatic);
            OnClosing(args);
            return args.Cancel;
        }

        internal override void ElementClosed()
        {
            s_open.Remove(this);
            OnClosed(EventArgs.Empty);
            _ended?.Invoke();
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

        internal AvaloniaObject? Host => TemplatedParent;

        /// <summary>The content of a tab gets the data of the tab, where nothing builds it from data of its own.</summary>
        internal void SetContentWithDataContext(object? content, object? dataContext)
        {
            SetCurrentValue(ContentProperty, content);
            DataContext = dataContext;
        }

        internal override void ElementTree(int what, nint one, nint other, nint source)
        {
            if (what == 8) RaisePropertyChanged(ChildProperty, At(one) as Control, At(other) as Control);
            else base.ElementTree(what, one, other, source);
        }
    }
}
