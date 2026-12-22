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
        /// <summary>What FerroUI tells the element of (<c>NativeResources</c>).</summary>
        public int Watched;
        public EventHandler? DataContextChanged, ActualThemeVariantChanged, Initialized, LayoutUpdated;
        public EventHandler<LogicalTreeAttachmentEventArgs>? AttachedToLogicalTree, DetachedFromLogicalTree;
        public EventHandler<ResourcesChangedEventArgs>? ResourcesChanged;
        public EventHandler<VisualTreeAttachmentEventArgs>? AttachedToVisualTree, DetachedFromVisualTree;
        public EventHandler<EffectiveViewportChangedEventArgs>? EffectiveViewportChanged;
        /// <summary>The lists of the children somebody asked for, and what ties them to those of FerroUI.</summary>
        public Avalonia.Collections.AvaloniaList<ILogical>? Logical;
        public Avalonia.Collections.AvaloniaList<Visual>? Visuals;
        public ChildrenLink<ILogical>? LogicalLink;
        public ChildrenLink<Visual>? VisualLink;
        public List<Visual.DrawnValue>? DrawnWith;
        public GestureRecognizerCollection? GestureRecognizers;
        public List<KeyBinding>? KeyBindings;
        /// <summary>What the classes of the controls add (<c>ControlExtra</c>).</summary>
        public object? OfControl;
    }
}
