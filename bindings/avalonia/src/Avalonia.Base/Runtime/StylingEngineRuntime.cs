#nullable enable
using Avalonia.Animation;
using Avalonia.Metadata;
using FerroAbi = FerroUI.Abi.Avalonia_Base.FerroAbi;

namespace Avalonia.Styling
{
    /// <summary>A selector of FerroUI.</summary>
    public abstract partial class Selector
    {
        internal static Selector Of(ulong handle) => new Known(handle);
        internal unsafe Type? TargetType => FerroClasses.ClassOf((nint)FerroImports.SelectorTarget(FerroHandle));

        private sealed unsafe class Known(ulong handle) : Selector(handle)
        {
            public override string ToString(Style? owner)
            {
                byte* room = stackalloc byte[256];
                var text = new FerroBound.List<byte>(room, 256);
                int status;
                do status = FerroAbi.ferro_selector_to_string_with_owner(FerroHandle, owner?.FerroHandle ?? 0, text.Room, text.Size, text.Count); while (text.Grow(status));
                FerroAbi.Check(status);
                return text.TakeText();
            }
        }
    }

    /// <summary>What FerroUI asks .NET for its styles (<c>managed_styles.rs</c>).</summary>
    internal static unsafe partial class NativeStyles
    {
        /// <summary>Keeps the values of selectors, which FerroUI gives back when it drops them.</summary>
        private sealed class Holder : AvaloniaObject { }
        internal static readonly AvaloniaObject Values = new Holder();

        internal static void Start() { }

        /// <summary>The place of an object that is asked about, for as long as FerroUI has it.</summary>
        internal static FerroObjectForm Keep(object value) => Values.KeepValue(value);

        /// <summary>What a style refuses is an operation that is not valid, with the text of FerroUI.</summary>
        internal static void Check(int status) { if (status != 0) FerroBound.ThrowOperation(status); }

        private static object? Of(FerroObjectForm* form) => default(FerroHeld).Read(in *form, 0);

        internal static Selector PropertyEquals(Selector? previous, AvaloniaProperty property, object? value)
        {
            ArgumentNullException.ThrowIfNull(property);
            ulong* room = stackalloc ulong[4];
            uint kind = property.WriteGiven(Values, value, room);
            int number = property.IsDirect ? property.Id : 0;
            fixed (byte* text = FerroBound.Utf8(value?.ToString(), stackalloc byte[128], out long length))
                return Selector.Of(FerroImports.SelectorProperty(previous?.FerroHandle ?? 0, (void*)property.Watched, kind, room, text, (int)length, number));
        }

        private static bool Setters(object? asked, void* style)
        {
            (asked as StyleBase)?.Give(style);
            return true;
        }

        private static void Build(FerroObjectForm* template, object? element, int property, void* built)
        {
            if (Of(template) is not ITemplate known || element is not AvaloniaObject target) return;
            var (of, value) = (AvaloniaProperty.OfNumber(property), known.Build());
            // An element is kept by who has it as a child, and here as long as a stronger value hides it.
            if (of.IsElement) target.KeepValue(value);
            of.WriteGiven(target, value, built);
        }

        private static void Apply(FerroObjectForm* what, object? element, bool isOn) { if (element is StyledElement target && Of(what) is Setter setter) setter.ApplyTo(target, hasActivator: isOn); }

        private static bool Equal(FerroObjectForm* one, FerroObjectForm* other, object? element, int property)
            => Equals(property == 0 ? Of(one) : (element as AvaloniaObject)?.GetValue(AvaloniaProperty.OfNumber(property)), Of(other));

        private static readonly ConditionalWeakTable<IStyle, Styles> s_others = new();

        /// <summary>The style of FerroUI for one of any class: what another <see cref="IStyle"/> has loaded is in one of its own. One of an application answers for its
        /// resources itself, what one of this package includes does that.</summary>
        internal static ulong HandleOf(IStyle style) => style is AvaloniaObject known ? known.FerroHandle : s_others.GetValue(style, static other =>
        {
            Styles styles = [.. other.Children ?? []];
            if (other is IResourceProvider provider && !OwnAssemblies.Contains(other.GetType())) styles.Resources.MergedDictionaries.Add(new NativeResources.Other(provider));
            return styles;
        }).FerroHandle;

        internal static AvaloniaList<IStyle> ChildrenOf(StyleBase style) => NativeResources.ListOf<IStyle>(style, HandleOf, (child, isIn) => (child as StyleBase)?.SetParent(isIn ? style : null));
    }

    public partial class Setter
    {
        /// <summary>The styles FerroUI has this setter from: the next element they match gets what it is then.</summary>
        internal List<StyleBase>? Givers;
        private void Changed() { foreach (var style in Givers?.ToArray() ?? []) style.SettersChanged(); }

        /// <summary>Writes the setter as FerroUI takes it. The style keeps its objects.</summary>
        internal unsafe void WriteTo(StyleBase style, SetterForm* form)
        {
            var property = Property ?? throw new InvalidOperationException("Setter.Property must be set.");
            *form = default;
            if (property.IsDirect) { form->What = 3; Put(this); return; }
            form->Property = (void*)property.Slot.Address;
            if (Value is IResourceBinding { Resource: { } resource }) { form->What = 5; form->Value = (ulong)NativeResources.Follow(null, property, resource); }
            else if (Value is BindingBase) { NativeBindings.Start(); form->What = 1; Put(Value); }
            else if (Value is ITemplate template && (property.PropertyType == typeof(object) || !property.PropertyType.IsInstanceOfType(template))) { form->What = 2; Put(Value); }
            else
            {
                try { form->Kind = property.WriteGiven(style, Value, &form->Value); }
                catch (ArgumentException e) { throw new InvalidCastException($"Setter value '{Value ?? "(null)"}' is not a valid value for property '{property}'.", e); }
            }

            // One object for both properties, where FerroUI has another one beside it.
            if (form->What == 0 && form->Kind == FerroSlots.Object && property.NeedsSync && (form->Third = Media.NativeMedia.HandleOf(Value)) is var native && (native != 0 || Value is null)) form->Fourth = 1;

            void Put(object value) => *(FerroObjectForm*)&form->Value = style.KeepValue(value);
        }

        /// <summary>Gives an element the value of a property that .NET keeps.</summary>
        internal void ApplyTo(StyledElement target, bool hasActivator)
        {
            if (hasActivator) throw new InvalidOperationException($"Cannot set direct property '{Property}' in a style with an activator.");
            if (Value is BindingBase binding) target.Bind(Property!, binding);
            else target.SetValue(Property!, Value is ITemplate template ? template.Build() : Value);
        }
    }

    public abstract partial class StyleBase
    {
        private bool _isGiven;

        protected StyleBase() => NativeStyles.Start();

        /// <summary>FerroUI asks for what is in the lists once; a change after that has it ask again.</summary>
        private AvaloniaList<T> Watched<T>()
        {
            var list = new AvaloniaList<T>();
            list.CollectionChanged += (_, _) => SettersChanged();
            return list;
        }

        internal unsafe void SettersChanged()
        {
            if (!_isGiven) return;
            _isGiven = false;
            foreach (var setter in Setters) (setter as Setter)?.Givers?.Remove(this);
            FerroImports.StyleChanged((void*)NativeAddress);
        }

        internal unsafe void Give(void* style)
        {
            var forms = new SetterForm[(_setters?.Count ?? 0) + (_animations?.Count ?? 0)];
            fixed (SetterForm* first = forms)
            {
                int count = 0;
                foreach (var setter in Setters) if (setter is Setter known) known.WriteTo(this, first + count++);
                if (_animations?.Count > 0) NativeAnimations.Start();
                foreach (var animation in Animations) { *(FerroObjectForm*)&first[count].Value = KeepValue(animation); first[count++].What = 4; }
                NativeStyles.Check(FerroImports.StyleSetters(style, first, count));
            }
            foreach (var setter in Setters) if (setter is Setter known) (known.Givers ??= new(1)).Add(this);
            // Last: one that failed is asked for again.
            _isGiven = true;
        }
    }

    public partial class Style
    {
        public unsafe Selector? Selector
        {
            get => _selector;
            set { FerroCalls.StyleSelector((void*)NativeAddress, value?.FerroHandle ?? 0); _selector = value; }
        }
    }

    public partial class ControlTheme
    {
        public Type? TargetType { get; set { field = value; Send(); } }
        public ControlTheme? BasedOn { get; set { field = value; Send(); } }
        private unsafe void Send() => FerroCalls.ThemeSet((void*)NativeAddress, TargetType is null ? null : (void*)FerroClasses.Of(TargetType), BasedOn?.FerroHandle ?? 0);
    }

    public partial class Styles : IAvaloniaListItemValidator<IStyle>
    {
        private void OnCollectionChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            NativeResources.Change<IStyle>(this, e, Count, NativeStyles.HandleOf);
            var host = Owner as IStyleHost;
            if (e.OldItems is { Count: > 0 } removed) host?.StylesRemoved(removed.Cast<IStyle>().ToArray());
            if (e.NewItems is { Count: > 0 } added) host?.StylesAdded(added.Cast<IStyle>().ToArray());
            CollectionChanged?.Invoke(this, e);
        }
    }
}

namespace Avalonia.Input
{
    public partial class InputElement
    {
        private List<KeyBinding>? _keyBindings { get => _extra?.KeyBindings; set => Extra.KeyBindings = value; }

        /// <summary>FerroUI keeps the state, with the commands and the elements around this one.</summary>
        protected void UpdateIsEffectivelyEnabled() { }
    }
}
