#nullable enable
// The trees of the elements are those of FerroUI (managed_trees.rs): an element of .NET asks who is above it, and has a list of who is below it only where
// somebody asks for one. FerroUI tells what happens in a tree to the elements whose class overrides the member for that, and to those with a handler for it.
using System.Collections.Specialized;
using Avalonia.Collections;
using FerroAbi = FerroUI.Abi.Avalonia_Base.FerroAbi;

namespace Avalonia
{
    /// <summary>What an element has above it.</summary>
    internal enum FerroTree { Parent, VisualParent, TemplatedParent, InheritanceParent, LogicalRoot, VisualRoot, InteractiveParent }

    /// <summary>The lists of what an element has: those below it, the children of a panel, which are in both of these, the columns and rows of a grid, and the
    /// inlines of a text.</summary>
    internal enum FerroBelow { Logical, Visual, Panel, Columns, Rows, Inlines }

    /// <summary>The ways through the trees, as <c>managed_trees.rs</c> numbers them.</summary>
    internal enum FerroWalk { LogicalAncestors, VisualAncestors, LogicalDescendants, VisualDescendants }

    public partial class AvaloniaObject
    {
        /// <summary>What this object has above it. One that has no other reference does not live for those below it.</summary>
        private protected unsafe AvaloniaObject? Above(FerroTree what)
        {
            if (!FerroNative.IsUiThread) VerifyAccess();
            if (_address == 0) return null;
            nint data = FerroImports.Above((void*)_address, (int)what);
            if (data == 0) return null;
            return FerroElementBridge.ElementOfData(data) is AvaloniaObject known ? known : MakeAbove(what);
        }

        /// <summary>An element FerroUI made gets its object when somebody comes to it from below.</summary>
        [MethodImpl(MethodImplOptions.NoInlining)]
        private unsafe AvaloniaObject? MakeAbove(FerroTree what) => FerroObjects.Take<AvaloniaObject>(FerroImports.AboveHandle((void*)_address, (int)what));

        /// <summary>The object at an address FerroUI gave.</summary>
        internal static unsafe AvaloniaObject? At(nint place)
        {
            nint data = FerroImports.DataAt((void*)place);
            if (data == 0) return null;
            return FerroElementBridge.ElementOfData(data) is AvaloniaObject known ? known : FerroObjects.Take<AvaloniaObject>(FerroImports.HandleAt((void*)place));
        }

        private protected unsafe void PutBelow(FerroTree what, AvaloniaObject? parent)
        {
            FerroElementBridge.Enter();
            try { FerroNative.Check(FerroImports.TreeParent((void*)Address, (int)what, (void*)(parent?._address ?? 0))); }
            finally { FerroElementBridge.Leave(); }
            GC.KeepAlive(parent);
        }

        /// <summary>Makes a change of a list in FerroUI, at a place some go and then others come.</summary>
        internal unsafe void ChangeBelow(FerroBelow which, int at, System.Collections.IList? gone, System.Collections.IList? came)
        {
            int count = (gone?.Count ?? 0) + (came?.Count ?? 0);
            Span<nint> places = count <= 64 ? stackalloc nint[count] : new nint[count];
            int left = Fill(gone, places), added = Fill(came, places[left..]);
            FerroElementBridge.Enter();
            try { fixed (nint* first = places) FerroNative.Check(FerroImports.TreeChange((void*)Address, (int)which, at, (void**)first, left, (void**)(first + left), added)); }
            finally { FerroElementBridge.Leave(); }
            GC.KeepAlive(gone);
            GC.KeepAlive(came);
            if (left != 0) FerroElements.Weigh();

            static int Fill(System.Collections.IList? objects, Span<nint> places)
            {
                int filled = 0;
                for (int i = 0; i < objects?.Count; i++) if (objects[i] is AvaloniaObject { _address: not 0 and var place }) places[filled++] = place;
                return filled;
            }
        }

        internal unsafe void MoveBelow(FerroBelow which, int from, int count, int to)
        {
            FerroElementBridge.Enter();
            try { FerroNative.Check(FerroImports.TreeMove((void*)Address, (int)which, from, count, to)); }
            finally { FerroElementBridge.Leave(); }
        }

        /// <summary>The objects of what is below this one, from a place in the list on.</summary>
        internal unsafe AvaloniaObject?[] Below(FerroBelow which, int from = 0, int count = int.MaxValue)
        {
            if (!FerroNative.IsUiThread) VerifyAccess();
            if (_address == 0) return [];
            FerroSharedRing.FlushIfPending();
            count = Math.Min(count, FerroImports.TreeChildren((void*)_address, (int)which, 0, null, 0) - from);
            if (count <= 0) return [];
            var children = count <= 64 ? stackalloc TreeChild[count] : new TreeChild[count];
            fixed (TreeChild* first = children) FerroImports.TreeChildren((void*)_address, (int)which, from, first, count);
            return ObjectsOf(children);
        }

        private static unsafe AvaloniaObject?[] ObjectsOf(ReadOnlySpan<TreeChild> children)
        {
            var found = new AvaloniaObject?[children.Length];
            for (int i = 0; i < found.Length; i++)
                found[i] = FerroElementBridge.ElementOfData(children[i].Data) is AvaloniaObject known ? known : FerroObjects.Take<AvaloniaObject>(FerroImports.HandleAt(children[i].Place));
            return found;
        }

        /// <summary>The next elements on a way through a tree after one of them, or the first: up to <paramref name="room"/>, 64 at most, of a class.</summary>
        private unsafe AvaloniaObject?[] Next(AvaloniaObject? after, FerroWalk how, nint type, int room)
        {
            if (!FerroNative.IsUiThread) VerifyAccess();
            if (_address == 0) return [];
            FerroSharedRing.FlushIfPending();
            var found = stackalloc TreeChild[room];
            return ObjectsOf(new(found, FerroImports.TreeWalk((void*)_address, (void*)(after?._address ?? 0), (int)how, (void*)type, found, room)));
        }

        /// <summary>The elements on a way through a tree. Who reads them may change the tree meanwhile: the next one above, or the children of the one read
        /// last, are asked for when it goes on, and the children asked for already are as they were.</summary>
        internal static IEnumerable<T> Walk<T>(T from, FerroWalk how, bool andSelf) where T : class
        {
            if (andSelf) yield return from;
            if (from is not AvaloniaObject start)
            {
                if (from is LogicalTree.ILogical other) foreach (var one in Beside(other, how).OfType<T>()) yield return one;
                yield break;
            }
            if (how <= FerroWalk.VisualAncestors)
            {
                for (var at = start; start.Next(at, how, 0, 1) is [{ } next]; at = next) if (next is T known) yield return known;
                yield break;
            }
            var which = how == FerroWalk.VisualDescendants ? FerroBelow.Visual : FerroBelow.Logical;
            var way = new Stack<(AvaloniaObject?[] Children, int Next)>();
            way.Push((start.Below(which), 0));
            while (way.TryPop(out var level))
            {
                if (level.Next == level.Children.Length) continue;
                way.Push((level.Children, level.Next + 1));
                if (level.Children[level.Next] is not { } one) continue;
                if (one is T known) yield return known;
                way.Push((one.Below(which), 0));
            }
        }

        /// <summary>The first of a type on a way through a tree that is wanted. FerroUI knows the classes: where one is looked for, no other element is seen here.</summary>
        internal static T? Find<T>(object? from, FerroWalk how, bool andSelf, Predicate<T>? wanted = null) where T : class
        {
            if (andSelf && from is T self && wanted?.Invoke(self) != false) return self;
            if (from is not AvaloniaObject start) return from is LogicalTree.ILogical other ? Beside(other, how).OfType<T>().FirstOrDefault() : null;
            nint type = typeof(T).IsAssignableTo(typeof(AvaloniaObject)) ? FerroClasses.Of(typeof(T)) : 0;
            AvaloniaObject?[] found;
            for (var (last, room) = (default(AvaloniaObject), type != 0 && wanted is null ? 1 : 16); ;)
            {
                found = start.Next(last, how, type, room);
                foreach (var one in found) if (one is T known && wanted?.Invoke(known) != false) return known;
                if (found.Length < room || (last = Array.FindLast(found, static one => one is not null)) is null) return null;
            }
        }

        /// <summary>The way of one that is no element of FerroUI: an application has classes of its own with a parent and children.</summary>
        private static IEnumerable<LogicalTree.ILogical> Beside(LogicalTree.ILogical from, FerroWalk how) => how == FerroWalk.LogicalAncestors
            ? from.LogicalParent is { } parent ? Beside(parent, how).Prepend(parent) : []
            : from.LogicalChildren.SelectMany(child => Beside(child, how).Prepend(child));

        internal unsafe int CountBelow(FerroBelow which) => _address == 0 ? 0 : FerroImports.TreeChildren((void*)_address, (int)which, 0, null, 0);
        private protected unsafe int TreeState => _address == 0 ? 0 : FerroImports.TreeState((void*)_address);
    }

    /// <summary>Ties a list of .NET to what is below an element of FerroUI. A change of the list is made there; one FerroUI makes is taken from there where the
    /// list <see cref="Follow">follows</see> it.</summary>
    internal sealed class ChildrenLink<T> where T : class
    {
        private readonly StyledElement _owner;
        private readonly FerroBelow _which;
        private readonly AvaloniaList<T> _list;
        /// <summary>The next change of the list comes from FerroUI.</summary>
        private bool _isTaking;
        private bool _isFollowing;
        /// <summary>FerroUI makes a change of the list, and tells it again.</summary>
        private bool _isGiving;
        private int _told;

        internal ChildrenLink(StyledElement owner, FerroBelow which, AvaloniaList<T> list)
        {
            (_owner, _which, _list) = (owner, which, list);
            list.CollectionChanged += OnChanged;
        }

        /// <summary>The list as its owner gives it: that of an element FerroUI made, or of one in a template, may have changed in FerroUI.</summary>
        internal static TList Of<TList>([System.Diagnostics.CodeAnalysis.NotNull] ref ChildrenLink<T>? link, StyledElement owner, FerroBelow which) where TList : AvaloniaList<T>, new()
        {
            link ??= new(owner, which, new TList());
            if (owner.IsOfTemplate) link.Read();
            return (TList)link._list;
        }

        /// <summary>Gives the owner another list, or none.</summary>
        internal static void Put(ref ChildrenLink<T>? link, StyledElement owner, FerroBelow which, AvaloniaList<T>? list)
        {
            if (ReferenceEquals(link?._list, list)) return;
            if (link != null) link._list.CollectionChanged -= link.OnChanged;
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
            int told = ++_told;
            if (_isGiving) return;
            if (at < 0 || _list.Count - removed + added != _owner.CountBelow(_which)) { Read(); return; }
            if (removed > 0) Take(() => _list.RemoveRange(at, removed));
            // A handler that heard of it changed the list again.
            if (told != _told) Read();
            else if (added > 0) Take(() => _list.InsertRange(at, _owner.Below(_which, at, added).OfType<T>()));
        }

        private void Take(Action change)
        {
            _isTaking = true;
            try { change(); }
            finally { _isTaking = false; }
        }

        /// <summary>Makes the list the one FerroUI has, again where a handler that hears of it changes the list.</summary>
        private void Read()
        {
            int told;
            do { told = _told; ReadOnce(); } while (told != _told);
        }

        /// <summary>What is no element is in the list only.</summary>
        private void ReadOnce()
        {
            var now = _owner.Below(_which).OfType<T>().ToList();
            if (_list.Count == 0)
            {
                if (now.Count > 0) Take(() => _list.AddRange(now));
                return;
            }
            var there = new HashSet<T>(now, ReferenceEqualityComparer.Instance);
            for (int i = _list.Count - 1; i >= 0; i--) if (_list[i] is AvaloniaObject && !there.Contains(_list[i])) Take(() => _list.RemoveAt(i));
            for (int i = 0; i < now.Count; i++)
            {
                if (i < _list.Count && ReferenceEquals(_list[i], now[i])) continue;
                int at = _list.IndexOf(now[i]);
                Take(() => { if (at >= 0) _list.Move(at, i); else _list.Insert(Math.Min(i, _list.Count), now[i]); });
            }
        }

        private void OnChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            if (_isTaking)
            {
                // What a handler changes after this is a change of its own.
                _isTaking = false;
                return;
            }
            var (wasGiving, told) = (_isGiving, _told);
            int own = (e.OldItems is { Count: > 0 } ? 1 : 0) + (e.NewItems is { Count: > 0 } && e.Action != NotifyCollectionChangedAction.Move ? 1 : 0);
            _isGiving = true;
            try
            {
                if (e.Action == NotifyCollectionChangedAction.Move) _owner.MoveBelow(_which, PlaceOf(e.OldStartingIndex), e.OldItems!.Count, PlaceOf(e.NewStartingIndex));
                else _owner.ChangeBelow(_which, PlaceOf(e.NewItems is { Count: > 0 } ? e.NewStartingIndex : e.OldStartingIndex), e.OldItems, e.NewItems);
            }
            // FerroUI refused it: a handler of those that went may have put in the ones that come.
            catch when (!wasGiving) { _isGiving = false; Read(); throw; }
            finally { _isGiving = wasGiving; }
            // FerroUI has no inlines beside a text that is set later.
            if (_which == FerroBelow.Inlines) Follow();
            // A handler that heard of the change made others.
            if (!wasGiving && _told - told > own) Read();
        }

        /// <summary>The place in FerroUI: what is no element is not there.</summary>
        private int PlaceOf(int index)
        {
            if (typeof(Visual).IsAssignableFrom(typeof(T))) return index;
            int place = index;
            for (int i = 0; i < index && i < _list.Count; i++) if (_list[i] is not AvaloniaObject) place--;
            return place;
        }
    }

    public partial class StyledElement
    {
        private bool IsInLogicalTree => (TreeState & 1) != 0;
        /// <summary>FerroUI made this element, or a template of its control, whose parts it writes to.</summary>
        internal bool IsOfTemplate => _isOfFerro || TemplatedParent != null;
        public bool IsInitialized => (TreeState & 4) != 0;
        bool ILogical.IsAttachedToLogicalTree => IsInLogicalTree;

        public StyledElement? Parent => Above(FerroTree.Parent) as StyledElement;
        ILogical? ILogical.LogicalParent => Parent;
        internal ILogicalRoot? GetLogicalRoot() => Above(FerroTree.LogicalRoot) as ILogicalRoot;

        public AvaloniaObject? TemplatedParent
        {
            get => Above(FerroTree.TemplatedParent);
            internal set => PutBelow(FerroTree.TemplatedParent, value);
        }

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
        {
            FerroElementBridge.Enter();
            try { FerroNative.Check(FerroImports.TreeNotify((void*)Address, isAttached, PlaceOf(e.Root), PlaceOf(e.Parent))); }
            finally { FerroElementBridge.Leave(); }

            static void* PlaceOf(object? element) => (void*)((element as AvaloniaObject)?.NativeAddress ?? 0);
        }

        // ---- who is below it ----

        /// <summary>What this element shows without a value that says so, as the containers of the items: one, or a list.</summary>
        private object? _kept;

        /// <summary>The object of an element FerroUI made: what it has of .NET, as handlers and children, is there as long as the element around it that .NET made.</summary>
        private unsafe void KeepTaken()
        {
            if (FerroElementBridge.ElementOfData(FerroImports.OwnerOf((void*)NativeAddress)) is not StyledElement owner) return;
            if (owner._kept is List<object> { Count: >= 16 and var count } many && System.Numerics.BitOperations.IsPow2(count))
                many.RemoveAll(one => one is StyledElement { _isOfFerro: true } part && part.LeavesFor(owner));
            owner.Keep(this);
        }

        /// <summary>Whether another element of .NET is around this one by now, which keeps it from then on, or none: its template is gone. That it is in no tree does not
        /// say so, as its owner may be in none either.</summary>
        private unsafe bool LeavesFor(StyledElement owner)
        {
            var around = FerroElementBridge.ElementOfData(FerroImports.OwnerOf((void*)NativeAddress)) as StyledElement;
            if (around is null) return (TreeState & 3) == 0;
            if (ReferenceEquals(around, owner)) return false;
            around.Keep(this);
            return true;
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
            if (element is null || _kept is null) return;
            if (_kept is not List<object> many)
            {
                if (ReferenceEquals(_kept, element)) _kept = null;
                return;
            }
            int at = many.FindLastIndex(one => ReferenceEquals(one, element));
            if (at < 0) return;
            many[at] = many[^1];
            many.RemoveAt(many.Count - 1);
        }

        private protected override void ElementValueChanged(object? before, object? now)
        {
            Keep(now);
            LetGo(before);
            if (before != null) FerroElements.Weigh();
        }

        IAvaloniaReadOnlyList<ILogical> ILogical.LogicalChildren => LogicalChildren;
        protected internal IAvaloniaList<ILogical> LogicalChildren
        {
            get
            {
                if (_extra?.Logical is { } known) return known;
                var list = Extra.Logical = new AvaloniaList<ILogical> { ResetBehavior = ResetBehavior.Remove };
                Extra.LogicalLink = new(this, FerroBelow.Logical, list);
                list.CollectionChanged += LogicalChildrenCollectionChanged;
                Extra.LogicalLink.Follow();
                return list;
            }
        }

        /// <summary>The children in the list are those of this element in FerroUI by now, but for what is no element.</summary>
        protected virtual void LogicalChildrenCollectionChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            foreach (var gone in e.OldItems ?? Array.Empty<object>())
                if (gone is not StyledElement && gone is ISetLogicalParent child && ReferenceEquals((gone as ILogical)?.LogicalParent, this)) child.SetParent(null);
            foreach (var came in e.NewItems ?? Array.Empty<object>())
                if (came is not StyledElement && came is ISetLogicalParent child && (came as ILogical)?.LogicalParent is null) child.SetParent(this);
        }

        internal override void ElementChildrenChanged(int which, int at, int removed, int added)
        {
            if (which == (int)FerroBelow.Logical) _extra?.LogicalLink?.Told(at, removed, added);
        }

        /// <summary>Puts an element among the logical children, or takes it away, without a list of them.</summary>
        internal void AddLogicalChild(StyledElement child) => ChangeBelow(FerroBelow.Logical, int.MaxValue, null, new[] { child });
        internal void RemoveLogicalChild(StyledElement child) => ChangeBelow(FerroBelow.Logical, -1, new[] { child }, null);

        // ---- what happens in the trees ----

        public event EventHandler? Initialized
        {
            add { HearTrees(); Extra.Initialized += value; }
            remove { if (_extra != null) _extra.Initialized -= value; }
        }
        public event EventHandler<LogicalTreeAttachmentEventArgs>? AttachedToLogicalTree
        {
            add { HearTrees(); Extra.AttachedToLogicalTree += value; }
            remove { if (_extra != null) _extra.AttachedToLogicalTree -= value; }
        }
        public event EventHandler<LogicalTreeAttachmentEventArgs>? DetachedFromLogicalTree
        {
            add { HearTrees(); Extra.DetachedFromLogicalTree += value; }
            remove { if (_extra != null) _extra.DetachedFromLogicalTree -= value; }
        }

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

        protected void InitializeIfNeeded()
        {
            if (InitCount != 0 || IsInitialized) return;
            FerroElementBridge.Enter();
            try { FerroNative.Check(FerroClasses.Initialized(Address)); }
            finally { FerroElementBridge.Leave(); }
        }

        protected virtual void OnInitialized() => _extra?.Initialized?.Invoke(this, EventArgs.Empty);

        private protected override void OnTaken()
        {
            base.OnTaken();
            KeepTaken();
            _name = FerroNative.GetString(FerroHandle, NameProperty.FerroPropertyId) is { Length: > 0 } name ? name : null;
        }
    }

    public partial class Visual
    {
        internal Visual? VisualParent => Above(FerroTree.VisualParent) as Visual;
        protected internal Visual? VisualRoot => Above(FerroTree.VisualRoot) as Visual;
        public bool IsEffectivelyVisible => IsVisible && VisualParent is null or { IsEffectivelyVisible: true };

        /// <summary>Whether FerroUI draws the element from the right, as its parent does not or the other way round.</summary>
        public bool HasMirrorTransform { get => (TreeState & 8) != 0 && !BypassFlowDirectionPolicies; protected set { } }

        /// <summary>The direction of the element or of its parent is another one, which FerroUI draws it with.</summary>
        protected internal virtual unsafe void InvalidateMirrorTransform()
        {
            FerroSharedRing.FlushIfPending();
            FerroNative.Check(FerroImports.Mirror((void*)Address));
        }

        protected internal IAvaloniaList<Visual> VisualChildren
        {
            get
            {
                if (_extra?.Visuals is { } known) return known;
                var list = Extra.Visuals = new AvaloniaList<Visual> { ResetBehavior = ResetBehavior.Remove };
                Extra.VisualLink = new(this, FerroBelow.Visual, list);
                Extra.VisualLink.Follow();
                return list;
            }
        }

        internal IReadOnlyList<Visual> TypedVisualChildren => CountBelow(FerroBelow.Visual) > 0 ? VisualChildren : Array.Empty<Visual>();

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
