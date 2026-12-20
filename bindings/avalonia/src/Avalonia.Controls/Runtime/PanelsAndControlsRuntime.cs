#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.CompilerServices;
using Avalonia.Collections;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.LogicalTree;
using Avalonia.Media;
using Avalonia.Styling;
using Avalonia.VisualTree;

namespace Avalonia.Controls
{
    public static partial class Design
    {
        private sealed class DesignAttachment
        {
            public object? DataContext;
            public ITemplate<Control>? PreviewTemplate;
            public Control? PreviewControl;
        }

        private static readonly ConditionalWeakTable<object, DesignAttachment> s_attachments = new();
        private static DesignAttachment GetOrCreate(object target) => s_attachments.GetOrCreateValue(target);

        public static void SetDataContext(IDataTemplate control, object? value) => GetOrCreate(control).DataContext = value;
        public static object? GetDataContext(IDataTemplate control)
            => s_attachments.TryGetValue(control, out var a) ? a.DataContext : null;

        public static void SetPreviewWith(AvaloniaObject target, ITemplate<Control> template)
            => GetOrCreate(target).PreviewTemplate = template;
        public static void SetPreviewWith(ResourceDictionary target, ITemplate<Control> template)
            => GetOrCreate(target).PreviewTemplate = template;
        public static void SetPreviewWith(ResourceDictionary target, Control control)
            => GetOrCreate(target).PreviewControl = control;
        public static Control? GetPreviewWith(ResourceDictionary target)
            => s_attachments.TryGetValue(target, out var a) ? a.PreviewControl : null;
        public static void SetPreviewWith(IDataTemplate target, ITemplate<Control> template)
            => GetOrCreate(target).PreviewTemplate = template;
        public static void SetPreviewWith(IDataTemplate target, Control control)
            => GetOrCreate(target).PreviewControl = control;
        public static Control? GetPreviewWith(IDataTemplate target)
            => s_attachments.TryGetValue(target, out var a) ? a.PreviewControl : null;
        public static void SetPreviewWith(IStyle target, ITemplate<Control> template)
            => GetOrCreate(target).PreviewTemplate = template;
        public static void SetPreviewWith(IStyle target, Control control)
            => GetOrCreate(target).PreviewControl = control;
        public static Control? GetPreviewWith(IStyle target)
            => s_attachments.TryGetValue(target, out var a) ? a.PreviewControl : null;

        public static void ApplyDesignModeProperties(Control target, Control source)
        {
            if (source.IsSet(WidthProperty))
                target.Width = source.GetValue(WidthProperty);
            if (source.IsSet(HeightProperty))
                target.Height = source.GetValue(HeightProperty);
            if (source.IsSet(DataContextProperty))
                target.DataContext = source.GetValue(DataContextProperty);
            if (source.IsSet(DesignStyleProperty) && source.GetValue(DesignStyleProperty) is { } style)
                target.Styles.Add(style);
        }

        public static Control CreatePreviewWithControl(object target)
        {
            Control? preview = null;
            if (s_attachments.TryGetValue(target, out var att))
            {
                preview = att.PreviewTemplate?.Build() ?? att.PreviewControl;
            }
            if (preview == null && target is AvaloniaObject ao && ao.IsSet(PreviewWithProperty))
            {
                preview = ao.GetValue(PreviewWithProperty);
            }

            if (target is ResourceDictionary rd)
            {
                preview ??= new ContentControl { Content = rd };
                preview.Resources.MergedDictionaries.Add(rd);
                return preview;
            }
            if (target is IDataTemplate dt)
            {
                var cc = preview as ContentControl ?? new ContentControl();
                cc.ContentTemplate = dt;
                if (preview == null && s_attachments.TryGetValue(dt, out var datt) && datt.DataContext != null)
                    cc.Content = datt.DataContext;
                return cc;
            }
            if (target is IStyle style)
            {
                preview ??= new ContentControl();
                preview.Styles.Add(style);
                return preview;
            }
            if (target is Control ctrl)
            {
                return preview ?? ctrl;
            }
            return preview ?? new ContentControl { Content = target };
        }
    }

    public static partial class Flex
    {
        public static FlexAlignItems? GetAlignSelf(Layoutable layoutable) => layoutable.GetValue(AlignSelfProperty);
        public static void SetAlignSelf(Layoutable layoutable, FlexAlignItems? value) => layoutable.SetValue(AlignSelfProperty, value);
<<<<<<< HEAD
        public static FlexBasis GetBasis(Layoutable layoutable) => layoutable.GetValue(BasisProperty);
        public static void SetBasis(Layoutable layoutable, FlexBasis value) => layoutable.SetValue(BasisProperty, value);
        public static double GetGrow(Layoutable layoutable) => layoutable.GetValue(GrowProperty);
        public static void SetGrow(Layoutable layoutable, double value) => layoutable.SetValue(GrowProperty, value);
        public static int GetOrder(Layoutable layoutable) => layoutable.GetValue(OrderProperty);
        public static void SetOrder(Layoutable layoutable, int value) => layoutable.SetValue(OrderProperty, value);
        public static double GetShrink(Layoutable layoutable) => layoutable.GetValue(ShrinkProperty);
        public static void SetShrink(Layoutable layoutable, double value) => layoutable.SetValue(ShrinkProperty, value);
=======
>>>>>>> avalonia-generated-links
    }

    public partial class LayoutTransformControl
    {
        static LayoutTransformControl()
        {
            LayoutTransformProperty.Changed.AddClassHandler<LayoutTransformControl>((x, e) => x.OnLayoutTransformChanged(e));
        }

        public Control? TransformRoot => Child;

        /// <summary>FerroUI has the value of the transform, so one that can change is given to it again when it does.</summary>
        private void OnLayoutTransformChanged(AvaloniaPropertyChangedEventArgs e)
        {
            if (e.OldValue is Transform before) before.Changed -= OnTransformChanged;
            if (e.NewValue is Transform after) after.Changed += OnTransformChanged;
        }

        private void OnTransformChanged(object? sender, EventArgs e) => SyncPropertyToFerro(LayoutTransformProperty, null, LayoutTransform);
    }
}

