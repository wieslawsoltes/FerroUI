#nullable enable
using System.Runtime.InteropServices;
using Avalonia.Controls.Documents;
using Avalonia.Controls.Presenters;
using Avalonia.Input.Platform;
using Avalonia.Platform.Storage;

namespace Avalonia.Controls
{
    public partial class Control
    {
        /// <summary>An item that is its own container: its items control gives it nothing to show.</summary>
        internal bool IsOwnContainer;
    }

    public partial class Panel
    {
        internal override bool IsOfTemplate => this is Primitives.DateTimePickerPanel || base.IsOfTemplate;
    }

    /// <summary>FerroUI makes the containers of the items, places them and uses them again. What an item is, is known here: FerroUI knows the items by their places.</summary>
    public partial class ItemsControl
    {
        /// <summary>The change of the items FerroUI is being told: it names those that leave by their places in it.</summary>
        internal NotifyCollectionChangedEventArgs? Change;
        /// <summary>How many items FerroUI knows of.</summary>
        private int _told;
        private bool _isSourceNew, _isSourceChanging, _isAhead;

        public int ItemCount => _items.Count;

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

        internal override bool ElementNeedsContainer(int index, out long recycleKey)
        {
            bool needs = NeedsContainerOverride(ItemAt(index), index, out var key);
            recycleKey = FerroElementBridge.TemplateId(key);
            return needs;
        }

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

        double Avalonia.Layout.ILayoutRoot.LayoutScaling => RenderScaling;
        Avalonia.Layout.ILayoutManager Avalonia.Layout.ILayoutRoot.LayoutManager => LayoutManager;
        Avalonia.Layout.Layoutable? Avalonia.Layout.ILayoutRoot.RootVisual => this;

        internal Avalonia.Layout.ILayoutManager LayoutManager => _layoutManager ??= new Avalonia.Layout.FerroLayoutManager(this);
        public Screens Screens => _screens ??= new Screens(PlatformImpl?.TryGetFeature<Avalonia.Platform.IScreenImpl>() ?? (_ownScreens = new FerroScreens(this)));
        public double RenderScaling => PlatformImpl is { RenderScaling: > 0 and var scaling } ? scaling : FerroNative.GetRenderScaling(FerroHandle);

        public void RequestAnimationFrame(Action<TimeSpan> action) => FerroNative.RequestAnimationFrame(FerroHandle, action);
        public static TopLevel? GetTopLevel(Visual? visual) => visual as TopLevel ?? visual?.VisualRoot as TopLevel ?? visual?.FindAncestorOfType<TopLevel>();
    }

    /// <summary>The clipboards of the window of FerroUI for one without a platform in .NET, and those of such a platform for the controls of FerroUI.</summary>
    internal static unsafe partial class FerroClipboards
    {
        internal static IClipboard? Of(TopLevel window, ClipboardType type) => !FerroImports.HasClipboard(window.FerroHandle, (int)type) ? null
            : new FerroClipboard(() => window.FerroHandle) { Among = type == ClipboardType.Default ? 0 : (int)FerroAsks.OfPrimarySelection };

        internal static void Own(TopLevel window) => FerroNative.Check(FerroImports.OwnClipboards(window.FerroHandle));
        private static bool Has(TopLevel window, int type) => window.TryGetClipboard((ClipboardType)type) != null;

        private static void Ask(TopLevel window, int type, int asked, long data, byte* formats, long length, long question)
            => FerroGiven.Ask(window.TryGetClipboard((ClipboardType)type)!, (FerroAsks)asked, FerroData.Of(new(data, new ReadOnlySpan<byte>(formats, (int)length).ToArray())), question);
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
            bool isOther = s_open.Add(this);
            try { FerroElementBridge.ShowWindow(FerroHandle, owner?.FerroHandle ?? 0, modal); }
            catch
            {
                if (isOther) s_open.Remove(this);
                throw;
            }
            FerroStart.Shown(FerroHandle);
            if (!modal) return null;
            var result = new TaskCompletionSource<TResult>();
            FerroNative.WhenDialogEnds(FerroHandle, () => result.TrySetResult((TResult)(_dialogResult ?? default(TResult)!)));
            return result.Task;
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

        internal override ulong ElementBuildTemplate(object? template, long scope)
        {
            if (scope == 0 && template != null) return base.ElementBuildTemplate(template, scope);
            var result = (template as Templates.IControlTemplate)?.Build(this);
            (_templateChild, _templateScope) = (result?.Result, result?.NameScope);
            if (_templateChild is not { } child) return 0;
            var parts = ((_templateScope as NameScope ?? (_templateScope as ChildNameScope)?._inner)?._inner ?? []).Where(static part => part.Value is AvaloniaObject { NativeAddress: not 0 }).ToArray();
            FerroNative.Check(FerroImports.ScopeFill(scope, string.Join('\0', parts.Select(static part => part.Key)), Array.ConvertAll(parts, static part => ((AvaloniaObject)part.Value).FerroHandle)));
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
