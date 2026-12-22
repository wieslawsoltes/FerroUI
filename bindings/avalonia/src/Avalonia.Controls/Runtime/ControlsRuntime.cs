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

        /// <summary><see cref="SizeChanged"/> follows the bounds, which FerroUI tells an object somebody asked for.</summary>
        private protected override void OnHandlerAdded(RoutedEvent routedEvent)
        {
            base.OnHandlerAdded(routedEvent);
            if (routedEvent == SizeChangedEvent) OnBoundsRequested();
        }
    }

    public partial class ContentControl : IContentControl;

    public partial class Panel
    {
        /// <summary>FerroUI puts the children here, not who has the panel.</summary>
        internal bool IsFilledByFerro { get; set; }
        /// <summary>The next control in a direction, whether the focus can go there or not.</summary>
        internal unsafe Avalonia.Input.IInputElement? Next(Avalonia.Input.NavigationDirection direction, object? from, bool wrap)
            => FerroObjects.Take<Avalonia.Input.InputElement>(FerroImports.NextControl((void*)NativeAddress, (int)direction, (void*)((from as AvaloniaObject)?.NativeAddress ?? 0), wrap));

        internal override bool IsOfTemplate => IsFilledByFerro || this is Primitives.DateTimePickerPanel || base.IsOfTemplate;
    }

    public abstract partial class DefinitionBase
    {
        internal int Index { get; set; }
        internal void OnEnterParentTree() { }
        internal void OnExitParentTree() { }
    }

    public partial class TableViewRow
    {
        internal TableViewCellsPresenter? CellsPresenter => VisualTree.VisualExtensions.FindDescendantOfType<TableViewCellsPresenter>(this);
    }

    public partial class ScrollViewer
    {
        internal override void ElementScrollChanged(double x, double y, double width, double height, double viewportWidth, double viewportHeight)
            => OnScrollChanged(new(new(width, height), new(x, y), new(viewportWidth, viewportHeight)));
    }

    /// <summary>FerroUI makes the containers of the items, places them and uses them again. What an item is, is known here: FerroUI knows the items by their places.</summary>
    public unsafe partial class ItemsControl
    {
        private static readonly System.Runtime.CompilerServices.ConditionalWeakTable<object, System.Runtime.CompilerServices.StrongBox<long>> s_recycleKeys = new();
        private static long s_nextRecycleKey;
        /// <summary>What a template built last for FerroUI, which puts it into the tree next: until then nobody else refers to it.</summary>
        private static Control? s_built;

        /// <summary>The change of the items FerroUI is being told: it names those that leave by their places in it.</summary>
        internal NotifyCollectionChangedEventArgs? Change { get; private set; }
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
                if (s_built is Panel { Children.Count: 0 } panel) panel.IsFilledByFerro = true;
                return s_built?.FerroHandle ?? 0;
            };
        }

        public int ItemCount => _items.Count;

        public ItemsPresenter? Presenter => Above(FerroTree.ItemsPresenter) as ItemsPresenter;
        public Panel? ItemsPanelRoot => Above(FerroTree.ItemsPanel) as Panel;
        internal void OnPresenterChanged() => _childIndexChanged?.Invoke(this, ChildIndexChangedEventArgs.ChildIndexesReset);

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
            else if (change.Property == ItemTemplateProperty || change.Property == DisplayMemberBindingProperty)
            {
                if (ItemTemplate != null && DisplayMemberBinding != null) throw new InvalidOperationException("Cannot set both DisplayMemberBinding and ItemTemplate.");
                if (change.Property == ItemTemplateProperty) return;
                _displayMemberItemTemplate = null;
                var template = GetEffectiveItemTemplate();
                var form = KeepValue(template);
                FerroCalls.MemberTemplate((void*)NativeAddress, FerroElementBridge.TemplateId(template), &form);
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
            TellChange(EventArgsCache.ResetCollectionChanged);
        }

        private protected virtual void TellChange(NotifyCollectionChangedEventArgs e)
        {
            var before = Change;
            Change = e;
            try { FerroElementBridge.ItemsChanged(FerroHandle, FerroItemsChange.Of(e, _told)); }
            finally { Change = before; }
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
        internal override object? ItemAt(int place) => ItemOf(_items, Change?.OldItems, place);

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
            PreparingContainer?.Invoke(this, new(container, index));
            var item = ItemAt(index);
            if (item is not Control) container.DataContext = item;
            PrepareContainerForItemOverride(container, item, index);
        }

        /// <summary>FerroUI gives the container what it shows, as the class of the control does.</summary>
        protected internal virtual void PrepareContainerForItemOverride(Control container, object? item, int index)
        {
            var form = ReferenceEquals(item, container) || ReferenceEquals(item, container.DataContext) ? default : KeepValue(item);
            fixed (char* text = item as string)
                FerroCalls.PrepareContainer((void*)NativeAddress, (void*)container.NativeAddress, form.Number != 0 ? &form : null, (void*)((item as StyledElement)?.NativeAddress ?? 0), (ushort*)text, (item as string)?.Length ?? 0, index);
            // An item of an application may have a header without being an element.
            if (item is Primitives.IHeadered headered and not AvaloniaObject && container is Primitives.HeaderedContentControl known && !known.IsSet(Primitives.HeaderedContentControl.HeaderProperty))
                known.SetCurrentValue(Primitives.HeaderedContentControl.HeaderProperty, headered.Header);
        }

        /// <summary>A control that is an item is there already.</summary>
        internal void AddLogicalChild(Control child)
        {
            if (child.Parent != this) base.AddLogicalChild(child);
        }

        internal void Step(Control container, FerroContainer what, int index = -1, int before = -1) => FerroCalls.ContainerStep((void*)NativeAddress, (void*)container.NativeAddress, (int)what, index, before);

        protected internal virtual void ClearContainerForItemOverride(Control container) => FerroCalls.ClearContainer((void*)NativeAddress, (void*)container.NativeAddress);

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
            if (!container.IsOwnContainer) ClearContainerForItemOverride(container);
            ContainerClearing?.Invoke(this, new(container));
            if (container.IsRecycledContainer && ItemsPanelRoot is VirtualizingPanel) container.AdoptVisibility(false);
            else LetGo(container);
            FerroElements.Weigh();
        }
    }

    public partial class TopLevel : Avalonia.Layout.ILayoutRoot
    {
        private Avalonia.Layout.ILayoutManager? _layoutManager;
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

        internal Avalonia.Layout.ILayoutManager LayoutManager => _layoutManager ??= new Avalonia.Layout.FerroLayoutManager(this);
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

        public PixelPoint Position
        {
            get => FerroImports.WindowPlace(FerroHandle) is var place ? new((int)place, (int)(place >> 32)) : default;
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
}

namespace Avalonia.Controls.Generators
{
    /// <summary>FerroUI has the steps of a container; which one an item gets is for the control to say.</summary>
    public partial class ItemContainerGenerator
    {
        private readonly ItemsControl _owner;
        internal ItemContainerGenerator(ItemsControl owner) => _owner = owner;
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

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == TemplateProperty) OnTemplateChanged(change);
        }

        internal override unsafe ulong ElementBuildTemplate(object? template, long scope)
        {
            if (scope == 0 && template != null) return base.ElementBuildTemplate(template, scope);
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
                if (!name.StartsWith("PART_", StringComparison.Ordinal)) continue;
                if (element is TextBlock text) TextBlock.TextProperty.Report(text);
                else if (element is ContentControl content) ContentControl.ContentProperty.Report(content);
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
            OnApplyTemplate(args);
            RaiseEvent(args);
        }
    }
}

namespace Avalonia.Controls.Presenters
{
    /// <summary>FerroUI makes the child from the content, or has a template of .NET build it (<see cref="Templates.NativeContent"/>).</summary>
    public partial class ContentPresenter
    {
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
