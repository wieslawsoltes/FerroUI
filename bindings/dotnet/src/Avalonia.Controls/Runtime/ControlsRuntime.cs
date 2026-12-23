#nullable enable
using FerroAbi = FerroUI.Abi.Avalonia_Controls.FerroAbi;

namespace Avalonia.Controls
{
    /// <summary>FerroUI makes the containers of the items, places them and uses them again. What an item is, is known here: FerroUI knows the items by their places.</summary>
    public partial class ItemsControl
    {
        /// <summary>The change of the items FerroUI is being told: it names those that leave by their places in it.</summary>
        internal NotifyCollectionChangedEventArgs? Change;
        /// <summary>How many items FerroUI knows of.</summary>
        private int _told;
        /// <summary>FerroUI is not told of the source yet; and the control is getting another one, which does not say so yet.</summary>
        private bool _isSourceNew, _isSourceChanging;

        internal void OnPresenterChanged() => _childIndexChanged?.Invoke(this, ChildIndexChangedEventArgs.ChildIndexesReset);

        /// <summary>The collection tells the items that go and come before it says that its source is another one.</summary>
        private void OnItemsSourceChanged(IEnumerable? source)
        {
            _isSourceChanging = true;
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

        /// <summary>The list of the items is another one. That of the control itself is told with its first items.</summary>
        private protected virtual void OnItemsViewSourceChanged()
        {
            if (_isSourceChanging) TellSource();
        }

        /// <summary>Gives FerroUI the items of another source.</summary>
        internal void TellSource()
        {
            if (!_isSourceNew) return;
            (_isSourceNew, _isSourceChanging, _told) = (false, false, _items.Count);
            FerroElementBridge.ItemsChanged(FerroHandle, null, _told, ItemsSource is null ? FerroItemList.OfControl : MayHaveElements(ItemsSource) ? FerroItemList.Another : FerroItemList.OfObjects);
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
            if (_isSourceChanging || _items.Count == _told) return;
            (_isSourceNew, _told) = (false, _items.Count);
            FerroElementBridge.ItemsChanged(FerroHandle, null, _told, FerroItemList.Ahead);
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
            if (!_isSourceChanging)
            {
                (_isSourceNew, _told) = (false, _items.Count);
                Tell(this, ref Change, e, _told);
            }
            _childIndexChanged?.Invoke(this, ChildIndexChangedEventArgs.TotalCountChanged);
        }

        /// <summary>An item that is a control is a logical child whether it is shown or not.</summary>
        private void ParentItems(IEnumerable? removed, IEnumerable? added)
        {
            var (gone, came) = (Among.Of<Control>(removed), Among.Of<Control>(added));
            gone.RemoveAll(item => item.Parent != this);
            came.RemoveAll(static item => item.Parent is not null);
            if (gone.Count + came.Count > 0) ChangeBelow(FerroBelow.Logical, gone.Count > 0 ? -1 : int.MaxValue, gone, came);
        }

        /// <summary>The item at an index, or for -1 - n the n-th of those that leave.</summary>
        internal override object? ItemAt(int place) => ItemOf(_items, Change, place);
        internal override IEnumerable? GivenItems => ItemsSource ?? _items;

        internal static object? ItemOf(IList? items, NotifyCollectionChangedEventArgs? told, int place)
        {
            var (among, index) = place >= 0 ? (items, place) : (told?.OldItems, -1 - place);
            return index < among?.Count ? among[index] : null;
        }

        internal override int ElementItemText(int index, FerroRoom<byte> text)
        {
            var item = ItemAt(index);
            using var evaluator = Utils.BindingEvaluator<string?>.TryCreate(TextSearch.GetTextBinding(this) ?? DisplayMemberBinding);
            return FerroElementBridge.Write(TextSearch.GetEffectiveText(item is HeaderedItemsControl { Header: { } header } headered && TextSearch.GetText(headered) is null ? header : item, evaluator), text);
        }

        internal sealed override ulong ElementCreateContainer(int index)
        {
            var item = ItemAt(index);
            NeedsContainerOverride(item, index, out var key);
            var container = CreateContainerForItemOverride(item, index, key);
            // It lives as long as FerroUI may use it again.
            Keep(container);
            return container.FerroHandle;
        }

        internal sealed override unsafe int ElementPrepareContainer(nint place, int index, ref FerroObjectForm kept, FerroRoom<byte> text)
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
            if (!container.Has(DataContextProperty, item)) kept = container.KeepValue(item);
            return item is string said ? FerroElementBridge.Write(said, text) : -1;
        }

        /// <summary>FerroUI gives the container what it shows, as the class of the control does.</summary>
        protected internal virtual void PrepareContainerForItemOverride(Control container, object? item, int index)
        {
            var form = ReferenceEquals(item, container) || container.Has(DataContextProperty, item) ? default : KeepValue(item);
            FerroCalls.PrepareContainer(NativeAddress, container.NativeAddress, form, (item as StyledElement)?.NativeAddress ?? 0, item as string, index);
            // An item of an application may have a header without being an element.
            if (item is IHeadered headered and not AvaloniaObject && container is Primitives.HeaderedContentControl known && !known.IsSet(Primitives.HeaderedContentControl.HeaderProperty))
                known.SetCurrentValue(Primitives.HeaderedContentControl.HeaderProperty, headered.Header);
        }

        internal void Step(Control container, FerroContainer what, int index = -1, int before = -1) => FerroCalls.ContainerStep(NativeAddress, container.NativeAddress, (int)what, index, before);

        protected internal virtual void ClearContainerForItemOverride(Control container) => FerroCalls.ClearContainer(NativeAddress, container.NativeAddress);

        internal sealed override void ElementClearContainer(nint place, bool isReused)
        {
            if (At(place) is not Control container) return;
            ClearContainerForItemOverride(container);
            _containerClearing?.Invoke(this, new(container));
            if (!isReused) LetGo(container);
            FerroElements.Weigh();
        }
    }

    public partial class TopLevel : Avalonia.Layout.ILayoutRoot
    {
        private FerroScreens? _ownScreens;

        private protected override bool IsRootOfFerro => true;

        /// <summary>The styles of the application are around those of every window.</summary>
        internal override Styling.IStyleHost? GetStylingParentCore() => base.GetStylingParentCore() ?? Application.Current;

        double Avalonia.Layout.ILayoutRoot.LayoutScaling => RenderScaling;
        Avalonia.Layout.ILayoutManager Avalonia.Layout.ILayoutRoot.LayoutManager => LayoutManager;
        Avalonia.Layout.Layoutable? Avalonia.Layout.ILayoutRoot.RootVisual => this;

        internal new PresentationSource PresentationSource => (PresentationSource)SourceOf(this);
        public Screens Screens => _screens ??= new Screens(PlatformImpl?.TryGetFeature<Avalonia.Platform.IScreenImpl>() ?? (_ownScreens = new FerroScreens(this)));
        public double RenderScaling => PlatformImpl is { RenderScaling: > 0 and var scaling } ? scaling : FerroNative.GetRenderScaling(FerroHandle);

        public void RequestAnimationFrame(Action<TimeSpan> action) => FerroNative.RequestAnimationFrame(FerroHandle, action);

        /// <summary>The platform of the window, none once it closed.</summary>
        public Avalonia.Platform.ITopLevelImpl? PlatformImpl { get; private set; }

        /// <summary>The popups the platform of a window made that are open: nobody else may know one.</summary>
        private static readonly HashSet<TopLevel> s_popups = new();
        /// <summary>The one the platform of this window made last, until it is said whose it is.</summary>
        private Avalonia.Platform.IPopupImpl? _popupOfPlatform;

        /// <summary>A popup of the platform is that of a root FerroUI made, whose size stays the one it has there; one without a root goes.</summary>
        private void GivePopup(Primitives.PopupRoot? root)
        {
            if (_popupOfPlatform is not { } popup) return;
            _popupOfPlatform = null;
            if (root is null) { popup.Dispose(); return; }
            TopLevel window = root;
            (window.PlatformImpl, var size) = (popup, window.ClientSize);
            s_popups.Add(window);
            Avalonia.Platform.ITopLevelImpl.HeardByTopLevel(popup, window);
            Avalonia.Platform.IWindowBaseImpl.HeardByWindowBase(popup, root);
            window.ClientSize = size;
        }

        internal override void ElementClosed()
        {
            var popup = s_popups.Remove(this) ? PlatformImpl : null;
            PlatformImpl = null;
            popup?.Dispose();
            OnClosed(EventArgs.Empty);
        }
        public static TopLevel? GetTopLevel(Visual? visual) => visual as TopLevel ?? visual?.VisualRoot as TopLevel ?? visual?.FindAncestorOfType<TopLevel>();
    }

    /// <summary>FerroUI shows, moves and closes a window, and says when.</summary>
    public partial class Window
    {
        /// <summary>The windows that are open: one lives until it closes, whoever refers to it.</summary>
        internal static readonly HashSet<Window> s_open = new();

        public Window() : this(AvaloniaLocator.Current.GetService<Avalonia.Platform.IWindowingPlatform>()?.CreateWindow()!) { }

        private void ShowCore(Window? owner)
        {
            FerroElementBridge.ShowWindow(FerroHandle, owner?.FerroHandle ?? 0);
            FerroStart.Shown(FerroHandle);
        }

        public Task<TResult> ShowDialog<TResult>(Window owner)
        {
            ArgumentNullException.ThrowIfNull(owner);
            FerroElementBridge.ShowDialog(FerroHandle, owner.FerroHandle);
            FerroStart.Shown(FerroHandle);
            var result = new TaskCompletionSource<TResult>();
            FerroNative.WhenDialogEnds(FerroHandle, () => result.TrySetResult((TResult)(_dialogResult ?? default(TResult)!)));
            return result.Task;
        }

        /// <summary>It is shown, by whatever that was.</summary>
        private void KeepOpen() => s_open.Add(this);

        internal override void ElementClosed()
        {
            s_open.Remove(this);
            base.ElementClosed();
        }
    }
}

namespace Avalonia.Controls.ApplicationLifetimes
{
    public unsafe partial class ClassicDesktopStyleApplicationLifetime
    {
        private bool _hearsPlatform;

        /// <summary>FerroUI hears of the end of the session from a platform of .NET, too, whether an <see cref="AppBuilder"/> gave it the lifetime or that is started by itself.</summary>
        private void HearPlatform()
        {
            if (_hearsPlatform || AvaloniaLocator.Current.GetService<Avalonia.Platform.IPlatformLifetimeEventsImpl>() is not { } platform) return;
            _hearsPlatform = true;
            platform.ShutdownRequested += (_, e) =>
            {
                byte isCancelled;
                FerroAbi.Check(FerroAbi.ferro_avalonia_classic_desktop_style_application_lifetime_request_shutdown(FerroHandle, (byte)(e.IsOSShutdown ? 1 : 0), &isCancelled));
                e.Cancel = isCancelled != 0;
            };
        }
    }
}

namespace Avalonia.Controls.Templates
{
    /// <summary>A template of FerroUI, as that of a theme. A control it is given to has it there as it is.</summary>
    internal sealed unsafe class FerroTemplate : IControlTemplate
    {
        private readonly FerroOwned _ferro;
        private readonly ulong _place;

        public FerroTemplate(ulong handle, ulong place)
        {
            (_ferro, _place) = (new(handle), place);
            FerroElementBridge.KnowTemplate(this, _ferro);
        }

        public TemplateResult<Control>? Build(TemplatedControl control)
        {
            ulong names;
            if (FerroObjects.Take<Control>(FerroImports.TemplateBuild(_ferro.Handle, control.FerroHandle, &names)) is not { } root) return null;
            var found = new FerroOwned(names);
            return new(root, new TemplatedControl.PartScope(name => FerroImports.NameFind(found.Handle, name)));
        }

        public override bool Equals(object? other) => other is FerroTemplate template && template._place == _place;
        public override int GetHashCode() => _place.GetHashCode();
    }
}

namespace Avalonia.Controls.Primitives
{
    public partial class DateTimePickerPanel
    {
        internal override bool IsOfTemplate => true;
    }

    /// <summary>
    /// The template is applied by FerroUI (<c>Layoutable::apply_template</c>): one of .NET is built here when it asks
    /// for it, one of a theme of FerroUI is its own.
    /// </summary>
    public partial class TemplatedControl
    {
        internal override object? TemplateOf(ulong handle, ulong place) => new Templates.FerroTemplate(handle, place);

        /// <summary>The names in a template of FerroUI: its parts get objects when one is looked for.</summary>
        internal sealed class PartScope(Func<byte[], ulong> find) : INameScope
        {
            public bool IsCompleted => true;
            public void Complete() { }
            public void Register(string name, object element) => throw new InvalidOperationException("The template is complete.");
            public Avalonia.Utilities.SynchronousCompletionAsyncResult<object?> FindAsync(string name) => new(Find(name));
            public object? Find(string name) => FerroObjects.Take<AvaloniaObject>(find(System.Text.Encoding.UTF8.GetBytes(name)));
        }

        /// <summary>Gives FerroUI the root of a template .NET built, and registers the names in it.</summary>
        internal static ulong Built(long scope, StyledElement? child, INameScope? names)
        {
            if (child is null) return 0;
            var (known, parts) = (new List<string>(), new List<object>());
            foreach (var (name, part) in (names as NameScope ?? (names as ChildNameScope)?._inner)?._inner ?? [])
                if (part is AvaloniaObject { NativeAddress: not 0 }) { known.Add(name); parts.Add(part); }
            FerroNative.Check(FerroImports.ScopeFill(scope, string.Join('\0', known), Among.Handles(parts, static part => ((AvaloniaObject)part).FerroHandle)));
            return child.FerroHandle;
        }

        /// <summary>The template is applied.</summary>
        internal sealed override void ElementTemplateApplied()
        {
            var args = new TemplateAppliedEventArgs(_templateScope ?? (Template is null or Templates.FerroTemplate ? new PartScope(name => FerroImports.Part(FerroHandle, name)) : new NameScope()));
            OnApplyTemplate(args);
            RaiseEvent(args);
        }
    }
}
