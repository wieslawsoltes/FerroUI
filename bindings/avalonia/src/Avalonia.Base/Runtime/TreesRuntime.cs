#nullable enable
// The trees of the elements are those of FerroUI (managed_trees.rs): .NET reads who is above an element and who is below it where FerroUI has that
// (FerroTrees), and has a list of who is below it only where somebody asks for one. FerroUI tells what happens in a tree to the elements whose class
// overrides the member for that, and to those with a handler for it.
using System.Collections;
using System.Collections.Specialized;
using System.Diagnostics.CodeAnalysis;
using Avalonia.Collections;
using FerroAbi = FerroUI.Abi.Avalonia_Base.FerroAbi;

namespace Avalonia
{
    /// <summary>What an element has above it, and what an items control shows its items with.</summary>
    internal enum FerroTree { Parent, VisualParent, TemplatedParent, InheritanceParent, LogicalRoot, VisualRoot, InteractiveParent, ItemsPresenter, ItemsPanel }

    /// <summary>The lists of what an element has: those below it, the children of a panel, which are in both of these, the columns and rows of a grid, and the
    /// inlines of a text. Then what FerroUI has of a control beside its children: the commands of a command bar as .NET has them, those it shows and those in its
    /// overflow, the popups that are open in a window, and the pages of a navigation page and those over all.</summary>
    internal enum FerroBelow { Logical, Visual, Panel, Columns, Rows, Inlines, Primary, Secondary, Shown, Overflow, Popups, Pages, Modals }

    /// <summary>The ways through a tree.</summary>
    internal enum FerroWalk { LogicalAncestors, VisualAncestors, LogicalDescendants, VisualDescendants }

    public partial class AvaloniaObject
    {
        /// <summary>The object at an address, none for 0. An element FerroUI made gets its object when somebody comes to it.</summary>
        internal static unsafe AvaloniaObject? At(nint place)
            => place == 0 ? null : Unsafe.As<AvaloniaObject>(FerroElementBridge.ObjectOf(FerroTrees.Record(place)->Data)) ?? FerroObjects.Take<AvaloniaObject>(FerroImports.HandleAt((void*)place));

        /// <summary>What this object has above it. One that has no other reference does not live for those below it.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private protected unsafe AvaloniaObject? Above(FerroTree what)
        {
            if (!FerroNative.IsUiThread) VerifyAccess();
            nint above = _address == 0 ? 0 : what == FerroTree.VisualParent ? FerroTrees.VisualParent(_address) : what == FerroTree.Parent ? FerroTrees.Parent(_address)
                : what == FerroTree.TemplatedParent ? FerroTrees.TemplatedParent(_address) : (nint)FerroImports.Above((void*)_address, (int)what);
            // Nothing is above a root but what .NET put it into: FerroUI has a window in a host.
            return above != 0 && FerroTrees.Record(above)->Class == 0 && what is FerroTree.Parent or FerroTree.VisualParent or FerroTree.InteractiveParent && this is ILogicalRoot ? null : At(above);
        }

        private protected unsafe void PutBelow(FerroTree what, AvaloniaObject? parent)
        {
            FerroCalls.TreeParent((void*)Address, (int)what, (void*)(parent?._address ?? 0));
            GC.KeepAlive(parent);
        }

        /// <summary>Makes a change of a list in FerroUI, at a place some go and then others come.</summary>
        internal unsafe void ChangeBelow(FerroBelow which, int at, IList? gone, IList? came)
        {
            int count = (gone?.Count ?? 0) + (came?.Count ?? 0);
            Span<nint> places = count <= 64 ? stackalloc nint[count] : new nint[count];
            int left = Fill(gone, places), added = Fill(came, places[left..]);
            fixed (nint* first = places) FerroCalls.TreeChange((void*)Address, (int)which, at, (void**)first, left, (void**)(first + left), added);
            GC.KeepAlive((gone, came));
            if (left != 0) FerroElements.Weigh();

            static int Fill(IList? objects, Span<nint> places)
            {
                int filled = 0;
                for (int i = 0; i < objects?.Count; i++) if (objects[i] is AvaloniaObject { _address: not 0 and var place }) places[filled++] = place;
                s_hasOthers |= filled < (objects?.Count ?? 0);
                return filled;
            }
        }

        internal unsafe void MoveBelow(FerroBelow which, int from, int count, int to) => FerroCalls.TreeMove((void*)Address, (int)which, from, count, to);

        /// <summary>The objects of what is below this one, from a place in the list on.</summary>
        internal unsafe AvaloniaObject?[] Below(FerroBelow which, int from = 0, int count = int.MaxValue)
        {
            if (!FerroNative.IsUiThread) VerifyAccess();
            FerroSharedRing.FlushIfPending();
            count = Math.Min(count, CountBelow(which) - from);
            if (count <= 0) return [];
            var children = count <= 64 ? stackalloc TreeChild[count] : new TreeChild[count];
            fixed (TreeChild* first = children) FerroImports.TreeChildren((void*)_address, (int)which, from, first, count);
            var found = new AvaloniaObject?[count];
            for (int i = 0; i < count; i++) found[i] = At((nint)children[i].Place);
            return found;
        }

        private protected T[] Below<T>(FerroBelow which) where T : AvaloniaObject => Array.ConvertAll(Below(which), static one => (T)one!);
        internal unsafe int CountBelow(FerroBelow which) => _address == 0 ? 0 : FerroImports.TreeChildren((void*)_address, (int)which, 0, null, 0);

        /// <summary>Somebody has children that are no elements, which only the lists of .NET have.</summary>
        private static bool s_hasOthers;

        /// <summary>A child of this object where FerroUI has it, null after the last. Children that changed since the first one was asked for are as a list of .NET that did.</summary>
        internal unsafe AvaloniaObject? Child(bool isVisual, uint at, ref uint version)
        {
            if (!FerroNative.IsUiThread) VerifyAccess();
            if (at == 0) FerroChanges.TakeIfPending();
            var list = _address == 0 ? null : isVisual ? FerroTrees.VisualChildren(_address) : FerroTrees.LogicalChildren(_address);
            if (list == null) return null;
            if (at == 0) version = list->Version;
            else if (version != list->Version) throw new InvalidOperationException("Collection was modified; enumeration operation may not execute.");
            return at < list->Count ? At(FerroTrees.Child(list, at)) : null;
        }

        /// <summary>The elements on a way through a tree, each before those below it. An application has classes of its own with a parent and children, which are no elements.</summary>
        internal static IEnumerable<T> Walk<T>(T from, FerroWalk how, bool andSelf) where T : class
        {
            if (andSelf) yield return from;
            for (object? at = from; how <= FerroWalk.VisualAncestors && (at = Over(at, how)) != null;) yield return Unsafe.As<T>(at);
            if (how == FerroWalk.LogicalDescendants && (s_hasOthers || from is not AvaloniaObject))
                foreach (var one in ((ILogical)from).LogicalChildren) foreach (var below in Walk(Unsafe.As<T>(one), how, true)) yield return below;
            else if (how > FerroWalk.VisualAncestors)
                // The children of an element are asked for when the walk goes on after it.
                for (var way = new List<(AvaloniaObject Of, uint Next, uint Version)> { (Unsafe.As<AvaloniaObject>(from), 0, 0) }; way.Count != 0;)
                {
                    ref var last = ref CollectionsMarshal.AsSpan(way)[^1];
                    if (last.Of.Child(how == FerroWalk.VisualDescendants, last.Next++, ref last.Version) is not { } one) { way.RemoveAt(way.Count - 1); continue; }
                    way.Add((one, 0, 0));
                    yield return Unsafe.As<T>(one);
                }
        }

        private static object? Over(object one, FerroWalk how) => how == FerroWalk.VisualAncestors ? Unsafe.As<Visual>(one).VisualParent : ((ILogical)one).LogicalParent;

        /// <summary>The first of a type on a way that is wanted. FerroUI finds one of its classes below another itself: no other element is seen here.</summary>
        internal static unsafe T? Find<T>(object? from, FerroWalk how, bool andSelf, Predicate<T>? wanted = null) where T : class
        {
            if (andSelf && from is T self && wanted?.Invoke(self) != false) return self;
            while (how <= FerroWalk.VisualAncestors && from != null) if ((from = Over(from, how)) is T above && wanted?.Invoke(above) != false) return above;
            if (from is null) return null;
            if (wanted is null && (how == FerroWalk.VisualDescendants || !s_hasOthers) && from is AvaloniaObject { NativeAddress: var address } && typeof(T).IsAssignableTo(typeof(AvaloniaObject)) && FerroClasses.Of(typeof(T)) is var type && FerroClasses.ClassOf(type) == typeof(T))
                return At((nint)FerroImports.TreeFind((void*)address, how == FerroWalk.VisualDescendants, (void*)type)) as T;
            foreach (var one in Walk(from, how, false)) if (one is T known && wanted?.Invoke(known) != false) return known;
            return null;
        }
    }

    /// <summary>Ties a list of .NET to what is below an element of FerroUI. A change of the list is made there; one FerroUI makes is taken from there where the
    /// list <see cref="Follow">follows</see> it.</summary>
    internal sealed class ChildrenLink<T> where T : class
    {
        private readonly StyledElement _owner;
        private readonly FerroBelow _which;
        /// <summary>The next change of the list comes from FerroUI.</summary>
        private bool _isTaking;
        private bool _isFollowing;
        /// <summary>FerroUI makes a change of the list, and tells it again.</summary>
        private bool _isGiving;
        private int _told;

        internal AvaloniaList<T> List { get; }

        internal ChildrenLink(StyledElement owner, FerroBelow which, AvaloniaList<T> list)
        {
            (_owner, _which, List) = (owner, which, list);
            list.CollectionChanged += OnChanged;
        }

        /// <summary>The list as its owner gives it: that of an element FerroUI made, or of one in a template, may have changed in FerroUI.</summary>
        internal static TList Of<TList>([NotNull] ref ChildrenLink<T>? link, StyledElement owner, FerroBelow which) where TList : AvaloniaList<T>, new()
        {
            link ??= new(owner, which, new TList());
            if (!link._isFollowing && owner.IsOfTemplate)
            {
                if (which == FerroBelow.Panel) link.Follow();
                else link.Read();
            }
            return (TList)link.List;
        }

        /// <summary>A list of all that is below an element, whoever puts it there. <paramref name="heard"/> hears its changes, with those that are there first.</summary>
        internal static AvaloniaList<T> OfAll(out ChildrenLink<T> link, StyledElement owner, FerroBelow which, NotifyCollectionChangedEventHandler? heard = null)
        {
            link = new(owner, which, new AvaloniaList<T> { ResetBehavior = ResetBehavior.Remove });
            var list = link.List;
            list.CollectionChanged += heard;
            link.Follow();
            return list;
        }

        /// <summary>Gives the owner another list, or none.</summary>
        internal static void Put(ref ChildrenLink<T>? link, StyledElement owner, FerroBelow which, AvaloniaList<T>? list)
        {
            if (ReferenceEquals(link?.List, list)) return;
            if (link != null) link.List.CollectionChanged -= link.OnChanged;
            link = list is null ? null : new(owner, which, list);
            owner.ChangeBelow(which, 0, owner.Below(which), list);
            if (which == FerroBelow.Inlines && list is { Count: > 0 }) link!.Follow();
        }

        /// <summary>FerroUI changes the children too.</summary>
        internal unsafe void Follow()
        {
            if (_isFollowing) return;
            _isFollowing = true;
            Read();
            FerroNative.Check(FerroImports.TreeWatch((void*)_owner.NativeAddress, (int)_which));
        }

        /// <summary>FerroUI has made a change, or is making one of the list.</summary>
        internal void Told(int at, int removed, int added)
        {
            _told++;
            if (_isGiving) return;
            if (at < 0 || List.Count - removed + added != _owner.CountBelow(_which)) Read();
            else Replace(at, removed, _owner.Below(_which, at, added).OfType<T>().ToList());
        }

        private void Replace(int at, int removed, List<T> came)
        {
            int told = _told;
            if (removed > 0) Take(() => List.RemoveRange(at, removed));
            // A handler that heard of it changed the list again.
            if (told != _told) Read();
            else if (came.Count > 0) Take(() => List.InsertRange(at, came));
        }

        private void Take(Action change)
        {
            _isTaking = true;
            try { change(); }
            finally { _isTaking = false; }
        }

        /// <summary>Makes the list the one FerroUI has: what differs goes, from the first to the last, and comes again. What is no element is in the list only.</summary>
        private void Read()
        {
            var now = _owner.Below(_which).OfType<T>().ToList();
            for (int i = 0; i < List.Count; i++) if (List[i] is not AvaloniaObject) now.Insert(Math.Min(i, now.Count), List[i]);
            int least = Math.Min(List.Count, now.Count), at = 0, end = 0;
            while (at < least && ReferenceEquals(List[at], now[at])) at++;
            while (end < least - at && ReferenceEquals(List[^(end + 1)], now[^(end + 1)])) end++;
            Replace(at, List.Count - at - end, now.GetRange(at, now.Count - at - end));
        }

        private void OnChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            // What a handler changes after this is a change of its own.
            if (_isTaking) { _isTaking = false; return; }
            var (wasGiving, told, isMove) = (_isGiving, _told, e.Action == NotifyCollectionChangedAction.Move);
            var (gone, came) = (e.OldItems is { Count: > 0 }, e.NewItems is { Count: > 0 });
            _isGiving = true;
            try
            {
                if (isMove) _owner.MoveBelow(_which, PlaceOf(e.OldStartingIndex), e.OldItems!.Count, PlaceOf(e.NewStartingIndex));
                else _owner.ChangeBelow(_which, PlaceOf(came ? e.NewStartingIndex : e.OldStartingIndex), e.OldItems, e.NewItems);
            }
            // FerroUI refused it: a handler of those that went may have put in the ones that come.
            catch when (!wasGiving) { _isGiving = false; Read(); throw; }
            finally { _isGiving = wasGiving; }
            // FerroUI has no inlines beside a text that is set later.
            if (_which == FerroBelow.Inlines) Follow();
            // A handler that heard of the change made others.
            if (!wasGiving && _told - told > (gone ? 1 : 0) + (came && !isMove ? 1 : 0)) Read();
        }

        /// <summary>The place in FerroUI: what is no element is not there.</summary>
        private int PlaceOf(int index) => typeof(Visual).IsAssignableFrom(typeof(T)) ? index : index - List.Take(index).Count(static one => one is not AvaloniaObject);
    }

    public partial class StyledElement
    {
        private bool IsInLogicalTree => _address != 0 && FerroTrees.IsInLogicalTree(_address);
        /// <summary>FerroUI made this element, or a template of its control, whose parts it writes to.</summary>
        internal virtual bool IsOfTemplate => _isOfFerro || TemplatedParent != null;
        public bool IsInitialized => _address != 0 && FerroTrees.IsInitialized(_address);
        bool ILogical.IsAttachedToLogicalTree => IsInLogicalTree;

        public StyledElement? Parent => Unsafe.As<StyledElement>(Above(FerroTree.Parent));
        ILogical? ILogical.LogicalParent => Parent;
        public AvaloniaObject? TemplatedParent { get => Above(FerroTree.TemplatedParent); internal set => PutBelow(FerroTree.TemplatedParent, value); }

        /// <summary>Gives the element a logical parent, or none.</summary>
        internal void SetLogicalParent(StyledElement? parent)
        {
            if (parent != null && Parent is { } before && before != parent) throw new InvalidOperationException("The Control already has a parent.");
            PutBelow(FerroTree.Parent, parent);
        }

        void ISetLogicalParent.SetParent(ILogical? parent) => SetLogicalParent(parent as StyledElement);
        void ILogical.NotifyAttachedToLogicalTree(LogicalTreeAttachmentEventArgs e) => Notify(true, e);
        void ILogical.NotifyDetachedFromLogicalTree(LogicalTreeAttachmentEventArgs e) => Notify(false, e);
        private unsafe void Notify(bool isAttached, LogicalTreeAttachmentEventArgs e)
            => FerroCalls.TreeNotify((void*)Address, isAttached, (void*)((AvaloniaObject)e.Root).NativeAddress, (void*)((e.Parent as AvaloniaObject)?.NativeAddress ?? 0));

        // ---- who is below it ----

        /// <summary>What this element shows without a value that says so, as the containers of the items: one, or a list.</summary>
        private object? _kept;

        /// <summary>The element that .NET made around this one, which keeps it where FerroUI made it: what it has of .NET, as handlers and children, is there as long.</summary>
        private unsafe StyledElement? Around => FerroElementBridge.ElementOfData(FerroImports.OwnerOf((void*)NativeAddress)) as StyledElement;

        /// <summary>Whether another element is around this one by now, which keeps it from then on, or none: its template is gone. That it is in no tree does not
        /// say so, as its owner may be in none either.</summary>
        private bool LeavesFor(StyledElement owner)
        {
            var around = Around;
            if (around != owner) around?.Keep(this);
            return around is null ? !FerroTrees.IsInLogicalTree(_address) && !FerroTrees.IsInVisualTree(_address) : around != owner;
        }

        /// <summary>The object of an element FerroUI holds lives as long as this one.</summary>
        internal void Keep(object? element)
        {
            if (element is null) return;
            if (_kept is List<object> many) many.Add(element);
            else _kept = _kept is null ? element : new List<object>(4) { _kept, element };
        }

        internal void LetGo(object? element)
        {
            if (element is null) return;
            if (ReferenceEquals(_kept, element)) _kept = null;
            else if (_kept is List<object> many && many.FindLastIndex(one => ReferenceEquals(one, element)) is >= 0 and var at)
            {
                many[at] = many[^1];
                many.RemoveAt(many.Count - 1);
            }
        }

        private protected override void ElementValueChanged(object? before, object? now)
        {
            Keep(now);
            LetGo(before);
            if (before != null) FerroElements.Weigh();
        }

        IAvaloniaReadOnlyList<ILogical> ILogical.LogicalChildren => LogicalChildren;
        protected internal IAvaloniaList<ILogical> LogicalChildren
            => _extra?.LogicalLink?.List ?? ChildrenLink<ILogical>.OfAll(out Extra.LogicalLink, this, FerroBelow.Logical, LogicalChildrenCollectionChanged);

        /// <summary>The children in the list are those of this element in FerroUI by now, but for what is no element.</summary>
        protected virtual void LogicalChildrenCollectionChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            foreach (var gone in e.OldItems ?? Array.Empty<object>()) if (gone is not StyledElement && gone is ILogical { LogicalParent: var parent } and ISetLogicalParent child && parent == this) child.SetParent(null);
            foreach (var came in e.NewItems ?? Array.Empty<object>()) if (came is not StyledElement && came is ISetLogicalParent child && (came as ILogical)?.LogicalParent is null) child.SetParent(this);
        }

        internal override void ElementChildrenChanged(int which, int at, int removed, int added)
        {
            if (which == (int)FerroBelow.Logical) _extra?.LogicalLink?.Told(at, removed, added);
        }

        /// <summary>Puts an element among the logical children, or takes it away, without a list of them.</summary>
        internal void AddLogicalChild(StyledElement child) => ChangeBelow(FerroBelow.Logical, int.MaxValue, null, new[] { child });
        internal void RemoveLogicalChild(StyledElement child) => ChangeBelow(FerroBelow.Logical, -1, new[] { child }, null);

        // ---- what happens in the trees ----

        private protected void HearTrees() => RequestHooks(FerroHandle, FerroHooks.Trees);
        private protected override void OnPlacesRequested() => RequestHooks(FerroHandle, FerroHooks.Places);

        internal override void ElementTree(int what, nint one, nint other, nint source)
        {
            switch (what)
            {
                case 0 or 1 when At(one) is ILogicalRoot root:
                    var e = new LogicalTreeAttachmentEventArgs(root, At(source) as ILogical ?? this, At(other) as ILogical);
                    if (what == 0) OnAttachedToLogicalTree(e); else OnDetachedFromLogicalTree(e);
                    (what == 0 ? _extra?.AttachedToLogicalTree : _extra?.DetachedFromLogicalTree)?.Invoke(this, e);
                    break;
                case 4: OnInitialized(); break;
                case 5: RaisePropertyChanged(ParentProperty, (At(one) as StyledElement)!, (At(other) as StyledElement)!); break;
                case 7: RaisePropertyChanged(TemplatedParentProperty, At(one)!, At(other)!); break;
            }
        }

        /// <summary>FerroUI gives an element its theme and its styles when it comes into the tree, and again before a layout.</summary>
        public unsafe bool ApplyStyling()
        {
            if (InitCount > 0) return false;
            byte applied;
            FerroElementBridge.Enter();
            try { FerroNative.Check(FerroAbi.ferro_styled_element_apply_styling(FerroHandle, &applied)); }
            finally { FerroElementBridge.Leave(); }
            return true;
        }

        /// <summary>The count is FerroUI's: an element that comes into the tree meanwhile gets its styles at the end.</summary>
        public virtual void BeginInit() => InitCount++;

        public virtual void EndInit()
        {
            if (InitCount == 0) throw new InvalidOperationException("EndInit called without matching BeginInit.");
            if (--InitCount != 0) return;
            if (IsInLogicalTree) ApplyStyling();
            InitializeIfNeeded();
        }

        protected unsafe void InitializeIfNeeded()
        {
            if (InitCount == 0 && !IsInitialized) FerroCalls.Initialized((void*)Address);
        }

        protected virtual void OnInitialized() => _extra?.Initialized?.Invoke(this, EventArgs.Empty);

        private protected override void OnTaken()
        {
            base.OnTaken();
            if (Around is { } owner)
            {
                if (owner._kept is List<object> { Count: >= 16 and var count } many && System.Numerics.BitOperations.IsPow2(count))
                    many.RemoveAll(one => one is StyledElement { _isOfFerro: true } part && part.LeavesFor(owner));
                owner.Keep(this);
            }
            _name = FerroNative.GetString(FerroHandle, NameProperty.FerroPropertyId) is { Length: > 0 } name ? name : null;
        }
    }

    public partial class Visual
    {
        internal Visual? VisualParent => Unsafe.As<Visual>(Above(FerroTree.VisualParent));
        protected internal Visual? VisualRoot => Unsafe.As<Visual>(Above(FerroTree.VisualRoot));
        public bool IsEffectivelyVisible => FerroTrees.IsEffectivelyVisible(Address);

        /// <summary>Whether FerroUI draws the element from the right, as its parent does not or the other way round.</summary>
        public bool HasMirrorTransform { get => FerroTrees.HasMirrorTransform(Address) && !BypassFlowDirectionPolicies; protected set { } }

        /// <summary>The direction of the element or of its parent is another one, which FerroUI draws it with.</summary>
        protected internal virtual unsafe void InvalidateMirrorTransform()
        {
            FerroSharedRing.FlushIfPending();
            FerroNative.Check(FerroImports.Mirror((void*)Address));
        }

        protected internal IAvaloniaList<Visual> VisualChildren => _extra?.VisualLink?.List ?? ChildrenLink<Visual>.OfAll(out Extra.VisualLink, this, FerroBelow.Visual);
        internal IEnumerable<Visual> EachVisual()
        {
            uint version = 0;
            for (uint i = 0; Child(true, i, ref version) is { } one; i++) yield return Unsafe.As<Visual>(one);
        }

        internal override void ElementChildrenChanged(int which, int at, int removed, int added)
        {
            if (which == (int)FerroBelow.Visual) _extra?.VisualLink?.Told(at, removed, added);
            else base.ElementChildrenChanged(which, at, removed, added);
        }

        internal override void ElementTree(int what, nint one, nint other, nint source)
        {
            switch (what)
            {
                case 2: OnAttachedToVisualTreeCore(new(At(other) as Visual, SourceOf(At(one) as Visual ?? this))); break;
                case 3: OnDetachedFromVisualTreeCore(new(At(other) as Visual, SourceOf(At(one) as Visual ?? this))); break;
                case 6: OnVisualParentChanged((At(one) as Visual)!, (At(other) as Visual)!); break;
                default: base.ElementTree(what, one, other, source); break;
            }
        }

        protected virtual void OnAttachedToVisualTreeCore(VisualTreeAttachmentEventArgs e)
        {
            OnAttachedToVisualTree(e);
            _extra?.AttachedToVisualTree?.Invoke(this, e);
        }

        protected virtual void OnDetachedFromVisualTreeCore(VisualTreeAttachmentEventArgs e)
        {
            OnDetachedFromVisualTree(e);
            _extra?.DetachedFromVisualTree?.Invoke(this, e);
        }

        protected virtual void OnVisualParentChanged(Visual oldParent, Visual newParent)
        {
            InvalidateMirrorTransform();
            RaisePropertyChanged(VisualParentProperty, oldParent, newParent);
        }
    }
}
