#nullable enable
using System;
using System.Collections.Generic;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Input.GestureRecognizers;
using Avalonia.Layout;
using Avalonia.LogicalTree;
using Avalonia.Media;
using Avalonia.Styling;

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
        public Visual? PopupHost;
        public List<Visual.DrawnValue>? DrawnWith;
        public GestureRecognizerCollection? GestureRecognizers;
        public List<KeyBinding>? KeyBindings;
        /// <summary>What the classes of the controls add (<c>ControlExtra</c>).</summary>
        public object? OfControl;
    }
}
