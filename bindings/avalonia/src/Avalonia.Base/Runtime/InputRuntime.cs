#nullable enable
using System.Buffers;

namespace Avalonia.Interactivity
{
    public unsafe partial class RoutedEvent
    {
        /// <summary>The events FerroUI has, by their numbers there.</summary>
        private static RoutedEvent?[] s_numbered = new RoutedEvent?[128];
        private FerroRoutedEvent* _event;
        private InputArguments? _arguments;
        private bool _isKnown;
        private uint _heard;

        /// <summary>The event in FerroUI, which routes it; null for one only .NET has.</summary>
        private FerroRoutedEvent* Event => _isKnown || !FerroNative.IsAvailable ? _event : Find();

        private FerroRoutedEvent* Find()
        {
            _isKnown = true;
            if ((_arguments = InputArguments.Of(EventArgsType)) is null || !OwnAssemblies.Contains(OwnerType)) return null;
            FerroNative.EnsureUiInitialized();
            _event = FerroImports.EventOf(Encoding.UTF8.GetBytes(OwnerType.Name), Encoding.UTF8.GetBytes(Name));
            if (_event == null) return null;
            if (_event->Number >= s_numbered.Length) Array.Resize(ref s_numbered, _event->Number * 2);
            s_numbered[_event->Number] = this;
            return _event;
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

        /// <summary>Whether FerroUI itself listens to the event: one .NET raises has to reach it, and nobody is called where nobody does.</summary>
        internal bool IsHeardInFerro => Event != null && *_event->Listeners != 0;

        /// <summary>Whether raising the event reaches anybody.</summary>
        internal bool ReachesAnybody => _heard != 0 || IsHeardInFerro;

        /// <summary>Has FerroUI tell .NET the event: at every element of .NET (2), or at the end of its route (4).</summary>
        private RoutedEvent Listen(uint how)
        {
            if ((_heard & how) != 0) return this;
            _heard |= how;
            if (Event != null) FerroImports.Listen(_event->Number, how);
            return this;
        }

        /// <summary>An element has handlers of the event, or has no more.</summary>
        internal void HearOn(Interactive element, bool on)
        {
            _heard |= 1;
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

        private void AddEventSubscription(RoutedEvent routedEvent, EventSubscription subscription)
        {
            AddSubscription(routedEvent, subscription);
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
            if (_eventHandlers?.GetValueOrDefault(e.RoutedEvent!) is not { Count: > 0 and var count } handlers) return;
            if (count == 1)
            {
                Invoke(handlers[0], e);
                return;
            }
            // A handler may add others, or take them away.
            var all = ArrayPool<EventSubscription>.Shared.Rent(count);
            handlers.CopyTo(all);
            for (int i = 0; i < count; i++) Invoke(in all[i], e);
            ArrayPool<EventSubscription>.Shared.Return(all, clearArray: true);
        }

        private void Invoke(in EventSubscription one, RoutedEventArgs e)
        {
            if ((one.Routes & e.Route) == 0 || e.Handled && !one.HandledEventsToo) return;
            if (one.InvokeAdapter is { } invoke) invoke(one.Handler, this, e);
            else if (one.Handler is EventHandler<RoutedEventArgs> plain) plain(this, e);
            else one.Handler.DynamicInvoke(this, e);
        }
    }
}

namespace Avalonia.Input
{
    public partial interface IInputRoot
    {
        /// <summary>The element FerroUI has the pointer over.</summary>
        internal IInputElement? PointerOverElement { get => FerroElementBridge.PointerOver(FocusRoot.FerroHandle) as IInputElement; set { } }
    }

    public partial class InputElement
    {
        private static IDisposable? s_keys;

        public List<KeyBinding> KeyBindings
        {
            get
            {
                s_keys ??= KeyDownEvent.RouteFinished.Subscribe(new Reactive.AnonymousObserver<RoutedEventArgs>(RunKeyBindings));
                return Extra.KeyBindings ??= new List<KeyBinding>();
            }
        }

        /// <summary>The key bindings around the element that has the focus, the nearest first, once nothing handled the key.</summary>
        private static void RunKeyBindings(RoutedEventArgs e)
        {
            for (var element = e.Source as StyledElement; element != null && !e.Handled; element = (element as Visual)?.VisualParent ?? element.Parent)
                foreach (var binding in (element as InputElement)?._extra?.KeyBindings?.ToArray() ?? [])
                    if (!e.Handled) binding.TryHandle((KeyEventArgs)e);
        }

        // ---- the route ----

        /// <summary>The events under way, the innermost last: the arguments are the same on all of a route.</summary>
        private static readonly List<RoutedEventArgs> s_routed = new(4);
        private static long s_raised;

        /// <summary>An event FerroUI routes is at <paramref name="target"/>: at its handlers, at the member its class overrides, or at the end; or FerroUI asks
        /// what a class that overrides a member does by it with the element <paramref name="of"/>.</summary>
        internal static bool Route(AvaloniaObject target, ref FerroInputEvent input, FerroByEvent what = default, Visual? of = null)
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
            bool answer = of != null && ((InputElement)target).ByEvent(what, of, e);
            if (of != null) { }
            else if (input.Phase == 2) { if (input.Threw == 0) routedEvent.InvokeRouteFinished(e); }
            else if (input.Phase != 0) target.CallInputMember((FerroInput)input.Kind, e);
            else
            {
                routedEvent.InvokeRaised(target, e);
                (target as Interactive)?.InvokeHandlers(e);
            }
            input.Handled = e.Handled ? 1 : 0;
            routedEvent.Arguments.Give?.Invoke(e, ref input);
            if (isEnd && e.Sequence > 0) e.Sequence = 0;
            return answer;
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

        /// <summary>What a class of an application does by an event.</summary>
        internal virtual bool ByEvent(FerroByEvent what, Visual of, RoutedEventArgs e) => false;

        /// <summary>What FerroUI does by an event, of a route or made by an application, with an element: as the class of <paramref name="control"/>.</summary>
        internal static unsafe bool ByEvent(Visual? control, Visual of, RoutedEventArgs e, FerroByEvent what)
        {
            var routedEvent = e.RoutedEvent ?? (e is KeyEventArgs ? KeyDownEvent : e is PointerEventArgs ? PointerPressedEvent : GotFocusEvent);
            var input = new FerroInputEvent { Kind = routedEvent.Number, Sequence = e.Sequence, Handled = e.Handled ? 1 : 0, Source = HandleOf(e.Source) };
            Visual? root = null;
            string? text = null;
            if (e.Sequence == 0 && !routedEvent.Arguments.Read(e, ref input, ref text, ref root)) return false;
            bool answer = FerroCalls.ByEvent(control?.FerroHandle ?? 0, of.FerroHandle, &input, root?.FerroHandle ?? 0, (int)what);
            e.Handled = (input.Handled & 1) != 0;
            return answer;
        }

        /// <summary><c>base.On…(e)</c> of an override: the member of the FerroUI class.</summary>
        private protected void CallElementMember(FerroInput kind, RoutedEventArgs e)
        {
            if (e.Sequence != 0) e.Handled = FerroElementBridge.CallInputMember(FerroHandle, (int)kind, e.Sequence, e.Handled);
        }

        // ---- what the arguments are made of (`InputArguments.g.cs`) ----

        internal static Visual? ElementOf(nint data) => FerroElementBridge.ElementOfData(data) as Visual;
        internal static nint HandleOf(object? element) => (nint)((element as Visual)?.FerroHandle ?? 0);
        internal static unsafe string? TextOf(in FerroInputEvent input) => input.Text == 0 ? null : Encoding.UTF8.GetString((byte*)input.Text, (int)input.TextLength);
    }

    /// <summary>The focus is the one of FerroUI.</summary>
    public partial class FocusManager
    {
        public bool Focus(IInputElement? element, NavigationMethod method = NavigationMethod.Unspecified, KeyModifiers keyModifiers = KeyModifiers.None)
            => (element is null or InputElement) && FerroElementBridge.Focus((ulong)InputElement.HandleOf(element), (int)method, (int)keyModifiers);
    }

    /// <summary>The pointers are those of FerroUI: an object of this class stands for one by its number.</summary>
    public partial class Pointer
    {
        private static readonly Dictionary<int, Pointer> s_pointers = new();
        private IInputElement? _foreign;

        /// <summary>The recognizer of gestures that captured the pointer: it gets its events, not an element.</summary>
        internal GestureRecognizers.GestureRecognizer? CapturedGestureRecognizer => FerroObjects.Take<GestureRecognizers.GestureRecognizer>(FerroImports.PointerRecognizer(Id));

        public IInputElement? Captured => _foreign ?? FerroElementBridge.PointerCaptured(Id) as IInputElement;

        public bool IsGestureRecognitionSkipped
        {
            get => FerroElementBridge.SkipGestures(Id, -1);
            set => FerroElementBridge.SkipGestures(Id, value ? 1 : 0);
        }

        internal static Pointer Of(in FerroInputEvent input)
        {
            var (type, isPrimary) = ((PointerType)input.PointerType, input.IsPrimary != 0);
            if (s_pointers.TryGetValue(input.Pointer, out var known) && known.Type == type && known.IsPrimary == isPrimary) return known;
            // A touch has a number of its own: what is here is of touches that ended.
            if (s_pointers.Count > 16) s_pointers.Clear();
            return s_pointers[input.Pointer] = new Pointer(input.Pointer, type, isPrimary);
        }

        public void Capture(IInputElement? control)
        {
            _foreign = control is InputElement ? null : control;
            if (_foreign is null) FerroElementBridge.CapturePointer(Id, (int)Type, IsPrimary, (ulong)InputElement.HandleOf(control));
            if (control is null) FerroElementBridge.ReleasePointer(Id);
            PlatformCapture(control);
        }

        public void Dispose()
        {
            _foreign = null;
            FerroElementBridge.ReleasePointer(Id);
        }
    }
}

namespace Avalonia
{
    public abstract partial class AvaloniaProperty
    {
        /// <summary>The classes whose objects get the value from FerroUI too: a write to it does not wait in a batch.</summary>
        private Type[] _reportedBy = [];

        internal bool IsReportedBy(AvaloniaObject target)
        {
            foreach (var type in _reportedBy) if (type.IsInstanceOfType(target)) return true;
            return false;
        }

        /// <summary>Has FerroUI tell the changes of the property it has beside this one: of the objects of a class <paramref name="element"/> is of, or of
        /// this object alone. Those of one that has its values there it tells in any case.</summary>
        internal void Report(AvaloniaObject element, Type? owner = null)
        {
            if (IsDirect || !IsInStore) return;
            if (owner is null) FerroNative.Check(FerroImports.ReportOf(element.FerroHandle, FerroPropertyId, Id));
            else
            {
                if (Array.IndexOf(_reportedBy, owner) < 0) _reportedBy = [.. _reportedBy, owner];
                FerroElementBridge.Report(element.FerroHandle, FerroPropertyId, Id);
            }
        }

        /// <summary>Asks FerroUI for the value it has: after a write, where it keeps the one it had and tells no change, or where it set one itself.</summary>
        internal void ReadBack(AvaloniaObject target)
        {
            if (IsInStore) FerroElementBridge.ReportValue(target.FerroHandle, FerroPropertyId, Id);
        }

        /// <summary>Gives an object the value FerroUI gave its element.</summary>
        internal virtual void Adopt(AvaloniaObject target, in FerroValue value) { }

        /// <summary>A value of FerroUI as one of .NET; false where it has none of this type.</summary>
        private protected static bool TryRead<T>(in FerroValue value, out T result)
        {
            object? given = value.Kind switch
            {
                FerroValueKind.Null => null,
                FerroValueKind.Text => value.Text(),
                FerroValueKind.Handle => FerroObjects.Take<AvaloniaObject>(FerroElementBridge.Retain((ulong)value.Data.Integer)),
                FerroValueKind.F64 => value.Data.Number,
                FerroValueKind.Bool => value.Data.Integer != 0,
                _ when typeof(T) == typeof(object) => (int)value.Data.Integer,
                _ when typeof(T) == typeof(Color?) => Color.FromUInt32((uint)value.Data.Integer),
                _ => value.Data.Integer,
            };
            bool isRead = TypeUtilities.TryConvert(typeof(T), given, CultureInfo.InvariantCulture, out var converted);
            result = isRead ? (T)converted! : default!;
            return isRead;
        }
    }

    public partial class StyledProperty<TValue>
    {
        /// <summary>The value of an element FerroUI made: what FerroUI gave it, where .NET gave it none.</summary>
        internal TValue OfFerro(AvaloniaObject target)
            => _place.OwnKind >= 8 ? NativeResources.Own(target, FerroPropertyId) is TValue own ? own : GetDefaultValue(target)
                : FerroPropertyId > 0 && FerroElementBridge.OwnValue(target.FerroHandle, FerroPropertyId) is { Kind: not FerroValueKind.Null } value
                && TryRead<TValue>(in value, out var known) ? known : GetDefaultValue(target);

        internal override void Adopt(AvaloniaObject target, in FerroValue value)
        {
            // An object FerroUI has is read with the property itself.
            var result = _place.OwnKind > 9 ? OfFerro(target) : TryRead<TValue>(in value, out var read) ? read : target.GetValue(this);
            if (!EqualityComparer<TValue>.Default.Equals(target.GetValue(this), result)) target.Adopt(this, result);
        }
    }

    public partial class DirectProperty<TOwner, TValue>
    {
        /// <summary>FerroUI has the values, which the getter reads there, and tells their changes.</summary>
        internal DirectProperty<TOwner, TValue> InFerro()
        {
            _isThere = true;
            return this;
        }
    }

    public abstract unsafe partial class DirectPropertyBase<TValue>
    {
        /// <summary>FerroUI has another value: the one before is there, and the new one where .NET need not ask for it. Where nobody hears it, the answer
        /// that says so keeps FerroUI from telling the next one.</summary>
        internal override void ValueChanged(AvaloniaObject target, BindingPriority priority, int flags, nint values)
        {
            if (target.IsHeard(this)) target.RaisePropertyChanged(this, (flags & 2) != 0 ? Told((nint*)values) : default!, (flags & 32) != 0 && ValueKind<TValue>.IsKnown ? Told((nint*)values + 4) : target.GetValue(this), BindingPriority.LocalValue, true);
        }

        /// <summary>A value where its type has a form, or a text, an object with -1, or one by its place with 1.</summary>
        private static TValue Told(nint* at) => typeof(TValue).IsValueType ? Unsafe.ReadUnaligned<TValue>(at) : (TValue)(at[2] != 0 ? NativeResources.ObjectAt((FerroObjectForm*)at) : at[1] < 0 ? FerroElementBridge.ObjectOf((void*)at[0]) : Encoding.UTF8.GetString((byte*)at[0], (int)at[1]))!;
    }

    public partial class AvaloniaObject
    {
        /// <summary>The property of an object that gets its value from FerroUI, which does not go back.</summary>
        private static (AvaloniaObject? Target, AvaloniaProperty? Property) s_adopting;

        /// <summary>Gives the object a value FerroUI has.</summary>
        internal void Adopt<T>(AvaloniaProperty<T> property, T value, bool isLocal = false)
        {
            var before = s_adopting;
            s_adopting = (this, property);
            try
            {
                if (isLocal) SetValue((AvaloniaProperty)property, value);
                else SetCurrentValue((StyledProperty<T>)property, value);
            }
            finally { s_adopting = before; }
        }

        /// <summary>Whether FerroUI has this value already.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private bool IsAdopted(AvaloniaProperty property)
        {
            if (!ReferenceEquals(s_adopting.Target, this) || !ReferenceEquals(s_adopting.Property, property)) return false;
            s_adopting = default;
            return true;
        }

        /// <summary>Calls the member an event of FerroUI is for, which the class overrides.</summary>
        internal virtual void CallInputMember(FerroInput kind, RoutedEventArgs e) { }
    }
}
