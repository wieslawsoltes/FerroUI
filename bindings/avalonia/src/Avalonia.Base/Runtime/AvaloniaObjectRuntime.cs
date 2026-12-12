#nullable enable
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Globalization;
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
    public partial class AvaloniaObject
    {
        private static readonly System.Collections.Concurrent.ConcurrentDictionary<Type, long> s_typeIdCache = new();

        private ulong _ferroHandle;
        private bool _handleInitialized;
        private Dictionary<int, object?>? _localValues;
        private Dictionary<int, SortedDictionary<int, object?>>? _priorityValues;
        private Dictionary<int, object?>? _directStore;
        private Dictionary<int, IDisposable>? _bindings;
        private Dictionary<int, (int Slot, long BindId)>? _signalBindings;
        private AvaloniaObject? _inheritanceParent;
        private PropertyChangedEventHandler? _inpcHandler;

        public AvaloniaObject()
        {
            InitializeNativeHandle();
        }

        ~AvaloniaObject()
        {
            var h = _ferroHandle;
            _ferroHandle = 0;
            if (h != 0)
                FerroHandleRegistry.ScheduleRelease(h);
        }

        /// <summary>Gets the underlying native FerroUI C ABI handle, lazily creating it if needed.</summary>
        public ulong FerroHandle
        {
            [MethodImpl(MethodImplOptions.AggressiveInlining)]
            get
            {
                if (!_handleInitialized) InitializeNativeHandle();
                return _ferroHandle;
            }
            internal set
            {
                _ferroHandle = value;
                _handleInitialized = true;
                if (value != 0) FerroHandleRegistry.Register(value, this);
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
            var typeId = FerroTypeId;
            if (typeId == 0)
            {
                var t = GetType();
                typeId = ResolveCachedTypeId(t);
                if (typeId == 0)
                {
                    // Dynamic native registry fallback (covers ColorPicker, TreeDataGrid, Dock, and extension crates)
                    var dyn = FerroNative.CreateByName(t.Name);
                    if (dyn != 0) return dyn;
                    return 0;
                }
            }
            if (typeId <= 0) return 0;
            return FerroNative.Create(typeId);
        }

        private void InitializeNativeHandle()
        {
            if (_handleInitialized) return;
            _handleInitialized = true;
            try
            {
                var h = CreateNativeFerroHandle();
                if (h != 0)
                {
                    _ferroHandle = h;
                    FerroHandleRegistry.Register(h, this);
                    OnNativeHandleCreated(h);
                }
            }
            catch
            {
                // Native library optional in pure metadata/compile-only contexts
            }
        }

        protected virtual void OnNativeHandleCreated(ulong handle) { }

        public Dispatcher Dispatcher => Dispatcher.UIThread;

        protected internal AvaloniaObject? InheritanceParent
        {
            get => _inheritanceParent;
            set
            {
                if (ReferenceEquals(_inheritanceParent, value)) return;
                _inheritanceParent = value;
                OnInheritanceParentChanged();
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
            get => new ReflectionBinding(binding.Property?.Name ?? string.Empty);
            set
            {
                if (binding.Property != null && value != null)
                    Bind(binding.Property, value);
            }
        }

        public event EventHandler<AvaloniaPropertyChangedEventArgs>? PropertyChanged;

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

        public bool IsSet(AvaloniaProperty property)
        {
            if (property is null) return false;
            if (property.IsDirect) return _directStore != null && _directStore.ContainsKey(property.Id);
            if (_localValues != null && _localValues.ContainsKey(property.Id)) return true;
            return _priorityValues != null && _priorityValues.TryGetValue(property.Id, out var slots) && slots.Count > 0;
        }

        public bool IsAnimating(AvaloniaProperty property)
        {
            return _priorityValues != null && _priorityValues.TryGetValue(property.Id, out var slots) && slots.ContainsKey((int)BindingPriority.Animation);
        }

        private bool TryGetEffectiveStoredValue(int propId, out object? value)
        {
            // Fast path: no non-local priorities exist on this object (99%+ of controls)
            if (_priorityValues == null)
            {
                if (_localValues != null && _localValues.TryGetValue(propId, out value) && !ReferenceEquals(value, AvaloniaProperty.UnsetValue))
                    return true;
                value = null;
                return false;
            }

            if (_priorityValues.TryGetValue(propId, out var slots) && slots.Count > 0)
            {
                object? localVal = null;
                bool hasLocal = _localValues != null && _localValues.TryGetValue(propId, out localVal) && !ReferenceEquals(localVal, AvaloniaProperty.UnsetValue);
                foreach (var kv in slots)
                {
                    if (ReferenceEquals(kv.Value, AvaloniaProperty.UnsetValue)) continue;
                    if (hasLocal && kv.Key > (int)BindingPriority.LocalValue)
                    {
                        value = localVal;
                        return true;
                    }
                    value = kv.Value;
                    return true;
                }
                if (hasLocal)
                {
                    value = localVal;
                    return true;
                }
            }
            else if (_localValues != null && _localValues.TryGetValue(propId, out value) && !ReferenceEquals(value, AvaloniaProperty.UnsetValue))
            {
                return true;
            }

            value = null;
            return false;
        }

        public object? GetValue(AvaloniaProperty property)
        {
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (property.IsDirect)
            {
                if (_directStore != null && _directStore.TryGetValue(property.Id, out var dv))
                    return dv;
                return property.GetDefaultValueUntyped(GetType());
            }

            if (TryGetEffectiveStoredValue(property.Id, out var found))
                return found;

            if (property.Inherits && _inheritanceParent != null)
                return _inheritanceParent.GetValue(property);

            return property.GetDefaultValueUntyped(GetType());
        }

        public T GetValue<T>(StyledProperty<T> property)
        {
            if (TryGetEffectiveStoredValue(property.Id, out var raw))
            {
                if (raw is T tv) return tv;
                if (raw is null) return default!;
                return FerroTypeConverter.Convert(raw, typeof(T)) is T converted ? converted : property.GetDefaultValue(this);
            }
            if (property.Inherits && _inheritanceParent != null)
            {
                var inherited = _inheritanceParent.GetValue((AvaloniaProperty)property);
                if (inherited is T itv) return itv;
                if (inherited is null) return default!;
            }
            return property.GetDefaultValue(this);
        }

        public T GetValue<T>(DirectPropertyBase<T> property) => property.InvokeGetter(this);

        public Optional<T> GetBaseValue<T>(StyledProperty<T> property)
        {
            if (_localValues != null && _localValues.TryGetValue(property.Id, out var lv) && !ReferenceEquals(lv, AvaloniaProperty.UnsetValue))
                return lv is T ltv ? new Optional<T>(ltv) : default;
            if (_priorityValues != null && _priorityValues.TryGetValue(property.Id, out var slots))
            {
                foreach (var kv in slots)
                {
                    if (kv.Key >= (int)BindingPriority.LocalValue && !ReferenceEquals(kv.Value, AvaloniaProperty.UnsetValue))
                        return kv.Value is T tv ? new Optional<T>(tv) : default;
                }
            }
            return default;
        }

        private void StoreValue(int propId, object? value, BindingPriority priority)
        {
            if (priority == BindingPriority.LocalValue)
            {
                _localValues ??= new Dictionary<int, object?>(4);
                _localValues[propId] = value;
                return;
            }
            _priorityValues ??= new Dictionary<int, SortedDictionary<int, object?>>(2);
            if (!_priorityValues.TryGetValue(propId, out var slots))
            {
                slots = new SortedDictionary<int, object?>();
                _priorityValues[propId] = slots;
            }
            slots[(int)priority] = value;
        }

        public IDisposable? SetValue(AvaloniaProperty property, object? value, BindingPriority priority = BindingPriority.LocalValue)
        {
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (ReferenceEquals(value, BindingOperations.DoNothing)) return null;
            if (ReferenceEquals(value, AvaloniaProperty.UnsetValue))
            {
                ClearPriority(property, priority);
                return null;
            }

            if (!property.IsValidValue(value))
                value = FerroTypeConverter.Convert(value, property.PropertyType);

            bool hadLocal = priority == BindingPriority.LocalValue
                && _localValues != null && _localValues.ContainsKey(property.Id);
            var oldValue = GetValue(property);

            if (property.IsDirect)
            {
                bool hadDirect = _directStore != null && _directStore.ContainsKey(property.Id);
                _directStore ??= new Dictionary<int, object?>(4);
                _directStore[property.Id] = value;
                if (!Equals(oldValue, value))
                {
                    SyncPropertyToFerro(property, oldValue, value);
                    RaiseUntypedChanged(property, oldValue, value, priority);
                }
                else if (!hadDirect)
                {
                    SyncPropertyToFerro(property, oldValue, value);
                }
                return null;
            }

            StoreValue(property.Id, value, priority);

            var effective = _priorityValues == null ? value : GetValue(property);
            if (!Equals(oldValue, effective))
            {
                SyncPropertyToFerro(property, oldValue, effective);
                RaiseUntypedChanged(property, oldValue, effective, priority);
            }
            else if (!hadLocal && priority == BindingPriority.LocalValue)
            {
                SyncPropertyToFerro(property, oldValue, effective);
            }

            return priority == BindingPriority.LocalValue ? null : new PriorityLease(this, property, priority);
        }

        public IDisposable? SetValue<T>(StyledProperty<T> property, T value, BindingPriority priority = BindingPriority.LocalValue)
        {
            if (property is null) throw new ArgumentNullException(nameof(property));
            var coerced = property.CoerceValue(this, value);
            if (property.ValidateValue != null && !property.ValidateValue(coerced))
                throw new ArgumentException($"Invalid value '{coerced}' for property {property.Name}.");

            bool hadLocal = priority == BindingPriority.LocalValue
                && _localValues != null && _localValues.ContainsKey(property.Id);
            var oldValue = GetValue(property);
            StoreValue(property.Id, coerced, priority);

            var effective = _priorityValues == null ? coerced : GetValue(property);
            if (!EqualityComparer<T>.Default.Equals(oldValue, effective))
            {
                SyncPropertyToFerroTyped(property, oldValue, effective);
                var args = new AvaloniaPropertyChangedEventArgs<T>(this, property, new Optional<T>(oldValue), new BindingValue<T>(effective), priority);
                RaiseChanged(property, args);
            }
            else if (!hadLocal && priority == BindingPriority.LocalValue)
            {
                SyncPropertyToFerroTyped(property, oldValue, effective);
            }

            return priority == BindingPriority.LocalValue ? null : new PriorityLease(this, property, priority);
        }

        public void SetValue<T>(DirectPropertyBase<T> property, T value)
        {
            if (property is null) throw new ArgumentNullException(nameof(property));
            var oldValue = property.InvokeGetter(this);
            property.InvokeSetter(this, value);
            if (!EqualityComparer<T>.Default.Equals(oldValue, value))
            {
                SyncPropertyToFerroTyped(property, oldValue, value);
                RaisePropertyChanged(property, oldValue, value);
            }
        }

        public void SetCurrentValue(AvaloniaProperty property, object? value) => SetValue(property, value, BindingPriority.LocalValue);
        public void SetCurrentValue<T>(StyledProperty<T> property, T value) => SetValue(property, value, BindingPriority.LocalValue);

        public void ClearValue(AvaloniaProperty property)
        {
            if (property is null) return;
            var oldValue = GetValue(property);
            if (_bindings != null && _bindings.Remove(property.Id, out var sub))
                sub.Dispose();
            _localValues?.Remove(property.Id);
            _directStore?.Remove(property.Id);

            var newValue = GetValue(property);
            if (_ferroHandle != 0 && FerroNative.IsAvailable)
            {
                if (property.FastSyncKind != FerroFastSyncKind.Generic)
                    SyncPropertyToFerro(property, oldValue, newValue);
                else if (property.FerroPropertyId > 0)
                    FerroNative.Clear(_ferroHandle, property.FerroPropertyId);
            }

            if (!Equals(oldValue, newValue))
                RaiseUntypedChanged(property, oldValue, newValue, BindingPriority.LocalValue);
        }

        public void ClearValue<T>(AvaloniaProperty<T> property) => ClearValue((AvaloniaProperty)property);
        public void ClearValue<T>(StyledProperty<T> property) => ClearValue((AvaloniaProperty)property);
        public void ClearValue<T>(DirectPropertyBase<T> property) => ClearValue((AvaloniaProperty)property);

        public void CoerceValue(AvaloniaProperty property)
        {
            var cur = GetValue(property);
            if (!ReferenceEquals(cur, AvaloniaProperty.UnsetValue))
                SyncPropertyToFerro(property, null, cur);
        }

        private void ClearPriority(AvaloniaProperty property, BindingPriority priority)
        {
            var oldValue = GetValue(property);
            if (priority == BindingPriority.LocalValue)
                _localValues?.Remove(property.Id);
            else if (_priorityValues != null && _priorityValues.TryGetValue(property.Id, out var slots))
                slots.Remove((int)priority);
            var newValue = GetValue(property);
            if (!Equals(oldValue, newValue))
            {
                SyncPropertyToFerro(property, oldValue, newValue);
                RaiseUntypedChanged(property, oldValue, newValue, priority);
            }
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
            var args = new UntypedPropertyChangedEventArgs(this, property, oldValue, newValue, priority);
            RaiseChanged(property, args);
        }

        private void RaiseChanged(AvaloniaProperty property, AvaloniaPropertyChangedEventArgs args)
        {
            OnPropertyChangedCore(args);
            OnPropertyChanged(args);
            PropertyChanged?.Invoke(this, args);
            _inpcHandler?.Invoke(this, new PropertyChangedEventArgs(property.Name));
            property.NotifyChanged(args);
        }

        protected virtual void OnPropertyChangedCore(AvaloniaPropertyChangedEventArgs change) { }
        protected virtual void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change) { }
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
            if (handle == 0 || !FerroNative.IsAvailable) return;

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
                    if (bs.Count > 0)
                    {
                        var s0 = bs[0];
                        FerroNative.SetBoxShadow(handle, s0.OffsetX, s0.OffsetY, s0.Blur, s0.Spread, s0.Color.ToUInt32(), s0.IsInset);
                    }
                    return;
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

            // Fast path 2: active shared-memory command ring batch
            var ring = FerroSharedRing.GetOrInit();
            bool useRing = ring.IsBatching;

            if (typeof(T) == typeof(double))
            {
                double d = Unsafe.As<T, double>(ref value);
                if (useRing) ring.EnqueueSetF64(handle, prop.FerroPropertyId, d);
                else FerroNative.SetF64(handle, prop.FerroPropertyId, d);
                return;
            }
            if (typeof(T) == typeof(bool))
            {
                bool b = Unsafe.As<T, bool>(ref value);
                if (useRing) ring.EnqueueSetBool(handle, prop.FerroPropertyId, b);
                else FerroNative.SetBool(handle, prop.FerroPropertyId, b);
                return;
            }
            if (typeof(T) == typeof(int))
            {
                long i = Unsafe.As<T, int>(ref value);
                if (useRing) ring.EnqueueSetI64(handle, prop.FerroPropertyId, i);
                else FerroNative.SetI64(handle, prop.FerroPropertyId, i);
                return;
            }
            if (typeof(T) == typeof(long))
            {
                long l = Unsafe.As<T, long>(ref value);
                if (useRing) ring.EnqueueSetI64(handle, prop.FerroPropertyId, l);
                else FerroNative.SetI64(handle, prop.FerroPropertyId, l);
                return;
            }
            if (typeof(T) == typeof(string))
            {
                var s = Unsafe.As<T, string?>(ref value);
                if (useRing) ring.EnqueueSetStr16(handle, prop.FerroPropertyId, s);
                else FerroNative.SetStr16(handle, prop.FerroPropertyId, s);
                return;
            }

            SyncPropertyToFerro(prop, oldValue, value);
        }

        internal void SyncPropertyToFerro(AvaloniaProperty prop, object? oldValue, object? value)
        {
            var handle = _ferroHandle;
            if (handle == 0 || !FerroNative.IsAvailable) return;

            var ring = FerroSharedRing.GetOrInit();
            bool useRing = ring.IsBatching;

            // v2 zero-parse binary setters (handles null clearing & rich Avalonia media/transform/layout types!)
            switch (prop.FastSyncKind)
            {
                case FerroFastSyncKind.Brush:
                {
                    if (oldValue is LinearGradientBrush oldLgb)
                        oldLgb.DetachOwner(handle, prop.FastSlot);

                    if (value is null || ReferenceEquals(value, AvaloniaProperty.UnsetValue))
                    {
                        if (useRing) ring.EnqueueSetSolidBrush(handle, prop.FastSlot, 0, isNull: true);
                        else FerroNative.SetSolidBrush(handle, prop.FastSlot, 0, isNull: true);
                        return;
                    }
                    if (value is ISolidColorBrush sb)
                    {
                        uint argb = sb.Color.ToUInt32();
                        if (sb.Opacity < 1.0)
                        {
                            byte a = (byte)Math.Clamp(Math.Round(((argb >> 24) & 0xFF) * sb.Opacity), 0, 255);
                            argb = ((uint)a << 24) | (argb & 0x00FFFFFFu);
                        }
                        if (useRing) ring.EnqueueSetSolidBrush(handle, prop.FastSlot, argb, isNull: false);
                        else FerroNative.SetSolidBrush(handle, prop.FastSlot, argb, isNull: false);
                        return;
                    }
                    if (value is LinearGradientBrush lgb)
                    {
                        lgb.AttachOwner(handle, prop.FastSlot);
                        lgb.SyncToNativeHandle(handle, prop.FastSlot);
                        return;
                    }
                    if (value is ILinearGradientBrush ilgb)
                    {
                        var stops = ilgb.GradientStops;
                        int n = stops?.Count ?? 0;
                        Span<double> offsets = n <= 16 ? stackalloc double[n] : new double[n];
                        Span<uint> colors = n <= 16 ? stackalloc uint[n] : new uint[n];
                        for (int i = 0; i < n; i++)
                        {
                            offsets[i] = stops![i].Offset;
                            colors[i] = stops[i].Color.ToUInt32();
                        }
                        FerroNative.SetLinearGradient(
                            handle, prop.FastSlot,
                            ilgb.StartPoint.Point.X, ilgb.StartPoint.Point.Y, ilgb.StartPoint.Unit == RelativeUnit.Absolute,
                            ilgb.EndPoint.Point.X, ilgb.EndPoint.Point.Y, ilgb.EndPoint.Unit == RelativeUnit.Absolute,
                            (int)ilgb.SpreadMethod,
                            offsets, colors);
                        return;
                    }
                    break;
                }
                case FerroFastSyncKind.Thickness when value is Thickness th:
                    FerroNative.SetThickness(handle, prop.FastSlot, th.Left, th.Top, th.Right, th.Bottom);
                    return;
                case FerroFastSyncKind.CornerRadius when value is CornerRadius cr:
                    FerroNative.SetCornerRadius(handle, cr.TopLeft, cr.TopRight, cr.BottomRight, cr.BottomLeft);
                    return;
                case FerroFastSyncKind.BoxShadow when value is BoxShadows bs:
                    if (bs.Count > 0)
                    {
                        var s0 = bs[0];
                        FerroNative.SetBoxShadow(handle, s0.OffsetX, s0.OffsetY, s0.Blur, s0.Spread, s0.Color.ToUInt32(), s0.IsInset);
                    }
                    return;
                case FerroFastSyncKind.RenderTransform when this is Visual vis:
                    vis.OnRenderTransformChanged(oldValue as Transform, value as Transform);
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
                case FerroFastSyncKind.ImageSource:
                {
                    ulong bmpId = value is Media.Imaging.Bitmap bmp ? bmp.EnsureNativeBitmapId() : 0;
                    FerroNative.ImageSetBitmap(handle, bmpId);
                    return;
                }
                case FerroFastSyncKind.ScrollOffset when value is Vector off:
                    if (useRing) ring.EnqueueSetScrollOffset(handle, off.X, off.Y);
                    else FerroNative.ScrollSetOffset(handle, off.X, off.Y);
                    return;
                case FerroFastSyncKind.PathData:
                {
                    string? svg = value is StreamGeometry sg ? sg.EnsurePathString() : (value as Geometry)?.PathData;
                    if (!string.IsNullOrEmpty(svg))
                    {
                        FerroNative.PathSetData(handle, svg, GetPathStrokeLineCap());
                    }
                    return;
                }
                case FerroFastSyncKind.StrokeLineCap when value is PenLineCap plc:
                {
                    if (prop.FerroPropertyId > 0)
                        FerroNative.SetStr16(handle, prop.FerroPropertyId, plc.ToString());
                    return;
                }
            }

            if (prop.FerroPropertyId <= 0) return;
            var pid = prop.FerroPropertyId;
            if (value is null || ReferenceEquals(value, AvaloniaProperty.UnsetValue))
            {
                FerroNative.Clear(handle, pid);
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
                case AvaloniaObject ao when ao.FerroHandle != 0:
                    if (useRing) ring.EnqueueSetHandle(handle, pid, ao.FerroHandle); else FerroNative.SetHandle(handle, pid, ao.FerroHandle);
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
                    if (useRing) ring.EnqueueSetStr16(handle, pid, ff.Name); else FerroNative.SetStr16(handle, pid, ff.Name);
                    return;
                default:
                    if (prop.FerroKind == FerroPropKind.String && value is IFormattable)
                    {
                        var text = value.ToString();
                        if (text != null)
                        {
                            if (useRing) ring.EnqueueSetStr16(handle, pid, text); else FerroNative.SetStr16(handle, pid, text);
                        }
                    }
                    return;
            }
        }

        internal virtual int GetPathStrokeLineCap() => -1;

        public BindingExpressionBase Bind(AvaloniaProperty property, BindingBase binding)
        {
            if (property is null) throw new ArgumentNullException(nameof(property));
            if (binding is null) throw new ArgumentNullException(nameof(binding));
            var expr = binding.CreateExpression(this, property);
            AttachBinding(property, expr);
            return expr;
        }

        public IDisposable Bind(AvaloniaProperty property, IObservable<object?> source, BindingPriority priority = BindingPriority.LocalValue)
        {
            var sub = source.Subscribe(new AnonymousObserver<object?>(v => SetValue(property, v, priority)));
            AttachBinding(property, sub);
            return sub;
        }

        public IDisposable Bind<T>(StyledProperty<T> property, IObservable<T> source, BindingPriority priority = BindingPriority.LocalValue)
        {
            var sub = source.Subscribe(new AnonymousObserver<T>(v => SetValue(property, v, priority)));
            AttachBinding(property, sub);
            return sub;
        }

        public IDisposable Bind<T>(StyledProperty<T> property, IObservable<object?> source, BindingPriority priority = BindingPriority.LocalValue)
        {
            var sub = source.Subscribe(new AnonymousObserver<object?>(v => SetValue((AvaloniaProperty)property, v, priority)));
            AttachBinding(property, sub);
            return sub;
        }

        public IDisposable Bind<T>(StyledProperty<T> property, IObservable<BindingValue<T>> source, BindingPriority priority = BindingPriority.LocalValue)
        {
            var sub = source.Subscribe(new AnonymousObserver<BindingValue<T>>(v =>
            {
                if (v.HasValue) SetValue(property, v.Value, priority);
                else if (v.Type == BindingValueType.UnsetValue) ClearPriority(property, priority);
            }));
            AttachBinding(property, sub);
            return sub;
        }

        public IDisposable Bind<T>(DirectPropertyBase<T> property, IObservable<T> source)
        {
            var sub = source.Subscribe(new AnonymousObserver<T>(v => SetValue(property, v)));
            AttachBinding(property, sub);
            return sub;
        }

        public IDisposable Bind<T>(DirectPropertyBase<T> property, IObservable<object?> source)
        {
            var sub = source.Subscribe(new AnonymousObserver<object?>(v => SetValue((AvaloniaProperty)property, v)));
            AttachBinding(property, sub);
            return sub;
        }

        public IDisposable Bind<T>(DirectPropertyBase<T> property, IObservable<BindingValue<T>> source)
        {
            var sub = source.Subscribe(new AnonymousObserver<BindingValue<T>>(v => { if (v.HasValue) SetValue(property, v.Value); }));
            AttachBinding(property, sub);
            return sub;
        }

        private void AttachBinding(AvaloniaProperty property, IDisposable sub)
        {
            _bindings ??= new Dictionary<int, IDisposable>(4);
            if (_bindings.TryGetValue(property.Id, out var old)) old.Dispose();
            _bindings[property.Id] = sub;
        }

        private sealed class PriorityLease(AvaloniaObject owner, AvaloniaProperty prop, BindingPriority priority) : IDisposable
        {
            public void Dispose() => owner.ClearPriority(prop, priority);
        }

        private sealed class UntypedPropertyChangedEventArgs(AvaloniaObject sender, AvaloniaProperty prop, object? oldVal, object? newVal, BindingPriority prio)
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
                target.PropertyChanged += handler;
                return new Unsub(() => target.PropertyChanged -= handler);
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
                target.PropertyChanged += handler;
                return new Unsub(() => target.PropertyChanged -= handler);
            }
        }

        private sealed class Unsub(Action dispose) : IDisposable
        {
            public void Dispose() => dispose();
        }
    }
}
