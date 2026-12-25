using System.Collections.Concurrent;
using FerroAbi = FerroUI.Abi.Avalonia_Base.FerroAbi;

namespace Avalonia
{
    public unsafe partial class StyledElement
    {
        /// <summary>What few elements have, none without any of it.</summary>
        private protected ElementExtra? _extra;
        private protected ElementExtra Extra => _extra ??= new();

        /// <summary>What FerroUI calls the objects of a class for: its first object is asked, and FerroUI makes the others with it.</summary>
        // Of these values the runtime has the code; for others every start would compile it.
        private static readonly ConcurrentDictionary<Type, object> s_classes = new();

        private FerroHooks Introduce(Type type)
        {
            var hooks = type.Assembly.IsDynamic ? OverriddenOf(type.BaseType!) : OverriddenMembers();
            FindProperties(type);
            if (HearsInApplication) AvaloniaProperty.FindAll(type);
            if ((hooks & FerroHooks.Defaults) != 0 && StyleKey is { } key) FerroClasses.SetStyleKey(type, key);
            FerroClasses.SetHooks(type, hooks);
            return hooks;
        }

        /// <summary>What the class says of this object that another one stands in for, made at run time as a test does: that one answers for every member itself.</summary>
        [System.Diagnostics.CodeAnalysis.UnconditionalSuppressMessage("Trimming", "IL2070", Justification = "A program without code made at run time has no such class.")]
        private FerroHooks OverriddenOf(Type type)
            => ((delegate*<StyledElement, FerroHooks>)type.GetMethod(nameof(OverriddenMembers), System.Reflection.BindingFlags.Instance | System.Reflection.BindingFlags.NonPublic)!.MethodHandle.GetFunctionPointer())(this);

        /// <summary>The object is there: FerroUI learns what its class has of its own.</summary>
        private void Begin()
        {
            if (FerroHandle == 0) return;
            var hooks = IsMadeKnown ? (FerroHooks)((FerroRecord*)NativeRecord)->Hooks : (FerroHooks)s_classes.GetOrAdd(GetType(), static (type, first) => (object)first.Introduce(type), this);
            if ((hooks & FerroHooks.Defaults) != 0) AvaloniaProperty.SendDefaults(this, GetType());
            // One of FerroUI goes on as it was: .NET only hears of it.
            RequestHooks(AvaloniaProperty.HeardOfAll | (IsMadeKnown ? 0 : _isOfFerro ? hooks & (FerroHooks.Signals | FerroHooks.Trees | FerroHooks.Places) : hooks));
            if ((hooks & FerroHooks.Children) != 0) HearChildren();
        }

        private protected virtual void HearChildren() => _ = LogicalChildren;

        /// <summary>Has FerroUI know the properties of a class it has the values of, or changes itself (<c>bridge.json</c>), once for each class.</summary>
        private static void FindProperties(Type type)
        {
            foreach (var property in AvaloniaPropertyRegistry.Instance.GetRegisteredDirect(type)) _ = property.IsThere;
            for (var owner = type; owner != null && owner != typeof(Visual); owner = owner.BaseType)
                foreach (var name in OwnAssemblies.Contains(owner) ? ReportedProperties.Of(owner.Name) : [])
                    if (AvaloniaPropertyRegistry.Instance.FindRegistered(type, name) is { IsDirect: false } property) _ = property.Slot;
        }

        private protected sealed override void RequestHooks(FerroHooks hooks)
        {
            if (FerroHandle == 0) return;
            var record = NativeRecord != 0 ? (FerroRecord*)NativeRecord : FerroTrees.Record(_address);
            // Mostly FerroUI tells all of it already, and nobody looks what the element is.
            uint more = record->IsKnown ? (uint)hooks & ~record->Hooks : uint.MaxValue;
            if (more != 0 && this is not Visual) (hooks, more) = (hooks & ~FerroHooks.Bounds, more & ~(uint)FerroHooks.Bounds);
            if (more != 0) FerroElementBridge.Attach(FerroHandle, Weak, hooks);
        }

        /// <summary>The classes; the pseudo classes among them are those of FerroUI, told from the first time somebody asks.</summary>
        public Classes Classes => _classes ?? WatchClasses();
        private Classes WatchClasses()
        {
            _classes = new() { Owner = this };
            if (FerroHandle != 0) FerroElementBridge.WatchClasses(FerroHandle);
            return _classes;
        }

        protected IPseudoClasses PseudoClasses => Classes;
        internal sealed override void ElementClassChanged(FerroRoom<byte> name, bool has) => _classes?.Adopt(string.Intern(Encoding.UTF8.GetString(name)), has);

        IStyleHost? IStyleHost.StylingParent => GetStylingParentCore();
        internal virtual IStyleHost? GetStylingParentCore() => InheritanceParent as IStyleHost ?? Parent ?? (this as Visual)?.VisualParent as IStyleHost;
    }

    public partial class Visual
    {
        public Rect Bounds
        {
            get => RectOf(in FerroLayout.Bounds(Address));
            protected set
            {
                var (before, after) = (FerroLayout.Bounds(Address), Unsafe.BitCast<Rect, FerroRect>(value));
                if (Bounds == value) return;
                FerroAbi.Check(FerroAbi.ferro_visual_set_bounds(FerroHandle, value));
                ElementBoundsChanged(in before, in after);
            }
        }
        internal static ref readonly Rect RectOf(in FerroRect rect) => ref Unsafe.As<FerroRect, Rect>(ref Unsafe.AsRef(in rect));
    }

    /// <summary>What few elements have: handlers, resources and styles of their own, the look of a drawing. An element has one reference to it, made with the
    /// first of these, so that the others are no larger for what they do not use. The handlers and the resources are written with the members that use them.</summary>
    internal sealed partial class ElementExtra
    {
        public Styles? Styles;
        public Input.GestureRecognizers.GestureRecognizerCollection? GestureRecognizers;
        public List<KeyBinding>? KeyBindings;
        /// <summary>What a control has: its data templates, its automation peer, and the parts templates of .NET built last for it.</summary>
        public object? DataTemplates, AutomationPeer, Parts;
    }
}
