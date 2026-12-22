#nullable enable
namespace Avalonia.Interactivity
{
    public unsafe partial class RoutedEvent
    {
        // What .NET hears of an event (`ferro_avalonia_listen`).
        private const uint HeardByElements = 1, HeardByClass = 2, HeardAtEnd = 4;

        /// <summary>The events FerroUI has, by their numbers there.</summary>
        private static RoutedEvent?[] s_numbered = new RoutedEvent?[128];
        private FerroRoutedEvent* _event;
        private InputArguments? _arguments;
        private bool _isKnown;
        private uint _heard;

        /// <summary>The event in FerroUI, which routes it; null for one only .NET has.</summary>
        private FerroRoutedEvent* Event
        {
            get
            {
                if (!_isKnown && FerroNative.IsAvailable)
                {
                    _isKnown = true;
                    if (InputArguments.Of.TryGetValue(EventArgsType, out _arguments) && OwnAssemblies.Contains(OwnerType)) Find();
                }
                return _event;
            }
        }

        private void Find()
        {
            FerroNative.EnsureUiInitialized();
            _event = FerroImports.EventOf(Encoding.UTF8.GetBytes(OwnerType.Name), Encoding.UTF8.GetBytes(Name));
            if (_event == null) return;
            if (_event->Number >= s_numbered.Length) Array.Resize(ref s_numbered, _event->Number * 2);
            s_numbered[_event->Number] = this;
        }

        /// <summary>The number of the event in FerroUI, negative for one only .NET has.</summary>
        internal int Number => Event != null ? _event->Number : -1;

        /// <summary>How the arguments of the event go to FerroUI and come from it.</summary>
        internal InputArguments Arguments => _arguments!;

        internal static RoutedEvent OfNumber(int number)
        {
            // FerroUI calls an override of an event nobody asked for yet.
            if (s_numbered[number] is null)
                foreach (var registered in RoutedEventRegistry.Instance.GetAllRegistered().ToArray()) _ = registered.Number;
            return s_numbered[number]!;
        }

        /// <summary>The event comes from a change .NET sees itself.</summary>
        internal void KeepManaged()
        {
            _isKnown = true;
            _event = null;
        }

        /// <summary>Whether FerroUI itself listens to the event: one .NET raises has to reach it, and nobody is called where nobody does.</summary>
        internal bool IsHeardInFerro => Event != null && *_event->Listeners != 0;

        /// <summary>Whether raising the event reaches anybody.</summary>
        internal bool ReachesAnybody => _heard != 0 || IsHeardInFerro;

        public IObservable<(object, RoutedEventArgs)> Raised
        {
            get
            {
                Listen(HeardByClass);
                return _raised;
            }
        }

        public IObservable<RoutedEventArgs> RouteFinished
        {
            get
            {
                Listen(HeardAtEnd);
                return _routeFinished;
            }
        }

        private void Listen(uint how)
        {
            if ((_heard & how) != 0) return;
            _heard |= how;
            if (Event != null) FerroImports.Listen(_event->Number, how);
        }

        /// <summary>An element has handlers of the event, or has no more.</summary>
        internal void HearOn(Interactive element, bool on)
        {
            _heard |= HeardByElements;
            if (Event != null) FerroNative.Check(FerroImports.Hears(element.FerroHandle, _event->Number, on));
        }
    }

    public partial class RoutedEventArgs
    {
        /// <summary>The number of the event while FerroUI routes it, negative for one .NET raised; 0 for an event .NET routes.</summary>
        internal long Sequence;
    }

    public partial class Interactive
    {
        /// <summary>The element above, or the owner of a tree of its own, as that of a popup.</summary>
        internal Interactive? InteractiveParent => Above(FerroTree.InteractiveParent) as Interactive;

        /// <summary>An event FerroUI only tells about when asked.</summary>
        private protected virtual void OnHandlerAdded(RoutedEvent routedEvent) { }

        private void AddEventSubscription(RoutedEvent routedEvent, EventSubscription subscription)
        {
            AddSubscription(routedEvent, subscription);
            OnHandlerAdded(routedEvent);
            if (_eventHandlers![routedEvent].Count == 1) routedEvent.HearOn(this, true);
        }

        public void RemoveHandler(RoutedEvent routedEvent, Delegate handler)
        {
            RemoveSubscription(routedEvent, handler);
            if (_eventHandlers?.GetValueOrDefault(routedEvent) is { Count: 0 }) routedEvent.HearOn(this, false);
        }

        public void RaiseEvent(RoutedEventArgs e)
        {
            if (e?.RoutedEvent is { } routed)
            {
                if (!routed.ReachesAnybody) return;
                e.Source ??= this;
                if (Input.InputElement.Raise(FerroHandle, e)) return;
            }
            RaiseInNet(e!);
        }

        /// <summary>Calls the handlers of the element for one part of the route.</summary>
        internal void InvokeHandlers(RoutedEventArgs e)
        {
            if (_eventHandlers?.GetValueOrDefault(e.RoutedEvent!) is not { Count: > 0 } handlers) return;
            ReadOnlySpan<EventSubscription> all = [handlers[0]];
            // A handler may add others, or take them away.
            if (handlers.Count > 1) all = handlers.ToArray();
            foreach (ref readonly var one in all)
            {
                if ((one.Routes & e.Route) == 0 || e.Handled && !one.HandledEventsToo) continue;
                if (one.InvokeAdapter is { } invoke) invoke(one.Handler, this, e);
                else if (one.Handler is EventHandler<RoutedEventArgs> plain) plain(this, e);
                else one.Handler.DynamicInvoke(this, e);
            }
        }
    }
}

namespace Avalonia.Input
{
    public partial interface IInputRoot
    {
        /// <summary>The element FerroUI has the pointer over.</summary>
        internal IInputElement? PointerOverElement { get => FerroElementBridge.FindFocus(FocusRoot.FerroHandle, -1) as IInputElement; set { } }
    }

    public partial class InputElement
    {
        // FerroUI has these, and tells their changes.
        public bool IsFocused => (State & 1) != 0;
        public bool IsKeyboardFocusWithin => (State & 2) != 0;
        public bool IsPointerOver => (State & 4) != 0;
        public bool IsEffectivelyEnabled => (State & 8) == 0;

        private int State
        {
            get
            {
                FerroSharedRing.FlushIfPending();
                return FerroImports.InputState(FerroHandle);
            }
        }

        private protected override bool AdoptState(AvaloniaProperty property, bool value)
        {
            if (property is not DirectProperty<InputElement, bool> state) return false;
            RaisePropertyChanged(state, !value, value);
            return true;
        }

        public bool Focus(NavigationMethod method = NavigationMethod.Unspecified, KeyModifiers keyModifiers = KeyModifiers.None)
            => FerroElementBridge.Focus(FerroHandle, (int)method, (int)keyModifiers);

        private static IDisposable? s_keys;

        public List<KeyBinding> KeyBindings
        {
            get
            {
                s_keys ??= KeyDownEvent.RouteFinished.Subscribe(new Reactive.AnonymousObserver<RoutedEventArgs>(RunKeyBindings));
                return _keyBindings ??= new List<KeyBinding>();
            }
        }

        /// <summary>The key bindings around the element that has the focus, the nearest first, once nothing handled the key.</summary>
        private static void RunKeyBindings(RoutedEventArgs e)
        {
            for (var element = e.Source as StyledElement; element != null && !e.Handled; element = (element as Visual)?.VisualParent ?? element.Parent)
                foreach (var binding in (element as InputElement)?._keyBindings?.ToArray() ?? [])
                    if (!e.Handled) binding.TryHandle((KeyEventArgs)e);
        }

        // ---- the route ----

        /// <summary>The events under way, the innermost last: the arguments are the same on all of a route.</summary>
        private static readonly List<RoutedEventArgs> s_routed = new(4);
        private static long s_raised;

        /// <summary>An event FerroUI routes is at <paramref name="target"/>: at its handlers, at the member its class overrides, or at the end.</summary>
        internal static void Route(AvaloniaObject target, ref FerroInputEvent input)
        {
            var routedEvent = RoutedEvent.OfNumber(input.Kind);
            int at = s_routed.Count - 1;
            while (at >= 0 && s_routed[at].Sequence != input.Sequence) at--;
            if (at < 0)
            {
                var source = ElementOf(input.Source);
                var made = routedEvent.Arguments.Make(routedEvent, source, in input);
                (made.RoutedEvent, made.Source, made.Sequence) = (routedEvent, source, input.Sequence);
                at = s_routed.Count;
                s_routed.Add(made);
            }
            var e = s_routed[at];
            (e.Route, e.Handled) = ((RoutingStrategies)input.Route, (input.Handled & 1) != 0);
            routedEvent.Arguments.Take?.Invoke(e, in input);
            bool isEnd = input.Phase >= 2;
            if (isEnd) s_routed.RemoveRange(at, s_routed.Count - at);
            if (input.Phase == 2) routedEvent.InvokeRouteFinished(e);
            else if (input.Phase != 0) target.CallInputMember((FerroInput)input.Kind, e);
            else
            {
                routedEvent.InvokeRaised(target, e);
                (target as Interactive)?.InvokeHandlers(e);
            }
            input.Handled = e.Handled ? 1 : 0;
            routedEvent.Arguments.Give?.Invoke(e, ref input);
            if (isEnd && e.Sequence > 0) e.Sequence = 0;
        }

        /// <summary>Has FerroUI route an event from an element, or give it to a recognizer of gestures. False: only .NET has the event.</summary>
        internal static bool Raise(ulong handle, RoutedEventArgs e)
        {
            var routedEvent = e.RoutedEvent!;
            if (handle == 0 || routedEvent.Number is not (>= 0 and var number)) return false;
            var input = new FerroInputEvent { Kind = number, Handled = e.Handled ? 1 : 0, Sequence = --s_raised };
            Visual? root = null;
            string? text = null;
            if (!routedEvent.Arguments.Read(e, ref input, ref text, ref root)) return false;
            routedEvent.Arguments.Give?.Invoke(e, ref input);
            int count = s_routed.Count;
            long before = e.Sequence;
            e.Sequence = input.Sequence;
            s_routed.Add(e);
            try
            {
                if (!FerroElementBridge.RaiseInput(handle, ref input, text, root?.FerroHandle ?? 0)) return false;
                e.Handled = (input.Handled & 1) != 0;
                routedEvent.Arguments.Take?.Invoke(e, in input);
                return true;
            }
            finally
            {
                if (s_routed.Count > count) s_routed.RemoveRange(count, s_routed.Count - count);
                e.Sequence = before;
            }
        }

        /// <summary><c>base.On…(e)</c> of an override: the member of the FerroUI class.</summary>
        private protected void CallElementMember(FerroInput kind, RoutedEventArgs e)
        {
            if (e.Sequence != 0) e.Handled = FerroElementBridge.CallInputMember(FerroHandle, (int)kind, e.Sequence, e.Handled);
        }

        // ---- what the arguments are made of (`InputArguments.g.cs`) ----

        internal static Visual? ElementOf(nint data) => FerroElementBridge.ElementOfData(data) as Visual;
        internal static nint HandleOf(object? element) => (nint)((element as Visual)?.FerroHandle ?? 0);
        internal static Visual? RootOf(in FerroInputEvent input, Visual? source) => ElementOf(input.Root) ?? source?.VisualRoot;
        internal static IPointer PointerOf(in FerroInputEvent input) => Pointer.Of(in input);
        internal static unsafe string? TextOf(in FerroInputEvent input) => input.Text == 0 ? null : Encoding.UTF8.GetString((byte*)input.Text, (int)input.TextLength);

        internal static void Fill(ref FerroInputEvent input, IPointer? pointer)
        {
            if (pointer != null) (input.Pointer, input.PointerType, input.IsPrimary) = (pointer.Id, (int)pointer.Type, pointer.IsPrimary ? 1 : 0);
        }

        internal static Visual? Fill(ref FerroInputEvent input, PointerEventArgs? e)
        {
            if (e is null) return null;
            Fill(ref input, e.Pointer);
            var position = e.GetPosition(null);
            (input.X, input.Y, input.HasPosition) = (position.X, position.Y, 1);
            (input.Timestamp, input.Modifiers) = (e.Timestamp, (int)e.KeyModifiers);
            input.Properties = Unsafe.BitCast<PointerPointProperties, FerroBasePointerPointProperties>(e.Properties);
            return e.RootVisual;
        }
    }

    public partial class PointerEventArgs
    {
        internal Visual? RootVisual => _eventPresentationSource?.RootVisual;
    }

    /// <summary>The focus is the one of FerroUI.</summary>
    public partial class FocusManager
    {
        private readonly InputElement? _root;

        internal FocusManager(InputElement root) => _root = root;

        private InputElement? Root => _root ?? ContentRoot as InputElement;

        private static IInputElement? Find(object? element, int what) => element is InputElement scope ? FerroElementBridge.FindFocus(scope.FerroHandle, what) as IInputElement : null;

        public IInputElement? GetFocusedElement() => FerroElementBridge.FindFocus(0, 0) as IInputElement;

        public IInputElement? GetFocusedElement(IFocusScope scope)
            => GetFocusedElement() is Visual focused && scope is Visual around && (focused == around || VisualTree.VisualExtensions.IsVisualAncestorOf(around, focused)) ? focused as IInputElement : null;

        public void SetFocusScope(IFocusScope scope) => (scope as InputElement)?.Focus();
        public void RemoveFocusRoot(IFocusScope scope) { }

        public bool Focus(IInputElement? element, NavigationMethod method = NavigationMethod.Unspecified, KeyModifiers keyModifiers = KeyModifiers.None)
        {
            if (element is InputElement target) return target.Focus(method, keyModifiers);
            if (element is null) FerroElementBridge.Focus(0, (int)method, (int)keyModifiers);
            return element is null;
        }

        public IInputElement FindFirstFocusableElement() => Find(Root, 1)!;
        public static IInputElement FindFirstFocusableElement(IInputElement searchScope) => Find(searchScope, 1)!;
        public IInputElement FindLastFocusableElement() => Find(Root, 2)!;
        public static IInputElement FindLastFocusableElement(IInputElement searchScope) => Find(searchScope, 2)!;
        public IInputElement FindNextElement(NavigationDirection direction, FindNextElementOptions? options = null)
            => Find(options?.FocusedElement ?? GetFocusedElement() ?? Root, 3 + (int)direction)!;

        public bool TryMoveFocus(NavigationDirection direction, FindNextElementOptions? options = null)
            => FindNextElement(direction, options) is { } next && next.Focus(direction is NavigationDirection.Next or NavigationDirection.Previous ? NavigationMethod.Tab : NavigationMethod.Directional);
    }

    /// <summary>The pointers are those of FerroUI: an object of this class stands for one by its number.</summary>
    public partial class Pointer
    {
        private static int s_nextFreePointerId = 1000;
        private static readonly Dictionary<int, Pointer> s_pointers = new();
        private readonly bool _isOwn;
        private IInputElement? _foreign;

        public Pointer(int id, PointerType type, bool isPrimary) : this(id, type, isPrimary, isOwn: true) { }

        private Pointer(int id, PointerType type, bool isPrimary, bool isOwn) => (Id, Type, IsPrimary, _isOwn) = (id, type, isPrimary, isOwn);

        /// <summary>The recognizer of gestures that captured the pointer: it gets its events, not an element.</summary>
        internal GestureRecognizers.GestureRecognizer? CapturedGestureRecognizer => FerroObjects.Take<GestureRecognizers.GestureRecognizer>(FerroImports.PointerRecognizer(Id));

        public IInputElement? Captured => _foreign ?? FerroElementBridge.PointerCaptured(Id) as IInputElement;

        public bool IsGestureRecognitionSkipped
        {
            get => FerroElementBridge.SkipGestures(Id, -1);
            set => FerroElementBridge.SkipGestures(Id, value ? 1 : 0);
        }

        public static int GetNextFreeId() => System.Threading.Interlocked.Increment(ref s_nextFreePointerId);

        internal static Pointer Of(in FerroInputEvent input)
        {
            var (type, isPrimary) = ((PointerType)input.PointerType, input.IsPrimary != 0);
            if (s_pointers.TryGetValue(input.Pointer, out var known) && known.Type == type && known.IsPrimary == isPrimary) return known;
            // A touch has a number of its own: what is here is of touches that ended.
            if (s_pointers.Count > 16) s_pointers.Clear();
            return s_pointers[input.Pointer] = new Pointer(input.Pointer, type, isPrimary, isOwn: false);
        }

        public void Capture(IInputElement? control)
        {
            _foreign = control is InputElement ? null : control;
            if (_foreign is null) FerroElementBridge.CapturePointer(Id, (int)Type, IsPrimary, (control as InputElement)?.FerroHandle ?? 0);
            if (control is null) Release();
            PlatformCapture(control);
        }

        public void Dispose()
        {
            _foreign = null;
            Release();
        }

        private void Release()
        {
            if (_isOwn) FerroElementBridge.ReleasePointer(Id);
        }
    }
}

namespace Avalonia
{
    public abstract partial class AvaloniaProperty
    {
        private static readonly List<AvaloniaProperty> s_reported = new();
        private int _reportNumber = -1;

        /// <summary>The class whose objects get the value from FerroUI too; a write to it does not wait in a batch.</summary>
        internal Type[]? ReportedBy { get; private set; }

        internal bool IsReportedBy(AvaloniaObject target) => Array.Exists(ReportedBy!, type => type.IsInstanceOfType(target));

        /// <summary>The number FerroUI tells the changes of the property by: each owner of one has its own.</summary>
        private int ReportNumber
        {
            get
            {
                if (_reportNumber >= 0) return _reportNumber;
                s_reported.Add(this);
                return _reportNumber = s_reported.Count - 1;
            }
        }

        internal static AvaloniaProperty Reported(int number) => s_reported[number];

        /// <summary>Has FerroUI tell the changes of this property of the class of <paramref name="element"/>.</summary>
        internal void Report(AvaloniaObject element, Type owner)
        {
            if (FerroPropertyId <= 0) return;
            if (ReportedBy is null || Array.IndexOf(ReportedBy, owner) < 0) ReportedBy = [.. ReportedBy ?? [], owner];
            // What lies in the property of FerroUI itself is told as it changes.
            if (!IsDirect) _ = Slot;
            if (!IsDirect && !NeedsSync) return;
            FerroElementBridge.Report(element.FerroHandle, FerroPropertyId, ReportNumber, anyClass: owner == typeof(InputElement));
        }

        /// <summary>Asks FerroUI for the value it has: after a write, where it keeps the one it had and tells no change, or where it set one itself.</summary>
        internal void ReadBack(AvaloniaObject target) => FerroElementBridge.ReportValue(target.FerroHandle, FerroPropertyId, ReportNumber);

        /// <summary>Has FerroUI tell the changes of this property of an element its control writes to.</summary>
        internal void ReportOf(AvaloniaObject target) => FerroNative.Check(FerroImports.ReportOf(target.FerroHandle, FerroPropertyId, ReportNumber));

        /// <summary>Gives an object the value FerroUI gave its element.</summary>
        internal abstract void Adopt(AvaloniaObject target, in FerroValue value);

        /// <summary>A value of FerroUI as one of .NET; false where it has none of this type.</summary>
        private protected static bool TryRead<T>(in FerroValue value, out T result)
        {
            result = default!;
            if (value.Kind == FerroValueKind.Null) return default(T) is null;
            bool isNumber = value.Kind == FerroValueKind.F64;
            if (typeof(T) == typeof(double) && !isNumber) return As((double)value.Data.Integer, out result);
            if (typeof(T) == typeof(int) && isNumber) return As((int)value.Data.Number, out result);
            if (typeof(T) == typeof(bool?)) return As<bool?, T>(value.Data.Integer != 0, out result);
            // .NET has these as they are in the value.
            if (typeof(T) == typeof(bool) || typeof(T) == typeof(int) || typeof(T) == typeof(double) || typeof(T) == typeof(Vector) || typeof(T) == typeof(Point)
                || typeof(T) == typeof(Size) || typeof(T).IsEnum && value.Kind is FerroValueKind.I64 or FerroValueKind.Enum) return As(value.Data.Integer, out result);
            var type = Nullable.GetUnderlyingType(typeof(T)) ?? typeof(T);
            object? boxed = value.Kind switch
            {
                _ when type == typeof(string) => value.Text(),
                _ when type == typeof(Color) => Color.FromUInt32((uint)value.Data.Integer),
                FerroValueKind.Text => type == typeof(object) ? value.Text() : Parse(type, value.Text()),
                FerroValueKind.Handle when type == typeof(ITransform) => FerroObjects.Take<Transform>(FerroElementBridge.Retain((ulong)value.Data.Integer)),
                FerroValueKind.Handle when typeof(AvaloniaObject).IsAssignableFrom(type) => FerroObjects.Take<AvaloniaObject>(FerroElementBridge.Retain((ulong)value.Data.Integer)),
                FerroValueKind.I64 or FerroValueKind.Enum when type.IsEnum => Enum.ToObject(type, value.Data.Integer),
                FerroValueKind.I64 when type == typeof(object) => (int)value.Data.Integer,
                _ => null,
            };
            if (boxed is not T typed) return false;
            result = typed;
            return true;
        }

        private static bool As<TFrom, T>(in TFrom value, out T result)
        {
            result = Unsafe.As<TFrom, T>(ref Unsafe.AsRef(in value));
            return true;
        }

        private static object? Parse(Type type, string text)
        {
            var culture = CultureInfo.InvariantCulture;
            if (type == typeof(DateTime)) return DateTime.TryParse(text, culture, DateTimeStyles.RoundtripKind, out var time) ? time : null;
            if (type == typeof(DateTimeOffset)) return DateTimeOffset.TryParse(text, culture, DateTimeStyles.AssumeLocal, out var offset) ? offset : null;
            if (type == typeof(TimeSpan)) return TimeSpan.TryParse(text, culture, out var span) ? span : null;
            if (type == typeof(HsvColor)) return HsvColor.TryParse(text, out var color) ? color : null;
            return null;
        }
    }

    public partial class StyledProperty<TValue>
    {
        /// <summary>The value of an element FerroUI made: what FerroUI gave it, where .NET gave it none.</summary>
        internal TValue OfFerro(AvaloniaObject target)
            => OwnKind >= 8 ? NativeResources.Own(target, FerroPropertyId) is TValue own ? own : GetDefaultValue(target)
                : FerroPropertyId > 0 && FerroElementBridge.OwnValue(target.FerroHandle, FerroPropertyId) is { Kind: not FerroValueKind.Null } value
                && TryRead<TValue>(in value, out var known) ? known : GetDefaultValue(target);

        internal override void Adopt(AvaloniaObject target, in FerroValue value)
        {
            // What lies in the property of FerroUI itself is told as it changes.
            _ = Slot;
            if (!NeedsSync) return;
            if (target.IsWriting(this) || !TryRead<TValue>(in value, out var result) || EqualityComparer<TValue>.Default.Equals(target.GetValue(this), result)) return;
            using (target.Adopting(this)) target.SetCurrentValue(this, result);
        }
    }

    public abstract partial class DirectPropertyBase<TValue>
    {
        internal override void Adopt(AvaloniaObject target, in FerroValue value)
        {
            if (!TryRead<TValue>(in value, out var result)) return;
            if (result is bool state && target.AdoptState(this, state)) return;
            var before = target.GetValue(this);
            if (EqualityComparer<TValue>.Default.Equals(before, result)) return;
            if (!IsReadOnly)
            {
                using (target.Adopting(this)) target.SetValue(this, result);
                return;
            }
            target.SetDirectStoreValue(this, result);
            target.RaisePropertyChanged(this, before, result, BindingPriority.LocalValue, true);
        }
    }

    public partial class AvaloniaObject
    {
        /// <summary>The property of an object that gets its value from FerroUI, which does not go back; and the one .NET writes that FerroUI may give another
        /// value: what it says meanwhile is asked for once the change itself is told, so that the last value told is the one the element has.</summary>
        private static (AvaloniaObject? Target, AvaloniaProperty? Property) s_adopting, s_writing;

        internal ref struct During
        {
            private readonly ref (AvaloniaObject?, AvaloniaProperty?) _place;
            private readonly (AvaloniaObject?, AvaloniaProperty?) _before;

            internal During(ref (AvaloniaObject?, AvaloniaProperty?) place, AvaloniaObject target, AvaloniaProperty property)
            {
                _place = ref place;
                _before = place;
                place = (target, property);
            }

            public void Dispose()
            {
                if (!Unsafe.IsNullRef(ref _place)) _place = _before;
            }
        }

        internal During Adopting(AvaloniaProperty property) => new(ref s_adopting, this, property);
        private During Writing(AvaloniaProperty property) => new(ref s_writing, this, property);
        internal bool IsWriting(AvaloniaProperty property) => ReferenceEquals(s_writing.Target, this) && ReferenceEquals(s_writing.Property, property);

        /// <summary>Whether FerroUI has this value already.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private bool IsAdopted(AvaloniaProperty property)
        {
            if (!ReferenceEquals(s_adopting.Target, this) || !ReferenceEquals(s_adopting.Property, property)) return false;
            s_adopting = default;
            return true;
        }

        /// <summary>FerroUI has another state or number, which the object reads there itself: whether it is told here.</summary>
        private protected virtual bool AdoptState(AvaloniaProperty property, bool value) => false;
        internal bool AdoptState<T>(DirectPropertyBase<T> property, bool value) => AdoptState((AvaloniaProperty)property, value);

        /// <summary>Calls the member an event of FerroUI is for, which the class overrides.</summary>
        internal virtual void CallInputMember(FerroInput kind, RoutedEventArgs e) { }
    }
}
