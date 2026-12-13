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

    public partial class DockPanel
    {
        protected override Size MeasureOverride(Size availableSize)
        {
            double hSpace = HorizontalSpacing;
            double vSpace = VerticalSpacing;
            double parentW = 0, parentH = 0;
            double accW = 0, accH = 0;
            var children = Children;
            int visibleCount = 0;
            for (int i = 0; i < children.Count; i++)
                if (children[i].IsVisible) visibleCount++;

            int seenVisible = 0;
            for (int i = 0; i < children.Count; i++)
            {
                var c = children[i];
                if (!c.IsVisible) continue;
                seenVisible++;
                bool isLast = seenVisible == visibleCount;
                var childAvail = new Size(Math.Max(0, availableSize.Width - accW), Math.Max(0, availableSize.Height - accH));
                c.Measure(childAvail);
                var d = c.DesiredSize;

                if (isLast && LastChildFill)
                {
                    parentW = Math.Max(parentW, accW + d.Width);
                    parentH = Math.Max(parentH, accH + d.Height);
                }
                else
                {
                    switch (GetDock(c))
                    {
                        case Dock.Left:
                        case Dock.Right:
                            parentH = Math.Max(parentH, accH + d.Height);
                            accW += d.Width + (!isLast ? hSpace : 0);
                            break;
                        case Dock.Top:
                        case Dock.Bottom:
                            parentW = Math.Max(parentW, accW + d.Width);
                            accH += d.Height + (!isLast ? vSpace : 0);
                            break;
                    }
                }
            }
            return new Size(Math.Max(parentW, accW), Math.Max(parentH, accH));
        }

        protected override Size ArrangeOverride(Size finalSize)
        {
            double hSpace = HorizontalSpacing;
            double vSpace = VerticalSpacing;
            double left = 0, top = 0, right = 0, bottom = 0;
            var children = Children;
            int lastVisible = -1;
            for (int i = children.Count - 1; i >= 0; i--)
                if (children[i].IsVisible) { lastVisible = i; break; }

            for (int i = 0; i < children.Count; i++)
            {
                var c = children[i];
                if (!c.IsVisible) continue;
                var d = c.DesiredSize;
                double remW = Math.Max(0, finalSize.Width - left - right);
                double remH = Math.Max(0, finalSize.Height - top - bottom);
                if (i == lastVisible && LastChildFill)
                {
                    c.Arrange(new Rect(left, top, remW, remH));
                    break;
                }
                switch (GetDock(c))
                {
                    case Dock.Left:
                        c.Arrange(new Rect(left, top, d.Width, remH));
                        left += d.Width + hSpace;
                        break;
                    case Dock.Right:
                        c.Arrange(new Rect(Math.Max(left, finalSize.Width - right - d.Width), top, d.Width, remH));
                        right += d.Width + hSpace;
                        break;
                    case Dock.Top:
                        c.Arrange(new Rect(left, top, remW, d.Height));
                        top += d.Height + vSpace;
                        break;
                    case Dock.Bottom:
                        c.Arrange(new Rect(left, Math.Max(top, finalSize.Height - bottom - d.Height), remW, d.Height));
                        bottom += d.Height + vSpace;
                        break;
                }
            }
            return finalSize;
        }
    }

    public partial class WrapPanel
    {
        static WrapPanel()
        {
            AffectsMeasure<WrapPanel>(
                OrientationProperty,
                ItemWidthProperty,
                ItemHeightProperty,
                ItemSpacingProperty,
                LineSpacingProperty,
                ItemsAlignmentProperty);
        }

        protected override Size MeasureOverride(Size constraint)
        {
            bool horiz = Orientation == Orientation.Horizontal;
            double itemW = ItemWidth;
            double itemH = ItemHeight;
            bool hasItemW = !double.IsNaN(itemW);
            bool hasItemH = !double.IsNaN(itemH);
            double itemSpacing = ItemSpacing;
            double lineSpacing = LineSpacing;
            bool rounding = UseLayoutRounding;
            double scale = rounding ? LayoutHelper.GetLayoutScale(this) : 1.0;
            if (rounding)
            {
                itemSpacing = LayoutHelper.RoundLayoutValue(itemSpacing, scale);
                lineSpacing = LayoutHelper.RoundLayoutValue(lineSpacing, scale);
            }

            double maxU = horiz ? constraint.Width : constraint.Height;
            if (rounding && !double.IsInfinity(maxU))
                maxU = LayoutHelper.RoundLayoutValue(maxU, scale);
            var childConstraint = new Size(
                hasItemW ? itemW : constraint.Width,
                hasItemH ? itemH : constraint.Height);

            double curU = 0, curV = 0;
            double totalU = 0, totalV = 0;
            bool lineHasItems = false;
            bool panelHasLines = false;

            var children = Children;
            for (int i = 0; i < children.Count; i++)
            {
                var c = children[i];
                if (!c.IsVisible) continue;
                c.Measure(childConstraint);
                double u = horiz ? (hasItemW ? itemW : c.DesiredSize.Width) : (hasItemH ? itemH : c.DesiredSize.Height);
                double v = horiz ? (hasItemH ? itemH : c.DesiredSize.Height) : (hasItemW ? itemW : c.DesiredSize.Width);
                if (rounding)
                {
                    u = LayoutHelper.RoundLayoutValue(u, scale);
                    v = LayoutHelper.RoundLayoutValue(v, scale);
                }

                double neededU = lineHasItems ? (curU + itemSpacing + u) : u;
                if (lineHasItems && neededU > maxU)
                {
                    totalU = Math.Max(totalU, curU);
                    totalV += (panelHasLines ? lineSpacing : 0) + curV;
                    panelHasLines = true;
                    curU = u;
                    curV = v;
                }
                else
                {
                    curU = neededU;
                    curV = Math.Max(curV, v);
                    lineHasItems = true;
                }
            }
            if (lineHasItems)
            {
                totalU = Math.Max(totalU, curU);
                totalV += (panelHasLines ? lineSpacing : 0) + curV;
            }
            return horiz ? new Size(totalU, totalV) : new Size(totalV, totalU);
        }

        protected override Size ArrangeOverride(Size finalSize)
        {
            bool horiz = Orientation == Orientation.Horizontal;
            double itemW = ItemWidth;
            double itemH = ItemHeight;
            bool hasItemW = !double.IsNaN(itemW);
            bool hasItemH = !double.IsNaN(itemH);
            double itemSpacing = ItemSpacing;
            double lineSpacing = LineSpacing;
            bool rounding = UseLayoutRounding;
            double scale = rounding ? LayoutHelper.GetLayoutScale(this) : 1.0;
            if (rounding)
            {
                itemSpacing = LayoutHelper.RoundLayoutValue(itemSpacing, scale);
                lineSpacing = LayoutHelper.RoundLayoutValue(lineSpacing, scale);
            }
            var align = ItemsAlignment;

            double maxU = horiz ? finalSize.Width : finalSize.Height;
            if (rounding && !double.IsInfinity(maxU))
                maxU = LayoutHelper.RoundLayoutValue(maxU, scale);
            var children = Children;

            var lines = new List<(List<(Control ctrl, double u, double v)> items, double lineU, double lineV)>();
            var curLine = new List<(Control ctrl, double u, double v)>();
            double curU = 0, curV = 0;

            for (int i = 0; i < children.Count; i++)
            {
                var c = children[i];
                if (!c.IsVisible) continue;
                double u = horiz ? (hasItemW ? itemW : c.DesiredSize.Width) : (hasItemH ? itemH : c.DesiredSize.Height);
                double v = horiz ? (hasItemH ? itemH : c.DesiredSize.Height) : (hasItemW ? itemW : c.DesiredSize.Width);
                if (rounding)
                {
                    u = LayoutHelper.RoundLayoutValue(u, scale);
                    v = LayoutHelper.RoundLayoutValue(v, scale);
                }

                double neededU = curLine.Count > 0 ? (curU + itemSpacing + u) : u;
                if (curLine.Count > 0 && neededU > maxU)
                {
                    lines.Add((curLine, curU, curV));
                    curLine = new List<(Control, double, double)> { (c, u, v) };
                    curU = u;
                    curV = v;
                }
                else
                {
                    curLine.Add((c, u, v));
                    curU = neededU;
                    curV = Math.Max(curV, v);
                }
            }
            if (curLine.Count > 0)
                lines.Add((curLine, curU, curV));

            double accV = 0;
            for (int li = 0; li < lines.Count; li++)
            {
                var (line, lineU, lineV) = lines[li];
                bool isLastLine = li == lines.Count - 1;
                double remaining = Math.Max(0, maxU - lineU);
                double uPos = align switch
                {
                    WrapPanelItemsAlignment.Center => remaining / 2.0,
                    WrapPanelItemsAlignment.End => remaining,
                    _ => 0,
                };

                double gap = itemSpacing;
                if (align == WrapPanelItemsAlignment.Justify && line.Count > 1 && remaining > 0)
                {
                    gap = itemSpacing + remaining / (line.Count - 1);
                }

                bool doStretch = (align == WrapPanelItemsAlignment.StretchAll || (align == WrapPanelItemsAlignment.Stretch && !isLastLine))
                    && remaining > 0;
                double sumItemsU = 0;
                if (doStretch)
                {
                    for (int j = 0; j < line.Count; j++) sumItemsU += line[j].u;
                }

                for (int j = 0; j < line.Count; j++)
                {
                    var (c, u, v) = line[j];
                    double arrangedU = u;
                    if (doStretch && sumItemsU > 0)
                    {
                        arrangedU = u + remaining * (u / sumItemsU);
                    }
                    var rect = horiz
                        ? new Rect(uPos, accV, arrangedU, lineV)
                        : new Rect(accV, uPos, lineV, arrangedU);
                    c.Arrange(rect);
                    uPos += arrangedU + gap;
                }
                accV += lineV + lineSpacing;
            }
            return finalSize;
        }
    }

    public static partial class Flex
    {
        static Flex()
        {
            var props = new AvaloniaProperty[]
            {
                AlignSelfProperty, BasisProperty, GrowProperty, OrderProperty, ShrinkProperty,
            };
            for (int i = 0; i < props.Length; i++)
            {
                props[i].Changed.AddClassHandler<Layoutable>(static (child, _) =>
                {
                    if (child.VisualParent is Layoutable parent)
                    {
                        parent.InvalidateMeasure();
                        parent.InvalidateArrange();
                    }
                });
            }
        }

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

    public sealed partial class FlexPanel
    {
        private sealed class FlexItem
        {
            public Control Control = null!;
            public int Index;
            public int Order;
            public double BaseMain;
            public double Main;
            public double Cross;
            public double Grow;
            public double Shrink;
            public FlexAlignItems AlignSelf;
        }

        private sealed class FlexLine
        {
            public readonly List<FlexItem> Items = new();
            public double MainSize;
            public double CrossSize;
        }

        private List<FlexLine>? _measuredLines;
        private bool _measuredIsRow;
        private bool _measuredIsRevMain;
        private bool _measuredIsRevCross;
        private double _measuredMainSpacing;
        private double _measuredCrossSpacing;

        private List<FlexLine> BuildLines(Size avail, out bool isRow, out bool isRevMain, out bool isRevCross, out double mainSpacing, out double crossSpacing)
        {
            var dir = Direction;
            isRow = dir == FlexDirection.Row || dir == FlexDirection.RowReverse;
            isRevMain = dir == FlexDirection.RowReverse || dir == FlexDirection.ColumnReverse;
            isRevCross = Wrap == FlexWrap.WrapReverse;
            mainSpacing = isRow ? ColumnSpacing : RowSpacing;
            crossSpacing = isRow ? RowSpacing : ColumnSpacing;
            double maxMain = isRow ? avail.Width : avail.Height;
            double maxCross = isRow ? avail.Height : avail.Width;
            bool canWrap = Wrap != FlexWrap.NoWrap;

            var items = new List<FlexItem>();
            var children = Children;
            for (int i = 0; i < children.Count; i++)
            {
                var c = children[i];
                if (!c.IsVisible) continue;
                var basis = Flex.GetBasis(c);
                double baseMain;
                if (basis.IsAbsolute)
                    baseMain = basis.Value;
                else if (basis.IsRelative && !double.IsInfinity(maxMain))
                    baseMain = maxMain * basis.Value;
                else
                    baseMain = double.NaN;

                double measureW = isRow ? (double.IsNaN(baseMain) ? double.PositiveInfinity : baseMain) : avail.Width;
                double measureH = isRow ? avail.Height : (double.IsNaN(baseMain) ? double.PositiveInfinity : baseMain);
                c.Measure(new Size(measureW, measureH));

                double measuredMain = isRow ? c.DesiredSize.Width : c.DesiredSize.Height;
                double measuredCross = isRow ? c.DesiredSize.Height : c.DesiredSize.Width;
                double resolvedBase = double.IsNaN(baseMain) ? measuredMain : baseMain;

                items.Add(new FlexItem
                {
                    Control = c,
                    Index = i,
                    Order = Flex.GetOrder(c),
                    BaseMain = resolvedBase,
                    Main = resolvedBase,
                    Cross = measuredCross,
                    Grow = Math.Max(0, Flex.GetGrow(c)),
                    Shrink = Math.Max(0, Flex.GetShrink(c)),
                    AlignSelf = Flex.GetAlignSelf(c) ?? AlignItems,
                });
            }

            items.Sort((a, b) => a.Order != b.Order ? a.Order.CompareTo(b.Order) : a.Index.CompareTo(b.Index));

            var lines = new List<FlexLine>();
            if (items.Count == 0) return lines;

            var cur = new FlexLine();
            foreach (var item in items)
            {
                double nextMain = cur.Items.Count > 0 ? cur.MainSize + mainSpacing + item.BaseMain : item.BaseMain;
                if (canWrap && cur.Items.Count > 0 && nextMain >= maxMain - LayoutHelper.LayoutEpsilon)
                {
                    lines.Add(cur);
                    cur = new FlexLine();
                }
                if (cur.Items.Count > 0) cur.MainSize += mainSpacing;
                cur.Items.Add(item);
                cur.MainSize += item.BaseMain;
                cur.CrossSize = Math.Max(cur.CrossSize, item.Cross);
            }
            lines.Add(cur);

            ResolveFlexibleLengths(lines, maxMain, mainSpacing);
            _ = maxCross;
            return lines;
        }

        private static void ResolveFlexibleLengths(List<FlexLine> lines, double maxMain, double mainSpacing)
        {
            if (double.IsInfinity(maxMain))
                return;

            foreach (var line in lines)
            {
                double baseSum = line.Items.Sum(x => x.BaseMain) + Math.Max(0, line.Items.Count - 1) * mainSpacing;
                double free = maxMain - baseSum;
                if (free > 0)
                {
                    double totalGrow = line.Items.Sum(x => x.Grow);
                    if (totalGrow > 0)
                    {
                        foreach (var it in line.Items)
                            it.Main = it.BaseMain + free * (it.Grow / totalGrow);
                        line.MainSize = maxMain;
                    }
                    else
                    {
                        foreach (var it in line.Items) it.Main = it.BaseMain;
                        line.MainSize = baseSum;
                    }
                }
                else if (free < 0)
                {
                    double totalScaledShrink = line.Items.Sum(x => x.Shrink * x.BaseMain);
                    if (totalScaledShrink > 0)
                    {
                        double overflow = -free;
                        foreach (var it in line.Items)
                            it.Main = Math.Max(0, it.BaseMain - overflow * ((it.Shrink * it.BaseMain) / totalScaledShrink));
                        line.MainSize = line.Items.Sum(x => x.Main) + Math.Max(0, line.Items.Count - 1) * mainSpacing;
                    }
                    else
                    {
                        foreach (var it in line.Items) it.Main = it.BaseMain;
                        line.MainSize = baseSum;
                    }
                }
                else
                {
                    foreach (var it in line.Items) it.Main = it.BaseMain;
                    line.MainSize = baseSum;
                }
            }
        }

        protected override Size MeasureOverride(Size availableSize)
        {
            var lines = BuildLines(availableSize, out bool isRow, out bool isRevMain, out bool isRevCross, out double mainSpacing, out double crossSpacing);
            _measuredLines = lines;
            _measuredIsRow = isRow;
            _measuredIsRevMain = isRevMain;
            _measuredIsRevCross = isRevCross;
            _measuredMainSpacing = mainSpacing;
            _measuredCrossSpacing = crossSpacing;
            double maxMain = 0, totalCross = 0;
            for (int i = 0; i < lines.Count; i++)
            {
                maxMain = Math.Max(maxMain, lines[i].MainSize);
                if (i > 0) totalCross += crossSpacing;
                totalCross += lines[i].CrossSize;
            }
            return isRow ? new Size(maxMain, totalCross) : new Size(totalCross, maxMain);
        }

        protected override Size ArrangeOverride(Size finalSize)
        {
            List<FlexLine> lines;
            bool isRow, isRevMain, isRevCross;
            double mainSpacing, crossSpacing;
            if (_measuredLines != null)
            {
                lines = new List<FlexLine>(_measuredLines);
                isRow = _measuredIsRow;
                isRevMain = _measuredIsRevMain;
                isRevCross = _measuredIsRevCross;
                mainSpacing = _measuredMainSpacing;
                crossSpacing = _measuredCrossSpacing;
                ResolveFlexibleLengths(lines, isRow ? finalSize.Width : finalSize.Height, mainSpacing);
            }
            else
            {
                lines = BuildLines(finalSize, out isRow, out isRevMain, out isRevCross, out mainSpacing, out crossSpacing);
            }
            if (lines.Count == 0) return finalSize;

            double containerMain = isRow ? finalSize.Width : finalSize.Height;
            double containerCross = isRow ? finalSize.Height : finalSize.Width;

            // Single-line cross size fills containerCross if AlignContent == Stretch
            double totalLinesCross = lines.Sum(l => l.CrossSize) + Math.Max(0, lines.Count - 1) * crossSpacing;
            double freeCross = Math.Max(0, containerCross - totalLinesCross);
            if (AlignContent == FlexAlignContent.Stretch && lines.Count > 0 && freeCross > 0)
            {
                double extra = freeCross / lines.Count;
                foreach (var l in lines) l.CrossSize += extra;
                freeCross = 0;
            }

            double crossCursor = AlignContent switch
            {
                FlexAlignContent.FlexEnd => freeCross,
                FlexAlignContent.Center => freeCross / 2.0,
                FlexAlignContent.SpaceAround => lines.Count > 0 ? freeCross / (lines.Count * 2.0) : 0,
                FlexAlignContent.SpaceEvenly => freeCross / (lines.Count + 1),
                _ => 0,
            };
            double crossGapExtra = AlignContent switch
            {
                FlexAlignContent.SpaceBetween => lines.Count > 1 ? freeCross / (lines.Count - 1) : 0,
                FlexAlignContent.SpaceAround => lines.Count > 0 ? freeCross / lines.Count : 0,
                FlexAlignContent.SpaceEvenly => freeCross / (lines.Count + 1),
                _ => 0,
            };

            if (isRevCross) lines.Reverse();

            foreach (var line in lines)
            {
                double itemsMainSum = line.Items.Sum(x => x.Main) + Math.Max(0, line.Items.Count - 1) * mainSpacing;
                double freeMain = Math.Max(0, containerMain - itemsMainSum);
                double mainCursor = JustifyContent switch
                {
                    FlexJustifyContent.FlexEnd => freeMain,
                    FlexJustifyContent.Center => freeMain / 2.0,
                    FlexJustifyContent.SpaceAround => line.Items.Count > 0 ? freeMain / (line.Items.Count * 2.0) : 0,
                    FlexJustifyContent.SpaceEvenly => freeMain / (line.Items.Count + 1),
                    _ => 0,
                };
                double mainGapExtra = JustifyContent switch
                {
                    FlexJustifyContent.SpaceBetween => line.Items.Count > 1 ? freeMain / (line.Items.Count - 1) : 0,
                    FlexJustifyContent.SpaceAround => line.Items.Count > 0 ? freeMain / line.Items.Count : 0,
                    FlexJustifyContent.SpaceEvenly => freeMain / (line.Items.Count + 1),
                    _ => 0,
                };

                var orderItems = isRevMain ? line.Items.AsEnumerable().Reverse().ToList() : line.Items;
                if (isRevMain)
                {
                    mainCursor = JustifyContent switch
                    {
                        FlexJustifyContent.FlexStart => freeMain,
                        FlexJustifyContent.FlexEnd => 0,
                        FlexJustifyContent.Center => freeMain / 2.0,
                        FlexJustifyContent.SpaceAround => line.Items.Count > 0 ? freeMain / (line.Items.Count * 2.0) : 0,
                        FlexJustifyContent.SpaceEvenly => freeMain / (line.Items.Count + 1),
                        _ => 0,
                    };
                }

                for (int i = 0; i < orderItems.Count; i++)
                {
                    var it = orderItems[i];
                    double itemCross = it.AlignSelf == FlexAlignItems.Stretch ? line.CrossSize : it.Cross;
                    double itemCrossOffset = it.AlignSelf switch
                    {
                        FlexAlignItems.FlexEnd => line.CrossSize - itemCross,
                        FlexAlignItems.Center => (line.CrossSize - itemCross) / 2.0,
                        _ => 0,
                    };

                    var rect = isRow
                        ? new Rect(mainCursor, crossCursor + itemCrossOffset, it.Main, itemCross)
                        : new Rect(crossCursor + itemCrossOffset, mainCursor, itemCross, it.Main);
                    it.Control.Arrange(rect);
                    mainCursor += it.Main + mainSpacing + mainGapExtra;
                }
                crossCursor += line.CrossSize + crossSpacing + crossGapExtra;
            }
            return finalSize;
        }
    }

    public partial class LayoutTransformControl
    {
        public static readonly StyledProperty<ITransform?> LayoutTransformProperty =
            AvaloniaProperty.Register<LayoutTransformControl, ITransform?>(nameof(LayoutTransform));

        public static readonly StyledProperty<bool> UseRenderTransformProperty =
            AvaloniaProperty.Register<LayoutTransformControl, bool>(nameof(UseRenderTransform));

        private const double AcceptableDelta = 0.0001;
        private const int DecimalsAfterRound = 8;

        private Size _childActualSize;
        private readonly MatrixTransform _matrixTransform = new();
        private Matrix _transformation = Matrix.Identity;

        static LayoutTransformControl()
        {
            ClipToBoundsProperty.OverrideDefaultValue<LayoutTransformControl>(true);
            LayoutTransformProperty.Changed.AddClassHandler<LayoutTransformControl>((x, e) => x.OnLayoutTransformChanged(e));
            ChildProperty.Changed.AddClassHandler<LayoutTransformControl>((x, _) => x.OnChildChanged());
            UseRenderTransformProperty.Changed.AddClassHandler<LayoutTransformControl>((x, e) => x.OnUseRenderTransformPropertyChanged(e));
            RenderTransformProperty.Changed.AddClassHandler<LayoutTransformControl>((x, _) =>
            {
                if (x.UseRenderTransform)
                    x.LayoutTransform = x.RenderTransform;
            });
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

        protected override Size ArrangeOverride(Size finalSize)
        {
            if (TransformRoot == null || LayoutTransform == null)
            {
                if (UseRenderTransform)
                    SetCurrentValue(LayoutTransformProperty, RenderTransform);
                return base.ArrangeOverride(finalSize);
            }

            Size finalSizeTransformed = ComputeLargestTransformedSize(finalSize);
            if (IsSizeSmaller(finalSizeTransformed, TransformRoot.DesiredSize))
                finalSizeTransformed = TransformRoot.DesiredSize;

            Rect transformedRect = new Rect(0, 0, finalSizeTransformed.Width, finalSizeTransformed.Height).TransformToAABB(_transformation);
            Rect finalRect = new Rect(
                -transformedRect.X + ((finalSize.Width - transformedRect.Width) / 2),
                -transformedRect.Y + ((finalSize.Height - transformedRect.Height) / 2),
                finalSizeTransformed.Width,
                finalSizeTransformed.Height);

            TransformRoot.Arrange(finalRect);
            Size arrangedSize = TransformRoot.Bounds.Size;
            if (!IsSizeSmaller(finalSizeTransformed, arrangedSize) || _childActualSize != default)
                _childActualSize = default;

            return finalSize;
        }

        protected override Size MeasureOverride(Size availableSize)
        {
            if (TransformRoot == null || LayoutTransform == null)
                return base.MeasureOverride(availableSize);

            Size measureSize = _childActualSize == default
                ? ComputeLargestTransformedSize(availableSize)
                : _childActualSize;

            TransformRoot.Measure(measureSize);
            var desiredSize = TransformRoot.DesiredSize;
            Rect transformedDesiredRect = new Rect(0, 0, desiredSize.Width, desiredSize.Height).TransformToAABB(_transformation);
            return new Size(transformedDesiredRect.Width, transformedDesiredRect.Height);
        }

        protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnAttachedToVisualTree(e);
            SubscribeLayoutTransform(LayoutTransform as Transform);
            ApplyLayoutTransform();
        }

        protected override void OnDetachedFromVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnDetachedFromVisualTree(e);
            UnsubscribeLayoutTransform(LayoutTransform as Transform);
        }

        private void OnUseRenderTransformPropertyChanged(AvaloniaPropertyChangedEventArgs e)
        {
            var shouldUse = e.NewValue is bool b && b;
            if (shouldUse)
            {
                LayoutTransform = RenderTransform;
            }
            else
            {
                ClearValue(LayoutTransformProperty);
            }
        }

        private void OnChildChanged()
        {
            if (TransformRoot != null)
            {
                TransformRoot.RenderTransform = _matrixTransform;
                TransformRoot.RenderTransformOrigin = new RelativePoint(0, 0, RelativeUnit.Absolute);
            }
            ApplyLayoutTransform();
        }

        private static bool IsSizeSmaller(Size a, Size b)
            => (a.Width + AcceptableDelta < b.Width) || (a.Height + AcceptableDelta < b.Height);

        private static Matrix RoundMatrix(Matrix matrix, int decimals)
            => new(
                Math.Round(matrix.M11, decimals),
                Math.Round(matrix.M12, decimals),
                Math.Round(matrix.M21, decimals),
                Math.Round(matrix.M22, decimals),
                matrix.M31,
                matrix.M32);

        private void ApplyLayoutTransform()
        {
            var matrix = LayoutTransform is null
                ? Matrix.Identity
                : RoundMatrix(LayoutTransform.Value, DecimalsAfterRound);

            if (_transformation == matrix)
                return;

            _transformation = matrix;
            _matrixTransform.Matrix = matrix;
            InvalidateMeasure();
        }

        private Size ComputeLargestTransformedSize(Size arrangeBounds)
        {
            Size computedSize;

            bool infiniteWidth = double.IsInfinity(arrangeBounds.Width);
            if (infiniteWidth)
                arrangeBounds = arrangeBounds.WithWidth(arrangeBounds.Height);
            bool infiniteHeight = double.IsInfinity(arrangeBounds.Height);
            if (infiniteHeight)
                arrangeBounds = arrangeBounds.WithHeight(arrangeBounds.Width);

            double a = _transformation.M11;
            double b = _transformation.M12;
            double c = _transformation.M21;
            double d = _transformation.M22;

            double maxWidthFromWidth = Math.Abs(arrangeBounds.Width / a);
            double maxHeightFromWidth = Math.Abs(arrangeBounds.Width / c);
            double maxWidthFromHeight = Math.Abs(arrangeBounds.Height / b);
            double maxHeightFromHeight = Math.Abs(arrangeBounds.Height / d);

            double idealWidthFromWidth = maxWidthFromWidth / 2;
            double idealHeightFromWidth = maxHeightFromWidth / 2;
            double idealWidthFromHeight = maxWidthFromHeight / 2;
            double idealHeightFromHeight = maxHeightFromHeight / 2;

            double slopeFromWidth = -(maxHeightFromWidth / maxWidthFromWidth);
            double slopeFromHeight = -(maxHeightFromHeight / maxWidthFromHeight);

            if (0 == arrangeBounds.Width || 0 == arrangeBounds.Height)
            {
                computedSize = new Size(arrangeBounds.Width, arrangeBounds.Height);
            }
            else if (infiniteWidth && infiniteHeight)
            {
                computedSize = new Size(double.PositiveInfinity, double.PositiveInfinity);
            }
            else if (!_transformation.HasInverse)
            {
                computedSize = new Size(0, 0);
            }
            else if (0 == b || 0 == c)
            {
                double maxHeight = infiniteHeight ? double.PositiveInfinity : maxHeightFromHeight;
                double maxWidth = infiniteWidth ? double.PositiveInfinity : maxWidthFromWidth;
                if (0 == b && 0 == c)
                    computedSize = new Size(maxWidth, maxHeight);
                else if (0 == b)
                {
                    double computedHeight = Math.Min(idealHeightFromWidth, maxHeight);
                    computedSize = new Size(maxWidth - Math.Abs((c * computedHeight) / a), computedHeight);
                }
                else
                {
                    double computedWidth = Math.Min(idealWidthFromHeight, maxWidth);
                    computedSize = new Size(computedWidth, maxHeight - Math.Abs((b * computedWidth) / d));
                }
            }
            else if (0 == a || 0 == d)
            {
                double maxWidth = infiniteHeight ? double.PositiveInfinity : maxWidthFromHeight;
                double maxHeight = infiniteWidth ? double.PositiveInfinity : maxHeightFromWidth;
                if (0 == a && 0 == d)
                    computedSize = new Size(maxWidth, maxHeight);
                else if (0 == a)
                {
                    double computedHeight = Math.Min(idealHeightFromHeight, maxHeight);
                    computedSize = new Size(maxWidth - Math.Abs((d * computedHeight) / b), computedHeight);
                }
                else
                {
                    double computedWidth = Math.Min(idealWidthFromWidth, maxWidth);
                    computedSize = new Size(computedWidth, maxHeight - Math.Abs((a * computedWidth) / c));
                }
            }
            else if (idealHeightFromWidth <= ((slopeFromHeight * idealWidthFromWidth) + maxHeightFromHeight))
            {
                computedSize = new Size(idealWidthFromWidth, idealHeightFromWidth);
            }
            else if (idealHeightFromHeight <= ((slopeFromWidth * idealWidthFromHeight) + maxHeightFromWidth))
            {
                computedSize = new Size(idealWidthFromHeight, idealHeightFromHeight);
            }
            else
            {
                double computedWidth = (maxHeightFromHeight - maxHeightFromWidth) / (slopeFromWidth - slopeFromHeight);
                computedSize = new Size(computedWidth, (slopeFromWidth * computedWidth) + maxHeightFromWidth);
            }

            return computedSize;
        }

        private void OnLayoutTransformChanged(AvaloniaPropertyChangedEventArgs e)
        {
            if (VisualRoot != null)
            {
                UnsubscribeLayoutTransform(e.OldValue as Transform);
                SubscribeLayoutTransform(e.NewValue as Transform);
            }
            ApplyLayoutTransform();
        }

        private void OnTransformChanged(object? sender, EventArgs e) => ApplyLayoutTransform();
        private void SubscribeLayoutTransform(Transform? transform) { if (transform != null) transform.Changed += OnTransformChanged; }
        private void UnsubscribeLayoutTransform(Transform? transform) { if (transform != null) transform.Changed -= OnTransformChanged; }
    }

    public partial class RelativePanel
    {
        private readonly Graph _childGraph = new();

        private Layoutable? GetDependencyElement(AvaloniaProperty property, AvaloniaObject child)
        {
            var dependency = child.GetValue(property);
            if (dependency is Layoutable layoutable)
            {
                if (Children.Contains(layoutable))
                    return layoutable;
                throw new ArgumentException($"RelativePanel error: Element does not exist in the current context: {property.Name}");
            }
            if (dependency is string name)
            {
                foreach (var ch in Children)
                    if (string.Equals(ch.Name, name, StringComparison.Ordinal))
                        return ch;
            }
            return null;
        }

        protected override Size MeasureOverride(Size availableSize)
        {
            _childGraph.Clear();
            foreach (var child in Children)
            {
                var node = _childGraph.AddNode(child);
                node.AlignLeftWithNode = _childGraph.AddLink(node, GetDependencyElement(AlignLeftWithProperty, child));
                node.AlignTopWithNode = _childGraph.AddLink(node, GetDependencyElement(AlignTopWithProperty, child));
                node.AlignRightWithNode = _childGraph.AddLink(node, GetDependencyElement(AlignRightWithProperty, child));
                node.AlignBottomWithNode = _childGraph.AddLink(node, GetDependencyElement(AlignBottomWithProperty, child));

                node.LeftOfNode = _childGraph.AddLink(node, GetDependencyElement(LeftOfProperty, child));
                node.AboveNode = _childGraph.AddLink(node, GetDependencyElement(AboveProperty, child));
                node.RightOfNode = _childGraph.AddLink(node, GetDependencyElement(RightOfProperty, child));
                node.BelowNode = _childGraph.AddLink(node, GetDependencyElement(BelowProperty, child));

                node.AlignHorizontalCenterWith = _childGraph.AddLink(node, GetDependencyElement(AlignHorizontalCenterWithProperty, child));
                node.AlignVerticalCenterWith = _childGraph.AddLink(node, GetDependencyElement(AlignVerticalCenterWithProperty, child));
            }

            _childGraph.Measure(availableSize);
            _childGraph.Reset(false);
            var calcWidth = double.IsNaN(Width) && HorizontalAlignment != HorizontalAlignment.Stretch;
            var calcHeight = double.IsNaN(Height) && VerticalAlignment != VerticalAlignment.Stretch;

            var boundingSize = _childGraph.GetBoundingSize(calcWidth, calcHeight);
            _childGraph.Reset();
            _childGraph.Measure(boundingSize);
            return boundingSize;
        }

        protected override Size ArrangeOverride(Size arrangeSize)
        {
            foreach (var node in _childGraph.GetNodes())
                node.Arrange(arrangeSize);
            return arrangeSize;
        }

        private sealed class GraphNode
        {
            public bool Measured { get; set; }
            public Layoutable Element { get; }
            private bool HorizontalOffsetFlag { get; set; }
            private bool VerticalOffsetFlag { get; set; }
            private Size BoundingSize { get; set; }
            public Size OriginDesiredSize { get; set; }
            public double Left { get; set; } = double.NaN;
            public double Top { get; set; } = double.NaN;
            public double Right { get; set; } = double.NaN;
            public double Bottom { get; set; } = double.NaN;
            public HashSet<GraphNode> OutgoingNodes { get; } = new();
            public GraphNode? AlignLeftWithNode { get; set; }
            public GraphNode? AlignTopWithNode { get; set; }
            public GraphNode? AlignRightWithNode { get; set; }
            public GraphNode? AlignBottomWithNode { get; set; }
            public GraphNode? LeftOfNode { get; set; }
            public GraphNode? AboveNode { get; set; }
            public GraphNode? RightOfNode { get; set; }
            public GraphNode? BelowNode { get; set; }
            public GraphNode? AlignHorizontalCenterWith { get; set; }
            public GraphNode? AlignVerticalCenterWith { get; set; }

            public GraphNode(Layoutable element) => Element = element;

            public void Arrange(Size arrangeSize)
                => Element.Arrange(new Rect(Left, Top, Math.Max(arrangeSize.Width - Left - Right, 0), Math.Max(arrangeSize.Height - Top - Bottom, 0)));

            public void Reset(bool clearPos)
            {
                if (clearPos)
                {
                    Left = double.NaN;
                    Top = double.NaN;
                    Right = double.NaN;
                    Bottom = double.NaN;
                }
                Measured = false;
            }

            public Size GetBoundingSize()
            {
                if (Left < 0 || Top < 0) return default;
                if (Measured) return BoundingSize;
                if (OutgoingNodes.Count == 0)
                {
                    BoundingSize = Element.DesiredSize;
                    Measured = true;
                }
                else
                {
                    BoundingSize = GetBoundingSize(this, Element.DesiredSize, OutgoingNodes);
                    Measured = true;
                }
                return BoundingSize;
            }

            private static Size GetBoundingSize(GraphNode prevNode, Size prevSize, IEnumerable<GraphNode> nodes)
            {
                foreach (var node in nodes)
                {
                    if (node.Measured || node.OutgoingNodes.Count == 0)
                    {
                        var nodeSize = node.Measured ? node.BoundingSize : node.GetBoundingSize();
                        if ((prevNode.LeftOfNode != null && prevNode.LeftOfNode == node) ||
                            (prevNode.RightOfNode != null && prevNode.RightOfNode == node))
                        {
                            prevSize = prevSize.WithWidth(prevSize.Width + nodeSize.Width);
                            if (GetAlignHorizontalCenterWithPanel(node.Element) || node.HorizontalOffsetFlag)
                            {
                                prevSize = prevSize.WithWidth(prevSize.Width + prevNode.OriginDesiredSize.Width);
                                prevNode.HorizontalOffsetFlag = true;
                            }
                            if (node.VerticalOffsetFlag)
                                prevNode.VerticalOffsetFlag = true;
                        }
                        if ((prevNode.AboveNode != null && prevNode.AboveNode == node) ||
                            (prevNode.BelowNode != null && prevNode.BelowNode == node))
                        {
                            prevSize = prevSize.WithHeight(prevSize.Height + nodeSize.Height);
                            if (GetAlignVerticalCenterWithPanel(node.Element) || node.VerticalOffsetFlag)
                            {
                                prevSize = prevSize.WithHeight(prevSize.Height + prevNode.OriginDesiredSize.Height);
                                prevNode.VerticalOffsetFlag = true;
                            }
                            if (node.HorizontalOffsetFlag)
                                prevNode.HorizontalOffsetFlag = true;
                        }
                    }
                    else
                    {
                        var chainSize = node.GetBoundingSize();
                        if ((prevNode.LeftOfNode != null && prevNode.LeftOfNode == node) ||
                            (prevNode.RightOfNode != null && prevNode.RightOfNode == node))
                        {
                            prevSize = prevSize.WithWidth(prevSize.Width + chainSize.Width);
                        }
                        if ((prevNode.AboveNode != null && prevNode.AboveNode == node) ||
                            (prevNode.BelowNode != null && prevNode.BelowNode == node))
                        {
                            prevSize = prevSize.WithHeight(prevSize.Height + chainSize.Height);
                        }
                    }
                }
                return prevSize;
            }
        }

        private sealed class Graph
        {
            private readonly Dictionary<AvaloniaObject, GraphNode> _nodeDic = new();
            private Size AvailableSize { get; set; }

            public IEnumerable<GraphNode> GetNodes() => _nodeDic.Values;
            public void Clear() { AvailableSize = default; _nodeDic.Clear(); }
            public void Reset(bool clearPos = true) { foreach (var n in _nodeDic.Values) n.Reset(clearPos); }

            public GraphNode? AddLink(GraphNode from, Layoutable? to)
            {
                if (to == null) return null;
                if (!_nodeDic.TryGetValue(to, out var nodeTo))
                {
                    nodeTo = new GraphNode(to);
                    _nodeDic[to] = nodeTo;
                }
                from.OutgoingNodes.Add(nodeTo);
                return nodeTo;
            }

            public GraphNode AddNode(Layoutable value)
            {
                if (!_nodeDic.TryGetValue(value, out var node))
                {
                    node = new GraphNode(value);
                    _nodeDic.Add(value, node);
                }
                return node;
            }

            public void Measure(Size availableSize)
            {
                AvailableSize = availableSize;
                Measure(_nodeDic.Values, null);
            }

            private void Measure(IEnumerable<GraphNode> nodes, HashSet<AvaloniaObject>? set)
            {
                set ??= new HashSet<AvaloniaObject>();
                foreach (var node in nodes)
                {
                    if (!node.Measured && node.OutgoingNodes.Count == 0)
                    {
                        MeasureChild(node);
                        continue;
                    }
                    if (node.OutgoingNodes.All(item => item.Measured))
                    {
                        MeasureChild(node);
                        continue;
                    }
                    if (!set.Add(node.Element))
                        throw new Exception("RelativePanel error: Circular dependency detected. Layout could not complete.");
                    Measure(node.OutgoingNodes, set);
                    if (!node.Measured)
                        MeasureChild(node);
                }
            }

            private void MeasureChild(GraphNode node)
            {
                var child = node.Element;
                child.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
                node.OriginDesiredSize = child.DesiredSize;

                if (GetAlignLeftWithPanel(child)) node.Left = 0;
                if (GetAlignTopWithPanel(child)) node.Top = 0;
                if (GetAlignRightWithPanel(child)) node.Right = 0;
                if (GetAlignBottomWithPanel(child)) node.Bottom = 0;

                if (node.AlignLeftWithNode != null)
                    node.Left = double.IsNaN(node.Left) ? node.AlignLeftWithNode.Left : node.AlignLeftWithNode.Left * 0.5;
                if (node.AlignTopWithNode != null)
                    node.Top = double.IsNaN(node.Top) ? node.AlignTopWithNode.Top : node.AlignTopWithNode.Top * 0.5;
                if (node.AlignRightWithNode != null)
                    node.Right = double.IsNaN(node.Right) ? node.AlignRightWithNode.Right : node.AlignRightWithNode.Right * 0.5;
                if (node.AlignBottomWithNode != null)
                    node.Bottom = double.IsNaN(node.Bottom) ? node.AlignBottomWithNode.Bottom : node.AlignBottomWithNode.Bottom * 0.5;

                if (node.BelowNode != null && double.IsNaN(node.Top))
                    node.Top = AvailableSize.Height - node.BelowNode.Bottom;
                if (node.RightOfNode != null && double.IsNaN(node.Left))
                    node.Left = AvailableSize.Width - node.RightOfNode.Right;

                var availableHeight = double.IsInfinity(AvailableSize.Height)
                    ? AvailableSize.Height
                    : AvailableSize.Height - node.Top - node.Bottom;
                if (double.IsNaN(availableHeight))
                {
                    availableHeight = AvailableSize.Height;
                    if (!double.IsNaN(node.Top) && double.IsNaN(node.Bottom)) availableHeight -= node.Top;
                    else if (double.IsNaN(node.Top) && !double.IsNaN(node.Bottom)) availableHeight -= node.Bottom;
                }

                var availableWidth = double.IsInfinity(AvailableSize.Width)
                    ? AvailableSize.Width
                    : AvailableSize.Width - node.Left - node.Right;
                if (double.IsNaN(availableWidth))
                {
                    availableWidth = AvailableSize.Width;
                    if (!double.IsNaN(node.Left) && double.IsNaN(node.Right)) availableWidth -= node.Left;
                    else if (double.IsNaN(node.Left) && !double.IsNaN(node.Right)) availableWidth -= node.Right;
                }

                child.Measure(new Size(Math.Max(availableWidth, 0), Math.Max(availableHeight, 0)));
                var childSize = child.DesiredSize;

                if (node.LeftOfNode != null && double.IsNaN(node.Left))
                    node.Left = node.LeftOfNode.Left - childSize.Width;
                if (node.AboveNode != null && double.IsNaN(node.Top))
                    node.Top = node.AboveNode.Top - childSize.Height;
                if (node.RightOfNode != null && double.IsNaN(node.Right))
                    node.Right = node.RightOfNode.Right - childSize.Width;
                if (node.BelowNode != null && double.IsNaN(node.Bottom))
                    node.Bottom = node.BelowNode.Bottom - childSize.Height;

                if (node.AlignHorizontalCenterWith != null)
                {
                    var halfWidthLeft = (AvailableSize.Width + node.AlignHorizontalCenterWith.Left - node.AlignHorizontalCenterWith.Right - childSize.Width) * 0.5;
                    var halfWidthRight = (AvailableSize.Width - node.AlignHorizontalCenterWith.Left + node.AlignHorizontalCenterWith.Right - childSize.Width) * 0.5;
                    node.Left = double.IsNaN(node.Left) ? halfWidthLeft : (node.Left + halfWidthLeft) * 0.5;
                    node.Right = double.IsNaN(node.Right) ? halfWidthRight : (node.Right + halfWidthRight) * 0.5;
                }
                if (node.AlignVerticalCenterWith != null)
                {
                    var halfHeightTop = (AvailableSize.Height + node.AlignVerticalCenterWith.Top - node.AlignVerticalCenterWith.Bottom - childSize.Height) * 0.5;
                    var halfHeightBottom = (AvailableSize.Height - node.AlignVerticalCenterWith.Top + node.AlignVerticalCenterWith.Bottom - childSize.Height) * 0.5;
                    node.Top = double.IsNaN(node.Top) ? halfHeightTop : (node.Top + halfHeightTop) * 0.5;
                    node.Bottom = double.IsNaN(node.Bottom) ? halfHeightBottom : (node.Bottom + halfHeightBottom) * 0.5;
                }
                if (GetAlignHorizontalCenterWithPanel(child))
                {
                    var halfSubWidth = (AvailableSize.Width - childSize.Width) * 0.5;
                    node.Left = double.IsNaN(node.Left) ? halfSubWidth : (node.Left + halfSubWidth) * 0.5;
                    node.Right = double.IsNaN(node.Right) ? halfSubWidth : (node.Right + halfSubWidth) * 0.5;
                }
                if (GetAlignVerticalCenterWithPanel(child))
                {
                    var halfSubHeight = (AvailableSize.Height - childSize.Height) * 0.5;
                    node.Top = double.IsNaN(node.Top) ? halfSubHeight : (node.Top + halfSubHeight) * 0.5;
                    node.Bottom = double.IsNaN(node.Bottom) ? halfSubHeight : (node.Bottom + halfSubHeight) * 0.5;
                }

                if (double.IsNaN(node.Left))
                {
                    if (!double.IsNaN(node.Right))
                        node.Left = AvailableSize.Width - node.Right - childSize.Width;
                    else
                    {
                        node.Left = 0;
                        node.Right = AvailableSize.Width - childSize.Width;
                    }
                }
                else if (double.IsNaN(node.Right))
                {
                    node.Right = AvailableSize.Width - node.Left - childSize.Width;
                }

                if (double.IsNaN(node.Top))
                {
                    if (!double.IsNaN(node.Bottom))
                        node.Top = AvailableSize.Height - node.Bottom - childSize.Height;
                    else
                    {
                        node.Top = 0;
                        node.Bottom = AvailableSize.Height - childSize.Height;
                    }
                }
                else if (double.IsNaN(node.Bottom))
                {
                    node.Bottom = AvailableSize.Height - node.Top - childSize.Height;
                }

                node.Measured = true;
            }

            public Size GetBoundingSize(bool calcWidth, bool calcHeight)
            {
                var boundingSize = new Size();
                foreach (var node in _nodeDic.Values)
                {
                    var size = node.GetBoundingSize();
                    boundingSize = boundingSize.WithWidth(Math.Max(boundingSize.Width, size.Width));
                    boundingSize = boundingSize.WithHeight(Math.Max(boundingSize.Height, size.Height));
                }

                var availableWidth = double.IsInfinity(AvailableSize.Width) ? boundingSize.Width : AvailableSize.Width;
                var availableHeight = double.IsInfinity(AvailableSize.Height) ? boundingSize.Height : AvailableSize.Height;

                boundingSize = boundingSize.WithWidth(calcWidth ? boundingSize.Width : availableWidth);
                boundingSize = boundingSize.WithHeight(calcHeight ? boundingSize.Height : availableHeight);
                return boundingSize;
            }
        }
    }

    public partial class SplitView
    {
        private SplitViewTemplateSettings? _templateSettings;
        private bool _isPaneOpenInternal;
        private bool _inPaneOpenChange;
        private TopLevel? _attachedTopLevel;

        static SplitView()
        {
            PointerReleasedEvent.AddClassHandler<SplitView>((x, e) => x.OnSplitViewPointerReleased(e));
        }

        public SplitView()
        {
            _templateSettings = new SplitViewTemplateSettings();
            UpdatePseudoClasses();
            UpdateTemplateSettings();
        }

        public SplitViewTemplateSettings TemplateSettings => _templateSettings ??= new SplitViewTemplateSettings();

        protected virtual bool OnCoerceIsPaneOpen(bool value)
        {
            if (value == _isPaneOpenInternal) return value;
            if (value)
            {
                var args = new CancelRoutedEventArgs(PaneOpeningEvent, this);
                OnPaneOpening(args);
                RaiseEvent(args);
                if (args.Cancel) return false;
            }
            else
            {
                var args = new CancelRoutedEventArgs(PaneClosingEvent, this);
                OnPaneClosing(args);
                RaiseEvent(args);
                if (args.Cancel) return true;
            }
            return value;
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == IsPaneOpenProperty && !_inPaneOpenChange)
            {
                bool requested = change.NewValue is bool b && b;
                bool coerced = OnCoerceIsPaneOpen(requested);
                if (coerced != requested)
                {
                    _inPaneOpenChange = true;
                    try { SetCurrentValue(IsPaneOpenProperty, coerced); }
                    finally { _inPaneOpenChange = false; }
                    return;
                }
                _isPaneOpenInternal = coerced;
                UpdatePseudoClasses();
                UpdateTemplateSettings();
                var doneArgs = new RoutedEventArgs(coerced ? PaneOpenedEvent : PaneClosedEvent, this);
                if (coerced) OnPaneOpened(doneArgs);
                else OnPaneClosed(doneArgs);
                RaiseEvent(doneArgs);
            }
            else if (change.Property == PaneProperty)
            {
                if (change.OldValue is ILogical oldLogical) LogicalChildren.Remove(oldLogical);
                if (change.OldValue is Visual oldVisual) VisualChildren.Remove(oldVisual);
                if (change.NewValue is ILogical newLogical && !LogicalChildren.Contains(newLogical)) LogicalChildren.Add(newLogical);
                if (change.NewValue is Visual newVisual && newVisual.VisualParent == null) VisualChildren.Add(newVisual);
            }
            else if (change.Property == DisplayModeProperty || change.Property == CompactPaneLengthProperty ||
                     change.Property == OpenPaneLengthProperty || change.Property == PanePlacementProperty)
            {
                UpdatePseudoClasses();
                UpdateTemplateSettings();
            }
        }

        private bool IsLightDismissableMode => DisplayMode == SplitViewDisplayMode.Overlay || DisplayMode == SplitViewDisplayMode.CompactOverlay;

        private void OnSplitViewPointerReleased(PointerReleasedEventArgs e)
        {
            if (IsPaneOpen && IsLightDismissableMode && !e.Handled)
            {
                if (Pane is Visual pane)
                {
                    var p = e.GetPosition(this);
                    double paneLen = OpenPaneLength;
                    bool overPane = PanePlacement switch
                    {
                        SplitViewPanePlacement.Left => p.X >= 0 && p.X <= paneLen,
                        SplitViewPanePlacement.Right => Bounds.Width > 0 && p.X >= Bounds.Width - paneLen,
                        SplitViewPanePlacement.Top => p.Y >= 0 && p.Y <= paneLen,
                        SplitViewPanePlacement.Bottom => Bounds.Height > 0 && p.Y >= Bounds.Height - paneLen,
                        _ => false,
                    };
                    if (overPane) return;
                }
                IsPaneOpen = false;
                e.Handled = true;
            }
        }

        protected override void OnKeyDown(KeyEventArgs e)
        {
            base.OnKeyDown(e);
            if (!e.Handled && e.Key == Key.Escape && IsPaneOpen && IsLightDismissableMode)
            {
                IsPaneOpen = false;
                e.Handled = true;
            }
        }

        protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnAttachedToVisualTree(e);
            UpdatePseudoClasses();
            UpdateTemplateSettings();
            _attachedTopLevel = TopLevel.GetTopLevel(this);
            if (_attachedTopLevel != null)
                _attachedTopLevel.BackRequested += OnTopLevelBackRequested;
        }

        protected override void OnDetachedFromVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnDetachedFromVisualTree(e);
            if (_attachedTopLevel != null)
            {
                _attachedTopLevel.BackRequested -= OnTopLevelBackRequested;
                _attachedTopLevel = null;
            }
        }

        private void OnTopLevelBackRequested(object? sender, RoutedEventArgs e)
        {
            if (!e.Handled && IsPaneOpen && IsLightDismissableMode)
            {
                IsPaneOpen = false;
                e.Handled = true;
            }
        }

        private void UpdatePseudoClasses()
        {
            bool open = _isPaneOpenInternal;
            PseudoClasses.Set(":open", open);
            PseudoClasses.Set(":closed", !open);
            var mode = DisplayMode;
            PseudoClasses.Set(":overlay", mode == SplitViewDisplayMode.Overlay);
            PseudoClasses.Set(":inline", mode == SplitViewDisplayMode.Inline);
            PseudoClasses.Set(":compactoverlay", mode == SplitViewDisplayMode.CompactOverlay);
            PseudoClasses.Set(":compactinline", mode == SplitViewDisplayMode.CompactInline);
            var place = PanePlacement;
            PseudoClasses.Set(":left", place == SplitViewPanePlacement.Left);
            PseudoClasses.Set(":right", place == SplitViewPanePlacement.Right);
            PseudoClasses.Set(":top", place == SplitViewPanePlacement.Top);
            PseudoClasses.Set(":bottom", place == SplitViewPanePlacement.Bottom);
        }

        private void UpdateTemplateSettings()
        {
            var ts = TemplateSettings;
            double compact = CompactPaneLength;
            var mode = DisplayMode;
            double closedW = (mode == SplitViewDisplayMode.CompactOverlay || mode == SplitViewDisplayMode.CompactInline) ? compact : 0;
            GridLength colLen = mode switch
            {
                SplitViewDisplayMode.Overlay => new GridLength(0),
                SplitViewDisplayMode.CompactOverlay => new GridLength(compact),
                SplitViewDisplayMode.Inline or SplitViewDisplayMode.CompactInline => GridLength.Auto,
                _ => new GridLength(0),
            };
            ts.Update(closedW, closedW, colLen, colLen);
        }
    }

    public partial class PipsPager
    {
        private PipsPagerTemplateSettings? _templateSettings;
        private Button? _prevButton;
        private Button? _nextButton;
        private ListBox? _pipsList;
        private bool _updatingIndex;

        public PipsPager()
        {
            _templateSettings = new PipsPagerTemplateSettings();
            UpdatePseudoClasses();
        }

        public PipsPagerTemplateSettings TemplateSettings => _templateSettings ??= new PipsPagerTemplateSettings();

        protected override void OnApplyTemplate(TemplateAppliedEventArgs e)
        {
            base.OnApplyTemplate(e);
            if (_prevButton != null) _prevButton.Click -= OnPrevClick;
            if (_nextButton != null) _nextButton.Click -= OnNextClick;

            _prevButton = e.NameScope.Find<Button>("PART_PreviousButton");
            _nextButton = e.NameScope.Find<Button>("PART_NextButton");
            _pipsList = e.NameScope.Find<ListBox>("PART_PipsPagerList");

            if (_prevButton != null) _prevButton.Click += OnPrevClick;
            if (_nextButton != null) _nextButton.Click += OnNextClick;

            UpdateButtons();
            UpdatePagerSize();
            UpdatePseudoClasses();
        }

        private void OnPrevClick(object? sender, RoutedEventArgs e)
        {
            if (SelectedPageIndex > 0) SelectedPageIndex--;
        }

        private void OnNextClick(object? sender, RoutedEventArgs e)
        {
            if (SelectedPageIndex < NumberOfPages - 1) SelectedPageIndex++;
        }

        protected override void OnKeyDown(KeyEventArgs e)
        {
            base.OnKeyDown(e);
            if (e.Handled || NumberOfPages <= 0) return;
            bool vert = Orientation == Orientation.Vertical;
            if ((!vert && e.Key == Key.Left) || (vert && e.Key == Key.Up))
            {
                if (SelectedPageIndex > 0) SelectedPageIndex--;
                e.Handled = true;
            }
            else if ((!vert && e.Key == Key.Right) || (vert && e.Key == Key.Down))
            {
                if (SelectedPageIndex < NumberOfPages - 1) SelectedPageIndex++;
                e.Handled = true;
            }
            else if (e.Key == Key.Home)
            {
                SelectedPageIndex = 0;
                e.Handled = true;
            }
            else if (e.Key == Key.End)
            {
                SelectedPageIndex = Math.Max(0, NumberOfPages - 1);
                e.Handled = true;
            }
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == NumberOfPagesProperty)
            {
                int n = NumberOfPages;
                if (n < 0)
                {
                    SetCurrentValue(NumberOfPagesProperty, 0);
                    return;
                }
                UpdatePipsCollection(n);
                ClampSelectedPageIndex();
                UpdateButtons();
                UpdatePagerSize();
                UpdatePseudoClasses();
            }
            else if (change.Property == SelectedPageIndexProperty && !_updatingIndex)
            {
                int oldIdx = change.OldValue is int oi ? oi : 0;
                int req = change.NewValue is int ni ? ni : 0;
                int clamped = ClampIndex(req);
                if (clamped != req)
                {
                    _updatingIndex = true;
                    try { SetCurrentValue(SelectedPageIndexProperty, clamped); }
                    finally { _updatingIndex = false; }
                }
                UpdateButtons();
                UpdatePseudoClasses();
                if (clamped != oldIdx)
                    RaiseEvent(new PipsPagerSelectedIndexChangedEventArgs(oldIdx, clamped) { Source = this });
            }
            else if (change.Property == MaxVisiblePipsProperty || change.Property == OrientationProperty ||
                     change.Property == IsPreviousButtonVisibleProperty || change.Property == IsNextButtonVisibleProperty)
            {
                UpdateButtons();
                UpdatePagerSize();
                UpdatePseudoClasses();
            }
        }

        private int ClampIndex(int idx)
        {
            int n = NumberOfPages;
            if (n <= 0) return 0;
            return Math.Clamp(idx, 0, n - 1);
        }

        private void ClampSelectedPageIndex()
        {
            int clamped = ClampIndex(SelectedPageIndex);
            if (clamped != SelectedPageIndex)
                SelectedPageIndex = clamped;
        }

        private void UpdatePipsCollection(int count)
        {
            var pips = TemplateSettings.Pips;
            pips.Clear();
            for (int i = 1; i <= count; i++)
                pips.Add(i);
        }

        private void UpdateButtons()
        {
            int n = NumberOfPages;
            int idx = SelectedPageIndex;
            if (_prevButton != null)
            {
                _prevButton.IsVisible = IsPreviousButtonVisible && n > 1;
                _prevButton.IsEnabled = idx > 0;
            }
            if (_nextButton != null)
            {
                _nextButton.IsVisible = IsNextButtonVisible && n > 1;
                _nextButton.IsEnabled = idx < n - 1;
            }
        }

        private void UpdatePagerSize()
        {
            if (_pipsList == null) return;
            int visible = Math.Min(Math.Max(0, NumberOfPages), Math.Max(0, MaxVisiblePips));
            double pipSize = 12.0;
            if (Orientation == Orientation.Horizontal)
            {
                _pipsList.Width = visible * pipSize;
                _pipsList.Height = double.NaN;
            }
            else
            {
                _pipsList.Height = visible * pipSize;
                _pipsList.Width = double.NaN;
            }
            if (NumberOfPages <= MaxVisiblePips && _pipsList.Scroll is ScrollViewer sv)
            {
                sv.Offset = default;
            }
        }

        private void UpdatePseudoClasses()
        {
            int n = NumberOfPages;
            int idx = SelectedPageIndex;
            PseudoClasses.Set(":first-page", n > 0 && idx == 0);
            PseudoClasses.Set(":last-page", n > 0 && idx >= n - 1);
            PseudoClasses.Set(":horizontal", Orientation == Orientation.Horizontal);
            PseudoClasses.Set(":vertical", Orientation == Orientation.Vertical);
        }
    }
}

namespace Avalonia.Controls.Primitives
{
    public partial class PipsPagerTemplateSettings
    {
        private readonly AvaloniaList<int> _pips = new();
        public AvaloniaList<int> Pips => _pips;
    }

    public partial class SplitViewTemplateSettings
    {
        internal void Update(double closedW, double closedH, GridLength colLen, GridLength rowLen)
        {
            SetValue(ClosedPaneWidthProperty, closedW);
            SetValue(ClosedPaneHeightProperty, closedH);
            SetValue(PaneColumnGridLengthProperty, colLen);
            SetValue(PaneRowGridLengthProperty, rowLen);
        }
    }

    public partial class UniformGrid
    {
        private void ResolveDimensions(out int rows, out int cols, out int firstCol)
        {
            int visible = 0;
            var children = Children;
            for (int i = 0; i < children.Count; i++)
                if (children[i].IsVisible) visible++;

            rows = Rows;
            cols = Columns;
            firstCol = rows == 0 ? Math.Max(0, FirstColumn) : 0;
            if (cols > 0 && firstCol >= cols) firstCol = 0;

            if (rows == 0 && cols == 0)
            {
                int total = visible + firstCol;
                int sq = (int)Math.Ceiling(Math.Sqrt(Math.Max(1, total)));
                rows = sq;
                cols = sq;
            }
            else if (rows == 0)
            {
                rows = (visible + firstCol + cols - 1) / cols;
            }
            else if (cols == 0)
            {
                cols = (visible + rows - 1) / rows;
            }
            rows = Math.Max(1, rows);
            cols = Math.Max(1, cols);
        }

        protected override Size MeasureOverride(Size availableSize)
        {
            ResolveDimensions(out int rows, out int cols, out _);
            double colSpace = ColumnSpacing;
            double rowSpace = RowSpacing;
            double totalColSpace = colSpace * Math.Max(0, cols - 1);
            double totalRowSpace = rowSpace * Math.Max(0, rows - 1);

            double cellAvailW = double.IsInfinity(availableSize.Width)
                ? double.PositiveInfinity
                : Math.Max(0, (availableSize.Width - totalColSpace) / cols);
            double cellAvailH = double.IsInfinity(availableSize.Height)
                ? double.PositiveInfinity
                : Math.Max(0, (availableSize.Height - totalRowSpace) / rows);

            var childAvail = new Size(cellAvailW, cellAvailH);
            double maxW = 0, maxH = 0;
            var children = Children;
            for (int i = 0; i < children.Count; i++)
            {
                var c = children[i];
                if (!c.IsVisible) continue;
                c.Measure(childAvail);
                maxW = Math.Max(maxW, c.DesiredSize.Width);
                maxH = Math.Max(maxH, c.DesiredSize.Height);
            }
            return new Size(maxW * cols + totalColSpace, maxH * rows + totalRowSpace);
        }

        protected override Size ArrangeOverride(Size finalSize)
        {
            ResolveDimensions(out int rows, out int cols, out int firstCol);
            double colSpace = ColumnSpacing;
            double rowSpace = RowSpacing;
            double totalColSpace = colSpace * Math.Max(0, cols - 1);
            double totalRowSpace = rowSpace * Math.Max(0, rows - 1);

            double cellW = Math.Max(0, (finalSize.Width - totalColSpace) / cols);
            double cellH = Math.Max(0, (finalSize.Height - totalRowSpace) / rows);

            if (UseLayoutRounding)
            {
                double scale = LayoutHelper.GetLayoutScale(this);
                cellW = Math.Floor(cellW * scale) / scale;
                cellH = Math.Floor(cellH * scale) / scale;
            }

            int x = firstCol;
            int y = 0;
            var children = Children;
            for (int i = 0; i < children.Count; i++)
            {
                var c = children[i];
                if (!c.IsVisible) continue;
                c.Arrange(new Rect(x * (cellW + colSpace), y * (cellH + rowSpace), cellW, cellH));
                x++;
                if (x >= cols)
                {
                    x = 0;
                    y++;
                }
            }
            return finalSize;
        }
    }
}
