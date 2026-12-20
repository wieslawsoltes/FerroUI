#nullable enable
using System;
using System.Buffers;
using System.Collections.Generic;
using System.ComponentModel;
using System.Globalization;
using System.Linq;
using System.Numerics;
using System.Runtime.CompilerServices;
using Avalonia.Data;
using Avalonia.Media;
using Avalonia.Threading;
using FerroUI.Avalonia.Interop;

namespace Avalonia
{
    /// <summary>
    /// Core FerroUI-backed AvaloniaObject runtime:
    /// - Full priority value store (Animation > LocalValue > StyleTrigger > Template > Style > Inherited)
    /// - Automatic native FerroHandle creation & GC-safe deferred UI-thread disposal
    /// - Zero-overhead sync over FerroSharedSignals / FerroSharedRing / direct UTF-16 & scalar C ABI
    /// - Real data binding & observable support
    /// </summary>
    public partial class AvaloniaObject : IFerroHolder
    {
        private static readonly System.Collections.Concurrent.ConcurrentDictionary<Type, long> s_typeIdCache = new();

        static AvaloniaObject() => FerroClasses.IsOwn = OwnAssemblies.Contains;

        private ulong _ferroHandle;
        /// <summary>The address of the object in FerroUI, where its values are.</summary>
        private nint _address;
        /// <summary>The properties with a value of a style, a binding or an animation of .NET: their values are kept here, by their
        /// numbers modulo 64.</summary>
        private ulong _layered;
        private bool _handleInitialized;
        private ulong _ownInheritedMask;
        internal ulong _effectiveInheritedMask;
        private Dictionary<int, object?>? _localValues;
        private Dictionary<int, SortedDictionary<int, List<(object? Value, PriorityLease? Lease)>>>? _priorityValues;
        private Dictionary<int, (object? UncoercedValue, object? CoercedValue, BindingPriority AttachedPriority)>? _overriddenCurrentValues;
        private Dictionary<int, object?>? _coercedDefaultValues;
        private Dictionary<int, (object? Value, BindingPriority Priority, StyleValueFrame Frame, StyleSetterEntry Entry)>? _styleValues;
        private List<StyleValueFrame>? _styleFrames;
        private Dictionary<int, object?>? _directStore;
        private Dictionary<int, IDisposable>? _bindings;
        private Dictionary<int, (int Slot, long BindId)>? _signalBindings;
        private AvaloniaObject? _inheritanceParent;
        private List<WeakReference<AvaloniaObject>>? _inheritanceChildren;
        private PropertyChangedEventHandler? _inpcHandler;

        public AvaloniaObject()
        {
            InitializeNativeHandle();
        }

        /// <summary>
        /// Owns the element of FerroUI. It is an object of its own because a finalizer keeps everything its object
        /// refers to for one more collection: on a control that is the whole tree around it.
        /// </summary>
        private sealed class NativeElement(ulong handle)
        {
            /// <summary>The weak handle FerroUI knows the .NET object by, freed after the element is released.</summary>
            internal IntPtr Peer;
            private bool _left;

            internal void SetLeft(bool left)
            {
                if (_left != left) FerroHandleRegistry.ElementLeft(_left = left);
            }

            ~NativeElement()
            {
                SetLeft(false);
                FerroHandleRegistry.ScheduleRelease(handle, Peer);
            }
        }

        private NativeElement? _native;

        private protected void SetNativePeer(IntPtr peer) => _native!.Peer = peer;

        /// <summary>The element left the tree, or came back: one that left may wait for the collector.</summary>
        private protected void SetLeftTree(bool left) => _native?.SetLeft(left);

        /// <summary>Somebody asks for the changes of the bounds: FerroUI tells them only then.</summary>
        private protected virtual void OnBoundsRequested() { }

        /// <summary>Somebody asks for the changes of a value FerroUI gives the element.</summary>
        private protected virtual void OnReportRequested() { }

        /// <summary>Gets the underlying native FerroUI C ABI handle, lazily creating it if needed.</summary>
        public ulong FerroHandle
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get
            {
                if (!_handleInitialized) InitializeNativeHandle();
                return _ferroHandle;
            }
        }

        private static long ResolveCachedTypeId(Type type) =>
            s_typeIdCache.GetOrAdd(type, static t =>
            {
                for (var cur = t; cur != null && cur != typeof(AvaloniaObject); cur = cur.BaseType)
                {
                    if (FerroIds.TypeIdByName.TryGetValue(cur.Name, out var id) && id > 0)
                        return id;
                }
                return 0;
            });

        protected virtual ulong CreateNativeFerroHandle()
        {
            if (!FerroNative.IsAvailable) return 0;
            FerroNative.EnsureUiInitialized();
            // A class of an application is a type of its own in FerroUI.
            if (!OwnAssemblies.Contains(GetType()) && FerroClasses.Make(GetType(), out _address) is not 0 and var made) return made;
            var typeId = FerroTypeId;
            if (typeId == 0)
            {
                var t = GetType();
                typeId = ResolveCachedTypeId(t);
                if (typeId < 0)
                    return 0;
                if (typeId == 0)
                {
                    var dyn = FerroNative.CreateByName(t.Name);
                    if (dyn != 0) return dyn;
                    // Negative-cache non-native types (SolidColorBrush, RotateTransform, Run, Style, Binding...)
                    // so subsequent constructions take 0 FFI calls!
                    s_typeIdCache[t] = -1;
                    return 0;
                }
            }
            if (typeId <= 0) return 0;
            return FerroNative.Create(typeId);
        }

        [ThreadStatic] private static ulong s_existing;
        /// <summary>FerroUI made the element, and gives it its look.</summary>
        private protected bool _isOfFerro;

        /// <summary>The object of something FerroUI has made itself: the one it has, or one <paramref name="make"/> makes. Takes <paramref name="handle"/> over.
        /// With <paramref name="hasLook"/> FerroUI gives it its look too, else the styles of .NET do.</summary>
        internal static T? Existing<T>(ulong handle, Func<T> make, bool hasLook = true) where T : AvaloniaObject
        {
            if (handle == 0) return null;
            if (FerroElementBridge.ElementOf(handle) is T known)
            {
                FerroElementBridge.Release(handle);
                return known;
            }
            s_existing = handle;
            try
            {
                var made = make();
                _ = made.FerroHandle;
                made._isOfFerro = hasLook;
                (made as Visual)?.EnsureElement();
                return made;
            }
            finally { s_existing = 0; }
        }

        private void InitializeNativeHandle()
        {
            if (_handleInitialized) return;
            _handleInitialized = true;
            try
            {
                var h = s_existing != 0 ? System.Threading.Interlocked.Exchange(ref s_existing, 0) : CreateNativeFerroHandle();
                if (h != 0)
                {
                    _ferroHandle = h;
                    _native = new NativeElement(h);
                    if (_address == 0) _address = FerroSlots.AddressOf(h);
                    OnNativeObjectCreated(h);
                    OnNativeHandleCreated(h);
                    return;
                }
            }
            catch
            {
            }
        }

        protected virtual void OnNativeHandleCreated(ulong handle) { }

        /// <summary>As <see cref="OnNativeHandleCreated"/>, for what is no element of the tree.</summary>
        private protected virtual void OnNativeObjectCreated(ulong handle) { }

        public Dispatcher Dispatcher => Dispatcher.UIThread;

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private void VerifyAccessIfStrict()
        {
            if (Dispatcher.UIThread.HasStrictThreadAffinity)
                VerifyAccess();
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private void UpdateInheritedMask(AvaloniaProperty property)
        {
            ulong bit = property.InheritedBit;
            if (bit == 0) return;
            if (HasOwnValue(property.Id))
                _ownInheritedMask |= bit;
            else
                _ownInheritedMask &= ~bit;
            ulong newEff = _ownInheritedMask | (_inheritanceParent?._effectiveInheritedMask ?? 0UL);
            if (newEff != _effectiveInheritedMask)
                PropagateEffectiveInheritedMask(newEff);
        }

        private void PropagateEffectiveInheritedMask(ulong newEff)
        {
            _effectiveInheritedMask = newEff;
            var children = _inheritanceChildren;
            if (children == null || children.Count == 0) return;
            for (int i = children.Count - 1; i >= 0; i--)
            {
                if (children[i].TryGetTarget(out var child))
                {
                    ulong childEff = child._ownInheritedMask | newEff;
                    if (childEff != child._effectiveInheritedMask)
                        child.PropagateEffectiveInheritedMask(childEff);
                }
                else
                {
                    int last = children.Count - 1;
                    children[i] = children[last];
                    children.RemoveAt(last);
                }
            }
        }

        /// <summary>The objects that inherit values from this one.</summary>
        internal int InheritanceChildCount => _inheritanceChildren?.Count ?? 0;
        internal AvaloniaObject? InheritanceChildAt(int index) => _inheritanceChildren![index].TryGetTarget(out var child) ? child : null;

        protected internal AvaloniaObject? InheritanceParent
        {
            get => _inheritanceParent;
            set
            {
                if (ReferenceEquals(_inheritanceParent, value)) return;
                var oldParent = _inheritanceParent;
                ulong oldParentMask = oldParent?._effectiveInheritedMask ?? 0UL;
                ulong newParentMask = value?._effectiveInheritedMask ?? 0UL;
                ulong affectedMask = (oldParentMask | newParentMask) & ~_ownInheritedMask;

                // O(1) zero-allocation fast path: neither old nor new ancestor chain sets any inherited property
                // that isn't already shadowed by `this`!
                if (affectedMask == 0 && !AvaloniaProperty.HasOverflowInherited)
                {
                    oldParent?.RemoveInheritanceChild(this);
                    _inheritanceParent = value;
                    value?.AddInheritanceChild(this);
                    ulong fastEff = _ownInheritedMask | newParentMask;
                    if (fastEff != _effectiveInheritedMask)
                        PropagateEffectiveInheritedMask(fastEff);
                    OnInheritanceParentChanged();
                    return;
                }

                // Slow path: capture old values ONLY for properties present in affectedMask (or overflow).
                List<(AvaloniaProperty Prop, object? OldVal)>? inheritedSnapshot = null;
                if (!AvaloniaProperty.HasOverflowInherited)
                {
                    ulong m = affectedMask;
                    while (m != 0)
                    {
                        int bitIdx = BitOperations.TrailingZeroCount(m);
                        m &= m - 1;
                        var p = AvaloniaProperty.s_inheritedByBit[bitIdx];
                        if (p != null)
                        {
                            inheritedSnapshot ??= new List<(AvaloniaProperty, object?)>(4);
                            inheritedSnapshot.Add((p, oldParent != null ? oldParent.GetValueInternal(p) : p.GetDefaultValueUntyped(GetType())));
                        }
                    }
                }
                else
                {
                    var inheritedProps = AvaloniaPropertyRegistry.Instance.GetAllInheritedProperties();
                    for (int i = 0; i < inheritedProps.Length; i++)
                    {
                        var p = inheritedProps[i];
                        if (!HasOwnValue(p.Id))
                        {
                            inheritedSnapshot ??= new List<(AvaloniaProperty, object?)>(8);
                            inheritedSnapshot.Add((p, GetValueInternal(p)));
                        }
                    }
                }

                oldParent?.RemoveInheritanceChild(this);
                _inheritanceParent = value;
                value?.AddInheritanceChild(this);
                ulong newEff = _ownInheritedMask | newParentMask;
                if (newEff != _effectiveInheritedMask)
                    PropagateEffectiveInheritedMask(newEff);
                OnInheritanceParentChanged();

                if (inheritedSnapshot != null)
                {
                    for (int i = 0; i < inheritedSnapshot.Count; i++)
                    {
                        var (prop, oldVal) = inheritedSnapshot[i];
                        if (HasOwnValue(prop.Id)) continue;
                        var newVal = GetValueInternal(prop);
                        if (!Equals(oldVal, newVal))
                        {
                            // Native FerroUI inherits TextElement.* / FlowDirection / Cursor down its own
                            // visual tree; do NOT stamp local native overrides onto every descendant!
                            RaiseUntypedChanged(prop, oldVal, newVal, BindingPriority.Inherited);
                            PropagateInheritedPropertyChanged(prop, oldVal, newVal);
                        }
                    }
                }
            }
        }

        private void AddInheritanceChild(AvaloniaObject child)
        {
            var list = _inheritanceChildren;
            if (list == null)
            {
                list = new List<WeakReference<AvaloniaObject>>(2);
                _inheritanceChildren = list;
            }
            else if (list.Count >= 64 && (list.Count & (list.Count - 1)) == 0)
            {
                // Periodic O(N) amortized dead-ref compaction at power-of-two growth thresholds
                for (int i = list.Count - 1; i >= 0; i--)
                {
                    if (!list[i].TryGetTarget(out _))
                    {
                        int last = list.Count - 1;
                        list[i] = list[last];
                        list.RemoveAt(last);
                    }
                }
            }
            // O(1) append: InheritanceParent enforces single-parent detachment before re-attachment.
            list.Add(new WeakReference<AvaloniaObject>(child));
        }

        private void RemoveInheritanceChild(AvaloniaObject child)
        {
            var list = _inheritanceChildren;
            if (list is null) return;
            for (int i = list.Count - 1; i >= 0; i--)
            {
                if (!list[i].TryGetTarget(out var existing) || ReferenceEquals(existing, child))
                {
                    int last = list.Count - 1;
                    list[i] = list[last];
                    list.RemoveAt(last);
                    if (ReferenceEquals(existing, child))
                        return;
                }
            }
        }

        private void PropagateInheritedPropertyChanged(AvaloniaProperty property, object? oldValue, object? newValue)
        {
            var children = _inheritanceChildren;
            if (!property.Inherits || children is null || children.Count == 0) return;

            // Fast path: single inheritance child (zero allocation)
            ulong bit = property.InheritedBit;
            bool parentProvidesValue = bit != 0 && (_effectiveInheritedMask & bit) != 0;
            if (children.Count == 1)
            {
                if (!children[0].TryGetTarget(out var single))
                {
                    children.Clear();
                    return;
                }
                if (single.HasOwnValue(property.Id)) return;
                var childNewVal = parentProvidesValue ? newValue : single.GetValueInternal(property);
                if (!Equals(oldValue, childNewVal))
                {
                    single.RaiseUntypedChanged(property, oldValue, childNewVal, BindingPriority.Inherited);
                    single.PropagateInheritedPropertyChanged(property, oldValue, childNewVal);
                }
                return;
            }

            // Pooled snapshot for multi-child nodes (zero GC heap allocation; safe against re-entrant detach)
            int count = children.Count;
            var rented = ArrayPool<AvaloniaObject>.Shared.Rent(count);
            int liveCount = 0;
            try
            {
                for (int i = children.Count - 1; i >= 0; i--)
                {
                    if (children[i].TryGetTarget(out var child))
                    {
                        rented[liveCount++] = child;
                    }
                    else
                    {
                        int last = children.Count - 1;
                        children[i] = children[last];
                        children.RemoveAt(last);
                    }
                }
                for (int i = liveCount - 1; i >= 0; i--)
                {
                    var child = rented[i];
                    if (child.HasOwnValue(property.Id)) continue;
                    var childNewVal = parentProvidesValue ? newValue : child.GetValueInternal(property);
                    if (!Equals(oldValue, childNewVal))
                    {
                        child.RaiseUntypedChanged(property, oldValue, childNewVal, BindingPriority.Inherited);
                        child.PropagateInheritedPropertyChanged(property, oldValue, childNewVal);
                    }
                }
            }
            finally
            {
                Array.Clear(rented, 0, liveCount);
                ArrayPool<AvaloniaObject>.Shared.Return(rented);
            }
        }

        protected virtual void OnInheritanceParentChanged() { }

        public object? this[AvaloniaProperty property]
        {
            get => GetValue(property);
            set => SetValue(property, value);
        }

        public BindingBase this[IndexerDescriptor binding]
        {
            get => new ReflectionBinding(binding?.Property?.Name ?? string.Empty)
            {
                Source = this,
                Mode = binding?.Mode ?? BindingMode.Default,
                Priority = binding?.Priority ?? BindingPriority.LocalValue,
            };
            set
            {
                if (binding?.Property != null && value != null)
                    Bind(binding.Property, value);
            }
        }

        private EventHandler<AvaloniaPropertyChangedEventArgs>? _propertyChanged;

        public event EventHandler<AvaloniaPropertyChangedEventArgs>? PropertyChanged
        {
            add
            {
                if (_propertyChanged == null) OnBoundsRequested();
                _propertyChanged += value;
            }
            remove => _propertyChanged -= value;
        }

        /// <summary>The event for a listener that wants one property: only one that wants the bounds has FerroUI tell them.</summary>
        internal void AddPropertyListener(EventHandler<AvaloniaPropertyChangedEventArgs> handler, bool bounds)
        {
            if (bounds) OnBoundsRequested();
            _propertyChanged += handler;
        }

        internal void AddPropertyListener(EventHandler<AvaloniaPropertyChangedEventArgs> handler, AvaloniaProperty property)
        {
            if (property.ReportedBy is not null) OnReportRequested();
            AddPropertyListener(handler, bounds: property.Name == "Bounds");
        }

        internal void RemovePropertyListener(EventHandler<AvaloniaPropertyChangedEventArgs> handler) => _propertyChanged -= handler;

        event PropertyChangedEventHandler? INotifyPropertyChanged.PropertyChanged
        {
            add => _inpcHandler += value;
            remove => _inpcHandler -= value;
        }

        public bool CheckAccess() => Dispatcher.UIThread.CheckAccess();
        public void VerifyAccess() => Dispatcher.UIThread.VerifyAccess();

        public sealed override bool Equals(object? obj) => ReferenceEquals(this, obj);
        public sealed override int GetHashCode() => RuntimeHelpers.GetHashCode(this);

        internal bool TryGetDirectStoreValue<T>(AvaloniaProperty prop, out T value)
        {
            if (_directStore != null && _directStore.TryGetValue(prop.Id, out var raw))
            {
                value = raw is T tv ? tv : default!;
                return true;
            }
            value = default!;
            return false;
        }

        internal void SetDirectStoreValue<T>(AvaloniaProperty prop, T value)
        {
            _directStore ??= new Dictionary<int, object?>(4);
            _directStore[prop.Id] = value;
        }

        // ---- Values in the memory of FerroUI ----------------------------------------------------------------------------

        /// <summary>Whether FerroUI has the value of a property, and .NET no copy.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal bool IsInSlot(AvaloniaProperty property) => _address != 0 && property.Slot.Kind != 0 && (_layered & 1UL << (property.Id & 63)) == 0;

        /// <summary>From now on the values of a property are kept here: it has one that FerroUI has no place for.</summary>
        private void Layer(AvaloniaProperty property)
        {
            if (!IsInSlot(property)) return;
            var value = property.ReadSlot(this, out bool isOwn);
            _layered |= 1UL << (property.Id & 63);
            if (isOwn) (_localValues ??= new Dictionary<int, object?>(4))[property.Id] = value;
            // Others with the same number modulo 64 that are in slots come along.
            CollectSlots(property);
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        internal unsafe T ReadSlot<T>(StyledProperty<T> property, out bool isOwn)
        {
            ref readonly var slot = ref property.Slot;
            byte* value = FerroSlots.Find(_address, slot.Id, out bool elsewhere);
            isOwn = value != null;
            return isOwn ? StyledProperty<T>.HasObjects ? (T)_held.Read(*(ulong*)value, Holder)! : Unsafe.ReadUnaligned<T>(value) : elsewhere ? ReadElsewhere(property, out isOwn) : property.GetDefaultValue(this);
        }

        /// <summary>A value that is in no slot: of a style or an animation of FerroUI, or one too many.</summary>
        [MethodImpl(MethodImplOptions.NoInlining)]
        private unsafe T ReadElsewhere<T>(StyledProperty<T> property, out bool isOwn)
        {
            ulong* room = stackalloc ulong[4];
            isOwn = FerroSlots.Read(_address, property.Slot.Address, property.Slot.Kind, room) == 2;
            return isOwn ? StyledProperty<T>.HasObjects ? (T)_held.Read(*room, Holder)! : Unsafe.ReadUnaligned<T>(room) : property.GetDefaultValue(this);
        }

        /// <summary>The objects that are values of this one: FerroUI has their places.</summary>
        private FerroHeld _held;
        ref FerroHeld IFerroHolder.Held => ref _held;
        /// <summary>The weak handle FerroUI knows this object by, 0 before it has one.</summary>
        private protected virtual nint Holder => 0;

        /// <summary>The place of the object that is the value of a property, 0 for one this object does not keep.</summary>
        private unsafe int PlaceOf(AvaloniaProperty property)
        {
            ref readonly var slot = ref property.Slot;
            if (slot.Kind != FerroSlots.Object) return 0;
            byte* value = FerroSlots.Find(_address, slot.Id, out bool elsewhere);
            if (value != null) return FerroHeld.OwnPlace(*(ulong*)value, Holder);
            ulong* room = stackalloc ulong[4];
            return elsewhere && FerroSlots.Read(_address, slot.Address, slot.Kind, room) == 2 ? FerroHeld.OwnPlace(*room, Holder) : 0;
        }

        /// <summary>Gives FerroUI a value. What it has afterwards is the value: it may refuse one, or coerce it.</summary>
        internal unsafe void WriteSlot<T>(StyledProperty<T> property, T value, bool current)
        {
            var old = ReadSlot(property, out bool isOwn);
            ref readonly var slot = ref property.Slot;
            if (StyledProperty<T>.HasObjects && isOwn && EqualityComparer<T>.Default.Equals(old, value)) return;
            int unused = PlaceOf(property), place = StyledProperty<T>.HasObjects ? _held.Keep(value) : 0;
            // What waits in a batch may be about the same element.
            if (property.ReportedBy is not null) FerroSharedRing.FlushIfPending();
            var before = s_writing;
            s_writing = (this, property);
            try
            {
                ulong* room = stackalloc ulong[4];
                *room = FerroHeld.Number(Holder, place);
                int status = FerroSlots.Write(_address, slot.Address, slot.Kind, place != 0 ? room : StyledProperty<T>.ToSlot(value, slot.Kind, room), current);
                // It keeps the value it had.
                if (status != FerroNative.FerroOk) unused = place;
                FerroNative.Check(status);
            }
            finally
            {
                s_writing = before;
                if (unused != 0) _held.Free(unused);
            }
            if (ReferenceEquals(s_told, property)) { s_told = null; return; }
            var now = ReadSlot(property, out _);
            if (!EqualityComparer<T>.Default.Equals(old, now)) RaiseTold(property, old, now);
            s_told = null;
        }

        /// <summary>The property whose changes FerroUI told while it was written.</summary>
        private static AvaloniaProperty? s_told;

        internal unsafe void ClearSlot(AvaloniaProperty property)
        {
            var before = s_writing;
            s_writing = (this, property);
            int place = PlaceOf(property);
            try { FerroNative.Check(FerroSlots.Clear(_address, property.Slot.Address)); }
            finally { s_writing = before; }
            if (place != 0) _held.Free(place);
        }

        /// <summary>Tells a change of a value FerroUI has.</summary>
        internal void RaiseTold<T>(StyledProperty<T> property, T old, T value)
        {
            ReadSlot(property, out bool isOwn);
            RaiseChanged(property, new AvaloniaPropertyChangedEventArgs<T>(this, property, new Optional<T>(old), new BindingValue<T>(value), isOwn ? BindingPriority.LocalValue : BindingPriority.Unset));
            s_told = property;
        }

        /// <summary>The slots whose properties share the place of <paramref name="property"/> in the mask.</summary>
        private void CollectSlots(AvaloniaProperty property)
        {
            foreach (var other in AvaloniaProperty.InSlots)
                if (!ReferenceEquals(other, property) && (other.Id & 63) == (property.Id & 63) && other.ReadSlot(this, out bool isOwn) is var value && isOwn)
                    (_localValues ??= new Dictionary<int, object?>(4))[other.Id] = value;
        }

        private bool HasOwnValue(int propId)
        {
            if (_overriddenCurrentValues != null && _overriddenCurrentValues.ContainsKey(propId)) return true;
            if (_localValues != null && _localValues.TryGetValue(propId, out var lv) && !ReferenceEquals(lv, AvaloniaProperty.UnsetValue)) return true;
            if (_styleValues != null && _styleValues.TryGetValue(propId, out var sv) && !ReferenceEquals(sv.Value, AvaloniaProperty.UnsetValue)) return true;
            if (_priorityValues != null && _priorityValues.TryGetValue(propId, out var slots))
            {
                foreach (var kv in slots)
                {
                    if (kv.Value.Count > 0 && !ReferenceEquals(kv.Value[^1].Value, AvaloniaProperty.UnsetValue))
                        return true;
                }
            }
            return false;
        }

        public bool IsSet(AvaloniaProperty property)
        {
            VerifyAccessIfStrict();
            if (property is null) return false;
            if (property.IsDirect) return _directStore != null && _directStore.ContainsKey(property.Id);
            if (IsInSlot(property)) { property.ReadSlot(this, out bool isOwn); return isOwn; }
            return HasOwnValue(property.Id) || Coercing is var (instance, coerced) && ReferenceEquals(instance, this) && ReferenceEquals(coerced, property);
        }

        /// <summary>The object and the property whose value is being coerced.</summary>
        [ThreadStatic] internal static (AvaloniaObject?, AvaloniaProperty?) Coercing;

        public bool IsAnimating(AvaloniaProperty property)
        {
            return _priorityValues != null && _priorityValues.TryGetValue(property.Id, out var slots)
                && slots.TryGetValue((int)BindingPriority.Animation, out var list) && list.Count > 0;
        }

        private bool TryGetEffectiveSlot(int propId, out object? value, out BindingPriority priority)
        {
            bool found = false;
            object? bestVal = null;
            int bestPrio = int.MaxValue;

            if (_localValues != null && _localValues.TryGetValue(propId, out var lv) && !ReferenceEquals(lv, AvaloniaProperty.UnsetValue))
            {
                found = true;
                bestVal = lv;
                bestPrio = (int)BindingPriority.LocalValue;
            }

            if (_priorityValues != null && _priorityValues.TryGetValue(propId, out var slots) && slots.Count > 0)
            {
                foreach (var kv in slots)
                {
                    if (kv.Value.Count == 0) continue;
                    var topVal = kv.Value[^1].Value;
                    if (ReferenceEquals(topVal, AvaloniaProperty.UnsetValue)) continue;
                    if (!found || kv.Key < bestPrio)
                    {
                        found = true;
                        bestVal = topVal;
                        bestPrio = kv.Key;
                    }
                    break;
                }
            }

            if (_styleValues != null && _styleValues.TryGetValue(propId, out var sv) && !ReferenceEquals(sv.Value, AvaloniaProperty.UnsetValue))
            {
                int sp = (int)sv.Priority;
                if (!found || sp < bestPrio)
                {
                    found = true;
                    bestVal = sv.Value;
                    bestPrio = sp;
                }
            }

            if (found)
            {
                value = bestVal;
                priority = (BindingPriority)bestPrio;
                return true;
            }

            value = null;
            priority = BindingPriority.Unset;
            return false;
        }

        private bool TryGetEffectiveStoredValue(int propId, out object? value)
        {
            bool hasSlot = TryGetEffectiveSlot(propId, out var slotVal, out var slotPrio);
            if (_overriddenCurrentValues != null && _overriddenCurrentValues.TryGetValue(propId, out var cur))
            {
                if (hasSlot && (int)slotPrio < (int)cur.AttachedPriority)
                {
                    value = slotVal;
                    return true;
                }
                value = cur.CoercedValue;
                return true;
            }
            if (hasSlot)
            {
                value = slotVal;
                return true;
            }
            if (_coercedDefaultValues != null && _coercedDefaultValues.TryGetValue(propId, out value))
                return true;
            value = null;
            return false;
        }

        private bool HasInheritedValueFromAncestor(AvaloniaProperty property, out object? value)
        {
            ulong bit = property.InheritedBit;
            if (bit != 0 && (_inheritanceParent == null || (_inheritanceParent._effectiveInheritedMask & bit) == 0))
            {
                value = null;
                return false;
            }
            for (var p = _inheritanceParent; p != null; p = p._inheritanceParent)
            {
                if (p.TryGetEffectiveStoredValue(property.Id, out value))
                    return true;
                if (bit != 0 && (p._effectiveInheritedMask & bit) == 0)
                    break;
            }
            value = null;
            return false;
        }

        internal Diagnostics.AvaloniaPropertyValue GetDiagnosticCore(AvaloniaProperty property)
        {
            if (property.IsDirect)
            {
                var dv = GetValueInternal(property);
                return new Diagnostics.AvaloniaPropertyValue(property, dv, BindingPriority.LocalValue, null, false);
            }
            bool hasSlot = TryGetEffectiveSlot(property.Id, out var slotVal, out var slotPrio);
            if (_overriddenCurrentValues != null && _overriddenCurrentValues.TryGetValue(property.Id, out var cur))
            {
                if (hasSlot && (int)slotPrio < (int)cur.AttachedPriority)
                    return new Diagnostics.AvaloniaPropertyValue(property, slotVal, slotPrio, null, false);
                return new Diagnostics.AvaloniaPropertyValue(property, cur.CoercedValue, hasSlot ? slotPrio : BindingPriority.Unset, null, true);
            }
            if (hasSlot)
                return new Diagnostics.AvaloniaPropertyValue(property, slotVal, slotPrio, null, false);
            if (property.Inherits && HasInheritedValueFromAncestor(property, out var inhVal))
                return new Diagnostics.AvaloniaPropertyValue(property, inhVal, BindingPriority.Inherited, null, false);
            return new Diagnostics.AvaloniaPropertyValue(property, property.GetDefaultValueUntyped(GetType()), BindingPriority.Unset, null, false);
        }

        internal BindingPriority GetEffectivePriority(AvaloniaProperty property)
        {
            if (IsInSlot(property)) { property.ReadSlot(this, out bool isOwn); return isOwn ? BindingPriority.LocalValue : BindingPriority.Unset; }
            if (TryGetEffectiveSlot(property.Id, out _, out var prio))
                return prio;
            if (property.Inherits && HasInheritedValueFromAncestor(property, out _))
                return BindingPriority.Inherited;
            return BindingPriority.Unset;
        }

        private object? GetValueInternal(AvaloniaProperty property)
        {
            if (property.IsDirect)
            {
                if (property is DirectPropertyBase<object?> dpObj) return dpObj.InvokeGetter(this);
                var getMethod = property.GetType().GetMethod("InvokeGetter", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic);
                if (getMethod != null) return getMethod.Invoke(property, new object[] { this });
                if (_directStore != null && _directStore.TryGetValue(property.Id, out var dv))
                    return dv;
                return property.GetDefaultValueUntyped(GetType());
            }

            if (IsInSlot(property)) return property.ReadSlot(this, out _);

            if (TryGetEffectiveStoredValue(property.Id, out var found))
                return found;

            if (property.Inherits && _inheritanceParent != null
                && (property.InheritedBit == 0 || (_inheritanceParent._effectiveInheritedMask & property.InheritedBit) != 0))
            {
                return _inheritanceParent.GetValueInternal(property);
            }

            return property.GetDefaultValueUntyped(GetType());
        }

        public object? GetValue(AvaloniaProperty property)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            return GetValueInternal(property);
        }

        public T GetValue<T>(StyledProperty<T> property)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (IsInSlot(property)) return ReadSlot(property, out _);
            if (TryGetEffectiveStoredValue(property.Id, out var raw))
            {
                if (raw is T tv) return tv;
                if (raw is null) return default!;
                return FerroTypeConverter.Convert(raw, typeof(T)) is T converted ? converted : property.GetDefaultValue(this);
            }
            if (property.Inherits && _inheritanceParent != null
                && (property.InheritedBit == 0 || (_inheritanceParent._effectiveInheritedMask & property.InheritedBit) != 0))
            {
                var inherited = _inheritanceParent.GetValueInternal(property);
                if (inherited is T itv) return itv;
                if (inherited is null) return default!;
            }
            return property.GetDefaultValue(this);
        }

        public T GetValue<T>(DirectPropertyBase<T> property)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            return property.InvokeGetter(this);
        }

        /// <summary>The value below the animations, or <see cref="AvaloniaProperty.UnsetValue"/>.</summary>
        internal object? GetBaseValueBoxed(AvaloniaProperty property)
        {
            if (IsInSlot(property)) { var own = property.ReadSlot(this, out bool isOwn); return isOwn ? own : AvaloniaProperty.UnsetValue; }
            if (_localValues != null && _localValues.TryGetValue(property.Id, out var local) && !ReferenceEquals(local, AvaloniaProperty.UnsetValue)) return local;
            if (_priorityValues != null && _priorityValues.TryGetValue(property.Id, out var slots))
                foreach (var slot in slots)
                    if (slot.Key >= (int)BindingPriority.LocalValue && slot.Value.Count > 0 && !ReferenceEquals(slot.Value[^1].Value, AvaloniaProperty.UnsetValue)) return slot.Value[^1].Value;
            return AvaloniaProperty.UnsetValue;
        }

        public Optional<T> GetBaseValue<T>(StyledProperty<T> property)
        {
            VerifyAccessIfStrict();
            if (IsInSlot(property)) { var own = ReadSlot(property, out bool isOwn); return isOwn ? new Optional<T>(own) : default; }
            if (_localValues != null && _localValues.TryGetValue(property.Id, out var lv) && !ReferenceEquals(lv, AvaloniaProperty.UnsetValue))
                return lv is T ltv ? new Optional<T>(ltv) : default;
            if (_priorityValues != null && _priorityValues.TryGetValue(property.Id, out var slots))
            {
                foreach (var kv in slots)
                {
                    if (kv.Key >= (int)BindingPriority.LocalValue && kv.Value.Count > 0)
                    {
                        var topVal = kv.Value[^1].Value;
                        if (!ReferenceEquals(topVal, AvaloniaProperty.UnsetValue))
                            return topVal is T tv ? new Optional<T>(tv) : default;
                    }
                }
            }
            return default;
        }

        private void StoreValue(int propId, object? value, BindingPriority priority, PriorityLease? lease = null)
        {
            if (priority == BindingPriority.LocalValue)
            {
                _localValues ??= new Dictionary<int, object?>(4);
                _localValues[propId] = value;
                return;
            }
            _priorityValues ??= new Dictionary<int, SortedDictionary<int, List<(object? Value, PriorityLease? Lease)>>>(2);
            if (!_priorityValues.TryGetValue(propId, out var slots))
            {
                slots = new SortedDictionary<int, List<(object? Value, PriorityLease? Lease)>>();
                _priorityValues[propId] = slots;
            }
            if (!slots.TryGetValue((int)priority, out var list))
            {
                list = new List<(object? Value, PriorityLease? Lease)>(1);
                slots[(int)priority] = list;
            }
            if (lease != null)
            {
                list.Add((value, lease));
            }
            else if (list.Count > 0)
            {
                list[^1] = (value, list[^1].Lease);
            }
            else
            {
                list.Add((value, null));
            }
        }

        internal static bool TryConvertForSetValue(object? value, Type targetType, out object? converted)
        {
            if (value is null)
            {
                converted = null;
                return !targetType.IsValueType || Nullable.GetUnderlyingType(targetType) != null;
            }
            if (targetType.IsInstanceOfType(value))
            {
                converted = value;
                return true;
            }
            var underlying = Nullable.GetUnderlyingType(targetType) ?? targetType;
            if (underlying.IsInstanceOfType(value))
            {
                converted = value;
                return true;
            }
            var srcType = value.GetType();
            if (TryImplicitNumericConversion(value, srcType, underlying, out converted))
                return true;
            // Check user-defined op_Implicit on source or target type
            foreach (var candidateType in new[] { srcType, underlying })
            {
                foreach (var m in candidateType.GetMethods(System.Reflection.BindingFlags.Public | System.Reflection.BindingFlags.Static))
                {
                    if (m.Name != "op_Implicit") continue;
                    var ps = m.GetParameters();
                    if (ps.Length == 1 && ps[0].ParameterType.IsAssignableFrom(srcType) && underlying.IsAssignableFrom(m.ReturnType))
                    {
                        converted = m.Invoke(null, new[] { value });
                        return true;
                    }
                }
            }
            converted = null;
            return false;
        }

        private static bool TryImplicitNumericConversion(object value, Type src, Type dst, out object? converted)
        {
            converted = null;
            if (dst == typeof(double) && src is { } && (src == typeof(float) || src == typeof(int) || src == typeof(uint) || src == typeof(long) || src == typeof(ulong) || src == typeof(short) || src == typeof(ushort) || src == typeof(byte) || src == typeof(sbyte)))
            {
                converted = Convert.ToDouble(value, CultureInfo.InvariantCulture);
                return true;
            }
            if (dst == typeof(float) && (src == typeof(int) || src == typeof(uint) || src == typeof(long) || src == typeof(ulong) || src == typeof(short) || src == typeof(ushort) || src == typeof(byte) || src == typeof(sbyte)))
            {
                converted = Convert.ToSingle(value, CultureInfo.InvariantCulture);
                return true;
            }
            if (dst == typeof(decimal) && (src == typeof(int) || src == typeof(uint) || src == typeof(long) || src == typeof(ulong) || src == typeof(short) || src == typeof(ushort) || src == typeof(byte) || src == typeof(sbyte)))
            {
                converted = Convert.ToDecimal(value, CultureInfo.InvariantCulture);
                return true;
            }
            if (dst == typeof(long) && (src == typeof(int) || src == typeof(uint) || src == typeof(short) || src == typeof(ushort) || src == typeof(byte) || src == typeof(sbyte)))
            {
                converted = Convert.ToInt64(value, CultureInfo.InvariantCulture);
                return true;
            }
            if (dst == typeof(int) && (src == typeof(short) || src == typeof(ushort) || src == typeof(byte) || src == typeof(sbyte)))
            {
                converted = Convert.ToInt32(value, CultureInfo.InvariantCulture);
                return true;
            }
            return false;
        }

        public IDisposable? SetValue(AvaloniaProperty property, object? value, BindingPriority priority = BindingPriority.LocalValue)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (ReferenceEquals(value, BindingOperations.DoNothing)) return null;
            if (ReferenceEquals(value, AvaloniaProperty.UnsetValue))
            {
                ClearPriority(property, priority);
                return null;
            }

            if (!property.IsValidValue(value))
            {
                if (!TryConvertForSetValue(value, property.PropertyType, out value))
                    throw new ArgumentException($"Invalid value for Property '{property.Name}': '{value}' ({value?.GetType().FullName ?? "null"})");
            }

            if (property.IsDirect)
            {
                var oldDirect = GetValueInternal(property);
                var setMethod = property.GetType().GetMethod("InvokeSetter", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic);
                if (setMethod != null) setMethod.Invoke(property, new[] { this, value });
                else
                {
                    _directStore ??= new Dictionary<int, object?>(4);
                    _directStore[property.Id] = value;
                }
                if (!Equals(oldDirect, value))
                {
                    SyncPropertyToFerro(property, oldDirect, value);
                    RaiseUntypedChanged(property, oldDirect, value, BindingPriority.LocalValue);
                }
                return null;
            }

            value = property.CoerceAndValidateUntyped(this, value, isSet: true);
            if (property.IsCoercedFor(this)) Layer(property);
            if (priority == BindingPriority.LocalValue && IsInSlot(property) && !IsAdopted(property)) { property.WriteSlot(this, value, current: false); return null; }
            Layer(property);

            bool hadLocal = priority == BindingPriority.LocalValue
                && _localValues != null && _localValues.ContainsKey(property.Id);
            var oldValue = GetValueInternal(property);

            if (_overriddenCurrentValues != null && _overriddenCurrentValues.TryGetValue(property.Id, out var curOv))
            {
                bool shouldClear = curOv.AttachedPriority == BindingPriority.Unset
                    || priority == curOv.AttachedPriority
                    || (priority != BindingPriority.Animation && (int)priority < (int)curOv.AttachedPriority);
                if (shouldClear)
                    _overriddenCurrentValues.Remove(property.Id);
            }

            PriorityLease? lease = priority == BindingPriority.LocalValue ? null : new PriorityLease(this, property, priority);
            StoreValue(property.Id, value, priority, lease);
            if (property.InheritedBit != 0) UpdateInheritedMask(property);

            var effective = GetValueInternal(property);
            var effPrio = GetEffectivePriority(property);
            if (!Equals(oldValue, effective))
            {
                SyncPropertyToFerro(property, oldValue, effective);
                RaiseUntypedChanged(property, oldValue, effective, effPrio);
                if (property.Inherits)
                    PropagateInheritedPropertyChanged(property, oldValue, effective);
            }
            else if (!hadLocal && priority == BindingPriority.LocalValue)
            {
                SyncPropertyToFerro(property, oldValue, effective);
            }

            return lease;
        }

        public IDisposable? SetValue<T>(StyledProperty<T> property, T value, BindingPriority priority = BindingPriority.LocalValue)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (ReferenceEquals(value, BindingOperations.DoNothing)) return null;
            if (ReferenceEquals(value, AvaloniaProperty.UnsetValue))
            {
                ClearPriority(property, priority);
                return null;
            }
            var coerced = property.CoerceValue(this, value);
            if (property.ValidateValue != null && !property.ValidateValue(coerced))
                throw new ArgumentException($"Invalid value '{coerced}' for property {property.Name}.");

            if (property.IsCoercedFor(this)) Layer(property);
            if (priority == BindingPriority.LocalValue && IsInSlot(property)) { WriteSlot(property, coerced, current: false); return null; }
            Layer(property);

            // Fast path: LocalValue with no higher/style/override slots (99% of calls!)
            if (priority == BindingPriority.LocalValue && _priorityValues == null && _overriddenCurrentValues == null && _styleValues == null)
            {
                bool hadLocalFast = false;
                T oldValFast;
                if (_localValues != null && _localValues.TryGetValue(property.Id, out var rawOld) && !ReferenceEquals(rawOld, AvaloniaProperty.UnsetValue))
                {
                    hadLocalFast = true;
                    oldValFast = rawOld is T tv ? tv : (rawOld is null ? default! : (FerroTypeConverter.Convert(rawOld, typeof(T)) is T c ? c : property.GetDefaultValue(this)));
                }
                else if (_coercedDefaultValues != null && _coercedDefaultValues.TryGetValue(property.Id, out var cdv))
                {
                    oldValFast = cdv is T tv ? tv : default!;
                }
                else if (property.Inherits && _inheritanceParent != null
                    && (property.InheritedBit == 0 || (_inheritanceParent._effectiveInheritedMask & property.InheritedBit) != 0))
                {
                    var inh = _inheritanceParent.GetValueInternal(property);
                    oldValFast = inh is T itv ? itv : (inh is null ? default! : property.GetDefaultValue(this));
                }
                else
                {
                    oldValFast = property.GetDefaultValue(this);
                }

                _localValues ??= new Dictionary<int, object?>(4);
                _localValues[property.Id] = coerced;
                if (property.InheritedBit != 0) UpdateInheritedMask(property);

                if (!EqualityComparer<T>.Default.Equals(oldValFast, coerced))
                {
                    SyncPropertyToFerroTyped(property, oldValFast, coerced);
                    if (typeof(T) == typeof(bool) && property.ReportedBy is not null && KeepsOld(property, oldValFast, coerced)) return null;
                    var args = new AvaloniaPropertyChangedEventArgs<T>(this, property, new Optional<T>(oldValFast), new BindingValue<T>(coerced), BindingPriority.LocalValue);
                    RaiseChanged(property, args);
                    if (property.Inherits)
                        PropagateInheritedPropertyChanged(property, oldValFast, coerced);
                }
                else if (!hadLocalFast)
                {
                    SyncPropertyToFerroTyped(property, oldValFast, coerced);
                }
                return null;
            }

            bool hadLocal = priority == BindingPriority.LocalValue
                && _localValues != null && _localValues.ContainsKey(property.Id);
            var oldValue = GetValue(property);

            if (_overriddenCurrentValues != null && _overriddenCurrentValues.TryGetValue(property.Id, out var curOv))
            {
                bool shouldClear = curOv.AttachedPriority == BindingPriority.Unset
                    || priority == curOv.AttachedPriority
                    || (priority != BindingPriority.Animation && (int)priority < (int)curOv.AttachedPriority);
                if (shouldClear)
                    _overriddenCurrentValues.Remove(property.Id);
            }

            PriorityLease? lease = priority == BindingPriority.LocalValue ? null : new PriorityLease(this, property, priority);
            StoreValue(property.Id, coerced, priority, lease);
            if (property.InheritedBit != 0) UpdateInheritedMask(property);

            var effective = GetValue(property);
            var effPrio = GetEffectivePriority(property);
            if (!EqualityComparer<T>.Default.Equals(oldValue, effective))
            {
                SyncPropertyToFerroTyped(property, oldValue, effective);
                if (typeof(T) == typeof(bool) && property.ReportedBy is not null && KeepsOld(property, oldValue, effective)) return lease;
                var args = new AvaloniaPropertyChangedEventArgs<T>(this, property, new Optional<T>(oldValue), new BindingValue<T>(effective), effPrio);
                RaiseChanged(property, args);
                if (property.Inherits)
                    PropagateInheritedPropertyChanged(property, oldValue, effective);
            }
            else if (!hadLocal && priority == BindingPriority.LocalValue)
            {
                SyncPropertyToFerroTyped(property, oldValue, effective);
            }

            return lease;
        }

        public void SetValue<T>(DirectPropertyBase<T> property, T value)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            var oldValue = property.InvokeGetter(this);
            property.InvokeSetter(this, value);
            if (!EqualityComparer<T>.Default.Equals(oldValue, value))
            {
                SyncPropertyToFerroTyped(property, oldValue, value);
                RaisePropertyChanged(property, oldValue, value);
            }
        }

        public void SetCurrentValue(AvaloniaProperty property, object? value)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (ReferenceEquals(value, BindingOperations.DoNothing)) return;
            if (ReferenceEquals(value, AvaloniaProperty.UnsetValue))
            {
                ClearValue(property);
                return;
            }
            if (property.IsDirect)
            {
                SetValue(property, value);
                return;
            }
            if (!property.IsValidValue(value))
            {
                if (!TryConvertForSetValue(value, property.PropertyType, out value))
                    throw new ArgumentException($"Invalid value for Property '{property.Name}': '{value}'");
            }
            var uncoerced = value;
            var coerced = property.CoerceAndValidateUntyped(this, value, isSet: true);
            if (property.IsCoercedFor(this)) Layer(property);
            if (IsInSlot(property)) { property.WriteSlot(this, coerced, current: true); return; }
            var oldValue = GetValueInternal(property);
            var prio = TryGetEffectiveSlot(property.Id, out _, out var sp) ? sp : BindingPriority.Unset;
            _overriddenCurrentValues ??= new Dictionary<int, (object?, object?, BindingPriority)>(2);
            _overriddenCurrentValues[property.Id] = (uncoerced, coerced, prio);
            if (property.InheritedBit != 0) UpdateInheritedMask(property);
            if (!Equals(oldValue, coerced))
            {
                SyncPropertyToFerro(property, oldValue, coerced);
                RaiseUntypedChanged(property, oldValue, coerced, prio);
                if (property.Inherits)
                    PropagateInheritedPropertyChanged(property, oldValue, coerced);
            }
        }

        public void SetCurrentValue<T>(StyledProperty<T> property, T value)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (ReferenceEquals(value, BindingOperations.DoNothing)) return;
            if (ReferenceEquals(value, AvaloniaProperty.UnsetValue))
            {
                ClearValue(property);
                return;
            }
            var coerced = property.CoerceValue(this, value);
            if (property.ValidateValue != null && !property.ValidateValue(coerced))
                throw new ArgumentException($"Invalid value '{coerced}' for property {property.Name}.");
            if (property.IsCoercedFor(this)) Layer(property);
            if (IsInSlot(property)) { WriteSlot(property, coerced, current: true); return; }
            var oldValue = GetValue(property);
            var prio = TryGetEffectiveSlot(property.Id, out _, out var sp) ? sp : BindingPriority.Unset;
            _overriddenCurrentValues ??= new Dictionary<int, (object?, object?, BindingPriority)>(2);
            _overriddenCurrentValues[property.Id] = (value, coerced, prio);
            if (property.InheritedBit != 0) UpdateInheritedMask(property);
            if (!EqualityComparer<T>.Default.Equals(oldValue, coerced))
            {
                SyncPropertyToFerroTyped(property, oldValue, coerced);
                if (typeof(T) == typeof(bool) && property.ReportedBy is not null && KeepsOld(property, oldValue, coerced)) return;
                var args = new AvaloniaPropertyChangedEventArgs<T>(this, property, new Optional<T>(oldValue), new BindingValue<T>(coerced), prio);
                RaiseChanged(property, args);
                if (property.Inherits)
                    PropagateInheritedPropertyChanged(property, oldValue, coerced);
            }
        }

        public void ClearValue(AvaloniaProperty property)
        {
            VerifyAccessIfStrict();
            if (property is null) return;
            var oldValue = GetValueInternal(property);
            if (_bindings != null && _bindings.Remove(property.Id, out var sub))
                sub.Dispose();
            if (IsInSlot(property))
            {
                ClearSlot(property);
                var now = GetValueInternal(property);
                if (!Equals(oldValue, now)) RaiseUntypedChanged(property, oldValue, now, GetEffectivePriority(property));
                return;
            }
            _overriddenCurrentValues?.Remove(property.Id);
            _coercedDefaultValues?.Remove(property.Id);
            _localValues?.Remove(property.Id);
            _directStore?.Remove(property.Id);
            if (property.InheritedBit != 0) UpdateInheritedMask(property);

            if (property.IsDirect)
            {
                var defVal = property.GetDefaultValueUntyped(GetType());
                var setMethod = property.GetType().GetMethod("InvokeSetter", System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic);
                if (setMethod != null) setMethod.Invoke(property, new[] { this, defVal });
            }

            var newValue = GetValueInternal(property);
            if (_ferroHandle != 0 && FerroNative.IsAvailable)
            {
                // What a style or a template gives the property is its value again.
                if (property.FastSyncKind != FerroFastSyncKind.Generic || TryGetEffectiveSlot(property.Id, out _, out _))
                    SyncPropertyToFerro(property, oldValue, newValue);
                else if (property.FerroPropertyId > 0)
                {
                    if (FerroSharedRing.ActiveBatchRing is { } ring)
                        ring.EnqueueClear(_ferroHandle, property.FerroPropertyId);
                    else
                        FerroNative.Clear(_ferroHandle, property.FerroPropertyId);
                }
            }

            if (!Equals(oldValue, newValue))
            {
                var effPrio = GetEffectivePriority(property);
                RaiseUntypedChanged(property, oldValue, newValue, effPrio);
                if (property.Inherits)
                    PropagateInheritedPropertyChanged(property, oldValue, newValue);
            }
        }

        public void ClearValue<T>(AvaloniaProperty<T> property) => ClearValue((AvaloniaProperty)property);
        public void ClearValue<T>(StyledProperty<T> property) => ClearValue((AvaloniaProperty)property);
        public void ClearValue<T>(DirectPropertyBase<T> property) => ClearValue((AvaloniaProperty)property);

        public void CoerceValue(AvaloniaProperty property)
        {
            VerifyAccessIfStrict();
            if (property is null || property.IsDirect) return;
            var oldValue = GetValueInternal(property);
            if (IsInSlot(property))
            {
                // FerroUI coerces its own values.
                if (!property.IsCoercedFor(this)) return;
                Layer(property);
            }
            (object? UncoercedValue, object? CoercedValue, BindingPriority AttachedPriority) curOv = default;
            bool hasOverride = _overriddenCurrentValues != null && _overriddenCurrentValues.TryGetValue(property.Id, out curOv);
            bool hasSlot = TryGetEffectiveSlot(property.Id, out var slotVal, out var sp);
            object? baseValue;
            if (hasOverride)
                baseValue = curOv.UncoercedValue;
            else if (hasSlot)
                baseValue = slotVal;
            else if (property.Inherits && _inheritanceParent != null)
                baseValue = _inheritanceParent.GetValueInternal(property);
            else
                baseValue = property.GetDefaultValueUntyped(GetType());

            var coerced = property.CoerceAndValidateUntyped(this, baseValue);
            if (!Equals(oldValue, coerced))
            {
                if (hasOverride)
                {
                    _overriddenCurrentValues![property.Id] = (curOv.UncoercedValue, coerced, curOv.AttachedPriority);
                    _coercedDefaultValues?.Remove(property.Id);
                }
                else if (hasSlot)
                {
                    StoreValue(property.Id, coerced, sp);
                    _coercedDefaultValues?.Remove(property.Id);
                }
                else
                {
                    if (Equals(coerced, baseValue))
                    {
                        _coercedDefaultValues?.Remove(property.Id);
                    }
                    else
                    {
                        _coercedDefaultValues ??= new Dictionary<int, object?>(2);
                        _coercedDefaultValues[property.Id] = coerced;
                    }
                }
                if (property.InheritedBit != 0) UpdateInheritedMask(property);
                SyncPropertyToFerro(property, oldValue, coerced);
                RaiseUntypedChanged(property, oldValue, coerced, GetEffectivePriority(property));
                if (property.Inherits)
                    PropagateInheritedPropertyChanged(property, oldValue, coerced);
            }
            else if (hasOverride || hasSlot)
            {
                // A value of its own, which FerroUI may have coerced with others. A default one stays free to be bound there.
                SyncPropertyToFerro(property, null, oldValue);
            }
        }

        private void ReleasePriorityLease(AvaloniaProperty property, BindingPriority priority, PriorityLease lease)
        {
            Layer(property);
            var oldValue = GetValueInternal(property);
            if (_priorityValues != null && _priorityValues.TryGetValue(property.Id, out var slots)
                && slots.TryGetValue((int)priority, out var list))
            {
                for (int i = list.Count - 1; i >= 0; i--)
                {
                    if (ReferenceEquals(list[i].Lease, lease))
                    {
                        list.RemoveAt(i);
                        break;
                    }
                }
                if (list.Count == 0)
                    slots.Remove((int)priority);
            }
            if (_overriddenCurrentValues != null && _overriddenCurrentValues.TryGetValue(property.Id, out var curOv))
            {
                if (curOv.AttachedPriority == priority || curOv.AttachedPriority == BindingPriority.Unset)
                    _overriddenCurrentValues.Remove(property.Id);
            }
            if (property.InheritedBit != 0) UpdateInheritedMask(property);
            var newValue = GetValueInternal(property);
            if (!Equals(oldValue, newValue))
            {
                SyncPropertyToFerro(property, oldValue, newValue);
                RaiseUntypedChanged(property, oldValue, newValue, GetEffectivePriority(property));
                if (property.Inherits)
                    PropagateInheritedPropertyChanged(property, oldValue, newValue);
            }
        }

        private void ClearPriority(AvaloniaProperty property, BindingPriority priority)
        {
            if (IsInSlot(property))
            {
                if (priority != BindingPriority.LocalValue) return;
                var had = GetValueInternal(property);
                ClearSlot(property);
                var now = GetValueInternal(property);
                if (!Equals(had, now)) RaiseUntypedChanged(property, had, now, GetEffectivePriority(property));
                return;
            }
            var oldValue = GetValueInternal(property);
            if (priority == BindingPriority.LocalValue)
                _localValues?.Remove(property.Id);
            else if (_priorityValues != null && _priorityValues.TryGetValue(property.Id, out var slots))
                slots.Remove((int)priority);
            if (_overriddenCurrentValues != null && _overriddenCurrentValues.TryGetValue(property.Id, out var curOv))
            {
                if (curOv.AttachedPriority == priority || curOv.AttachedPriority == BindingPriority.Unset)
                    _overriddenCurrentValues.Remove(property.Id);
            }
            if (property.InheritedBit != 0) UpdateInheritedMask(property);
            var newValue = GetValueInternal(property);
            if (!Equals(oldValue, newValue))
            {
                SyncPropertyToFerro(property, oldValue, newValue);
                RaiseUntypedChanged(property, oldValue, newValue, GetEffectivePriority(property));
                if (property.Inherits)
                    PropagateInheritedPropertyChanged(property, oldValue, newValue);
            }
        }

        internal void AddStyleFrame(StyleValueFrame frame)
        {
            _styleFrames ??= new List<StyleValueFrame>(4);
            _styleFrames.Add(frame);
            if (frame.IsActive)
                ReevaluateFrameProperties(frame);
        }

        internal void RemoveStyleFrame(StyleValueFrame frame)
        {
            if (_styleFrames is null || !_styleFrames.Remove(frame))
                return;
            bool wasActive = frame.IsActive;
            frame.IsActive = false;
            frame.DeactivateAllBindings();
            if (wasActive)
                ReevaluateFrameProperties(frame);
        }

        internal void UpdateStyleFrameActive(StyleValueFrame frame, bool active)
        {
            if (frame.IsActive == active) return;
            frame.IsActive = active;
            if (!active)
                frame.DeactivateAllBindings();
            ReevaluateFrameProperties(frame);
        }

        private void ReevaluateFrameProperties(StyleValueFrame frame)
        {
            for (int i = 0; i < frame.Entries.Count; i++)
                ReevaluateStyledProperty(frame.Entries[i].Property);
        }

        private void ReevaluateStyledProperty(AvaloniaProperty property)
        {
            StyleValueFrame? bestFrame = null;
            StyleSetterEntry? bestEntry = null;

            if (_styleFrames != null)
            {
                for (int f = 0; f < _styleFrames.Count; f++)
                {
                    var frame = _styleFrames[f];
                    if (!frame.IsActive) continue;
                    for (int e = 0; e < frame.Entries.Count; e++)
                    {
                        var entry = frame.Entries[e];
                        if (entry.Property != property) continue;
                        if (bestFrame is null || IsHigherStyleFrame(frame, bestFrame))
                        {
                            bestFrame = frame;
                            bestEntry = entry;
                        }
                    }
                }
            }

            (object? Value, BindingPriority Priority, StyleValueFrame Frame, StyleSetterEntry Entry) prevSlot = default;
            bool hadPrev = _styleValues != null && _styleValues.TryGetValue(property.Id, out prevSlot);
            var prevEntry = hadPrev ? prevSlot.Entry : null;

            if (ReferenceEquals(prevEntry, bestEntry))
                return;

            // Deactivate outgoing binding entry BEFORE applying incoming value so outgoing TwoWay bindings
            // never write back the incoming style's value and immediately drop INPC subscriptions!
            prevEntry?.Deactivate();
            Layer(property);

            if (bestEntry is null || bestFrame is null)
            {
                var oldValue = GetValueInternal(property);
                _styleValues?.Remove(property.Id);
                if (_overriddenCurrentValues != null && hadPrev && _overriddenCurrentValues.TryGetValue(property.Id, out var curOv)
                    && curOv.AttachedPriority == prevSlot.Priority)
                {
                    _overriddenCurrentValues.Remove(property.Id);
                }
                if (property.InheritedBit != 0) UpdateInheritedMask(property);
                var newValue = GetValueInternal(property);
                if (!Equals(oldValue, newValue))
                {
                    SyncPropertyToFerro(property, oldValue, newValue);
                    RaiseUntypedChanged(property, oldValue, newValue, GetEffectivePriority(property));
                    if (property.Inherits)
                        PropagateInheritedPropertyChanged(property, oldValue, newValue);
                }
                return;
            }

            if (bestEntry.RawValue is BindingBase bb)
            {
                _styleValues ??= new Dictionary<int, (object?, BindingPriority, StyleValueFrame, StyleSetterEntry)>(4);
                _styleValues[property.Id] = (AvaloniaProperty.UnsetValue, bestFrame.Priority, bestFrame, bestEntry);
                var capturedFrame = bestFrame;
                var capturedEntry = bestEntry;
                bestEntry.ActiveBinding = bb.CreateExpression(
                    this,
                    property,
                    bestFrame.Priority,
                    val => OnStyleBindingValue(property, capturedFrame, capturedEntry, val));
                return;
            }

            object? resolved = bestEntry.ResolveStaticValue(property);
            ApplyResolvedStyleValue(property, bestFrame, bestEntry, resolved);
        }

        private void OnStyleBindingValue(AvaloniaProperty property, StyleValueFrame frame, StyleSetterEntry entry, object? value)
        {
            if (!frame.IsActive) return;
            if (_styleValues == null || !_styleValues.TryGetValue(property.Id, out var cur) || !ReferenceEquals(cur.Entry, entry))
                return;
            if (ReferenceEquals(value, BindingOperations.DoNothing)) return;
            if (value is BindingNotification bn)
            {
                if (!bn.HasValue)
                {
                    ApplyResolvedStyleValue(property, frame, entry, AvaloniaProperty.UnsetValue);
                    return;
                }
                value = bn.Value;
            }
            ApplyResolvedStyleValue(property, frame, entry, value);
        }

        private void ApplyResolvedStyleValue(AvaloniaProperty property, StyleValueFrame frame, StyleSetterEntry entry, object? value)
        {
            if (property.IsDirect)
            {
                if (ReferenceEquals(value, AvaloniaProperty.UnsetValue))
                    value = property.GetDefaultValueUntyped(GetType());
                SetValue(property, value);
                return;
            }

            var oldValue = GetValueInternal(property);

            if (ReferenceEquals(value, AvaloniaProperty.UnsetValue))
            {
                _styleValues ??= new Dictionary<int, (object?, BindingPriority, StyleValueFrame, StyleSetterEntry)>(4);
                _styleValues[property.Id] = (AvaloniaProperty.UnsetValue, frame.Priority, frame, entry);
            }
            else
            {
                if (!property.IsValidValue(value))
                {
                    if (!TryConvertForSetValue(value, property.PropertyType, out value))
                        return;
                }
                value = property.CoerceAndValidateUntyped(this, value);

                if (_overriddenCurrentValues != null && _overriddenCurrentValues.TryGetValue(property.Id, out var curOv))
                {
                    if (curOv.AttachedPriority == BindingPriority.Unset || (int)frame.Priority <= (int)curOv.AttachedPriority)
                        _overriddenCurrentValues.Remove(property.Id);
                }

                _styleValues ??= new Dictionary<int, (object?, BindingPriority, StyleValueFrame, StyleSetterEntry)>(4);
                _styleValues[property.Id] = (value, frame.Priority, frame, entry);
            }

            if (property.InheritedBit != 0) UpdateInheritedMask(property);
            var effective = GetValueInternal(property);
            var effPrio = GetEffectivePriority(property);
            if (!Equals(oldValue, effective))
            {
                SyncPropertyToFerro(property, oldValue, effective);
                RaiseUntypedChanged(property, oldValue, effective, effPrio);
                if (property.Inherits)
                    PropagateInheritedPropertyChanged(property, oldValue, effective);
            }
        }

        private static bool IsHigherStyleFrame(StyleValueFrame candidate, StyleValueFrame current)
        {
            // Smaller BindingPriority integer wins (StyleTrigger = 1 beats Style = 3)
            int cmp = ((int)candidate.Priority).CompareTo((int)current.Priority);
            if (cmp != 0) return cmp < 0;
            // Higher StyleFrameKind wins (Style = 2 beats TemplatedParentTheme = 1 beats Theme = 0)
            cmp = ((int)candidate.Kind).CompareTo((int)current.Kind);
            if (cmp != 0) return cmp > 0;
            // Later Order wins
            return candidate.Order >= current.Order;
        }

        protected void RaisePropertyChanged<T>(DirectPropertyBase<T> property, T oldValue, T newValue)
        {
            var args = new AvaloniaPropertyChangedEventArgs<T>(this, property, new Optional<T>(oldValue), new BindingValue<T>(newValue), BindingPriority.LocalValue);
            RaiseChanged(property, args);
        }

        protected bool SetAndRaise<T>(DirectPropertyBase<T> property, ref T field, T value)
        {
            if (EqualityComparer<T>.Default.Equals(field, value)) return false;
            var old = field;
            field = value;
            SetDirectStoreValue(property, value);
            SyncPropertyToFerroTyped(property, old, value);
            RaisePropertyChanged(property, old, value);
            return true;
        }

        private void RaiseUntypedChanged(AvaloniaProperty property, object? oldValue, object? newValue, BindingPriority priority)
        {
            var args = property.CreateChangedEventArgs(this, oldValue, newValue, priority);
            RaiseChanged(property, args);
        }

        private void RaiseChanged(AvaloniaProperty property, AvaloniaPropertyChangedEventArgs args)
        {
            // Those who hear of the change may write other properties.
            bool isWritten = property.ReportedBy is not null && TakeWritten(property);
            OnPropertyChangedCore(args);
            OnOwnPropertyChanged(args);
            OnPropertyChanged(args);
            property.NotifyChanged(args);
            _propertyChanged?.Invoke(this, args);
            _inpcHandler?.Invoke(this, new PropertyChangedEventArgs(property.Name));
            if (isWritten) property.ReadBack(this);
            // An element the control did not take as its child is shown where FerroUI puts it.
            if (property.HoldsElement && args.NewValue is Visual { VisualParent: null } element) element.WatchAttachment();
        }

        protected virtual void OnPropertyChangedCore(AvaloniaPropertyChangedEventArgs change) { }
        protected virtual void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change) { }

        /// <summary>What a class of this package does with a change where the same class of Avalonia does not override
        /// <see cref="OnPropertyChanged"/>: a subclass compiled against Avalonia calls past such an override.</summary>
        private protected virtual void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change) { }
        protected virtual void UpdateDataValidation(AvaloniaProperty property, BindingValueType state, Exception? error) { }

        /// <summary>
        /// High-performance shared-memory signal binding: allocates a lock-free `FerroSignalTable` slot
        /// bound to this AvaloniaProperty so subsequent writes execute as ~5 ns raw `Volatile`/`Interlocked`
        /// operations with zero P/Invoke transitions.
        /// </summary>
        public FerroSharedSignalHandle<T> BindSharedSignal<T>(AvaloniaProperty<T> property)
        {
            var handle = FerroHandle;
            if (handle == 0 || property.FerroPropertyId <= 0 || !FerroNative.IsAvailable)
                return default;
            var kind = typeof(T) == typeof(double) || typeof(T) == typeof(float) ? FerroSignalKind.F64
                : typeof(T) == typeof(bool) ? FerroSignalKind.Bool
                : typeof(T) == typeof(int) || typeof(T) == typeof(long) || typeof(T).IsEnum ? FerroSignalKind.I64
                : FerroSignalKind.Handle;
            Layer(property);
            var signals = FerroSharedSignals.GetOrInit();
            var slot = signals.AllocSlot(kind);
            var bindId = signals.BindProperty(slot, handle, property.FerroPropertyId);
            _signalBindings ??= new Dictionary<int, (int, long)>();
            _signalBindings[property.Id] = (slot, bindId);
            return new FerroSharedSignalHandle<T>(signals, slot, bindId);
        }

        /// <summary>
        /// Fastest-path property synchronization to native FerroUI C ABI:
        /// 1. Bound `FerroSharedSignals` slot (lock-free shared memory, ~5 ns)
        /// 2. Precomputed v2 zero-parse binary setters (`Brush`, `Thickness`, `CornerRadius`, `BoxShadow`, `RenderTransform`, `Grid`, `Canvas`, `Image`, `Scroll`, `Path`)
        /// 3. Active `FerroSharedRing` batch (shared-memory command ring)
        /// 4. Direct function-pointer table `FerroNative.Api->Set*` (UTF-16 `SetStr16`, scalar, handle)
        /// </summary>
        internal void SyncPropertyToFerroTyped<T>(AvaloniaProperty prop, T oldValue, T value)
        {
            var handle = _ferroHandle;
            if (handle == 0 || IsSyncSuspended || !FerroNative.IsAvailable || IsAdopted(prop)) return;

            // Fast path 0: precomputed v2 binary native setters (zero string formatting/parsing!)
            var fast = prop.FastSyncKind;
            if (fast != FerroFastSyncKind.Generic)
            {
                if (typeof(T) == typeof(Thickness) && fast == FerroFastSyncKind.Thickness)
                {
                    var th = Unsafe.As<T, Thickness>(ref value);
                    FerroNative.SetThickness(handle, prop.FastSlot, th.Left, th.Top, th.Right, th.Bottom);
                    return;
                }
                if (typeof(T) == typeof(CornerRadius) && fast == FerroFastSyncKind.CornerRadius)
                {
                    var cr = Unsafe.As<T, CornerRadius>(ref value);
                    FerroNative.SetCornerRadius(handle, cr.TopLeft, cr.TopRight, cr.BottomRight, cr.BottomLeft);
                    return;
                }
                if (typeof(T) == typeof(double))
                {
                    double d = Unsafe.As<T, double>(ref value);
                    if (fast == FerroFastSyncKind.CanvasLeft) { FerroNative.CanvasSetPos(handle, d, double.NaN); return; }
                    if (fast == FerroFastSyncKind.CanvasTop) { FerroNative.CanvasSetPos(handle, double.NaN, d); return; }
                }
                if (typeof(T) == typeof(int))
                {
                    int iv = Unsafe.As<T, int>(ref value);
                    switch (fast)
                    {
                        case FerroFastSyncKind.GridRow: FerroNative.GridSetCell(handle, iv, -1, -1, -1); return;
                        case FerroFastSyncKind.GridColumn: FerroNative.GridSetCell(handle, -1, iv, -1, -1); return;
                        case FerroFastSyncKind.GridRowSpan: FerroNative.GridSetCell(handle, -1, -1, iv, -1); return;
                        case FerroFastSyncKind.GridColumnSpan: FerroNative.GridSetCell(handle, -1, -1, -1, iv); return;
                    }
                }
                if (typeof(T) == typeof(BoxShadows) && fast == FerroFastSyncKind.BoxShadow)
                {
                    var bs = Unsafe.As<T, BoxShadows>(ref value);
                    if (bs.Count == 1)
                    {
                        var s0 = bs[0];
                        FerroNative.SetBoxShadow(handle, s0.OffsetX, s0.OffsetY, s0.Blur, s0.Spread, s0.Color.ToUInt32(), s0.IsInset);
                        return;
                    }
                }
                SyncPropertyToFerro(prop, oldValue, value);
                return;
            }

            if (prop.FerroPropertyId <= 0) return;

            // Fast path 1: bound shared-memory signal slot
            if (_signalBindings != null && _signalBindings.TryGetValue(prop.Id, out var sig))
            {
                var signals = FerroSharedSignals.GetOrInit();
                if (typeof(T) == typeof(double)) { signals.WriteF64(sig.Slot, Unsafe.As<T, double>(ref value)); return; }
                if (typeof(T) == typeof(bool)) { signals.WriteBool(sig.Slot, Unsafe.As<T, bool>(ref value)); return; }
                if (typeof(T) == typeof(int)) { signals.WriteI64(sig.Slot, Unsafe.As<T, int>(ref value)); return; }
                if (typeof(T) == typeof(long)) { signals.WriteI64(sig.Slot, Unsafe.As<T, long>(ref value)); return; }
            }

            // Fast path 2: active shared-memory command ring batch (single field read when not batching)
            if (prop.ReportedBy is not null && prop.IsReportedBy(this) && (typeof(T) == typeof(double) || typeof(T) == typeof(int)))
            {
                FerroSharedRing.FlushIfPending();
                using (Writing(prop))
                {
                    if (typeof(T) == typeof(double)) FerroNative.SetF64(handle, prop.FerroPropertyId, Unsafe.As<T, double>(ref value));
                    else FerroNative.SetI64(handle, prop.FerroPropertyId, Unsafe.As<T, int>(ref value));
                }
                return;
            }

            var ring = BatchFor(prop);
            bool useRing = ring != null;

            if (typeof(T) == typeof(double))
            {
                double d = Unsafe.As<T, double>(ref value);
                if (useRing) ring!.EnqueueSetF64(handle, prop.FerroPropertyId, d);
                else FerroNative.SetF64(handle, prop.FerroPropertyId, d);
                return;
            }
            if (typeof(T) == typeof(bool))
            {
                bool b = Unsafe.As<T, bool>(ref value);
                if (useRing) ring!.EnqueueSetBool(handle, prop.FerroPropertyId, b);
                else FerroNative.SetBool(handle, prop.FerroPropertyId, b);
                return;
            }
            if (typeof(T) == typeof(int))
            {
                long i = Unsafe.As<T, int>(ref value);
                if (useRing) ring!.EnqueueSetI64(handle, prop.FerroPropertyId, i);
                else FerroNative.SetI64(handle, prop.FerroPropertyId, i);
                return;
            }
            if (typeof(T) == typeof(long))
            {
                long l = Unsafe.As<T, long>(ref value);
                if (useRing) ring!.EnqueueSetI64(handle, prop.FerroPropertyId, l);
                else FerroNative.SetI64(handle, prop.FerroPropertyId, l);
                return;
            }
            if (typeof(T) == typeof(string))
            {
                var s = Unsafe.As<T, string?>(ref value);
                if (useRing) ring!.EnqueueSetStr16(handle, prop.FerroPropertyId, s);
                else FerroNative.SetStr16(handle, prop.FerroPropertyId, s);
                return;
            }

            SyncPropertyToFerro(prop, oldValue, value);
        }

        /// <summary>The batch a write waits in. One to a property FerroUI changes too goes at once, after what waits:
        /// the answer is about the value .NET has then.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private FerroSharedRing? BatchFor(AvaloniaProperty prop)
        {
            var ring = FerroSharedRing.ActiveBatchRing;
            if (ring is null || prop.ReportedBy is null || !prop.IsReportedBy(this)) return ring;
            FerroSharedRing.FlushIfPending();
            return null;
        }

        /// <summary>Gives FerroUI the default an application has for its class.</summary>
        internal virtual void SendDefault(AvaloniaProperty property, object? value)
        {
            Layer(property);
            SyncPropertyToFerro(property, null, value);
        }

        /// <summary>FerroUI has a new value already, or gets it in another way.</summary>
        private protected bool IsSyncSuspended;

        internal void SyncPropertyToFerro(AvaloniaProperty prop, object? oldValue, object? value)
        {
            var handle = _ferroHandle;
            if (handle == 0 || IsSyncSuspended || !FerroNative.IsAvailable || IsAdopted(prop)) return;

            var ring = BatchFor(prop);
            bool useRing = ring != null;

            // v2 zero-parse binary setters (handles null clearing & rich Avalonia media/transform/layout types!)
            switch (prop.FastSyncKind)
            {
                case FerroFastSyncKind.Brush when this is StyledElement && value is null or IImmutableSolidColorBrush || ReferenceEquals(value, AvaloniaProperty.UnsetValue):
                {
                    var paint = Media.NativeMedia.Paint(value as IBrush);
                    if (useRing) ring!.EnqueueSetSolidBrush(handle, prop.FastSlot, paint.Argb, isNull: paint.IsSet == 0);
                    else FerroNative.SetSolidBrush(handle, prop.FastSlot, paint.Argb, isNull: paint.IsSet == 0);
                    return;
                }
                case FerroFastSyncKind.Thickness when value is Thickness th:
                    FerroNative.SetThickness(handle, prop.FastSlot, th.Left, th.Top, th.Right, th.Bottom);
                    return;
                case FerroFastSyncKind.CornerRadius when value is CornerRadius cr:
                    FerroNative.SetCornerRadius(handle, cr.TopLeft, cr.TopRight, cr.BottomRight, cr.BottomLeft);
                    return;
                case FerroFastSyncKind.BoxShadow when value is BoxShadows { Count: 1 } bs:
                    if (bs.Count > 0)
                    {
                        var s0 = bs[0];
                        FerroNative.SetBoxShadow(handle, s0.OffsetX, s0.OffsetY, s0.Blur, s0.Spread, s0.Color.ToUInt32(), s0.IsInset);
                    }
                    return;
                case FerroFastSyncKind.TextTrimming:
                    FerroNative.SetTextTrimming(handle, (value as TextTrimming)?.FerroMode ?? 0);
                    return;
                case FerroFastSyncKind.GridRow when value is int r:
                    if (useRing) ring.EnqueueGridSetCell(handle, r, -1, -1, -1);
                    else FerroNative.GridSetCell(handle, r, -1, -1, -1);
                    return;
                case FerroFastSyncKind.GridColumn when value is int c:
                    if (useRing) ring.EnqueueGridSetCell(handle, -1, c, -1, -1);
                    else FerroNative.GridSetCell(handle, -1, c, -1, -1);
                    return;
                case FerroFastSyncKind.GridRowSpan when value is int rs:
                    if (useRing) ring.EnqueueGridSetCell(handle, -1, -1, rs, -1);
                    else FerroNative.GridSetCell(handle, -1, -1, rs, -1);
                    return;
                case FerroFastSyncKind.GridColumnSpan when value is int cs:
                    if (useRing) ring.EnqueueGridSetCell(handle, -1, -1, -1, cs);
                    else FerroNative.GridSetCell(handle, -1, -1, -1, cs);
                    return;
                case FerroFastSyncKind.CanvasLeft when value is double lx:
                    if (useRing) ring.EnqueueCanvasSetPos(handle, lx, double.NaN);
                    else FerroNative.CanvasSetPos(handle, lx, double.NaN);
                    return;
                case FerroFastSyncKind.CanvasTop when value is double ty:
                    if (useRing) ring.EnqueueCanvasSetPos(handle, double.NaN, ty);
                    else FerroNative.CanvasSetPos(handle, double.NaN, ty);
                    return;
                case FerroFastSyncKind.ScrollOffset when value is Vector off:
                    if (useRing) ring.EnqueueSetScrollOffset(handle, off.X, off.Y);
                    else FerroNative.ScrollSetOffset(handle, off.X, off.Y);
                    return;
                case FerroFastSyncKind.StrokeLineCap when value is PenLineCap plc:
                {
                    if (prop.FerroPropertyId > 0)
                        FerroNative.SetStr16(handle, prop.FerroPropertyId, plc.ToString());
                    return;
                }
            }

            if (prop.FerroPropertyId <= 0) return;
            var pid = prop.FerroPropertyId;
            // Null is a value where the default is another one, as of a check box with three states.
            if (value is null && Nullable.GetUnderlyingType(prop.PropertyType) is not null && prop.GetDefaultValueUntyped(GetType()) is not null)
            {
                if (useRing) ring!.EnqueueSetHandle(handle, pid, 0);
                else FerroNative.SetHandle(handle, pid, 0);
                return;
            }
            if (value is null || ReferenceEquals(value, AvaloniaProperty.UnsetValue))
            {
                if (useRing) ring!.EnqueueClear(handle, pid);
                else FerroNative.Clear(handle, pid);
                return;
            }

            switch (value)
            {
                case double d:
                    if (useRing) ring.EnqueueSetF64(handle, pid, d); else FerroNative.SetF64(handle, pid, d);
                    return;
                case float f:
                    if (useRing) ring.EnqueueSetF64(handle, pid, f); else FerroNative.SetF64(handle, pid, f);
                    return;
                case bool b:
                    if (useRing) ring.EnqueueSetBool(handle, pid, b); else FerroNative.SetBool(handle, pid, b);
                    return;
                case int i:
                    if (useRing) ring.EnqueueSetI64(handle, pid, i); else FerroNative.SetI64(handle, pid, i);
                    return;
                case long l:
                    if (useRing) ring.EnqueueSetI64(handle, pid, l); else FerroNative.SetI64(handle, pid, l);
                    return;
                case Enum e:
                    if (prop.FerroKind == FerroPropKind.Enum || prop.FerroKind == FerroPropKind.Parsed)
                    {
                        var en = e.ToString();
                        if (useRing) ring.EnqueueSetStr16(handle, pid, en); else FerroNative.SetStr16(handle, pid, en);
                    }
                    else
                    {
                        var ev = Convert.ToInt64(e, CultureInfo.InvariantCulture);
                        if (useRing) ring.EnqueueSetI64(handle, pid, ev); else FerroNative.SetI64(handle, pid, ev);
                    }
                    return;
                case string s:
                    if (useRing) ring.EnqueueSetStr16(handle, pid, s); else FerroNative.SetStr16(handle, pid, s);
                    return;
                case Avalonia.Animation.IPageTransition transition:
                    Avalonia.Animation.PageTransitions.Send(handle, pid, transition);
                    return;
                case char letter:
                    FerroNative.SetStr16(handle, pid, letter == 0 ? "" : letter.ToString());
                    return;
                case AvaloniaObject or Media.Imaging.Bitmap or IBrush and not ISolidColorBrush or IPen or IDashStyle or IEffect when Media.NativeMedia.HandleOf(value) is not 0 and var known:
                    if (useRing) ring!.EnqueueSetHandle(handle, pid, known); else FerroNative.SetHandle(handle, pid, known);
                    return;
                case Input.Cursor { Picture: null } cursor:
                    FerroNative.SetStr16(handle, pid, cursor.ToString());
                    return;
                case Input.Cursor { Picture: { } picture } cursor:
                    FerroImports.SetCursor(handle, picture.FerroHandle, cursor.HotSpot.X, cursor.HotSpot.Y);
                    return;
                case Styling.ThemeVariant { Key: string variant }:
                    FerroNative.SetStr16(handle, pid, variant);
                    return;
                case Media.INativeIcon icon:
                    FerroImports.SetIcon(handle, pid, icon.Bitmap.FerroHandle);
                    return;
                case IEnumerable<double> dashes when this is not Media.DashStyle:
                    Media.MediaParts.Set(this, dashes);
                    return;
                case ISolidColorBrush sb:
                {
                    var cs = sb.Color.ToString();
                    if (useRing) ring.EnqueueSetStr16(handle, pid, cs); else FerroNative.SetStr16(handle, pid, cs);
                    return;
                }
                case Color c:
                {
                    var cs = c.ToString();
                    if (useRing) ring.EnqueueSetStr16(handle, pid, cs); else FerroNative.SetStr16(handle, pid, cs);
                    return;
                }
                case Thickness th:
                {
                    var ts = th.ToString();
                    if (useRing) ring.EnqueueSetStr16(handle, pid, ts); else FerroNative.SetStr16(handle, pid, ts);
                    return;
                }
                case CornerRadius cr:
                {
                    var cs = cr.ToString();
                    if (useRing) ring.EnqueueSetStr16(handle, pid, cs); else FerroNative.SetStr16(handle, pid, cs);
                    return;
                }
                case FontFamily ff:
                    if (useRing) ring.EnqueueSetStr16(handle, pid, ff.NativeName); else FerroNative.SetStr16(handle, pid, ff.NativeName);
                    return;
                default:
                    // A number of a property is that of its name, whose first class may have values of another kind.
                    if ((prop.FerroKind is FerroPropKind.String or FerroPropKind.Parsed || value is decimal or DateTime or DateTimeOffset or TimeSpan) && TextOf(value) is { } text)
                    {
                        if (useRing) ring.EnqueueSetStr16(handle, pid, text); else FerroNative.SetStr16(handle, pid, text);
                    }
                    return;
            }
        }

        /// <summary>The text FerroUI reads a value from, as markup has it; null for one only .NET knows.</summary>
        internal static string? TextOf(object value)
        {
            if (value is ITransform transform) value = transform.Value;
            return value switch
            {
                Matrix m => string.Create(CultureInfo.InvariantCulture, $"matrix({m.M11},{m.M12},{m.M21},{m.M22},{m.M31},{m.M32})"),
                IEnumerable<Point> points => string.Join(" ", points.Select(static p => string.Create(CultureInfo.InvariantCulture, $"{p.X},{p.Y}"))),
                // The same in every culture, as FerroUI reads it with its own.
                DateTime or DateTimeOffset => ((IFormattable)value).ToString("o", CultureInfo.InvariantCulture),
                IFormattable formattable => formattable.ToString(null, CultureInfo.InvariantCulture),
                ValueType => value.ToString(),
                _ => null,
            };
        }

        private bool IsDataValidationEnabled(AvaloniaProperty property)
            => property.GetMetadata(GetType()).EnableDataValidation == true;

        private void NotifyDataValidation(AvaloniaProperty property, BindingValueType state, Exception? error)
        {
            if (IsDataValidationEnabled(property))
                UpdateDataValidation(property, state, error);
        }

        public BindingExpressionBase Bind(AvaloniaProperty property, BindingBase binding)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (binding is null) throw new ArgumentNullException(nameof(binding));
            var expr = binding.CreateExpression(this, property);
            AttachBinding(property, expr);
            return expr;
        }

        public IDisposable Bind(AvaloniaProperty property, IObservable<object?> source, BindingPriority priority = BindingPriority.LocalValue)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (source is null) throw new ArgumentNullException(nameof(source));
            return BindUntypedObservable(property, source, priority);
        }

        public IDisposable Bind<T>(StyledProperty<T> property, IObservable<T> source, BindingPriority priority = BindingPriority.LocalValue)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (source is null) throw new ArgumentNullException(nameof(source));
            var sub = new BindingSubscription(this, property, priority);
            var weakSub = new WeakReference<BindingSubscription>(sub);
            var inner = source.Subscribe(new WeakTargetObserver<T>(
                new WeakReference<AvaloniaObject>(this),
                weakSub,
                static (owner, v, prop, prio) =>
                {
                    owner.SetValue((StyledProperty<T>)prop, v, prio);
                    owner.NotifyDataValidation(prop, BindingValueType.Value, null);
                },
                property,
                priority));
            sub.SetInner(inner);
            AttachBinding(property, sub);
            return sub;
        }

        public IDisposable Bind<T>(StyledProperty<T> property, IObservable<object?> source, BindingPriority priority = BindingPriority.LocalValue)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (source is null) throw new ArgumentNullException(nameof(source));
            return BindUntypedObservable(property, source, priority);
        }

        public IDisposable Bind<T>(StyledProperty<T> property, IObservable<BindingValue<T>> source, BindingPriority priority = BindingPriority.LocalValue)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (source is null) throw new ArgumentNullException(nameof(source));
            var sub = new BindingSubscription(this, property, priority);
            var weakSub = new WeakReference<BindingSubscription>(sub);
            var inner = source.Subscribe(new WeakTargetObserver<BindingValue<T>>(
                new WeakReference<AvaloniaObject>(this),
                weakSub,
                static (owner, v, prop, prio) => owner.ApplyBindingValue((StyledProperty<T>)prop, v, prio),
                property,
                priority));
            sub.SetInner(inner);
            AttachBinding(property, sub);
            return sub;
        }

        public IDisposable Bind<T>(DirectPropertyBase<T> property, IObservable<T> source)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (source is null) throw new ArgumentNullException(nameof(source));
            var sub = new BindingSubscription(this, property, BindingPriority.LocalValue);
            var weakSub = new WeakReference<BindingSubscription>(sub);
            var inner = source.Subscribe(new WeakTargetObserver<T>(
                new WeakReference<AvaloniaObject>(this),
                weakSub,
                static (owner, v, prop, _) =>
                {
                    owner.SetValue((DirectPropertyBase<T>)prop, v);
                    owner.NotifyDataValidation(prop, BindingValueType.Value, null);
                },
                property,
                BindingPriority.LocalValue));
            sub.SetInner(inner);
            AttachBinding(property, sub);
            return sub;
        }

        public IDisposable Bind<T>(DirectPropertyBase<T> property, IObservable<object?> source)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (source is null) throw new ArgumentNullException(nameof(source));
            return BindUntypedObservable(property, source, BindingPriority.LocalValue);
        }

        public IDisposable Bind<T>(DirectPropertyBase<T> property, IObservable<BindingValue<T>> source)
        {
            VerifyAccessIfStrict();
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (source is null) throw new ArgumentNullException(nameof(source));
            var sub = new BindingSubscription(this, property, BindingPriority.LocalValue);
            var weakSub = new WeakReference<BindingSubscription>(sub);
            var inner = source.Subscribe(new WeakTargetObserver<BindingValue<T>>(
                new WeakReference<AvaloniaObject>(this),
                weakSub,
                static (owner, v, prop, _) => owner.ApplyDirectBindingValue((DirectPropertyBase<T>)prop, v),
                property,
                BindingPriority.LocalValue));
            sub.SetInner(inner);
            AttachBinding(property, sub);
            return sub;
        }

        private IDisposable BindUntypedObservable(AvaloniaProperty property, IObservable<object?> source, BindingPriority priority)
        {
            var sub = new BindingSubscription(this, property, priority);
            var weakSub = new WeakReference<BindingSubscription>(sub);
            var inner = source.Subscribe(new WeakTargetObserver<object?>(
                new WeakReference<AvaloniaObject>(this),
                weakSub,
                static (owner, v, prop, prio) => owner.ApplyUntypedBindingValue(prop, v, prio),
                property,
                priority));
            sub.SetInner(inner);
            AttachBinding(property, sub);
            return sub;
        }

        private void ApplyBindingValue<T>(StyledProperty<T> property, BindingValue<T> v, BindingPriority priority)
        {
            switch (v.Type)
            {
                case BindingValueType.DoNothing:
                    return;
                case BindingValueType.UnsetValue:
                    ClearPriority(property, priority);
                    NotifyDataValidation(property, BindingValueType.UnsetValue, null);
                    return;
                case BindingValueType.Value:
                    SetValue(property, property.Allowed(this, v.Value), priority);
                    NotifyDataValidation(property, BindingValueType.Value, null);
                    return;
                case BindingValueType.BindingError:
                case BindingValueType.BindingErrorWithFallback:
                    if (v.HasValue) SetValue(property, property.Allowed(this, v.Value), priority);
                    else ClearPriority(property, priority);
                    NotifyDataValidation(property, BindingValueType.BindingError, v.Error);
                    return;
                case BindingValueType.DataValidationError:
                case BindingValueType.DataValidationErrorWithFallback:
                    if (v.HasValue) SetValue(property, property.Allowed(this, v.Value), priority);
                    NotifyDataValidation(property, BindingValueType.DataValidationError, v.Error);
                    return;
            }
        }

        private void ApplyDirectBindingValue<T>(DirectPropertyBase<T> property, BindingValue<T> v)
        {
            switch (v.Type)
            {
                case BindingValueType.DoNothing:
                    return;
                case BindingValueType.UnsetValue:
                    SetValue(property, property.GetUnsetValue(this));
                    NotifyDataValidation(property, BindingValueType.UnsetValue, null);
                    return;
                case BindingValueType.Value:
                    SetValue(property, v.Value);
                    NotifyDataValidation(property, BindingValueType.Value, null);
                    return;
                case BindingValueType.BindingError:
                case BindingValueType.BindingErrorWithFallback:
                    SetValue(property, v.HasValue ? v.Value : property.GetUnsetValue(this));
                    NotifyDataValidation(property, BindingValueType.BindingError, v.Error);
                    return;
                case BindingValueType.DataValidationError:
                case BindingValueType.DataValidationErrorWithFallback:
                    if (v.HasValue) SetValue(property, v.Value);
                    NotifyDataValidation(property, BindingValueType.DataValidationError, v.Error);
                    return;
            }
        }

        /// <summary>Gives a property what a binding expression has: without a value the property has its default one, not what it
        /// inherits or has by a lower priority.</summary>
        internal void ApplyExpressionValue(AvaloniaProperty property, object? v, BindingPriority priority)
            => ApplyUntypedBindingValue(property, v, priority, isExpression: true);

        internal void ApplyUntypedBindingValueInternal(AvaloniaProperty property, object? v, BindingPriority priority)
            => ApplyUntypedBindingValue(property, v, priority);

        private void ApplyUntypedBindingValue(AvaloniaProperty property, object? v, BindingPriority priority, bool isExpression = false)
        {
            void Missing()
            {
                if (isExpression || property.IsDirect) SetValue(property, property.GetDefaultValueUntyped(GetType()), priority);
                else ClearPriority(property, priority);
            }

            if (ReferenceEquals(v, BindingOperations.DoNothing)) return;
            if (v is BindingNotification bn)
            {
                if (bn.ErrorType == BindingErrorType.DataValidationError)
                {
                    if (bn.HasValue && TryConvertForBinding(bn.Value, property, out var cv)) SetValue(property, property.AllowedUntyped(this, cv), priority);
                    NotifyDataValidation(property, BindingValueType.DataValidationError, bn.Error);
                    return;
                }
                if (bn.ErrorType == BindingErrorType.Error)
                {
                    if (bn.HasValue && TryConvertForBinding(bn.Value, property, out var cv)) SetValue(property, property.AllowedUntyped(this, cv), priority);
                    else Missing();
                    NotifyDataValidation(property, BindingValueType.BindingError, bn.Error);
                    return;
                }
                if (bn.HasValue && TryConvertForBinding(bn.Value, property, out var okv)) SetValue(property, property.AllowedUntyped(this, okv), priority);
                else Missing();
                NotifyDataValidation(property, BindingValueType.Value, null);
                return;
            }

            if (ReferenceEquals(v, AvaloniaProperty.UnsetValue))
            {
                Missing();
                NotifyDataValidation(property, BindingValueType.UnsetValue, null);
                return;
            }

            if (!property.IsValidValue(v))
            {
                if (!TryConvertForBinding(v, property, out var converted))
                {
                    Missing();
                    NotifyDataValidation(property, BindingValueType.BindingError,
                        new InvalidCastException($"Unable to convert '{v ?? "(null)"}' to '{property.PropertyType.Name}'."));
                    return;
                }
                v = converted;
            }

            SetValue(property, property.AllowedUntyped(this, v), priority);
            NotifyDataValidation(property, BindingValueType.Value, null);
        }

        private static bool TryConvertForBinding(object? value, AvaloniaProperty property, out object? converted)
        {
            if (property.IsValidValue(value))
            {
                converted = value;
                return true;
            }
            if (TryConvertForSetValue(value, property.PropertyType, out converted) && property.IsValidValue(converted))
                return true;
            if (value is null)
            {
                converted = null;
                return false;
            }
            var targetType = property.PropertyType;
            var underlying = Nullable.GetUnderlyingType(targetType) ?? targetType;
            try
            {
                var tc = System.ComponentModel.TypeDescriptor.GetConverter(underlying);
                if (tc != null && tc.CanConvertFrom(value.GetType()))
                {
                    var res = tc.ConvertFrom(null, System.Globalization.CultureInfo.InvariantCulture, value);
                    if (property.IsValidValue(res))
                    {
                        converted = res;
                        return true;
                    }
                }
                var srcTc = System.ComponentModel.TypeDescriptor.GetConverter(value.GetType());
                if (srcTc != null && srcTc.CanConvertTo(underlying))
                {
                    var res = srcTc.ConvertTo(null, System.Globalization.CultureInfo.InvariantCulture, value, underlying);
                    if (property.IsValidValue(res))
                    {
                        converted = res;
                        return true;
                    }
                }
                var fc = FerroTypeConverter.Convert(value, targetType);
                if (property.IsValidValue(fc))
                {
                    converted = fc;
                    return true;
                }
            }
            catch
            {
            }
            converted = null;
            return false;
        }

        private void AttachBinding(AvaloniaProperty property, IDisposable sub)
        {
            _bindings ??= new Dictionary<int, IDisposable>(4);
            if (_bindings.TryGetValue(property.Id, out var old)) old.Dispose();
            _bindings[property.Id] = sub;
        }

        private sealed class BindingSubscription(AvaloniaObject owner, AvaloniaProperty prop, BindingPriority priority) : IDisposable
        {
            private readonly WeakReference<AvaloniaObject> _weakOwner = new(owner);
            private IDisposable? _inner;
            private int _completed;
            private int _disposed;

            public void SetInner(IDisposable inner)
            {
                if (System.Threading.Volatile.Read(ref _disposed) != 0)
                    inner.Dispose();
                else
                    _inner = inner;
            }

            public void Complete()
            {
                if (System.Threading.Interlocked.Exchange(ref _completed, 1) == 0)
                {
                    _inner = null;
                    if (_weakOwner.TryGetTarget(out var target))
                        target.NotifyDataValidation(prop, BindingValueType.UnsetValue, null);
                }
            }

            public void Dispose()
            {
                if (System.Threading.Interlocked.Exchange(ref _disposed, 1) == 0)
                {
                    var inner = System.Threading.Interlocked.Exchange(ref _inner, null);
                    inner?.Dispose();
                    if (_weakOwner.TryGetTarget(out var target))
                    {
                        if (System.Threading.Interlocked.Exchange(ref _completed, 1) == 0)
                            target.NotifyDataValidation(prop, BindingValueType.UnsetValue, null);
                        if (!prop.IsDirect)
                            target.ClearPriority(prop, priority);
                    }
                }
            }
        }

        private sealed class WeakTargetObserver<T>(
            WeakReference<AvaloniaObject> weakOwner,
            WeakReference<BindingSubscription> weakSub,
            Action<AvaloniaObject, T, AvaloniaProperty, BindingPriority> onNext,
            AvaloniaProperty property,
            BindingPriority priority) : IObserver<T>
        {
            public void OnCompleted()
            {
                if (weakSub.TryGetTarget(out var sub))
                    sub.Complete();
            }

            public void OnError(Exception error)
            {
                if (weakSub.TryGetTarget(out var sub))
                    sub.Complete();
            }

            public void OnNext(T value)
            {
                if (weakOwner.TryGetTarget(out var owner))
                    onNext(owner, value, property, priority);
                else if (weakSub.TryGetTarget(out var sub))
                    sub.Dispose();
            }
        }

        internal Data.BindingExpressionBase? GetBindingExpressionBaseInternal(AvaloniaProperty property)
        {
            if (_bindings != null && _bindings.TryGetValue(property.Id, out var b) && b is Data.BindingExpressionBase beb)
                return beb;
            if (_styleValues != null && _styleValues.TryGetValue(property.Id, out var sv) && sv.Entry.ActiveBinding is Data.BindingExpressionBase sbeb)
                return sbeb;
            return null;
        }

        private sealed class PriorityLease(AvaloniaObject owner, AvaloniaProperty prop, BindingPriority priority) : IDisposable
        {
            private int _disposed;
            public void Dispose()
            {
                if (System.Threading.Interlocked.Exchange(ref _disposed, 1) == 0)
                    owner.ReleasePriorityLease(prop, priority, this);
            }
        }

        internal sealed class UntypedPropertyChangedEventArgs(AvaloniaObject sender, AvaloniaProperty prop, object? oldVal, object? newVal, BindingPriority prio)
            : AvaloniaPropertyChangedEventArgs(sender, prio)
        {
            protected override AvaloniaProperty GetProperty() => prop;
            protected override object? GetOldValue() => oldVal;
            protected override object? GetNewValue() => newVal;
        }

        internal sealed class AnonymousObserver<T>(Action<T> onNext) : IObserver<T>
        {
            public void OnCompleted() { }
            public void OnError(Exception error) { }
            public void OnNext(T value) => onNext(value);
        }
    }

    internal enum StyleFrameKind
    {
        Theme = 0,
        TemplatedParentTheme = 1,
        Style = 2,
    }

    internal sealed class StyleSetterEntry(AvaloniaProperty property, object? rawValue)
    {
        public AvaloniaProperty Property { get; } = property;
        public object? RawValue { get; } = rawValue;
        public IDisposable? ActiveBinding { get; set; }
        private object? _materialized;
        private bool _hasMaterialized;

        public object? ResolveStaticValue(AvaloniaProperty property)
        {
            if (RawValue is Styling.ITemplate tpl && (property.PropertyType == typeof(object) || !property.PropertyType.IsAssignableFrom(tpl.GetType())))
            {
                if (!_hasMaterialized)
                {
                    _materialized = tpl.Build();
                    _hasMaterialized = true;
                }
                return _materialized;
            }
            return RawValue;
        }

        public void Deactivate()
        {
            if (ActiveBinding != null)
            {
                var b = ActiveBinding;
                ActiveBinding = null;
                b.Dispose();
            }
            _materialized = null;
            _hasMaterialized = false;
        }
    }

    internal sealed class StyleValueFrame
    {
        private static long s_nextOrder;

        public StyleValueFrame(BindingPriority priority, StyleFrameKind kind, List<StyleSetterEntry> entries, bool isActive)
        {
            Priority = priority;
            Kind = kind;
            Entries = entries;
            IsActive = isActive;
            Order = System.Threading.Interlocked.Increment(ref s_nextOrder);
        }

        public BindingPriority Priority { get; }
        public StyleFrameKind Kind { get; }
        public long Order { get; }
        public bool IsActive { get; set; }
        public List<StyleSetterEntry> Entries { get; }

        public void DeactivateAllBindings()
        {
            for (int i = 0; i < Entries.Count; i++)
                Entries[i].Deactivate();
        }
    }

    public readonly struct FerroSharedSignalHandle<T> : IDisposable
    {
        private readonly FerroSharedSignals? _signals;
        private readonly int _slot;
        private readonly long _bindId;

        internal FerroSharedSignalHandle(FerroSharedSignals signals, int slot, long bindId)
        {
            _signals = signals;
            _slot = slot;
            _bindId = bindId;
        }

        public bool IsValid => _signals != null && _slot >= 0;
        public int Slot => _slot;

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void Write(T value)
        {
            if (_signals == null) return;
            if (typeof(T) == typeof(double)) _signals.WriteF64(_slot, Unsafe.As<T, double>(ref value));
            else if (typeof(T) == typeof(bool)) _signals.WriteBool(_slot, Unsafe.As<T, bool>(ref value));
            else if (typeof(T) == typeof(int)) _signals.WriteI64(_slot, Unsafe.As<T, int>(ref value));
            else if (typeof(T) == typeof(long)) _signals.WriteI64(_slot, Unsafe.As<T, long>(ref value));
        }

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public long Apply() => _signals?.Apply() ?? 0;

        public void Dispose()
        {
            if (_signals != null && _bindId > 0)
            {
                _signals.Unbind(_bindId);
                _signals.FreeSlot(_slot);
            }
        }
    }

    public static partial class AvaloniaObjectExtensions
    {
        public static IDisposable Bind<T>(this AvaloniaObject target, AvaloniaProperty<T> property, IObservable<BindingValue<T>> source, BindingPriority priority = BindingPriority.LocalValue)
        {
            if (target is null) throw new ArgumentNullException(nameof(target));
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (source is null) throw new ArgumentNullException(nameof(source));
            if (property is StyledProperty<T> styled) return target.Bind(styled, source, priority);
            if (property is DirectPropertyBase<T> direct) return target.Bind(direct, source);
            throw new NotSupportedException($"Unsupported property type '{property.GetType()}'.");
        }

        public static IDisposable Bind<T>(this AvaloniaObject target, AvaloniaProperty<T> property, IObservable<T> source, BindingPriority priority = BindingPriority.LocalValue)
        {
            if (target is null) throw new ArgumentNullException(nameof(target));
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (source is null) throw new ArgumentNullException(nameof(source));
            if (property is StyledProperty<T> styled) return target.Bind(styled, source, priority);
            if (property is DirectPropertyBase<T> direct) return target.Bind(direct, source);
            throw new NotSupportedException($"Unsupported property type '{property.GetType()}'.");
        }

        public static BindingBase ToBinding<T>(this IObservable<T> source)
        {
            if (source is null) throw new ArgumentNullException(nameof(source));
            return new ObservableBinding<T>(source);
        }

        public static T GetValue<T>(this AvaloniaObject target, AvaloniaProperty<T> property)
        {
            var v = target.GetValue((AvaloniaProperty)property);
            return v is T tv ? tv : default!;
        }

        public static IObservable<object?> GetObservable(this AvaloniaObject o, AvaloniaProperty property) =>
            new PropertyObservable<object?>(o, property, v => v);

        public static IObservable<T> GetObservable<T>(this AvaloniaObject o, AvaloniaProperty<T> property) =>
            new PropertyObservable<T>(o, property, v => v is T tv ? tv : default!);

        public static IObservable<AvaloniaPropertyChangedEventArgs> GetPropertyChangedObservable(this AvaloniaObject o, AvaloniaProperty property) =>
            new PropertyChangedObservable(o, property);

        public static IDisposable AddClassHandler<TTarget>(this IObservable<AvaloniaPropertyChangedEventArgs> observable, Action<TTarget, AvaloniaPropertyChangedEventArgs> action)
            where TTarget : AvaloniaObject =>
            observable.Subscribe(new AvaloniaObject.AnonymousObserver<AvaloniaPropertyChangedEventArgs>(e =>
            {
                if (e.Sender is TTarget t) action(t, e);
            }));

        public static IDisposable AddClassHandler<TTarget, TValue>(this IObservable<AvaloniaPropertyChangedEventArgs<TValue>> observable, Action<TTarget, AvaloniaPropertyChangedEventArgs<TValue>> action)
            where TTarget : AvaloniaObject =>
            observable.Subscribe(new AvaloniaObject.AnonymousObserver<AvaloniaPropertyChangedEventArgs<TValue>>(e =>
            {
                if (e.Sender is TTarget t) action(t, e);
            }));

        private sealed class PropertyObservable<T>(AvaloniaObject target, AvaloniaProperty prop, Func<object?, T> project) : IObservable<T>
        {
            public IDisposable Subscribe(IObserver<T> observer)
            {
                observer.OnNext(project(target.GetValue(prop)));
                EventHandler<AvaloniaPropertyChangedEventArgs> handler = (_, e) =>
                {
                    if (e.Property == prop) observer.OnNext(project(e.NewValue));
                };
                target.AddPropertyListener(handler, prop);
                return new Unsub(() => target.RemovePropertyListener(handler));
            }
        }

        private sealed class PropertyChangedObservable(AvaloniaObject target, AvaloniaProperty prop) : IObservable<AvaloniaPropertyChangedEventArgs>
        {
            public IDisposable Subscribe(IObserver<AvaloniaPropertyChangedEventArgs> observer)
            {
                EventHandler<AvaloniaPropertyChangedEventArgs> handler = (_, e) =>
                {
                    if (e.Property == prop) observer.OnNext(e);
                };
                target.AddPropertyListener(handler, prop);
                return new Unsub(() => target.RemovePropertyListener(handler));
            }
        }

        private sealed class Unsub(Action dispose) : IDisposable
        {
            public void Dispose() => dispose();
        }
    }
}
