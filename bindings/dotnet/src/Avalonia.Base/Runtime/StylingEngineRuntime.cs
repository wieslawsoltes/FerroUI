using Avalonia.Animation;

namespace Avalonia
{
    /// <summary>The values FerroUI has of .NET that no object keeps, as those of selectors and keys: it gives them back when it drops them.</summary>
    internal static unsafe partial class KeptValues
    {
        internal static readonly AvaloniaObject All = new();

        /// <summary>The place of an object that is asked about, for as long as FerroUI has it.</summary>
        internal static FerroObjectForm Keep(object value) => All.KeepValue(value);

        /// <summary>An element FerroUI made has its object now, which keeps what a template of a style makes for it.</summary>
        private static void Known(AvaloniaObject element) { }

        /// <summary>FerroUI waits for an answer until this ends, the innermost first: the source with the number of one writes its value there.</summary>
        internal readonly ref struct Answer
        {
            private static Followed* s_first;
            public Answer(Followed* answer) { answer->Above = s_first; s_first = answer; }
            public void Dispose() => s_first = s_first->Above;

            public static Followed* For(long number) { for (var answer = s_first; ; answer = answer->Above) if (answer == null || answer->Number == number) return answer; }
        }

        /// <summary>FerroUI wants the values of a source from now on, the one there is as the answer. Without one a stronger value hides them: nobody follows it until then.</summary>
        internal static void Go(object source, Followed* answer)
        {
            var expression = source as BindingExpressionBase;
            if (answer != null) using (new Answer(answer)) { if (expression != null) expression.Start(produceValue: true); else ((IObserved)source).Go(true); }
            else if (expression != null) ((PropertyStore.IValueEntry)expression).Unsubscribe();
            else ((IObserved)source).Go(false);
        }

        private static bool IsEqual(object? one, object? other, AvaloniaObject? element, int property) => Equals(property == 0 ? one : element?.GetValue(AvaloniaProperty.OfNumber(property)), other);
    }
}

namespace Avalonia.Styling
{
    /// <summary>What FerroUI asks .NET for its styles (<c>managed_styles.rs</c>).</summary>
    internal static unsafe partial class NativeStyles
    {
        static partial void Started() => KeptValues.Start();

        internal static Selector PropertyEquals(Selector? previous, AvaloniaProperty property, object? value)
        {
            ArgumentNullException.ThrowIfNull(property);
            ulong* room = stackalloc ulong[4];
            uint kind = property.WriteGiven(KeptValues.All, value, room);
            int number = property.IsDirect ? property.Id : 0;
            fixed (byte* text = FerroBound.Utf8(value?.ToString(), stackalloc byte[128], out long length))
                return new KnownSelector(FerroImports.SelectorProperty(previous?.FerroHandle ?? 0, (void*)property.Watched, kind, room, text, (int)length, number));
        }

        private static void Build(ITemplate template, AvaloniaObject element, int property, void* built)
        {
            var (of, value) = (AvaloniaProperty.OfNumber(property), template.Build());
            // An element is kept by who has it as a child, and here as long as a stronger value hides it.
            if (of.IsElement) element.KeepValue(value);
            of.WriteGiven(element, value, built);
        }
    }

    public partial class Setter
    {
        /// <summary>Has the styles FerroUI has this setter from ask again: the next element they match gets what it is then.</summary>
        internal Action? Changed;

        /// <summary>Writes the setter as FerroUI takes it. The style keeps its objects.</summary>
        internal unsafe void WriteTo(StyleBase style, SetterForm* form)
        {
            var property = Property ?? throw new InvalidOperationException("Setter.Property must be set.");
            if (property.IsDirect) { form->What = 3; Put(this); return; }
            form->Property = (void*)property.Slot.Address;
            FollowedForm source = default;
            if (Value is IFollowedBinding followed && followed.Followed(property, &source) is not null) (form->What, form->Value) = (5, (ulong)FerroCalls.Follow(null, form->Property, &source, 0, null));
            else if (Value is BindingBase) { NativeBindings.Start(); form->What = 1; Put(Value); }
            else if (Value is ITemplate template && (property.PropertyType == typeof(object) || !property.PropertyType.IsInstanceOfType(template))) { form->What = 2; Put(Value); }
            else
            {
                try { form->Kind = property.WriteGiven(style, Value, &form->Value); }
                catch (ArgumentException e) { throw new InvalidCastException($"Setter value '{Value ?? "(null)"}' is not a valid value for property '{property}'.", e); }
                // One object for both properties, where FerroUI has another one beside it.
                ulong what = property.Place.OwnKind == 9 && Value != null ? 2UL : Value is Media.ISolidColorBrush and not AvaloniaObject && property.PropertyType != typeof(object) ? 3UL : 1;
                if (form->Kind == FerroSlots.Object && property.NeedsSync && (form->Third = what switch { 2 => (ulong)FerroElementBridge.TemplateId(Value), 3 => Media.NativeMedia.Known((Media.ISolidColorBrush)Value!), _ => Media.NativeMedia.HandleOf(Value) }) is var native && (native != 0 || what == 3 || Value is null)) form->Fourth = what;
            }

            void Put(object value) => *(FerroObjectForm*)&form->Value = style.KeepValue(value);
        }

        /// <summary>Gives an element the value of a property that .NET keeps.</summary>
        internal void ApplyTo(AvaloniaObject target, bool hasActivator)
        {
            if (hasActivator) throw new InvalidOperationException($"Cannot set direct property '{Property}' in a style with an activator.");
            if (Value is BindingBase binding) target.Bind(Property!, binding);
            else target.SetValue(Property!, Value is ITemplate template ? template.Build() : Value);
        }
    }

    public abstract unsafe partial class StyleBase
    {
        private bool _isGiven;

        protected StyleBase() => NativeStyles.Start();

        /// <summary>FerroUI asks for what is in the lists once; a change after that has it ask again.</summary>
        private AvaloniaList<T> Watched<T>()
        {
            var list = new AvaloniaList<T>();
            list.CollectionChanged += (_, _) => AskAgain();
            return list;
        }

        /// <summary>Gives FerroUI the animations. It is known once somebody asks a style for them: a program without any has nothing that runs them.</summary>
        private Action<nint>? _giveAnimations;
        private AvaloniaList<IAnimation> WatchedAnimations() { _giveAnimations = GiveAnimations; return Watched<IAnimation>(); }
        private void GiveAnimations(nint there)
        {
            NativeAnimations.Start();
            foreach (var animation in _animations!)
            {
                var kept = KeepValue(animation);
                FerroCalls.StyleAnimation((void*)there, &kept);
            }
        }

        private void AskAgain()
        {
            if (!_isGiven) return;
            _isGiven = false;
            FerroImports.StyleChanged(There);
        }

        internal bool Give(void* style)
        {
            var forms = new SetterForm[_setters?.Count ?? 0];
            fixed (SetterForm* first = forms)
            {
                int count = 0;
                foreach (var one in Setters)
                {
                    if (one is not Setter setter) continue;
                    setter.WriteTo(this, first + count++);
                    setter.Changed -= AskAgain;
                    setter.Changed += AskAgain;
                }
                FerroCalls.StyleSetters(style, first, count);
            }
            if (_animations is { Count: > 0 }) _giveAnimations!((nint)style);
            // Last: one that failed is asked again.
            return _isGiven = true;
        }
    }

    public partial class Styles : IAvaloniaListItemValidator<IStyle>
    {
        private void OnCollectionChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            NativeResources.Change(this, e, Count);
            if (Owner is IStyleHost host)
            {
                if (e.OldItems is { Count: > 0 } removed) host.StylesRemoved(Among.Of<IStyle>(removed));
                if (e.NewItems is { Count: > 0 } added) host.StylesAdded(Among.Of<IStyle>(added));
            }
            CollectionChanged?.Invoke(this, e);
        }
    }
}
