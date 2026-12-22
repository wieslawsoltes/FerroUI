#nullable enable
using System.Runtime.InteropServices;
using Avalonia.Controls.Documents;
using Avalonia.Controls.Presenters;

namespace Avalonia.Controls
{
    public partial class Control
    {
        /// <summary>An item that is its own container: its items control gives it nothing to show.</summary>
        internal bool IsOwnContainer;
    }

    public partial class Panel
    {
        /// <summary>The next control in a direction, whether the focus can go there or not.</summary>
        internal Avalonia.Input.IInputElement? Next(Avalonia.Input.NavigationDirection direction, object? from, bool wrap)
            => FerroObjects.Take<Avalonia.Input.InputElement>(FerroElementBridge.NextControl(NativeAddress, (int)direction, (from as AvaloniaObject)?.NativeAddress ?? 0, wrap));

        internal override bool IsOfTemplate => this is Primitives.DateTimePickerPanel || base.IsOfTemplate;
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
    public partial class ItemsControl
    {
        private static readonly System.Runtime.CompilerServices.ConditionalWeakTable<object, System.Runtime.CompilerServices.StrongBox<long>> s_recycleKeys = new();
        private static long s_nextRecycleKey;
        /// <summary>The change of the items FerroUI is being told: it names those that leave by their places in it.</summary>
        internal NotifyCollectionChangedEventArgs? Change;
        /// <summary>How many items FerroUI knows of.</summary>
        private int _told;
        private bool _isSourceNew, _isSourceChanging, _isAhead;

        public int ItemCount => _items.Count;

        public ItemsPresenter? Presenter => Above(FerroTree.ItemsPresenter) as ItemsPresenter;
        public Panel? ItemsPanelRoot => Above(FerroTree.ItemsPanel) as Panel;
        internal void OnPresenterChanged() => _childIndexChanged?.Invoke(this, ChildIndexChangedEventArgs.ChildIndexesReset);

        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            if (FerroObjects.IsTaking) return;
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
            else if (change.Property == ItemTemplateProperty || change.Property == DisplayMemberBindingProperty)
            {
                if (ItemTemplate != null && DisplayMemberBinding != null) throw new InvalidOperationException("Cannot set both DisplayMemberBinding and ItemTemplate.");
                if (change.Property == ItemTemplateProperty) return;
                _displayMemberItemTemplate = null;
                var template = GetEffectiveItemTemplate();
                FerroCalls.MemberTemplate(NativeAddress, FerroElementBridge.TemplateId(template), KeepValue(template));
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
            FerroElementBridge.ItemsChanged(FerroHandle, null, _items.TryGetInitializedSource() is null ? -1 : _told, ItemsSource is null ? FerroItemList.OfControl : MayHaveElements(ItemsSource) ? FerroItemList.Another : FerroItemList.OfObjects);
        }

        /// <summary>Whether an item may be an element, by the type a list says its items have: where none is, FerroUI does not ask for each. It asks where a
        /// trimmed program says nothing of the type.</summary>
        [System.Diagnostics.CodeAnalysis.UnconditionalSuppressMessage("Trimming", "IL2075", Justification = "Without the interfaces each item is asked for.")]
        private static bool MayHaveElements(IEnumerable items)
            => items.GetType().GetInterfaces().Where(static known => known.IsGenericType && known.GetGenericTypeDefinition() == typeof(IEnumerable<>)).Select(static known => known.GetGenericArguments()[0]).ToArray() is not { Length: > 0 } kinds
                || kinds.Any(static kind => kind.IsInterface || kind.IsAssignableFrom(typeof(Control)) || typeof(Control).IsAssignableFrom(kind));

        /// <summary>Who hears of a change of the items first may select one at once: FerroUI has to know of the items by then.</summary>
        private protected void TellItems()
        {
            if (_isSourceNew && !_isSourceChanging) TellSource();
            if (_isSourceNew || _items.Count == _told) return;
            (_isAhead, _told) = (true, _items.Count);
            Tell(this, ref Change, EventArgsCache.ResetCollectionChanged, _told);
        }

        /// <summary>Tells FerroUI how the items of a control or of a selection changed, of which there are <paramref name="count"/> now.</summary>
        internal static void Tell(AvaloniaObject of, ref NotifyCollectionChangedEventArgs? told, NotifyCollectionChangedEventArgs e, int count)
        {
            var before = told;
            told = e;
            try { FerroElementBridge.ItemsChanged(of.FerroHandle, e, count); }
            finally { told = before; }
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
                if (!isKnown) Tell(this, ref Change, e, _told);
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
        internal override object? ItemAt(int place) => ItemOf(_items, Change, place);

        internal static object? ItemOf(IList? items, NotifyCollectionChangedEventArgs? told, int place)
        {
            var (among, index) = place >= 0 ? (items, place) : (told?.OldItems, -1 - place);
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

        private delegate bool Needs(object? item, int index, out object? recycleKey);
        /// <summary>Whether a class of an application says which containers the items have, or what one shows.</summary>
        private bool HasOwnContainers => IsOfApplication((Needs)NeedsContainerOverride) || IsOfApplication((Action<Control, object?, int>)PrepareContainerForItemOverride) || IsOfApplication((Action<Control>)ClearContainerForItemOverride);
        private void HearContainers() => RequestHooks(FerroHooks.Prepared);

        internal override ulong ElementCreateContainer(int index)
        {
            var item = ItemAt(index);
            var container = NeedsContainerOverride(item, index, out var key) ? CreateContainerForItemOverride(item, index, key) : (Control)item!;
            container.IsOwnContainer = ReferenceEquals(container, item);
            // It lives as long as FerroUI may use it again.
            if (!container.IsOwnContainer) Keep(container);
            return container.FerroHandle;
        }

        internal override unsafe int ElementPrepareContainer(nint place, int index, ref FerroObjectForm kept, Span<byte> text)
        {
            if (At(place) is not Control container) return -3;
            PreparingContainer?.Invoke(this, new(container, index));
            var item = ItemAt(index);
            if (item is Control or IHeadered || (((FerroRecord*)NativeRecord)->Hooks & (uint)FerroHooks.Containers) != 0)
            {
                if (item is not Control) container.DataContext = item;
                PrepareContainerForItemOverride(container, item, index);
                return -3;
            }
            if (item is null) return -2;
            if (!IsSame(container.DataContext, item)) kept = container.KeepValue(item);
            return item is string said ? FerroElementBridge.Write(said, text) : -1;
        }

        /// <summary>FerroUI gives the container what it shows, as the class of the control does.</summary>
        protected internal virtual void PrepareContainerForItemOverride(Control container, object? item, int index)
        {
            var form = ReferenceEquals(item, container) || ReferenceEquals(item, container.DataContext) ? default : KeepValue(item);
            FerroCalls.PrepareContainer(NativeAddress, container.NativeAddress, form, (item as StyledElement)?.NativeAddress ?? 0, item as string, index);
            // An item of an application may have a header without being an element.
            if (item is IHeadered headered and not AvaloniaObject && container is Primitives.HeaderedContentControl known && !known.IsSet(Primitives.HeaderedContentControl.HeaderProperty))
                known.SetCurrentValue(Primitives.HeaderedContentControl.HeaderProperty, headered.Header);
        }

        internal void Step(Control container, FerroContainer what, int index = -1, int before = -1) => FerroCalls.ContainerStep(NativeAddress, container.NativeAddress, (int)what, index, before);

        protected internal virtual void ClearContainerForItemOverride(Control container) => FerroCalls.ClearContainer(NativeAddress, container.NativeAddress);

        internal override void ElementContainerPrepared(nint place, int index)
        {
            if (At(place) is Control container) ItemContainerPrepared(container, ItemAt(index), index);
        }

        internal override void ElementContainerIndexChanged(nint place, int oldIndex, int newIndex)
        {
            if (At(place) is Control container) ItemContainerIndexChanged(container, oldIndex, newIndex);
        }

        internal override void ElementClearContainer(nint place, bool isReused)
        {
            if (At(place) is not Control container) return;
            if (!container.IsOwnContainer) ClearContainerForItemOverride(container);
            _containerClearing?.Invoke(this, new(container));
            if (!isReused) LetGo(container);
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

        public TopLevel(Avalonia.Platform.ITopLevelImpl? impl) { if ((PlatformImpl = impl) != null) Hear(impl!); }

        public Avalonia.Platform.ITopLevelImpl? PlatformImpl { get; }

        double Avalonia.Layout.ILayoutRoot.LayoutScaling => RenderScaling;
        Avalonia.Layout.ILayoutManager Avalonia.Layout.ILayoutRoot.LayoutManager => LayoutManager;
        Avalonia.Layout.Layoutable? Avalonia.Layout.ILayoutRoot.RootVisual => this;

        internal Avalonia.Layout.ILayoutManager LayoutManager => _layoutManager ??= new Avalonia.Layout.FerroLayoutManager(this);
        public Screens Screens => _screens ??= new Screens(Feature<Avalonia.Platform.IScreenImpl>() ?? (_ownScreens = new FerroScreens(this)));
        public double RenderScaling => PlatformImpl is { RenderScaling: > 0 and var scaling } ? scaling : FerroNative.GetRenderScaling(FerroHandle);

        public void RequestAnimationFrame(Action<TimeSpan> action)
        {
            FerroChanges.TakeIfPending();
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
        public WindowBase(Avalonia.Platform.IWindowBaseImpl? impl) : base(impl) { if (impl != null) Hear(impl); }
    }

    /// <summary>FerroUI shows, moves and closes a window, and says when.</summary>
    public partial class Window
    {
        /// <summary>The windows that are open: one lives until it closes, whoever refers to it.</summary>
        private static readonly HashSet<Window> s_open = new();

        /// <summary>Ends the task of a dialog.</summary>
        private Action? _ended;

        public Window() : this(AvaloniaLocator.Current.GetService<Avalonia.Platform.IWindowingPlatform>()?.CreateWindow()) { }
        public Window(Avalonia.Platform.IWindowImpl? impl) : base(impl) { if (impl != null) Hear(impl); }

        private Task<TResult>? ShowCore<TResult>(Window? owner, bool modal)
        {
            if (modal) ArgumentNullException.ThrowIfNull(owner);
            var (before, result) = (_ended, modal ? new TaskCompletionSource<TResult>() : null);
            if (result != null)
            {
                _ended = () => result.TrySetResult((TResult)(_dialogResult ?? default(TResult)!));
                RequestHooks(FerroHooks.Closing);
            }
            bool isOther = s_open.Add(this);
            try { FerroElementBridge.ShowWindow(FerroHandle, owner?.FerroHandle ?? 0, modal); }
            catch
            {
                if (isOther) s_open.Remove(this);
                _ended = before;
                throw;
            }
            FerroStart.Shown(FerroHandle);
            return result?.Task;
        }

        /// <summary>It is shown by something else, as by <see cref="Visual.IsVisible"/>.</summary>
        private void KeepOpen() => s_open.Add(this);

        internal void CloseCore(WindowCloseReason reason, bool isProgrammatic, bool ignoreCancel)
        {
            bool isClosed = false;
            try { isClosed = FerroElementBridge.CloseWindow(FerroHandle, (int)reason, isProgrammatic, ignoreCancel) != 0; }
            // A handler may have thrown when it had closed.
            finally { if (!IsVisible) s_open.Remove(this); }
            if (isClosed) ElementClosed();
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
            foreach (var (name, element) in (_templateScope as NameScope ?? (_templateScope as ChildNameScope)?._inner)?._inner ?? [])
            {
                if (element is not AvaloniaObject { NativeAddress: not 0 and var place }) continue;
                lengths.Add((int)System.Text.Encoding.UTF8.GetBytes(name, names));
                places.Add(place);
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
    }
}
