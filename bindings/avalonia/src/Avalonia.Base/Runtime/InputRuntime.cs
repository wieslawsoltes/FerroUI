#nullable enable
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Runtime.CompilerServices;
using System.Text;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Media;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Interactivity
{
    public partial class RoutedEvent
    {
        private const int NotRouted = -2;
        internal const int PlainEvents = 64;
        private static readonly List<RoutedEvent> s_plain = new();
        private int _inputKind = -1;
        private bool _listensInClass;

        /// <summary>The number of an event FerroUI routes (<see cref="FerroInput"/>, or from <see cref="PlainEvents"/> on);
        /// negative for one .NET routes.</summary>
        internal int InputKind
        {
            get => _inputKind;
            set
            {
                _inputKind = value;
                if (Array.Exists(_classHandlers, static handler => !handler.IsOwn) || HasRaisedSubscriptions) InputElement.AddClassInterest(value);
            }
        }

        internal static RoutedEvent Plain(int kind) => s_plain[kind - PlainEvents];

        /// <summary>The arguments of an event that says nothing but that it happens, by their class: what makes them of the event and its source.</summary>
        private static readonly Dictionary<Type, PlainArgs> s_plainArgs = new()
        {
            [typeof(RoutedEventArgs)] = static (routedEvent, source, in _) => new RoutedEventArgs(routedEvent, source),
            [typeof(CancelRoutedEventArgs)] = static (routedEvent, source, in _) => new CancelRoutedEventArgs(routedEvent, source),
            [typeof(SwipeGestureEventArgs)] = static (_, source, in input) => new SwipeGestureEventArgs(input.Count, new Vector(input.DeltaX, input.DeltaY), new Vector(input.X, input.Y)) { Source = source },
            [typeof(PinchEventArgs)] = static (_, source, in input) => new PinchEventArgs(input.Contact.X, new Point(input.X, input.Y), input.Contact.Y, input.Contact.Width) { Source = source },
            [typeof(PinchEndedEventArgs)] = static (routedEvent, source, in _) => new PinchEndedEventArgs { RoutedEvent = routedEvent, Source = source },
            [typeof(PullGestureEventArgs)] = static (_, source, in input) => new PullGestureEventArgs(input.Count, new Vector(input.DeltaX, input.DeltaY), (PullDirection)input.Button) { Source = source },
            [typeof(PullGestureEndedEventArgs)] = static (_, source, in input) => new PullGestureEndedEventArgs(input.Count, (PullDirection)input.Button) { Source = source },
            [typeof(ScrollGestureEventArgs)] = static (_, source, in input) => new ScrollGestureEventArgs(input.Count, new Vector(input.DeltaX, input.DeltaY)) { Source = source },
            [typeof(ScrollGestureEndedEventArgs)] = static (_, source, in input) => new ScrollGestureEndedEventArgs(input.Count) { Source = source },
            [typeof(ScrollGestureInertiaStartingEventArgs)] = static (_, source, in input) => new ScrollGestureInertiaStartingEventArgs(input.Count, new Vector(input.DeltaX, input.DeltaY)) { Source = source },
            [typeof(SwipeGestureEndedEventArgs)] = static (_, source, in input) => new SwipeGestureEndedEventArgs(input.Count, new Vector(input.X, input.Y)) { Source = source },
        };

        internal delegate RoutedEventArgs PlainArgs(RoutedEvent routedEvent, object? source, in FerroInputEvent input);

        internal static void AddPlainArgs<T>(Func<RoutedEvent, object?, T> make) where T : RoutedEventArgs => s_plainArgs[typeof(T)] = (routedEvent, source, in _) => make(routedEvent, source);
        internal static void AddArgs<T>(PlainArgs make) where T : RoutedEventArgs => s_plainArgs[typeof(T)] = make;
        internal RoutedEventArgs MakePlainArgs(object? source, in FerroInputEvent input) => s_plainArgs[_eventArgsType](this, source, in input);

        /// <summary>Where FerroUI has the number of its own handlers of the event; null where it has no such event.</summary>
        private unsafe uint* _listeners;
        private bool _isKnown;

        /// <summary>Whether FerroUI itself listens to the event: one .NET raises has to reach it, and nobody is called where nobody does.</summary>
        internal unsafe bool IsHeardInFerro
        {
            get
            {
                if (!_isKnown && FerroNative.IsAvailable)
                {
                    _isKnown = true;
                    if (FerroEventId > 0 && OwnAssemblies.Contains(_ownerType))
                        fixed (byte* owner = FerroBound.Utf8(_ownerType.Name, stackalloc byte[128], out long ownerLength), name = FerroBound.Utf8(_name, stackalloc byte[128], out long length))
                            _listeners = FerroImports.EventListeners(owner, ownerLength, name, length);
                }
                return _listeners != null && *_listeners != 0;
            }
        }

        /// <summary>The event comes from a change .NET sees itself.</summary>
        internal void KeepManaged() => _inputKind = NotRouted;

        /// <summary>Somebody handles the event, with <paramref name="inClass"/> on every object of a class.</summary>
        internal void Listen(bool inClass)
        {
            if (_inputKind == NotRouted || _inputKind >= PlainEvents && (!inClass || _listensInClass)) return;
            if (_inputKind >= 0 && _inputKind < PlainEvents)
            {
                if (inClass) InputElement.AddClassInterest(_inputKind);
                return;
            }
            if (_inputKind < 0 && (FerroEventId <= 0 || !s_plainArgs.ContainsKey(_eventArgsType) || _name is "Loaded" or "Unloaded" || !OwnAssemblies.Contains(_ownerType)))
            {
                _inputKind = NotRouted;
                return;
            }
            if (!FerroNative.IsAvailable) return;
            int number = _inputKind < 0 ? s_plain.Count : _inputKind - PlainEvents;
            if (!FerroElementBridge.Listen(_ownerType.Name, _name, number, inClass)) { _inputKind = NotRouted; return; }
            if (_inputKind < 0) { s_plain.Add(this); _inputKind = PlainEvents + number; }
            _listensInClass |= inClass;
        }

        /// <summary>The member of a class of this package an event calls where .NET routes it; FerroUI calls the member itself.</summary>
        internal virtual void InvokeHandler(Delegate handler, object sender, RoutedEventArgs e)
        {
            if (handler is EventHandler<RoutedEventArgs> plain) plain(sender, e);
            else InvokeUntyped(handler, sender, e);
        }

        private protected static void InvokeUntyped(Delegate handler, object sender, RoutedEventArgs e)
        {
            try
            {
                handler.DynamicInvoke(sender, e);
            }
            catch (System.Reflection.TargetInvocationException tie) when (tie.InnerException != null)
            {
                System.Runtime.ExceptionServices.ExceptionDispatchInfo.Capture(tie.InnerException).Throw();
            }
        }

        /// <summary>Calls the handlers of one element for one part of the route.</summary>
        internal void InvokeOn(Interactive target, RoutedEventArgs e, RoutingStrategies phase, bool withOwn)
        {
            InvokeClassHandlers(target, e, phase, withOwn);
            if (target.HandlersOf(this) is not { } handlers) return;
            foreach (var (handler, routes, handledToo) in handlers)
            {
                if ((routes & phase) == 0 || e.Handled && !handledToo) continue;
                InvokeHandler(handler, target, e);
            }
        }
    }

    public partial class RoutedEvent<TEventArgs>
    {
        internal override void InvokeHandler(Delegate handler, object sender, RoutedEventArgs e)
        {
            if (handler is EventHandler<TEventArgs> typed && e is TEventArgs args) typed(sender, args);
            else base.InvokeHandler(handler, sender, e);
        }

        internal void AddOwnClassHandler<TTarget>(Action<TTarget, TEventArgs> handler) where TTarget : Interactive
            => AddClassHandlerInternal(new ClassHandlerEntry(typeof(TTarget), handler, RoutingStrategies.Direct | RoutingStrategies.Bubble, false,
                static (del, sender, args) =>
                {
                    if (sender is TTarget t && args is TEventArgs typed) ((Action<TTarget, TEventArgs>)del)(t, typed);
                }, IsOwn: true));
    }

    public partial class CancelRoutedEventArgs
    {
        internal override bool IsCanceled => Cancel;
    }

    public partial class RoutedEventArgs
    {
        /// <summary>A handler stopped what the event announces.</summary>
        internal virtual bool IsCanceled => false;

        /// <summary>Reads what a handler may change, and writes it for FerroUI.</summary>
        internal virtual void Take(in FerroInputEvent input) { }
        internal virtual void Give(ref FerroInputEvent input) { }
        /// <summary>The element an event is about that is not its source.</summary>
        internal virtual Visual? Subject => null;

        /// <summary>The number FerroUI knows the event by while it routes it, 0 for an event .NET routes.</summary>
        internal long Sequence;
    }

    public partial class Interactive
    {
        internal (Delegate Handler, RoutingStrategies Routes, bool HandledToo)[]? HandlersOf(RoutedEvent routedEvent)
            => _handlers != null && _handlers.TryGetValue(routedEvent, out var list) && list.Count > 0 ? list.ToArray() : null;

        /// <summary>Tells FerroUI which events of the input the element has handlers for.</summary>
        private void UpdateInputInterest()
        {
            var handle = FerroHandle;
            if (handle == 0 || !FerroNative.IsAvailable) return;
            uint interest = 0;
            foreach (var (routedEvent, handlers) in _handlers!)
                if (routedEvent.InputKind >= 0 && handlers.Count > 0) interest |= 1u << Math.Min(routedEvent.InputKind, 31);
            FerroElementBridge.SetInputInterest(EnsureElement(handle), interest);
        }

        /// <summary>Has FerroUI route an event of the input. False: .NET routes it.</summary>
        private protected virtual bool RaiseInput(RoutedEventArgs e) => false;
    }
}

namespace Avalonia.Input
{
    public partial class InputElement
    {
        private static readonly RoutedEvent[] s_events = new RoutedEvent[Enum.GetValues<FerroInput>().Length];
        private static uint s_classInterest;
        private static uint s_finishInterest;
        private static List<RoutedEventArgs?>? s_raised;
        private static readonly List<RoutedEventArgs> s_active = new(4);
        private bool _isPointerOver;

        static InputElement()
        {
            var events = InputEvents();
            for (int i = 0; i < events.Length; i++) RouteInput((FerroInput)i, events[i]);
            AddOwnClassHandlers();
            FerroElementBridge.InputEnded = OnInputEnded;
        }

        /// <summary>FerroUI routes <paramref name="routedEvent"/>.</summary>
        internal static void RouteInput(FerroInput kind, RoutedEvent routedEvent)
        {
            s_events[(int)kind] = routedEvent;
            routedEvent.InputKind = (int)kind;
        }

        // FerroUI keeps these. An element it was not told of, as one outside a tree, gets no changes: its state is asked for.
        public bool IsEffectivelyEnabled => StateOf(IsEffectivelyEnabledProperty, _isEffectivelyEnabled);
        public bool IsFocused => StateOf(IsFocusedProperty, _isFocused);
        public bool IsKeyboardFocusWithin => StateOf(IsKeyboardFocusWithinProperty, _isKeyboardFocusWithin);
        public bool IsPointerOver => StateOf(IsPointerOverProperty, _isPointerOver);

        private bool StateOf(AvaloniaProperty property, bool told)
            => IsElementKnown || FerroHandle is not (not 0 and var handle) || !FerroNative.IsAvailable ? told : FerroElementBridge.GetBool(handle, property.FerroPropertyId, told);

        private protected override void OnElementKnown(ulong handle)
            => _isEffectivelyEnabled = FerroElementBridge.GetBool(handle, IsEffectivelyEnabledProperty.FerroPropertyId, true);

        public List<KeyBinding> KeyBindings
        {
            get
            {
                if (_keyBindings is null)
                {
                    _keyBindings = new List<KeyBinding>();
                    AddFinishInterest((int)FerroInput.KeyDown);
                }
                return _keyBindings;
            }
        }

        internal static void AddClassInterest(int kind)
        {
            if ((s_classInterest & 1u << kind) != 0) return;
            s_classInterest |= 1u << kind;
            SendClassInterest();
        }

        internal static void AddFinishInterest(int kind)
        {
            if ((s_finishInterest & 1u << kind) != 0) return;
            s_finishInterest |= 1u << kind;
            SendClassInterest();
        }

        private static void SendClassInterest()
        {
            if (!FerroNative.IsAvailable) return;
            FerroNative.EnsureUiInitialized();
            FerroElementBridge.SetClassInputInterest(s_classInterest, s_finishInterest);
        }

        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers() | (OverridesInput() ? FerroHooks.Input : 0);

        public bool Focus(NavigationMethod method = NavigationMethod.Unspecified, KeyModifiers keyModifiers = KeyModifiers.None)
            => FerroElementBridge.Focus(EnsureElement(), (int)method, (int)keyModifiers);

        private protected override void OnTaken()
        {
            base.OnTaken();
            int state = FerroImports.InputState(FerroHandle);
            (_isFocused, _isKeyboardFocusWithin, _isPointerOver, _isEffectivelyEnabled) = ((state & 1) != 0, (state & 2) != 0, (state & 4) != 0, (state & 8) == 0);
        }

        /// <summary>A state of the element FerroUI keeps.</summary>
        private protected override bool AdoptState(AvaloniaProperty property, bool value)
        {
            if (property == IsPointerOverProperty) SetState(IsPointerOverProperty, ref _isPointerOver, value);
            else if (property == IsKeyboardFocusWithinProperty) SetState(IsKeyboardFocusWithinProperty, ref _isKeyboardFocusWithin, value);
            else if (property == IsEffectivelyEnabledProperty) SetState(IsEffectivelyEnabledProperty, ref _isEffectivelyEnabled, value);
            else if (property == IsFocusedProperty) SetState(IsFocusedProperty, ref _isFocused, value);
            else return false;
            return true;
        }

        private void SetState(DirectProperty<InputElement, bool> property, ref bool field, bool value)
        {
            if (field == value) return;
            field = value;
            RaisePropertyChanged(property, !value, value);
        }

        // ---- events FerroUI routes ----

        private protected override void OnElementInput(ref FerroInputEvent input)
        {
            if (input.Phase == 1) HandleInput(ref input, this, static (element, e) => element.CallInputMember((FerroInput)e.RoutedEvent!.InputKind, e));
            else HandleInput(ref input, this, static (element, e) => e.RoutedEvent!.InvokeOn(element, e, e.Route, withOwn: false));
        }

        /// <summary>Has <paramref name="target"/> handle an event of FerroUI: with the arguments all of its route have, or where it has no route with its own.</summary>
        internal static void HandleInput<T>(ref FerroInputEvent input, T target, Action<T, RoutedEventArgs> handle)
        {
            var kind = (FerroInput)input.Kind;
            bool isAlone = input.Phase == 3;
            var e = !isAlone ? ArgsOf(in input, kind) : input.Sequence < 0 ? Raised(input.Sequence) : CreateArgs(in input, kind);
            e.Route = (RoutingStrategies)input.Route;
            e.Handled = (input.Handled & 1) != 0;
            e.Take(in input);
            handle(target, e);
            e.Give(ref input);
            input.Handled = (e.Handled ? 1 : 0) | (e.IsCanceled || e is ScrollGestureEventArgs { ShouldEndScrollGesture: true } ? 2 : 0);
            if (isAlone && e.Sequence > 0) e.Sequence = 0;
        }

        /// <summary><c>base.On…(e)</c> of an override: the member of the FerroUI class.</summary>
        private void CallElementMember(FerroInput kind, RoutedEventArgs e)
        {
            if (e.Sequence != 0) e.Handled = FerroElementBridge.CallInputMember(FerroHandle, (int)kind, e.Sequence, e.Handled);
        }

        private static void OnInputEnded(ref FerroInputEvent input)
        {
            RoutedEventArgs? e = null;
            for (int i = s_active.Count - 1; i >= 0; i--)
            {
                if (s_active[i].Sequence != input.Sequence) continue;
                e = s_active[i];
                s_active.RemoveRange(i, s_active.Count - i);
                break;
            }
            if (input.Kind < 32 && (s_finishInterest & 1u << input.Kind) != 0)
            {
                e ??= input.Sequence < 0 ? Raised(input.Sequence) : CreateArgs(in input, (FerroInput)input.Kind);
                e.Handled = (input.Handled & 1) != 0;
                if (e is KeyEventArgs { Handled: false } key && input.Kind == (int)FerroInput.KeyDown) RunKeyBindings(key);
                e.RoutedEvent!.InvokeRouteFinished(e);
                input.Handled = e.Handled ? 1 : 0;
            }
            if (e is { Sequence: > 0 }) e.Sequence = 0;
        }

        /// <summary>The key bindings around the element that has the focus, the nearest first, once nothing handled the key.</summary>
        private static void RunKeyBindings(KeyEventArgs e)
        {
            for (var element = e.Source as StyledElement; element != null; element = (element as Visual)?.VisualParent ?? element.Parent)
            {
                if (element is not InputElement { _keyBindings: { Count: > 0 } bindings }) continue;
                foreach (var binding in bindings.ToArray())
                {
                    binding.TryHandle(e);
                    if (e.Handled) return;
                }
            }
        }

        private static RoutedEventArgs ArgsOf(in FerroInputEvent input, FerroInput kind)
        {
            if (input.Sequence < 0) return Raised(input.Sequence);
            for (int i = s_active.Count - 1; i >= 0; i--)
                if (s_active[i].Sequence == input.Sequence) return s_active[i];
            var e = CreateArgs(in input, kind);
            s_active.Add(e);
            return e;
        }

        private static Visual? ElementOf(nint data) => FerroElementBridge.ElementOfData(data) as Visual;

        private static string? TextOf(in FerroInputEvent input)
        {
            unsafe { return input.Text == 0 ? null : Encoding.UTF8.GetString((byte*)input.Text, (int)input.TextLength); }
        }

        private static PointerPointProperties PropertiesOf(in FerroInputEvent input) => new(
            (RawInputModifiers)input.Buttons, (PointerUpdateKind)input.UpdateKind, (float)input.Twist, (float)input.Pressure,
            (float)input.TiltX, (float)input.TiltY, new Rect(input.Contact.X, input.Contact.Y, input.Contact.Width, input.Contact.Height));

        private static RoutedEventArgs CreateArgs(in FerroInputEvent input, FerroInput kind)
        {
            var source = ElementOf(input.Source);
            var modifiers = (KeyModifiers)input.Modifiers;
            var position = new Point(input.X, input.Y);
            RoutedEventArgs e;
            switch (kind)
            {
                case FerroInput.KeyDown or FerroInput.KeyUp:
                    e = new KeyEventArgs
                    {
                        Key = (Key)input.Key, PhysicalKey = (PhysicalKey)input.PhysicalKey, KeyModifiers = modifiers,
                        KeyDeviceType = (KeyDeviceType)input.Device, KeySymbol = TextOf(in input)!,
                    };
                    break;
                case FerroInput.TextInput:
                    e = new TextInputEventArgs { Text = TextOf(in input)! };
                    break;
                case FerroInput.GotFocus or FerroInput.LostFocus:
                    e = new FocusChangedEventArgs(kind == FerroInput.GotFocus ? GotFocusEvent : LostFocusEvent)
                    {
                        OldFocusedElement = (ElementOf(input.OldFocus) as IInputElement)!, NewFocusedElement = (ElementOf(input.NewFocus) as IInputElement)!,
                        NavigationMethod = (NavigationMethod)input.Count, KeyModifiers = modifiers,
                    };
                    break;
                case FerroInput.GettingFocus or FerroInput.LosingFocus:
                    e = new FocusChangingEventArgs(kind == FerroInput.GettingFocus ? GettingFocusEvent : LosingFocusEvent, ElementOf(input.NewFocus) as IInputElement)
                    {
                        OldFocusedElement = (ElementOf(input.OldFocus) as IInputElement)!, NavigationMethod = (NavigationMethod)input.Count, KeyModifiers = modifiers,
                    };
                    break;
                case FerroInput.ContextCanceled:
                    e = new RoutedEventArgs();
                    break;
                case FerroInput.DragStarted or FerroInput.DragDelta or FerroInput.DragCompleted:
                    e = new VectorEventArgs { Vector = new Vector(input.X, input.Y) };
                    break;
                case FerroInput.DragEnter or FerroInput.DragOver or FerroInput.DragLeave or FerroInput.Drop:
                    e = new DragEventArgs((RoutedEvent<DragEventArgs>)s_events[(int)kind], DragDrop.Dragged ?? global::Avalonia.Platform.FerroData.Of(input.Transfer), (Interactive)source!, position, modifiers);
                    break;
                case FerroInput.Spin:
                    e = SpinArgs!(input.Count, input.Button != 0);
                    break;
                case >= (FerroInput)RoutedEvent.PlainEvents:
                    e = RoutedEvent.Plain(input.Kind).MakePlainArgs(source, in input);
                    e.Sequence = input.Sequence;
                    return e;
                case FerroInput.ContextRequested when input.HasPosition == 0:
                    e = new ContextRequestedEventArgs();
                    break;
                case FerroInput.PointerCaptureLost:
                    e = new PointerCaptureLostEventArgs(source!, PointerOf(in input));
                    break;
                case FerroInput.PointerPressed:
                    e = new PointerPressedEventArgs(source, PointerOf(in input), ElementOf(input.Root), position, input.Timestamp, PropertiesOf(in input), modifiers, input.Count);
                    break;
                case FerroInput.PointerReleased:
                    e = new PointerReleasedEventArgs(source, PointerOf(in input), ElementOf(input.Root), position, input.Timestamp, PropertiesOf(in input), modifiers, (MouseButton)input.Button);
                    break;
                case FerroInput.PointerWheelChanged:
                    e = new PointerWheelEventArgs(source!, PointerOf(in input), ElementOf(input.Root)!, position, input.Timestamp, PropertiesOf(in input), modifiers, new Vector(input.DeltaX, input.DeltaY));
                    break;
                default:
                    var pointer = new PointerEventArgs(s_events[(int)kind], source, PointerOf(in input), ElementOf(input.Root), position, input.Timestamp, PropertiesOf(in input), modifiers) { IsFromElement = true };
                    e = kind switch
                    {
                        FerroInput.Tapped or FerroInput.DoubleTapped or FerroInput.RightTapped => new TappedEventArgs(s_events[(int)kind], pointer),
                        FerroInput.Holding => new HoldingRoutedEventArgs((HoldingState)input.Count, position, pointer.Pointer.Type),
                        FerroInput.ContextRequested => new ContextRequestedEventArgs(pointer),
                        _ => pointer,
                    };
                    break;
            }
            if (e is PointerEventArgs fromElement) fromElement.IsFromElement = true;
            e.RoutedEvent = s_events[(int)kind];
            e.Source = source;
            e.Sequence = input.Sequence;
            return e;
        }

        /// <summary>The arguments of a spin, a class of the controls.</summary>
        internal static Func<int, bool, RoutedEventArgs>? SpinArgs { get; set; }
        internal static Func<RoutedEventArgs, (int Direction, int Wheel)> SpinOf { get; set; } = static _ => default;

        internal static IPointer PointerOf(in FerroInputEvent input) => Pointer.Of(input.Pointer, (PointerType)input.PointerType, input.IsPrimary != 0);

        // ---- events .NET raises ----

        private static RoutedEventArgs Raised(long sequence) => s_raised![(int)(-sequence - 1)]!;

        private protected override bool RaiseInput(RoutedEventArgs e) => FerroHandle is not 0 and var handle && Raise(EnsureElement(handle), e);

        /// <summary>Has FerroUI route an event from an element, or give it to a recognizer of gestures.</summary>
        internal static bool Raise(ulong handle, RoutedEventArgs e)
        {
            if (handle == 0 || !FerroNative.IsAvailable) return false;
            var kind = (FerroInput)e.RoutedEvent!.InputKind;
            var input = new FerroInputEvent { Kind = (int)kind, Handled = e.Handled ? 1 : 0 };
            Visual? root = null;
            string? text = null;
            switch (e)
            {
                case KeyEventArgs key:
                    (input.Key, input.PhysicalKey, input.Modifiers, input.Device, text) = ((int)key.Key, (int)key.PhysicalKey, (int)key.KeyModifiers, (int)key.KeyDeviceType, key.KeySymbol);
                    break;
                case TextInputEventArgs typed:
                    text = typed.Text;
                    break;
                case PointerEventArgs pointer:
                    root = Fill(ref input, pointer);
                    if (pointer is PointerPressedEventArgs pressed) input.Count = pressed.ClickCount;
                    else if (pointer is PointerReleasedEventArgs released) input.Button = (int)released.InitialPressMouseButton;
                    else if (pointer is PointerWheelEventArgs wheel) (input.DeltaX, input.DeltaY) = (wheel.Delta.X, wheel.Delta.Y);
                    break;
                case TappedEventArgs { LastPointerEventArgs: { } last }:
                    root = Fill(ref input, last);
                    break;
                case ContextRequestedEventArgs { PointerEventArgs: { } last }:
                    root = Fill(ref input, last);
                    input.HasPosition = 1;
                    break;
                case PointerCaptureLostEventArgs lost:
                    if (lost.Pointer is null) return false;
                    Fill(ref input, lost.Pointer);
                    break;
                case ContextRequestedEventArgs:
                    break;
                case SwipeGestureEventArgs swipe:
                    (input.Count, input.DeltaX, input.DeltaY, input.X, input.Y) = (swipe.Id, swipe.Delta.X, swipe.Delta.Y, swipe.Velocity.X, swipe.Velocity.Y);
                    break;
                case SwipeGestureEndedEventArgs swipe:
                    (input.Count, input.X, input.Y) = (swipe.Id, swipe.Velocity.X, swipe.Velocity.Y);
                    break;
                case PinchEventArgs pinch:
                    (input.X, input.Y, input.Contact) = (pinch.ScaleOrigin.X, pinch.ScaleOrigin.Y, System.Runtime.CompilerServices.Unsafe.BitCast<Rect, FerroRect>(new Rect(pinch.Scale, pinch.Angle, pinch.AngleDelta, 0)));
                    break;
                case PullGestureEventArgs pull:
                    (input.Count, input.Button, input.DeltaX, input.DeltaY) = (pull.Id, (int)pull.PullDirection, pull.Delta.X, pull.Delta.Y);
                    break;
                case PullGestureEndedEventArgs pull:
                    (input.Count, input.Button) = (pull.Id, (int)pull.PullDirection);
                    break;
                case ScrollGestureEventArgs scroll:
                    (input.Count, input.DeltaX, input.DeltaY) = (scroll.Id, scroll.Delta.X, scroll.Delta.Y);
                    break;
                case ScrollGestureEndedEventArgs scroll:
                    input.Count = scroll.Id;
                    break;
                case ScrollGestureInertiaStartingEventArgs scroll:
                    (input.Count, input.DeltaX, input.DeltaY) = (scroll.Id, scroll.Inertia.X, scroll.Inertia.Y);
                    break;
                case VectorEventArgs vector when kind is FerroInput.DragStarted or FerroInput.DragDelta or FerroInput.DragCompleted:
                    (input.X, input.Y) = (vector.Vector.X, vector.Vector.Y);
                    break;
                case not null when kind == FerroInput.Spin:
                    (input.Count, input.Button) = SpinOf(e);
                    break;
                default:
                    if (kind != FerroInput.ContextCanceled && (int)kind < RoutedEvent.PlainEvents) return false;
                    break;
            }
            root = e.Subject ?? root;
            e.Give(ref input);
            var raised = s_raised ??= new List<RoutedEventArgs?>();
            raised.Add(e);
            var before = e.Sequence;
            e.Sequence = input.Sequence = -raised.Count;
            try
            {
                if (!FerroElementBridge.RaiseInput(handle, ref input, text, root?.FerroHandle ?? 0)) return false;
                e.Handled = (input.Handled & 1) != 0;
                e.Take(in input);
                if ((input.Handled & 2) != 0 && e is CancelRoutedEventArgs announced) announced.Cancel = true;
                else if ((input.Handled & 2) != 0 && e is ScrollGestureEventArgs scrolled) scrolled.ShouldEndScrollGesture = true;
            }
            finally
            {
                e.Sequence = before;
                raised.RemoveAt(raised.Count - 1);
            }
            return true;
        }

        private static void Fill(ref FerroInputEvent input, IPointer pointer)
            => (input.Pointer, input.PointerType, input.IsPrimary) = (pointer.Id, (int)pointer.Type, pointer.IsPrimary ? 1 : 0);

        private static Visual? Fill(ref FerroInputEvent input, PointerEventArgs e)
        {
            if (e.Pointer is { } pointer) Fill(ref input, pointer);
            var position = e.GetPosition(null);
            var properties = e.Properties;
            (input.X, input.Y, input.Timestamp, input.Modifiers) = (position.X, position.Y, e.Timestamp, (int)e.KeyModifiers);
            (input.UpdateKind, input.Pressure, input.Twist, input.TiltX, input.TiltY) = ((int)properties.PointerUpdateKind, properties.Pressure, properties.Twist, properties.XTilt, properties.YTilt);
            RawInputModifiers buttons = 0;
            if (properties.IsLeftButtonPressed) buttons |= RawInputModifiers.LeftMouseButton;
            if (properties.IsRightButtonPressed) buttons |= RawInputModifiers.RightMouseButton;
            if (properties.IsMiddleButtonPressed) buttons |= RawInputModifiers.MiddleMouseButton;
            if (properties.IsXButton1Pressed) buttons |= RawInputModifiers.XButton1MouseButton;
            if (properties.IsXButton2Pressed) buttons |= RawInputModifiers.XButton2MouseButton;
            if (properties.IsInverted) buttons |= RawInputModifiers.PenInverted;
            if (properties.IsEraser) buttons |= RawInputModifiers.PenEraser;
            if (properties.IsBarrelButtonPressed) buttons |= RawInputModifiers.PenBarrelButton;
            input.Buttons = (int)buttons;
            return e.RootVisual;
        }
    }

    public partial class PointerEventArgs
    {
        /// <summary>The position is one in the root of the tree: FerroUI made the event.</summary>
        internal bool IsFromElement { get; set; }
        internal Visual? RootVisual => _rootVisual;

        public Point GetPosition(Visual? relativeTo)
        {
            if (relativeTo is null || ReferenceEquals(relativeTo, _rootVisual)) return _rootVisualPosition;
            if (IsFromElement)
            {
                var (x, y) = FerroElementBridge.PointFromRoot(relativeTo.FerroHandle, _rootVisualPosition.X, _rootVisualPosition.Y);
                return new Point(x, y);
            }
            return _rootVisual?.TranslatePoint(_rootVisualPosition, relativeTo) ?? _rootVisualPosition;
        }

        public void PreventGestureRecognition()
        {
            if (Pointer is Pointer p) p.IsGestureRecognitionSkipped = true;
            if (Sequence != 0) FerroElementBridge.SkipGestures(Sequence);
        }
    }

    public partial class DragEventArgs
    {
        internal override void Take(in FerroInputEvent input) => DragEffects = (DragDropEffects)input.Count;
        internal override void Give(ref FerroInputEvent input) => input.Count = (int)DragEffects;
    }

    public partial class TappedEventArgs
    {
        internal PointerEventArgs? LastPointerEventArgs { get; }

        public TappedEventArgs(RoutedEvent routedEvent, PointerEventArgs lastPointerEventArgs) : base(routedEvent) => LastPointerEventArgs = lastPointerEventArgs;
        protected internal TappedEventArgs() { }

        public KeyModifiers KeyModifiers => LastPointerEventArgs?.KeyModifiers ?? KeyModifiers.None;
        public IPointer Pointer => LastPointerEventArgs?.Pointer!;
        public ulong Timestamp => LastPointerEventArgs?.Timestamp ?? 0;
        public Point GetPosition(Visual relativeTo) => LastPointerEventArgs?.GetPosition(relativeTo) ?? default;
    }

    public partial class ContextRequestedEventArgs
    {
        internal PointerEventArgs? PointerEventArgs => _pointerEventArgs;
    }

    public partial class HoldingRoutedEventArgs
    {
        internal HoldingRoutedEventArgs(HoldingState state, Point position, PointerType type) : base(InputElement.HoldingEvent)
            => (HoldingState, Position, PointerType) = (state, position, type);

        protected internal HoldingRoutedEventArgs() { }
    }

    public partial class FocusChangingEventArgs
    {
        private bool _canceled;

        internal FocusChangingEventArgs(RoutedEvent routedEvent, IInputElement? newElement) : base(routedEvent) => NewFocusedElement = newElement!;
        protected internal FocusChangingEventArgs() { }

        public bool Canceled => _canceled;
        internal override bool IsCanceled => _canceled;
        public bool TryCancel() => _canceled = Sequence != 0;
        public bool TrySetNewFocusedElement(IInputElement inputElement) => ReferenceEquals(inputElement, NewFocusedElement);
    }

    public partial class KeyBinding
    {
        public void TryHandle(KeyEventArgs args)
        {
            if (Gesture?.Matches(args) != true || Command is not { } command) return;
            args.Handled = true;
            if (command.CanExecute(CommandParameter)) command.Execute(CommandParameter);
        }
    }

    /// <summary>The focus is the one of FerroUI.</summary>
    public partial class FocusManager
    {
        private readonly InputElement? _root;

        internal FocusManager(InputElement root) => _root = root;

        private InputElement? Root => _root ?? ContentRoot as InputElement;

        private static IInputElement? Find(IInputElement? element, int what)
            => what == 0 || element is InputElement ? FerroElementBridge.FindFocus((element as InputElement)?.EnsureElement() ?? 0, what) as IInputElement : null;

        public IInputElement? GetFocusedElement() => Find(null, 0);

        public IInputElement? GetFocusedElement(IFocusScope scope)
        {
            var focused = GetFocusedElement();
            for (var v = focused as Visual; v != null; v = v.VisualParent)
                if (ReferenceEquals(v, scope)) return focused;
            return null;
        }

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
        public static bool GetIsFocusScope(IInputElement e) => e is IFocusScope;

        public bool TryMoveFocus(NavigationDirection direction, FindNextElementOptions? options = null)
            => FindNextElement(direction, options) is { } next && next.Focus(direction is NavigationDirection.Next or NavigationDirection.Previous ? NavigationMethod.Tab : NavigationMethod.Directional);
    }
}

namespace Avalonia
{
    public abstract partial class AvaloniaProperty
    {
        private static readonly List<AvaloniaProperty> s_reported = new();

        /// <summary>The class whose objects get the value from FerroUI too; a write to it does not wait in a batch.</summary>
        internal Type[]? ReportedBy { get; private set; }

        internal bool IsReportedBy(AvaloniaObject target)
        {
            foreach (var type in ReportedBy!)
                if (type.IsInstanceOfType(target)) return true;
            return false;
        }

        internal static AvaloniaProperty Reported(int number) => s_reported[number];

        /// <summary>Has FerroUI tell the changes of this property of the class of <paramref name="element"/>.</summary>
        internal void Report(AvaloniaObject element, Type owner)
        {
            if (FerroPropertyId <= 0) return;
            int number = ReportNumber;
            if (ReportedBy is null || Array.IndexOf(ReportedBy, owner) < 0) ReportedBy = [.. ReportedBy ?? [], owner];
            FerroElementBridge.Report(element.FerroHandle, FerroPropertyId, number, anyClass: owner == typeof(InputElement));
        }

        private int ReportNumber
        {
            get
            {
                if (s_reported.IndexOf(this) is >= 0 and var known) return known;
                s_reported.Add(this);
                return s_reported.Count - 1;
            }
        }

        /// <summary>Asks FerroUI for the value it has: after a write, where it keeps the one it had and tells no change, or where it set one itself.</summary>
        internal void ReadBack(AvaloniaObject target) => FerroElementBridge.ReportValue(target.FerroHandle, FerroPropertyId, ReportNumber);

        /// <summary>Has FerroUI tell the changes of this property of an element its control writes to.</summary>
        internal void ReportOf(AvaloniaObject target) => FerroNative.Check(FerroImports.ReportOf(target.FerroHandle, FerroPropertyId, ReportNumber));

        /// <summary>Gives an object the value FerroUI gave its element.</summary>
        internal abstract void Adopt(AvaloniaObject target, in FerroValue value, nint old);

        /// <summary>A value of FerroUI as one of .NET; false where it has none of this type.</summary>
        private protected static bool TryRead<T>(in FerroValue value, out T result)
        {
            result = default!;
            if (value.Kind == FerroValueKind.Null) return default(T) is null;
            if (typeof(T) == typeof(bool)) return As(value.Integer != 0, out result);
            if (typeof(T) == typeof(bool?)) return As<bool?, T>(value.Integer != 0, out result);
            if (typeof(T) == typeof(double)) return As(value.Kind == FerroValueKind.F64 ? value.X : value.Integer, out result);
            if (typeof(T) == typeof(int)) return As(value.Kind == FerroValueKind.F64 ? (int)value.X : (int)value.Integer, out result);
            if (typeof(T) == typeof(Vector)) return As(new Vector(value.X, value.Y), out result);
            if (typeof(T) == typeof(Point)) return As(new Point(value.X, value.Y), out result);
            if (typeof(T) == typeof(Size)) return As(new Size(value.X, value.Y), out result);
            if (typeof(T) == typeof(string)) return As(value.Text(), out result);
            if (typeof(T) == typeof(Color)) return As(Color.FromUInt32((uint)value.Integer), out result);
            if (typeof(T).IsEnum && value.Kind is FerroValueKind.I64 or FerroValueKind.Enum) { result = (T)Enum.ToObject(typeof(T), value.Integer); return true; }
            var type = Nullable.GetUnderlyingType(typeof(T)) ?? typeof(T);
            object? boxed = value.Kind switch
            {
                FerroValueKind.Text => Parse(type, value.Text()),
                FerroValueKind.Handle when type == typeof(ITransform) => FerroObjects.Take<Transform>(FerroElementBridge.Retain((ulong)value.Integer)),
                FerroValueKind.I64 or FerroValueKind.Enum when type.IsEnum => Enum.ToObject(type, value.Integer),
                FerroValueKind.I64 when type == typeof(object) => (int)value.Integer,
                _ => null,
            };
            if (boxed is not T typed) return false;
            result = typed;
            return true;
        }

        private static bool As<TFrom, T>(TFrom value, out T result)
        {
            result = Unsafe.As<TFrom, T>(ref value);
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
        internal unsafe TValue OfFerro(AvaloniaObject target)
        {
            FerroValue value;
            return FerroPropertyId > 0 && FerroImports.OwnValue(target.FerroHandle, FerroPropertyId, &value) >= 0 && value.Kind != FerroValueKind.Null
                && TryRead<TValue>(in value, out var known) ? known : GetDefaultValue(target);
        }

        internal override void Adopt(AvaloniaObject target, in FerroValue value, nint old)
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
        internal override void Adopt(AvaloniaObject target, in FerroValue value, nint old)
        {
            if (!TryRead<TValue>(in value, out var result)) return;
            if (result is bool state && target.AdoptState(this, state) || result is int number && target.AdoptNumber(this, number)) return;
            if (EqualityComparer<TValue>.Default.Equals(target.GetValue(this), result)) return;
            if (IsReadOnly) { target.AdoptReadOnly(this, result); return; }
            using (target.Adopting(this)) target.SetValue(this, result);
        }
    }

    public partial class AvaloniaObject
    {
        /// <summary>The property of an object that gets its value from FerroUI: the value does not go back.</summary>
        private static (AvaloniaObject? Target, AvaloniaProperty? Property) s_adopting;

        internal AdoptionOfValue Adopting(AvaloniaProperty property)
        {
            var before = s_adopting;
            s_adopting = (this, property);
            return new AdoptionOfValue(before);
        }

        /// <summary>The write of a property FerroUI may give another value: what it says meanwhile is asked for once the
        /// change itself is told, so that the last value told is the one the element has.</summary>
        private static (AvaloniaObject? Target, AvaloniaProperty? Property) s_writing;
        private static (AvaloniaObject? Target, AvaloniaProperty? Property) s_written;

        private WriteOfValue Writing(AvaloniaProperty property)
        {
            var before = s_writing;
            s_writing = (this, property);
            return new WriteOfValue(before);
        }

        private readonly struct WriteOfValue((AvaloniaObject?, AvaloniaProperty?) before) : IDisposable
        {
            public void Dispose() => (s_written, s_writing) = (s_writing, before);
        }

        internal bool IsWriting(AvaloniaProperty property) => ReferenceEquals(s_writing.Target, this) && ReferenceEquals(s_writing.Property, property);

        internal readonly struct AdoptionOfValue((AvaloniaObject?, AvaloniaProperty?) before) : IDisposable
        {
            public void Dispose() => s_adopting = before;
        }

        /// <summary>Whether FerroUI has this value already.</summary>
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        private bool IsAdopted(AvaloniaProperty property)
        {
            if (!ReferenceEquals(s_adopting.Target, this) || !ReferenceEquals(s_adopting.Property, property)) return false;
            s_adopting = default;
            return true;
        }

        private protected virtual bool AdoptState(AvaloniaProperty property, bool value) => false;

        /// <summary>FerroUI has another number, which the object reads there itself: whether it is told here.</summary>
        internal virtual bool AdoptNumber(AvaloniaProperty property, int value) => false;

        internal bool AdoptState<T>(DirectPropertyBase<T> property, bool value) => AdoptState((AvaloniaProperty)property, value);

        internal void AdoptReadOnly<T>(DirectPropertyBase<T> property, T value)
        {
            var old = GetValue(property);
            SetDirectStoreValue(property, value);
            RaisePropertyChanged(property, old, value);
        }
    }
}

namespace Avalonia.Input
{
    /// <summary>The pointers are those of FerroUI: an object of this class stands for one by its number.</summary>
    public partial class Pointer
    {
        private static int s_nextFreePointerId = 1000;
        private static readonly Dictionary<int, Pointer> s_pointers = new();
        private readonly bool _isOwn;
        private IInputElement? _foreign;

        public Pointer(int id, PointerType type, bool isPrimary) : this(id, type, isPrimary, isOwn: true) { }

        private Pointer(int id, PointerType type, bool isPrimary, bool isOwn) => (Id, Type, IsPrimary, _isOwn) = (id, type, isPrimary, isOwn);

        protected internal Pointer() { }

        /// <summary>The recognizer of gestures that captured the pointer: it gets its events, not an element.</summary>
        internal GestureRecognizers.GestureRecognizer? CapturedGestureRecognizer => FerroObjects.Take<GestureRecognizers.GestureRecognizer>(FerroImports.PointerRecognizer(Id));

        public IInputElement? Captured => _foreign ?? FerroElementBridge.PointerCaptured(Id) as IInputElement;

        public static int GetNextFreeId() => System.Threading.Interlocked.Increment(ref s_nextFreePointerId);

        internal static Pointer Of(int id, PointerType type, bool isPrimary)
        {
            if (s_pointers.TryGetValue(id, out var known) && known.Type == type && known.IsPrimary == isPrimary) return known;
            // A touch has a number of its own: what is here is of touches that ended.
            if (s_pointers.Count > 16) s_pointers.Clear();
            return s_pointers[id] = new Pointer(id, type, isPrimary, isOwn: false);
        }

        public void Capture(IInputElement? control)
        {
            _foreign = null;
            if (control is InputElement or null)
            {
                FerroElementBridge.CapturePointer(Id, (int)Type, IsPrimary, (control as InputElement)?.EnsureElement() ?? 0);
                if (_isOwn && control is null) FerroElementBridge.ReleasePointer(Id);
            }
            else _foreign = control;
            PlatformCapture(control);
        }

        public void Dispose()
        {
            _foreign = null;
            if (_isOwn) FerroElementBridge.ReleasePointer(Id);
        }
    }
}
