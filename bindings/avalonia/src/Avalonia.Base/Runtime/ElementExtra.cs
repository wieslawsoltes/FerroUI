#nullable enable
using Avalonia.Input.GestureRecognizers;

namespace Avalonia
{
    /// <summary>What few elements have: handlers, resources and styles of their own, the look of a drawing. An element has one reference to it, made with the
    /// first of these, so that the others are no larger for what they do not use.</summary>
    internal sealed class ElementExtra
    {
        public IResourceDictionary? Resources;
        public Styles? Styles;
        public EventHandler? DataContextChanged, ActualThemeVariantChanged, Initialized, LayoutUpdated;
        public EventHandler<LogicalTreeAttachmentEventArgs>? AttachedToLogicalTree, DetachedFromLogicalTree;
        public EventHandler<ResourcesChangedEventArgs>? ResourcesChanged;
        public EventHandler<VisualTreeAttachmentEventArgs>? AttachedToVisualTree, DetachedFromVisualTree;
        public EventHandler<EffectiveViewportChangedEventArgs>? EffectiveViewportChanged;
        /// <summary>The lists of the children somebody asked for, tied to those of FerroUI.</summary>
        public ChildrenLink<ILogical>? LogicalLink;
        public ChildrenLink<Visual>? VisualLink;
        public GestureRecognizerCollection? GestureRecognizers;
        public List<KeyBinding>? KeyBindings;
        /// <summary>What a control has: its data templates, its automation peer, and the parts templates of .NET built last for it.</summary>
        public object? DataTemplates, AutomationPeer, Parts;
    }
}
