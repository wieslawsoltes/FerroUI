#nullable enable
using System.Collections.Concurrent;

namespace Avalonia
{
    public unsafe partial class StyledElement
    {
        /// <summary>What few elements have, none without any of it.</summary>
        private protected ElementExtra? _extra;
        private protected ElementExtra Extra => _extra ??= new();

        /// <summary>What FerroUI calls the objects of a class for: its first object is asked, and FerroUI makes the others with it.</summary>
        private static readonly ConcurrentDictionary<Type, FerroHooks> s_classes = new();

        private FerroHooks Introduce(Type type)
        {
            var hooks = OverriddenMembers();
            ReportProperties(type);
            if ((hooks & FerroHooks.Defaults) != 0) FerroClasses.SetStyleKey(type, StyleKey);
            FerroClasses.SetHooks(type, hooks);
            return hooks;
        }

        /// <summary>The element is the root of what is below it, wherever it is: FerroUI knows that of its own.</summary>
        private protected virtual bool IsRootItself => this is ILogicalRoot;

        /// <summary>What somebody hears of all elements.</summary>
        private static FerroHooks HeardOfAll
            => !AvaloniaProperty.IsPlaceHeard ? 0 : (ParentProperty is { HasChangedObservers: true } || TemplatedParentProperty is { HasChangedObservers: true } || Visual.VisualParentProperty is { HasChangedObservers: true }
                ? FerroHooks.Places : 0) | (Visual.BoundsProperty is { HasChangedObservers: true } ? FerroHooks.Bounds : 0);

        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            var hooks = IsMadeKnown ? (FerroHooks)((FerroRecord*)NativeRecord)->Hooks : s_classes.GetOrAdd(GetType(), static (type, first) => first.Introduce(type), this);
            if ((hooks & FerroHooks.Defaults) != 0) AvaloniaProperty.SendDefaults(this, GetType());
            // One of FerroUI goes on as it was: .NET only hears of it.
            RequestHooks(HeardOfAll | (IsMadeKnown ? 0 : _isOfFerro ? hooks & (FerroHooks.Signals | FerroHooks.Trees | FerroHooks.Places) : hooks));
            if ((hooks & FerroHooks.Children) != 0) _ = LogicalChildren;
        }

        /// <summary>Names the properties of a class whose values FerroUI has or changes itself (<c>bridge.json</c>), once for each class.</summary>
        private void ReportProperties(Type type)
        {
            for (var owner = type; owner != null && owner != typeof(Visual); owner = owner.BaseType)
            {
                if (!OwnAssemblies.Contains(owner)) continue;
                // The properties of a class are registered when one is used first, which may be after this.
                RuntimeHelpers.RunClassConstructor(owner.TypeHandle);
                foreach (var name in ReportedProperties.Of(owner.Name)) AvaloniaPropertyRegistry.Instance.FindRegistered(type, name)?.Report(this, owner);
            }
            foreach (var property in AvaloniaPropertyRegistry.Instance.GetRegisteredDirect(type)) _ = property.IsThere;
        }

        private protected override void RequestHooks(FerroHooks hooks)
        {
            var record = (FerroRecord*)NativeRecord;
            if (this is not Visual) hooks &= ~FerroHooks.Bounds;
            if (FerroHandle != 0 && (record == null || !record->IsKnown || ((uint)hooks & ~record->Hooks) != 0)) FerroElementBridge.Attach(FerroHandle, Weak, hooks);
        }

        /// <summary>The member of the FerroUI class.</summary>
        private protected void CallElementMember(int member) => FerroElementBridge.CallMember(FerroHandle, member);

        /// <summary>The classes; the pseudo classes among them are those of FerroUI, told from the first time somebody asks.</summary>
        public Classes Classes => _classes ?? WatchClasses();
        private Classes WatchClasses()
        {
            _classes = new() { Owner = this };
            if (FerroHandle != 0) FerroElementBridge.WatchClasses(FerroHandle);
            return _classes;
        }

        protected IPseudoClasses PseudoClasses => Classes;
        internal override void ElementClassChanged(ReadOnlySpan<byte> name, bool has) => _classes?.Adopt(string.Intern(System.Text.Encoding.UTF8.GetString(name)), has);

        IStyleHost? IStyleHost.StylingParent => GetStylingParentCore();
        internal virtual IStyleHost? GetStylingParentCore() => InheritanceParent as IStyleHost ?? Parent ?? (this as Visual)?.VisualParent as IStyleHost;
    }

    public partial class Visual
    {
        /// <summary>FerroUI has shown or hidden the element itself, as a panel does with a container it keeps for later.</summary>
        internal void AdoptVisibility(bool value) { if (IsVisible != value) Adopt(IsVisibleProperty, value); }

        /// <summary>The layout places an element: what an override of ArrangeCore sets is not kept.</summary>
        public Rect Bounds { get => RectOf(in FerroLayout.Bounds(Address)); protected set { } }
        internal static ref readonly Rect RectOf(in FerroRect rect) => ref Unsafe.As<FerroRect, Rect>(ref Unsafe.AsRef(in rect));

    }
}
