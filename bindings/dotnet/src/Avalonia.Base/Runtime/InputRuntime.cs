#nullable enable

namespace Avalonia.Interactivity
{
    public unsafe partial class RoutedEvent
    {
        /// <summary>The events that were registered, by their places there (`managed_routed.rs`).</summary>
        private static readonly List<RoutedEvent> s_registered = new();
        private int _place;
        private FerroRoutedEvent* _event;
        private InputArguments? _arguments;

        internal int Place { get { lock (s_registered) { if (_place == 0) { s_registered.Add(this); _place = s_registered.Count; } return _place; } } }
        internal static RoutedEvent OfNumber(int place) { lock (s_registered) return s_registered[place - 1]; }

        /// <summary>The event in FerroUI, which routes every one: its own, or one made for that of an application. Null without FerroUI.</summary>
        private FerroRoutedEvent* Event => _event != null || !FerroNative.IsAvailable ? _event : Find();

        private FerroRoutedEvent* Find()
        {
            _arguments = OwnAssemblies.Contains(OwnerType) ? InputArguments.Of(EventArgsType, Name) : null;
            FerroNative.EnsureUiInitialized();
            _event = FerroImports.EventOf(Encoding.UTF8.GetBytes(_arguments != null ? OwnerType.Name : ""), Encoding.UTF8.GetBytes(Name), (int)RoutingStrategies);
            _event->Object = (void*)GCHandle.ToIntPtr(GCHandle.Alloc(this));
            return _event;
        }

        /// <summary>The number of the event in FerroUI, which knows its arguments where the event is one of FerroUI's.</summary>
        internal int Number => Event != null ? _event->Number : -1;
        internal bool IsFerro => Event != null && _arguments != null;

        /// <summary>How the arguments of the event go to FerroUI and come from it.</summary>
        internal InputArguments Arguments => _arguments ?? InputArguments.Plain;

        /// <summary>The event FerroUI routes. It calls an override of one nobody asked for yet, too.</summary>
        internal static RoutedEvent Of(in FerroInputEvent input)
        {
            // The number of one may be the first anybody asks for, which registers more: the list is an array of its own.
            int number = input.Kind;
            return input.RoutedEvent != 0 ? (RoutedEvent)GCHandle.FromIntPtr(input.RoutedEvent).Target! : RoutedEventRegistry.Instance.GetAllRegistered().First(known => known.Number == number);
        }

        /// <summary>Whether raising the event reaches anybody, on either side.</summary>
        internal bool ReachesAnybody => Event != null && (*_event->Listeners | _event->Heard) != 0;

        /// <summary>Has FerroUI tell .NET the event: at every element of .NET (2), at the end of its route (4), or before it, for key bindings (16).</summary>
        internal RoutedEvent Listen(uint how)
        {
            if (Event != null && (_event->Heard & how) == 0) FerroImports.Listen(_event->Number, how);
            return this;
        }

        /// <summary>An element has handlers of the event, or has no more.</summary>
        internal void HearOn(Interactive element, bool on) => FerroNative.Check(FerroImports.Hears(element.FerroHandle, Number, on));
    }

    public partial class RoutedEventArgs
    {
        /// <summary>The number of the event while FerroUI routes it, negative for one .NET raised; 0 for an event that is not routed.</summary>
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
                if (handlers[i] is var one && (one.Routes & e.Route) != 0 && (!e.Handled || one.HandledEventsToo)) Invoke(one.Handler, one.InvokeAdapter, this, e);
        }

        internal static void Invoke(Delegate handler, Action<Delegate, object, RoutedEventArgs>? adapter, object sender, RoutedEventArgs e)
        {
            if (adapter != null) adapter(handler, sender, e);
            else if (handler is EventHandler<RoutedEventArgs> plain) plain(sender, e);
            else handler.DynamicInvoke(sender, e);
        }
    }
}

namespace Avalonia.Input
{
    public unsafe partial class InputElement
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
            var routedEvent = RoutedEvent.Of(in input);
            if (input.Place <= 0)
            {
                // What is above the last event that is still routed ended without saying so.
                Leave(-input.Place);
                var source = ElementOf(input.Source);
                var made = routedEvent.Arguments.Make(routedEvent, source, in input);
                (made.RoutedEvent, made.Source) = (routedEvent, source);
                s_routed.Add(made);
                input.Place = s_routed.Count;
            }
            var (place, isEnd, e) = (input.Place, input.Phase is 2 or 3, s_routed[input.Place - 1]);
            try
            {
                (e.Route, e.Handled, e.Sequence) = ((RoutingStrategies)input.Route, (input.Handled & 1) != 0, input.Sequence);
                routedEvent.Arguments.Take?.Invoke(e, in input);
                bool answer = of != null && ((InputElement)target).ByEvent(what, of, e);
                if (of == null) switch (input.Phase)
                {
                    case 0:
                        routedEvent.InvokeRaised(target, e);
                        (target as Interactive)?.InvokeHandlers(e);
                        break;
                    case 2 or 5: if (input.Threw == 0) routedEvent.InvokeRouteFinished(e); break;
                    case 4: RunKeyBindings((KeyEventArgs)e); break;
                    case 6: Interactive.Invoke(FerroKnown.Kept<Delegate>((void*)input.Handler)!, FerroKnown.Kept<Action<Delegate, object, RoutedEventArgs>>((void*)input.Adapter), target, e); break;
                    default: target.CallInputMember((FerroInput)input.Kind, e); break;
                }
                input.Handled = e.Handled ? 1 : 0;
                routedEvent.Arguments.Give?.Invoke(e, ref input);
                return answer;
            }
            finally
            {
                // It is there until the last handler is done, which may have FerroUI go on with it. One .NET raised leaves with its call (`Raise`).
                if (isEnd) Leave(input.Sequence < 0 ? place : place - 1);
                if (isEnd && e.Sequence > 0) e.Sequence = 0;
            }
        }

        private static void Leave(int count) { if (s_routed.Count > count) s_routed.RemoveRange(count, s_routed.Count - count); }

        /// <summary>Has FerroUI route an event from an element or on a route an application built, or give it to a recognizer of gestures.</summary>
        internal static void Raise(ulong handle, RoutedEventArgs e)
        {
            var routedEvent = e.RoutedEvent!;
            var input = new FerroInputEvent { Kind = routedEvent.Number, Handled = e.Handled ? 1 : 0, Source = HandleOf(e.Source), Place = s_routed.Count + 1 };
            Visual? root = null;
            // Arguments of another class than those of the event go to the handlers of .NET as they are.
            if (!routedEvent.Arguments.Read(e, ref input, ref root)) input.Phase = -1;
            routedEvent.Arguments.Give?.Invoke(e, ref input);
            var (count, before) = (s_routed.Count, e.Sequence);
            s_routed.Add(e);
            try
            {
                FerroElementBridge.RaiseInput(handle, ref input, root?.FerroHandle ?? 0);
                e.Handled = (input.Handled & 1) != 0;
                routedEvent.Arguments.Take?.Invoke(e, in input);
            }
            finally
            {
                Leave(count);
                e.Sequence = before;
            }
        }

        /// <summary>What a class of an application does by an event.</summary>
        internal virtual bool ByEvent(FerroByEvent what, Visual of, RoutedEventArgs e) => false;

        /// <summary>What FerroUI does by an event, of a route or made by an application, with an element: as the class of <paramref name="control"/>, a control or a handler.</summary>
        internal static bool ByEvent(ulong control, Visual? of, RoutedEventArgs e, FerroByEvent what, RoutedEvent? plain = null)
        {
            var routedEvent = e.RoutedEvent is { IsFerro: true } known ? known : plain ?? (e is KeyEventArgs ? KeyDownEvent : e is PointerEventArgs ? PointerPressedEvent : GotFocusEvent);
            var input = new FerroInputEvent { Kind = routedEvent.Number, Sequence = e.Sequence, Handled = e.Handled ? 1 : 0, Source = HandleOf(e.Source) };
            Visual? root = null;
            if (e.Sequence == 0 && !routedEvent.Arguments.Read(e, ref input, ref root)) return false;
            routedEvent.Arguments.Give?.Invoke(e, ref input);
            bool answer = FerroCalls.ByEvent(control, of?.FerroHandle ?? 0, &input, root?.FerroHandle ?? 0, (int)what);
            e.Handled = (input.Handled & 1) != 0;
            routedEvent.Arguments.Take?.Invoke(e, in input);
            return answer;
        }

        /// <summary><c>base.On…(e)</c> of an override: the member of the FerroUI class, for an event of a route or one an application made.</summary>
        private protected void CallElementMember(FerroInput kind, RoutedEventArgs e)
        {
            if (e.Sequence != 0) e.Handled = FerroElementBridge.CallInputMember(FerroHandle, (int)kind, e.Sequence, e.Handled);
            else ByEvent(FerroHandle, this, e, FerroByEvent.Input + (int)kind, RoutedEvent.Of(new FerroInputEvent { Kind = (int)kind }));
        }

        /// <summary>Has a device of FerroUI process a raw event, of the platform of a window by its way, or only find the pointer it has for one. A device of the application does it itself.</summary>
        internal static Pointer? Process(IInputDevice given, Raw.RawInputEventArgs e, bool asks = false, Visual? window = null)
        {
            var input = new FerroInputEvent();
            if (given is not IFerroOwned device) { given.ProcessRawEvent(e); return null; }
            if (!Interactivity.InputArguments.Raw(e, ref input)) return null;
            FerroElementBridge.Enter();
            int status = FerroImports.DeviceProcess(device.FerroHandle, &input, (ulong)HandleOf(e.Root.RootElement), (ulong)HandleOf(e.Root.FocusRoot), (ulong)HandleOf(window), asks);
            FerroElementBridge.Leave();
            GC.KeepAlive(device);
            FerroNative.Check(status);
            Interactivity.InputArguments.Changed(e, in input);
            return asks && input.Pointer >= 0 ? Pointer.Of(in input) : null;
        }

        // ---- what the arguments are made of (`InputArguments.g.cs`) ----

        internal static Visual? ElementOf(nint place) => At(place) as Visual;
        internal static nint HandleOf(object? element) => (nint)((element as Visual)?.FerroHandle ?? 0);
        internal static string? TextOf(nint at, long length) => at == 0 ? null : Encoding.UTF8.GetString((byte*)at, (int)length);
    }

    /// <summary>The pointers are those of FerroUI: an object of this class has one.</summary>
    public partial class Pointer
    {
        /// <summary>Those that stand for the pointers of a class of the application.</summary>
        private static readonly ConditionalWeakTable<IPointer, Pointer> s_beside = new();

        /// <summary>The object of the pointer of an event, which FerroUI knows weakly, or a new one.</summary>
        internal static Pointer Of(in FerroInputEvent input)
        {
            var weak = input.PointerObject != 0 ? GCHandle.FromIntPtr(input.PointerObject) : FerroWeak.For(null);
            if (weak.Target is not Pointer pointer) weak.Target = pointer = new(FerroImports.PointerOf(input.Pointer, GCHandle.ToIntPtr(weak)));
            return pointer;
        }

        /// <summary>The object of FerroUI's pointer for one of any class.</summary>
        internal static Pointer Own(IPointer pointer) => pointer as Pointer ?? s_beside.GetValue(pointer, static other => new Pointer(other.Id, other.Type, other.IsPrimary));
    }
}

namespace Avalonia.Input.TextInput
{
    /// <summary>The clients of the text controls, which the input method asks (`managed_text_input.rs`).</summary>
    internal static unsafe partial class NativeTextInput
    {
        /// <summary>The client an event has: the one that is there, or another that came.</summary>
        internal static TextInputMethodClient? Of(in FerroObjectForm form, TextInputMethodClient? there)
            => Is(there, form) ? there : form.Serial != 0 ? default(FerroHeld).Read(in form, 0) as TextInputMethodClient : form.Number != 0 ? new FerroTextClient(form.Number) : null;

        internal static void Give(TextInputMethodClient? client, ref FerroObjectForm form)
        {
            if (!Is(client, form)) form = client is null ? default : client is FerroTextClient known ? new(known.FerroHandle, 0) : KeptValues.Keep(client);
        }

        private static bool Is(TextInputMethodClient? client, in FerroObjectForm form)
            => form.Serial != 0 ? client != null && client == default(FerroHeld).Read(in form, 0) : client is FerroTextClient known ? known.FerroHandle == form.Number : client is null && form.Number == 0;
    }
}

namespace Avalonia
{
    public partial class StyledProperty<TValue>
    {
        /// <summary>The value of an element FerroUI made: what FerroUI gave it, where .NET gave it none.</summary>
        internal TValue OfFerro(AvaloniaObject target) => FerroPropertyId > 0 ? Taken(target, NativeResources.Own(target, FerroPropertyId)) : GetDefaultValue(target);

        /// <summary>A value of the property of FerroUI beside this one, or the default for what .NET has nothing for.</summary>
        internal TValue Taken(AvaloniaObject target, object? value) => NativeResources.TryTake(typeof(TValue), value, out var made) && made is TValue own ? own : GetDefaultValue(target);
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
        /// <summary>Calls the member an event of FerroUI is for, which the class overrides.</summary>
        internal virtual void CallInputMember(FerroInput kind, RoutedEventArgs e) { }
    }
}
