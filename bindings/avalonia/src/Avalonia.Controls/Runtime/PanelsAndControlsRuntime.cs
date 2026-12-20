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
    public partial class ModalPoppedEventArgs
    {
        public ModalPoppedEventArgs(Page modal) => Modal = modal;
        protected internal ModalPoppedEventArgs() { }
        public Page Modal { get; } = null!;
    }

    public partial class ModalPushedEventArgs
    {
        public ModalPushedEventArgs(Page modal) => Modal = modal;
        protected internal ModalPushedEventArgs() { }
        public Page Modal { get; } = null!;
    }

    public partial class NavigatedFromEventArgs
    {
        public NavigatedFromEventArgs(Page? destinationPage, NavigationType navigationType)
            : this(destinationPage, navigationType, null) { }
        public NavigatedFromEventArgs(Page? destinationPage, NavigationType navigationType, object? parameter)
        {
            DestinationPage = destinationPage!;
            NavigationType = navigationType;
            Parameter = parameter!;
        }
        protected internal NavigatedFromEventArgs() { }
        public Page DestinationPage { get; } = null!;
        public NavigationType NavigationType { get; }
        public object Parameter { get; } = null!;
    }

    public partial class NavigatedToEventArgs
    {
        public NavigatedToEventArgs(Page? previousPage, NavigationType navigationType)
            : this(previousPage, navigationType, null) { }
        public NavigatedToEventArgs(Page? previousPage, NavigationType navigationType, object? parameter)
        {
            PreviousPage = previousPage!;
            NavigationType = navigationType;
            Parameter = parameter!;
        }
        protected internal NavigatedToEventArgs() { }
        public Page PreviousPage { get; } = null!;
        public NavigationType NavigationType { get; }
        public object Parameter { get; } = null!;
    }

    public partial class NavigatingFromEventArgs
    {
        public NavigatingFromEventArgs(Page? destinationPage, NavigationType navigationType)
            : this(destinationPage, navigationType, null) { }
        public NavigatingFromEventArgs(Page? destinationPage, NavigationType navigationType, object? parameter)
        {
            DestinationPage = destinationPage!;
            NavigationType = navigationType;
            Parameter = parameter!;
        }
        protected internal NavigatingFromEventArgs() { }
        public Page DestinationPage { get; } = null!;
        public NavigationType NavigationType { get; }
        public object Parameter { get; } = null!;
    }

    public partial class NavigationEventArgs
    {
        public NavigationEventArgs(Page page, NavigationType navigationType)
            : this(page, navigationType, null) { }
        public NavigationEventArgs(Page page, NavigationType navigationType, object? parameter)
        {
            Page = page;
            NavigationType = navigationType;
            Parameter = parameter!;
        }
        protected internal NavigationEventArgs() { }
        public Page Page { get; } = null!;
        public NavigationType NavigationType { get; }
        public object Parameter { get; } = null!;
    }

    public partial class PageSelectionChangedEventArgs
    {
        public PageSelectionChangedEventArgs(RoutedEvent routedEvent, Page? previousPage, Page? currentPage)
            : base(routedEvent)
        {
            PreviousPage = previousPage!;
            CurrentPage = currentPage!;
        }
        protected internal PageSelectionChangedEventArgs() { }
        public Page PreviousPage { get; } = null!;
        public Page CurrentPage { get; } = null!;
    }

    public partial class PipsPagerSelectedIndexChangedEventArgs
    {
        public PipsPagerSelectedIndexChangedEventArgs(int oldIndex, int newIndex)
            : base(PipsPager.SelectedIndexChangedEvent)
        {
            OldIndex = oldIndex;
            NewIndex = newIndex;
        }
        protected internal PipsPagerSelectedIndexChangedEventArgs() { }
        public int OldIndex { get; }
        public int NewIndex { get; }
    }

    public partial class PixelPointEventArgs
    {
        public PixelPointEventArgs(PixelPoint point) => Point = point;
        protected internal PixelPointEventArgs() { }
        public PixelPoint Point { get; }
    }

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

        public static void SetHeight(Control control, double value) => control.SetValue(HeightProperty, value);
        public static double GetHeight(Control control) => control.GetValue(HeightProperty);
        public static void SetWidth(Control control, double value) => control.SetValue(WidthProperty, value);
        public static double GetWidth(Control control) => control.GetValue(WidthProperty);
        public static void SetDataContext(Control control, object? value) => control.SetValue(DataContextProperty, value!);
        public static object? GetDataContext(Control control) => control.GetValue(DataContextProperty);
        public static void SetDataContext(IDataTemplate control, object? value) => GetOrCreate(control).DataContext = value;
        public static object? GetDataContext(IDataTemplate control)
            => s_attachments.TryGetValue(control, out var a) ? a.DataContext : null;
        public static void SetDesignStyle(Control control, IStyle value) => control.SetValue(DesignStyleProperty, value);
        public static IStyle GetDesignStyle(Control control) => control.GetValue(DesignStyleProperty);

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
        public static FlexBasis GetBasis(Layoutable layoutable) => layoutable.GetValue(BasisProperty);
        public static void SetBasis(Layoutable layoutable, FlexBasis value) => layoutable.SetValue(BasisProperty, value);
        public static double GetGrow(Layoutable layoutable) => layoutable.GetValue(GrowProperty);
        public static void SetGrow(Layoutable layoutable, double value) => layoutable.SetValue(GrowProperty, value);
        public static int GetOrder(Layoutable layoutable) => layoutable.GetValue(OrderProperty);
        public static void SetOrder(Layoutable layoutable, int value) => layoutable.SetValue(OrderProperty, value);
        public static double GetShrink(Layoutable layoutable) => layoutable.GetValue(ShrinkProperty);
        public static void SetShrink(Layoutable layoutable, double value) => layoutable.SetValue(ShrinkProperty, value);
    }

    public readonly partial struct FlexBasis
    {
        private readonly double _value;
        private readonly FlexBasisKind _kind;

        public FlexBasis(double value) : this(value, FlexBasisKind.Absolute) { }
        public FlexBasis(double value, FlexBasisKind kind)
        {
            if (kind == FlexBasisKind.Auto) { _value = 0; _kind = FlexBasisKind.Auto; return; }
            if (double.IsNaN(value) || double.IsInfinity(value) || value < 0)
                throw new ArgumentException("Invalid FlexBasis value.", nameof(value));
            _value = value;
            _kind = kind;
        }

        public static FlexBasis Auto => new(0, FlexBasisKind.Auto);
        public FlexBasisKind Kind => _kind;
        public double Value => _value;
        public bool IsAuto => _kind == FlexBasisKind.Auto;
        public bool IsAbsolute => _kind == FlexBasisKind.Absolute;
        public bool IsRelative => _kind == FlexBasisKind.Relative;

        public static FlexBasis Parse(string str)
        {
            if (str == null) throw new ArgumentNullException(nameof(str));
            var t = str.Trim();
            if (string.Equals(t, "auto", StringComparison.OrdinalIgnoreCase))
                return Auto;
            if (t.EndsWith("%", StringComparison.Ordinal))
            {
                if (double.TryParse(t[..^1], System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out var pct))
                    return new FlexBasis(pct / 100.0, FlexBasisKind.Relative);
            }
            if (double.TryParse(t, System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out var px))
                return new FlexBasis(px, FlexBasisKind.Absolute);
            throw new ArgumentException($"Invalid FlexBasis '{str}'.", nameof(str));
        }

        public bool Equals(FlexBasis other) => _kind == other._kind && (_kind == FlexBasisKind.Auto || _value.Equals(other._value));
        public override bool Equals(object? obj) => obj is FlexBasis other && Equals(other);
        public override int GetHashCode() => _kind == FlexBasisKind.Auto ? 0 : HashCode.Combine(_kind, _value);
        public override string ToString() => _kind switch
        {
            FlexBasisKind.Auto => "auto",
            FlexBasisKind.Relative => (_value * 100.0).ToString(System.Globalization.CultureInfo.InvariantCulture) + "%",
            _ => _value.ToString(System.Globalization.CultureInfo.InvariantCulture),
        };
        public static bool operator ==(FlexBasis left, FlexBasis right) => left.Equals(right);
        public static bool operator !=(FlexBasis left, FlexBasis right) => !left.Equals(right);
    }

    public partial class LayoutTransformControl
    {
        public static readonly StyledProperty<ITransform?> LayoutTransformProperty =
            AvaloniaProperty.Register<LayoutTransformControl, ITransform?>(nameof(LayoutTransform));

        public static readonly StyledProperty<bool> UseRenderTransformProperty =
            AvaloniaProperty.Register<LayoutTransformControl, bool>(nameof(UseRenderTransform));

        static LayoutTransformControl()
        {
            LayoutTransformProperty.Changed.AddClassHandler<LayoutTransformControl>((x, e) => x.OnLayoutTransformChanged(e));
        }

        public ITransform? LayoutTransform
        {
            get => GetValue(LayoutTransformProperty);
            set => SetValue(LayoutTransformProperty, value);
        }

        public bool UseRenderTransform
        {
            get => GetValue(UseRenderTransformProperty);
            set => SetValue(UseRenderTransformProperty, value);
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

namespace Avalonia.Controls.Primitives
{
}
