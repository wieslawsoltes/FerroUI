#nullable enable

namespace Avalonia.Interactivity
{
    public unsafe partial class RoutedEvent
    {
        /// <summary>The events FerroUI has, by their numbers there.</summary>
        private static RoutedEvent?[] s_numbered = new RoutedEvent?[128];
        private FerroRoutedEvent* _event;
        private InputArguments? _arguments;
        private bool _isKnown;
        private uint _heardInNet;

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

        /// <summary>Whether raising the event reaches anybody, on either side.</summary>
        internal bool ReachesAnybody => Event != null ? (*_event->Listeners | _event->Heard) != 0 : _heardInNet != 0;

        /// <summary>Has FerroUI tell .NET the event: at every element of .NET (2), at the end of its route (4), or before it, for key bindings (16).</summary>
        internal RoutedEvent Listen(uint how)
        {
            if (Event == null) _heardInNet |= how;
            else if ((_event->Heard & how) == 0) FerroImports.Listen(_event->Number, how);
            return this;
        }

        /// <summary>An element has handlers of the event, or has no more.</summary>
        internal void HearOn(Interactive element, bool on)
        {
            if (Event == null) _heardInNet |= 1;
            else FerroNative.Check(FerroImports.Hears(element.FerroHandle, _event->Number, on));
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

        /// <summary>Calls the handlers of the element for one part of the route. Who takes one away leaves this list as it is.</summary>
        internal void InvokeHandlers(RoutedEventArgs e)
        {
            if (_eventHandlers?.GetValueOrDefault(e.RoutedEvent!) is not { } handlers) return;
            for (int i = 0, count = handlers.Count; i < count; i++)
            {
                var one = handlers[i];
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
        internal IInputElement? PointerOverElement { get => FerroElementBridge.PointerOver(FocusRoot.FerroHandle) as IInputElement; set { } }
    }

    public partial class InputElement
    {
        public List<KeyBinding> KeyBindings
        {
            get
            {
                KeyDownEvent.Listen(16);
                return Extra.KeyBindings ??= new List<KeyBinding>();
            }
        }

        /// <summary>The key bindings around the element that has the focus, the nearest first, until one takes the key.</summary>
        private static void RunKeyBindings(KeyEventArgs e)
        {
            for (var element = e.Source as Visual; element != null; element = element.VisualParent)
                foreach (var binding in (element as InputElement)?._extra?.KeyBindings?.ToArray() ?? [])
                    if (e.Handled) return; else binding.TryHandle(e);
        }

        // ---- the route ----

        /// <summary>The events under way, the innermost last: the arguments are the same on all of a route.</summary>
        private static readonly List<RoutedEventArgs> s_routed = new(4);

        /// <summary>An event FerroUI routes is at <paramref name="target"/>: at its handlers, at the member its class overrides, or at an end of the route; or FerroUI asks
        /// what a class that overrides a member does by it with the element <paramref name="of"/>.</summary>
        internal static bool Route(AvaloniaObject target, ref FerroInputEvent input, FerroByEvent what = default, Visual? of = null)
        {
            var routedEvent = RoutedEvent.OfNumber(input.Kind);
            if (input.Place == 0)
            {
                var source = ElementOf(input.Source);
                var made = routedEvent.Arguments.Make(routedEvent, source, in input);
                (made.RoutedEvent, made.Source) = (routedEvent, source);
                s_routed.Add(made);
                input.Place = s_routed.Count;
            }
            var e = s_routed[input.Place - 1];
            (e.Route, e.Handled, e.Sequence) = ((RoutingStrategies)input.Route, (input.Handled & 1) != 0, input.Sequence);
            routedEvent.Arguments.Take?.Invoke(e, in input);
            bool isEnd = input.Phase is 2 or 3;
            if (isEnd) s_routed.RemoveRange(input.Place - 1, s_routed.Count - input.Place + 1);
            bool answer = of != null && ((InputElement)target).ByEvent(what, of, e);
            if (of == null) switch (input.Phase)
            {
                case 0:
                    routedEvent.InvokeRaised(target, e);
                    (target as Interactive)?.InvokeHandlers(e);
                    break;
                case 2: if (input.Threw == 0) routedEvent.InvokeRouteFinished(e); break;
                case 4: RunKeyBindings((KeyEventArgs)e); break;
                default: target.CallInputMember((FerroInput)input.Kind, e); break;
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
            var input = new FerroInputEvent { Kind = number, Handled = e.Handled ? 1 : 0, Place = s_routed.Count + 1 };
            Visual? root = null;
            if (!routedEvent.Arguments.Read(e, ref input, ref root)) return false;
            routedEvent.Arguments.Give?.Invoke(e, ref input);
            var (count, before) = (s_routed.Count, e.Sequence);
            s_routed.Add(e);
            try
            {
                if (!FerroElementBridge.RaiseInput(handle, ref input, root?.FerroHandle ?? 0)) return false;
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
            if (e.Sequence == 0 && !routedEvent.Arguments.Read(e, ref input, ref root)) return false;
            bool answer = FerroCalls.ByEvent(control?.FerroHandle ?? 0, of.FerroHandle, &input, root?.FerroHandle ?? 0, (int)what);
            e.Handled = (input.Handled & 1) != 0;
            return answer;
        }

        /// <summary><c>base.On…(e)</c> of an override: the member of the FerroUI class.</summary>
        private protected void CallElementMember(FerroInput kind, RoutedEventArgs e)
        {
            if (e.Sequence != 0) e.Handled = FerroElementBridge.CallInputMember(FerroHandle, (int)kind, e.Sequence, e.Handled);
        }

        /// <summary>Has a device of FerroUI process a raw event, or only find the pointer it has for one.</summary>
        internal static unsafe Pointer? Process(IFerroOwned device, Raw.RawInputEventArgs e, bool asks = false)
        {
            var input = new FerroInputEvent();
            if (!Interactivity.InputArguments.Raw(e, ref input)) return null;
            FerroElementBridge.Enter();
            int status = FerroImports.DeviceProcess(device.FerroHandle, &input, (ulong)HandleOf(e.Root.RootElement), (ulong)HandleOf(e.Root.FocusRoot), asks);
            FerroElementBridge.Leave();
            GC.KeepAlive(device);
            FerroNative.Check(status);
            e.Handled = input.Handled != 0;
            return asks && input.Pointer >= 0 ? Pointer.Of(in input) : null;
        }

        // ---- what the arguments are made of (`InputArguments.g.cs`) ----

        /// <summary>The memory of the texts of an event .NET raises, by their places: FerroUI copies them when it makes its arguments.</summary>
        private static readonly (nint At, int Length)[] s_texts = new (nint, int)[4];

        internal static unsafe nint Put(int place, string? text, out long length)
        {
            length = 0;
            if (text is null) return 0;
            ref var room = ref s_texts[place];
            int most = Encoding.UTF8.GetMaxByteCount(text.Length);
            if (room.Length < most) room = ((nint)NativeMemory.Realloc((void*)room.At, (nuint)most), most);
            length = Encoding.UTF8.GetBytes(text, new Span<byte>((void*)room.At, most));
            return room.At;
        }

        internal static Visual? ElementOf(nint data) => FerroElementBridge.ElementOfData(data) as Visual;
        internal static nint HandleOf(object? element) => (nint)((element as Visual)?.FerroHandle ?? 0);
        internal static unsafe string? TextOf(nint at, long length) => at == 0 ? null : Encoding.UTF8.GetString((byte*)at, (int)length);
    }

    /// <summary>The pointers are those of FerroUI: an object of this class has one.</summary>
    public partial class Pointer
    {
        /// <summary>The objects of the last pointers, by their numbers, and those that stand for the pointers of a class of the application.</summary>
        private static readonly Dictionary<int, Pointer> s_known = new();
        private static readonly ConditionalWeakTable<IPointer, Pointer> s_beside = new();

        internal static Pointer Of(in FerroInputEvent input) => s_known.TryGetValue(input.Pointer, out var known) ? known : Know(input.Pointer, new Pointer(FerroImports.PointerOf(input.Pointer)));

        /// <summary>The object of FerroUI's pointer for one of any class.</summary>
        internal static Pointer Own(IPointer pointer) => pointer as Pointer ?? s_beside.GetValue(pointer, static other => new Pointer(other.Id, other.Type, other.IsPrimary));

        /// <summary>The number of the pointer of an event .NET raises.</summary>
        internal static int Given(IPointer pointer)
        {
            int number = pointer.Id;
            Know(number, Own(pointer));
            return number;
        }

        private static Pointer Know(int number, Pointer pointer)
        {
            // A touch has a number of its own: what is here is of touches that ended.
            if (s_known.Count > 16) s_known.Clear();
            return s_known[number] = pointer;
        }

        public void Capture(IInputElement? control)
        {
            if (FerroElementBridge.CapturePointer(FerroHandle, (ulong)InputElement.HandleOf(control))) PlatformCapture(control);
        }
    }
}

namespace Avalonia
{
    public abstract partial class AvaloniaProperty
    {
        /// <summary>The classes whose objects get the value from FerroUI too: a write to it does not wait in a batch.</summary>
        private HashSet<Type>? _reportedBy;

        internal bool IsReportedBy(AvaloniaObject target) => _reportedBy != null && _reportedBy.Contains(target.GetType());

        /// <summary>Has FerroUI tell the changes of the property it has beside this one: of the objects of the class of <paramref name="element"/>, or of
        /// this object alone. Those of one that has its values there it tells in any case.</summary>
        internal void Report(AvaloniaObject element, bool isClass = false)
        {
            if (IsDirect || !IsInStore) return;
            if (isClass) (_reportedBy ??= []).Add(element.GetType());
            FerroElementBridge.Report(element.FerroHandle, FerroPropertyId, Id, isClass);
        }

        /// <summary>Asks FerroUI for the value it has: after a write, where it keeps the one it had and tells no change, or where it set one itself.</summary>
        internal void ReadBack(AvaloniaObject target)
        {
            if (IsInStore) Adopt(target, NativeResources.Own(target, FerroPropertyId));
        }

        /// <summary>Gives an object the value FerroUI gave its element.</summary>
        internal virtual void Adopt(AvaloniaObject target, object? given) { }
    }

    public partial class StyledProperty<TValue>
    {
        /// <summary>The value of an element FerroUI made: what FerroUI gave it, where .NET gave it none.</summary>
        internal TValue OfFerro(AvaloniaObject target)
            => FerroPropertyId > 0 && TypeUtilities.TryConvert(typeof(TValue), NativeResources.Own(target, FerroPropertyId), CultureInfo.InvariantCulture, out var value)
                && value is TValue own ? own : GetDefaultValue(target);

        internal override void Adopt(AvaloniaObject target, object? given)
        {
            if (TypeUtilities.TryConvert(typeof(TValue), given, CultureInfo.InvariantCulture, out var value) && !EqualityComparer<TValue>.Default.Equals(target.GetValue(this), (TValue)value!))
                target.Adopt(this, (TValue)value!);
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
