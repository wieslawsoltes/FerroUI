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

        /// <summary>The collection tells the items that go and come before it says that its source is another one.</summary>
        private void OnItemsSourceChanged(IEnumerable? source)
        {
            _isSourceNew = _isSourceChanging = true;
            try { _items.SetItemsSource(source); }
            finally { _isSourceChanging = false; }
        }

        private void OnItemTemplateChanged(bool isTemplate)
        {
            if (ItemTemplate != null && DisplayMemberBinding != null) throw new InvalidOperationException("Cannot set both DisplayMemberBinding and ItemTemplate.");
            if (isTemplate) return;
            _displayMemberItemTemplate = null;
            var template = GetEffectiveItemTemplate();
            FerroCalls.MemberTemplate(NativeAddress, FerroElementBridge.TemplateId(template), KeepValue(template));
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
            FerroElementBridge.ItemsChanged(FerroHandle, null, _items.TryGetInitializedSource() is null ? -1 : _told);
        }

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
            FerroCalls.PrepareContainer(NativeAddress, container.NativeAddress, form, (item as StyledElement)?.NativeAddress ?? 0, item as string, index);
            // An item of an application may have a header without being an element.
            if (item is IHeadered headered and not AvaloniaObject && container is Primitives.HeaderedContentControl known && !known.IsSet(Primitives.HeaderedContentControl.HeaderProperty))
                known.SetCurrentValue(Primitives.HeaderedContentControl.HeaderProperty, headered.Header);
        }

        internal void Step(Control container, FerroContainer what, int index = -1, int before = -1) => FerroCalls.ContainerStep(NativeAddress, container.NativeAddress, (int)what, index, before);

        protected internal virtual void ClearContainerForItemOverride(Control container) => FerroCalls.ClearContainer(NativeAddress, container.NativeAddress);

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

        double Avalonia.Layout.ILayoutRoot.LayoutScaling => RenderScaling;
        Avalonia.Layout.ILayoutManager Avalonia.Layout.ILayoutRoot.LayoutManager => LayoutManager;
        Avalonia.Layout.Layoutable? Avalonia.Layout.ILayoutRoot.RootVisual => this;

        internal Avalonia.Layout.ILayoutManager LayoutManager => _layoutManager ??= new Avalonia.Layout.FerroLayoutManager(this);
        public Screens Screens => _screens ??= new Screens(Feature<Avalonia.Platform.IScreenImpl>() ?? (_ownScreens = new FerroScreens(this)));
        public double RenderScaling => PlatformImpl is { RenderScaling: > 0 and var scaling } ? scaling : FerroNative.GetRenderScaling(FerroHandle);

        public void RequestAnimationFrame(Action<TimeSpan> action) => FerroNative.RequestAnimationFrame(FerroHandle, action);
        public static TopLevel? GetTopLevel(Visual? visual) => visual as TopLevel ?? visual?.VisualRoot as TopLevel ?? visual?.FindAncestorOfType<TopLevel>();
    }

    /// <summary>FerroUI shows, moves and closes a window, and says when.</summary>
    public partial class Window
    {
        /// <summary>The windows that are open: one lives until it closes, whoever refers to it.</summary>
        private static readonly HashSet<Window> s_open = new();

        public Window() : this(AvaloniaLocator.Current.GetService<Avalonia.Platform.IWindowingPlatform>()?.CreateWindow()!) { }

        private Task<TResult>? ShowCore<TResult>(Window? owner, bool modal)
        {
            if (modal) ArgumentNullException.ThrowIfNull(owner);
            FerroElementBridge.ShowWindow(FerroHandle, owner?.FerroHandle ?? 0, modal);
            FerroStart.Shown(FerroHandle);
            if (!modal) return null;
            var result = new TaskCompletionSource<TResult>();
            FerroNative.WhenDialogEnds(FerroHandle, () => result.TrySetResult((TResult)(_dialogResult ?? default(TResult)!)));
            return result.Task;
        }

        /// <summary>However it is shown, as by <see cref="Visual.IsVisible"/>.</summary>
        private void OnIsVisibleChanged(bool now) { if (now) s_open.Add(this); }

        internal override void ElementClosed()
        {
            s_open.Remove(this);
            OnClosed(EventArgs.Empty);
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
