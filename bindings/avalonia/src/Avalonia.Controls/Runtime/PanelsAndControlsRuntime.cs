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
                    return new FlexBasis(pct, FlexBasisKind.Relative);
            }
            if (double.TryParse(t, System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out var px))
                return new FlexBasis(px, FlexBasisKind.Absolute);
            throw new FormatException($"Invalid FlexBasis '{str}'.");
        }

        public bool Equals(FlexBasis other) => _kind == other._kind && (_kind == FlexBasisKind.Auto || _value.Equals(other._value));
        public override bool Equals(object? obj) => obj is FlexBasis other && Equals(other);
        public override int GetHashCode() => _kind == FlexBasisKind.Auto ? 0 : HashCode.Combine(_kind, _value);
        public override string ToString() => _kind switch
        {
            FlexBasisKind.Auto => "auto",
            FlexBasisKind.Relative => _value.ToString(System.Globalization.CultureInfo.InvariantCulture) + "%",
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
                    baseMain = maxMain * (basis.Value / 100.0);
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
                if (canWrap && cur.Items.Count > 0 && nextMain > maxMain + LayoutHelper.LayoutEpsilon)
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

            // Resolve flex grow / shrink per line when maxMain is finite
            if (!double.IsInfinity(maxMain))
            {
                foreach (var line in lines)
                {
                    double free = maxMain - line.MainSize;
                    if (free > 0)
                    {
                        double totalGrow = line.Items.Sum(x => x.Grow);
                        if (totalGrow > 0)
                        {
                            foreach (var it in line.Items)
                                it.Main = it.BaseMain + free * (it.Grow / totalGrow);
                            line.MainSize = maxMain;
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
                    }
                }
            }
            _ = maxCross;
            return lines;
        }

        protected override Size MeasureOverride(Size availableSize)
        {
            var lines = BuildLines(availableSize, out bool isRow, out _, out _, out _, out double crossSpacing);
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
            var lines = BuildLines(finalSize, out bool isRow, out bool isRevMain, out bool isRevCross, out double mainSpacing, out double crossSpacing);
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
        private Matrix _transform = Matrix.Identity;
        private Control? _transformRoot;
        private Size _childDesiredSize;

        public Control? TransformRoot => _transformRoot;

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == LayoutTransformProperty)
            {
                if (change.OldValue is Transform oldT)
                    oldT.Changed -= OnTransformChanged;
                if (change.NewValue is Transform newT)
                    newT.Changed += OnTransformChanged;
                UpdateTransformMatrix();
                InvalidateMeasure();
            }
            else if (change.Property == ChildProperty)
            {
                EnsureTransformRoot();
            }
            else if (change.Property == UseRenderTransformProperty)
            {
                UpdateTransformMatrix();
                InvalidateMeasure();
            }
        }

        private void OnTransformChanged(object? sender, EventArgs e)
        {
            UpdateTransformMatrix();
            InvalidateMeasure();
        }

        private void EnsureTransformRoot()
        {
            _transformRoot = Child;
            UpdateTransformMatrix();
        }

        private static double SnapZero(double v) => Math.Abs(v) < 1e-12 ? 0.0 : v;

        private void UpdateTransformMatrix()
        {
            var t = LayoutTransform;
            if (t == null)
            {
                _transform = Matrix.Identity;
            }
            else
            {
                var m = t.Value;
                _transform = new Matrix(SnapZero(m.M11), SnapZero(m.M12), SnapZero(m.M21), SnapZero(m.M22), 0, 0);
            }

            if (_transformRoot != null)
            {
                if (UseRenderTransform && t != null)
                {
                    _transformRoot.RenderTransformOrigin = RelativePoint.TopLeft;
                    _transformRoot.RenderTransform = new MatrixTransform(_transform);
                }
                else
                {
                    _transformRoot.RenderTransform = null;
                }
            }
        }

        private static Size ComputeLargestTransformedSize(Size arrangeBounds, Matrix m)
        {
            double a = Math.Abs(m.M11);
            double b = Math.Abs(m.M12);
            double c = Math.Abs(m.M21);
            double d = Math.Abs(m.M22);

            bool wInf = double.IsInfinity(arrangeBounds.Width);
            bool hInf = double.IsInfinity(arrangeBounds.Height);
            if (wInf && hInf)
                return arrangeBounds;

            double maxW = arrangeBounds.Width;
            double maxH = arrangeBounds.Height;

            if (a == 0 && b == 0 && c == 0 && d == 0)
                return default;

            if (b == 0 && c == 0)
            {
                return new Size(
                    a > 0 ? maxW / a : double.PositiveInfinity,
                    d > 0 ? maxH / d : double.PositiveInfinity);
            }
            if (a == 0 && d == 0)
            {
                return new Size(
                    b > 0 ? maxH / b : double.PositiveInfinity,
                    c > 0 ? maxW / c : double.PositiveInfinity);
            }

            double det = Math.Abs(a * d - b * c);
            if (det < 1e-12)
                return default;

            double w1 = wInf ? double.PositiveInfinity : (a > 0 ? maxW / a : double.PositiveInfinity);
            double w2 = hInf ? double.PositiveInfinity : (b > 0 ? maxH / b : double.PositiveInfinity);
            double h1 = wInf ? double.PositiveInfinity : (c > 0 ? maxW / c : double.PositiveInfinity);
            double h2 = hInf ? double.PositiveInfinity : (d > 0 ? maxH / d : double.PositiveInfinity);

            return new Size(Math.Min(w1, w2), Math.Min(h1, h2));
        }

        private static Rect TransformRect(Rect r, Matrix m)
        {
            var p0 = new Point(r.Left, r.Top) * m;
            var p1 = new Point(r.Right, r.Top) * m;
            var p2 = new Point(r.Left, r.Bottom) * m;
            var p3 = new Point(r.Right, r.Bottom) * m;
            double minX = Math.Min(Math.Min(p0.X, p1.X), Math.Min(p2.X, p3.X));
            double maxX = Math.Max(Math.Max(p0.X, p1.X), Math.Max(p2.X, p3.X));
            double minY = Math.Min(Math.Min(p0.Y, p1.Y), Math.Min(p2.Y, p3.Y));
            double maxY = Math.Max(Math.Max(p0.Y, p1.Y), Math.Max(p2.Y, p3.Y));
            return new Rect(minX, minY, maxX - minX, maxY - minY);
        }

        protected override Size MeasureOverride(Size availableSize)
        {
            EnsureTransformRoot();
            UpdateTransformMatrix();
            var child = _transformRoot;
            if (child == null) return default;

            var childConstraint = ComputeLargestTransformedSize(availableSize, _transform);
            child.Measure(childConstraint);
            _childDesiredSize = child.DesiredSize;
            var transformed = TransformRect(new Rect(_childDesiredSize), _transform);
            return transformed.Size;
        }

        protected override Size ArrangeOverride(Size finalSize)
        {
            EnsureTransformRoot();
            UpdateTransformMatrix();
            var child = _transformRoot;
            if (child == null) return finalSize;

            var largest = ComputeLargestTransformedSize(finalSize, _transform);
            var childSize = new Size(
                Math.Max(_childDesiredSize.Width, double.IsInfinity(largest.Width) ? _childDesiredSize.Width : Math.Min(_childDesiredSize.Width, largest.Width)),
                Math.Max(_childDesiredSize.Height, double.IsInfinity(largest.Height) ? _childDesiredSize.Height : Math.Min(_childDesiredSize.Height, largest.Height)));
            var transformed = TransformRect(new Rect(childSize), _transform);
            double dx = (finalSize.Width - transformed.Width) / 2.0 - transformed.X;
            double dy = (finalSize.Height - transformed.Height) / 2.0 - transformed.Y;

            if (UseRenderTransform && LayoutTransform != null)
            {
                child.RenderTransformOrigin = RelativePoint.TopLeft;
                child.RenderTransform = new MatrixTransform(_transform);
                child.Arrange(new Rect(dx, dy, childSize.Width, childSize.Height));
            }
            else
            {
                child.Arrange(new Rect(dx, dy, childSize.Width, childSize.Height));
            }
            return finalSize;
        }
    }

    public partial class RelativePanel
    {
        private Control? ResolveTarget(object? val)
        {
            if (val is Control c && Children.Contains(c)) return c;
            if (val is string name)
            {
                foreach (var child in Children)
                    if (string.Equals(child.Name, name, StringComparison.Ordinal)) return child;
            }
            return null;
        }

        private sealed class RelNode
        {
            public Control Control = null!;
            public double Left = double.NaN;
            public double Top = double.NaN;
            public double Right = double.NaN;
            public double Bottom = double.NaN;
            public bool Measured;
            public bool Arranged;
        }

        protected override Size MeasureOverride(Size availableSize)
        {
            var children = Children;
            var nodes = new Dictionary<Control, RelNode>(children.Count);
            var list = new List<RelNode>(children.Count);
            foreach (var c in children)
            {
                var n = new RelNode { Control = c };
                nodes[c] = n;
                list.Add(n);
            }

            void ResolveAndMeasure(RelNode node, HashSet<Control> visiting)
            {
                if (node.Measured) return;
                if (!visiting.Add(node.Control))
                    throw new InvalidOperationException("RelativePanel detected circular dependency.");

                var c = node.Control;
                void Dep(object? o)
                {
                    var t = ResolveTarget(o);
                    if (t != null && nodes.TryGetValue(t, out var tn))
                        ResolveAndMeasure(tn, visiting);
                }

                Dep(GetLeftOf(c));
                Dep(GetRightOf(c));
                Dep(GetAbove(c));
                Dep(GetBelow(c));
                Dep(GetAlignLeftWith(c));
                Dep(GetAlignRightWith(c));
                Dep(GetAlignTopWith(c));
                Dep(GetAlignBottomWith(c));
                Dep(GetAlignHorizontalCenterWith(c));
                Dep(GetAlignVerticalCenterWith(c));

                double minX = 0, maxX = availableSize.Width;
                double minY = 0, maxY = availableSize.Height;

                if (GetAlignLeftWithPanel(c)) minX = 0;
                if (GetAlignRightWithPanel(c)) maxX = availableSize.Width;
                if (GetAlignTopWithPanel(c)) minY = 0;
                if (GetAlignBottomWithPanel(c)) maxY = availableSize.Height;

                if (ResolveTarget(GetRightOf(c)) is { } ro && nodes.TryGetValue(ro, out var ron) && !double.IsNaN(ron.Right))
                    minX = Math.Max(minX, ron.Right);
                if (ResolveTarget(GetLeftOf(c)) is { } lo && nodes.TryGetValue(lo, out var lon) && !double.IsNaN(lon.Left))
                    maxX = Math.Min(maxX, lon.Left);
                if (ResolveTarget(GetBelow(c)) is { } bo && nodes.TryGetValue(bo, out var bon) && !double.IsNaN(bon.Bottom))
                    minY = Math.Max(minY, bon.Bottom);
                if (ResolveTarget(GetAbove(c)) is { } ao && nodes.TryGetValue(ao, out var aon) && !double.IsNaN(aon.Top))
                    maxY = Math.Min(maxY, aon.Top);

                if (ResolveTarget(GetAlignLeftWith(c)) is { } al && nodes.TryGetValue(al, out var aln) && !double.IsNaN(aln.Left))
                    minX = aln.Left;
                if (ResolveTarget(GetAlignRightWith(c)) is { } ar && nodes.TryGetValue(ar, out var arn) && !double.IsNaN(arn.Right))
                    maxX = arn.Right;
                if (ResolveTarget(GetAlignTopWith(c)) is { } at && nodes.TryGetValue(at, out var atn) && !double.IsNaN(atn.Top))
                    minY = atn.Top;
                if (ResolveTarget(GetAlignBottomWith(c)) is { } ab && nodes.TryGetValue(ab, out var abn) && !double.IsNaN(abn.Bottom))
                    maxY = abn.Bottom;

                double availW = double.IsInfinity(maxX) ? double.PositiveInfinity : Math.Max(0, maxX - minX);
                double availH = double.IsInfinity(maxY) ? double.PositiveInfinity : Math.Max(0, maxY - minY);
                c.Measure(new Size(availW, availH));
                var d = c.DesiredSize;

                // Horizontal position
                bool hasLeft = GetAlignLeftWithPanel(c) || ResolveTarget(GetAlignLeftWith(c)) != null || ResolveTarget(GetRightOf(c)) != null;
                bool hasRight = GetAlignRightWithPanel(c) || ResolveTarget(GetAlignRightWith(c)) != null || ResolveTarget(GetLeftOf(c)) != null;

                if (hasLeft && hasRight && !double.IsInfinity(maxX))
                {
                    node.Left = minX;
                    node.Right = Math.Max(minX, maxX);
                }
                else if (hasLeft)
                {
                    node.Left = minX;
                    node.Right = minX + d.Width;
                }
                else if (hasRight && !double.IsInfinity(maxX))
                {
                    node.Right = maxX;
                    node.Left = maxX - d.Width;
                }
                else if (ResolveTarget(GetAlignHorizontalCenterWith(c)) is { } ahc && nodes.TryGetValue(ahc, out var ahcn))
                {
                    double cx = (ahcn.Left + ahcn.Right) / 2.0;
                    node.Left = cx - d.Width / 2.0;
                    node.Right = cx + d.Width / 2.0;
                }
                else if (GetAlignHorizontalCenterWithPanel(c) && !double.IsInfinity(availableSize.Width))
                {
                    node.Left = (availableSize.Width - d.Width) / 2.0;
                    node.Right = node.Left + d.Width;
                }
                else
                {
                    node.Left = 0;
                    node.Right = d.Width;
                }

                // Vertical position
                bool hasTop = GetAlignTopWithPanel(c) || ResolveTarget(GetAlignTopWith(c)) != null || ResolveTarget(GetBelow(c)) != null;
                bool hasBottom = GetAlignBottomWithPanel(c) || ResolveTarget(GetAlignBottomWith(c)) != null || ResolveTarget(GetAbove(c)) != null;

                if (hasTop && hasBottom && !double.IsInfinity(maxY))
                {
                    node.Top = minY;
                    node.Bottom = Math.Max(minY, maxY);
                }
                else if (hasTop)
                {
                    node.Top = minY;
                    node.Bottom = minY + d.Height;
                }
                else if (hasBottom && !double.IsInfinity(maxY))
                {
                    node.Bottom = maxY;
                    node.Top = maxY - d.Height;
                }
                else if (ResolveTarget(GetAlignVerticalCenterWith(c)) is { } avc && nodes.TryGetValue(avc, out var avcn))
                {
                    double cy = (avcn.Top + avcn.Bottom) / 2.0;
                    node.Top = cy - d.Height / 2.0;
                    node.Bottom = cy + d.Height / 2.0;
                }
                else if (GetAlignVerticalCenterWithPanel(c) && !double.IsInfinity(availableSize.Height))
                {
                    node.Top = (availableSize.Height - d.Height) / 2.0;
                    node.Bottom = node.Top + d.Height;
                }
                else
                {
                    node.Top = 0;
                    node.Bottom = d.Height;
                }

                node.Measured = true;
                visiting.Remove(c);
            }

            var visitingSet = new HashSet<Control>();
            foreach (var n in list)
                ResolveAndMeasure(n, visitingSet);

            double maxW = 0, maxH = 0;
            foreach (var n in list)
            {
                if (!n.Control.IsVisible) continue;
                double w = Math.Max(0, n.Right);
                double h = Math.Max(0, n.Bottom);
                if (GetAlignRightWithPanel(n.Control) && !double.IsInfinity(availableSize.Width))
                    w = availableSize.Width;
                if (GetAlignBottomWithPanel(n.Control) && !double.IsInfinity(availableSize.Height))
                    h = availableSize.Height;
                maxW = Math.Max(maxW, w);
                maxH = Math.Max(maxH, h);
            }
            return new Size(maxW, maxH);
        }

        protected override Size ArrangeOverride(Size arrangeSize)
        {
            var children = Children;
            var nodes = new Dictionary<Control, RelNode>(children.Count);
            var list = new List<RelNode>(children.Count);
            foreach (var c in children)
            {
                var n = new RelNode { Control = c };
                nodes[c] = n;
                list.Add(n);
            }

            void ArrangeNode(RelNode node, HashSet<Control> visiting)
            {
                if (node.Arranged) return;
                if (!visiting.Add(node.Control)) return;

                var c = node.Control;
                void Dep(object? o)
                {
                    var t = ResolveTarget(o);
                    if (t != null && nodes.TryGetValue(t, out var tn))
                        ArrangeNode(tn, visiting);
                }

                Dep(GetLeftOf(c)); Dep(GetRightOf(c)); Dep(GetAbove(c)); Dep(GetBelow(c));
                Dep(GetAlignLeftWith(c)); Dep(GetAlignRightWith(c));
                Dep(GetAlignTopWith(c)); Dep(GetAlignBottomWith(c));
                Dep(GetAlignHorizontalCenterWith(c)); Dep(GetAlignVerticalCenterWith(c));

                double minX = 0, maxX = arrangeSize.Width;
                double minY = 0, maxY = arrangeSize.Height;

                if (ResolveTarget(GetRightOf(c)) is { } ro && nodes.TryGetValue(ro, out var ron)) minX = ron.Right;
                if (ResolveTarget(GetLeftOf(c)) is { } lo && nodes.TryGetValue(lo, out var lon)) maxX = lon.Left;
                if (ResolveTarget(GetBelow(c)) is { } bo && nodes.TryGetValue(bo, out var bon)) minY = bon.Bottom;
                if (ResolveTarget(GetAbove(c)) is { } ao && nodes.TryGetValue(ao, out var aon)) maxY = aon.Top;
                if (ResolveTarget(GetAlignLeftWith(c)) is { } al && nodes.TryGetValue(al, out var aln)) minX = aln.Left;
                if (ResolveTarget(GetAlignRightWith(c)) is { } ar && nodes.TryGetValue(ar, out var arn)) maxX = arn.Right;
                if (ResolveTarget(GetAlignTopWith(c)) is { } at && nodes.TryGetValue(at, out var atn)) minY = atn.Top;
                if (ResolveTarget(GetAlignBottomWith(c)) is { } ab && nodes.TryGetValue(ab, out var abn)) maxY = abn.Bottom;

                var d = c.DesiredSize;
                bool hasLeft = GetAlignLeftWithPanel(c) || ResolveTarget(GetAlignLeftWith(c)) != null || ResolveTarget(GetRightOf(c)) != null;
                bool hasRight = GetAlignRightWithPanel(c) || ResolveTarget(GetAlignRightWith(c)) != null || ResolveTarget(GetLeftOf(c)) != null;

                if (hasLeft && hasRight) { node.Left = minX; node.Right = Math.Max(minX, maxX); }
                else if (hasLeft) { node.Left = minX; node.Right = minX + d.Width; }
                else if (hasRight) { node.Right = maxX; node.Left = maxX - d.Width; }
                else if (ResolveTarget(GetAlignHorizontalCenterWith(c)) is { } ahc && nodes.TryGetValue(ahc, out var ahcn))
                {
                    double cx = (ahcn.Left + ahcn.Right) / 2.0;
                    node.Left = cx - d.Width / 2.0; node.Right = cx + d.Width / 2.0;
                }
                else if (GetAlignHorizontalCenterWithPanel(c))
                {
                    node.Left = (arrangeSize.Width - d.Width) / 2.0; node.Right = node.Left + d.Width;
                }
                else { node.Left = 0; node.Right = d.Width; }

                bool hasTop = GetAlignTopWithPanel(c) || ResolveTarget(GetAlignTopWith(c)) != null || ResolveTarget(GetBelow(c)) != null;
                bool hasBottom = GetAlignBottomWithPanel(c) || ResolveTarget(GetAlignBottomWith(c)) != null || ResolveTarget(GetAbove(c)) != null;

                if (hasTop && hasBottom) { node.Top = minY; node.Bottom = Math.Max(minY, maxY); }
                else if (hasTop) { node.Top = minY; node.Bottom = minY + d.Height; }
                else if (hasBottom) { node.Bottom = maxY; node.Top = maxY - d.Height; }
                else if (ResolveTarget(GetAlignVerticalCenterWith(c)) is { } avc && nodes.TryGetValue(avc, out var avcn))
                {
                    double cy = (avcn.Top + avcn.Bottom) / 2.0;
                    node.Top = cy - d.Height / 2.0; node.Bottom = cy + d.Height / 2.0;
                }
                else if (GetAlignVerticalCenterWithPanel(c))
                {
                    node.Top = (arrangeSize.Height - d.Height) / 2.0; node.Bottom = node.Top + d.Height;
                }
                else { node.Top = 0; node.Bottom = d.Height; }

                c.Arrange(new Rect(node.Left, node.Top, Math.Max(0, node.Right - node.Left), Math.Max(0, node.Bottom - node.Top)));
                node.Arranged = true;
                visiting.Remove(c);
            }

            var visitingSet = new HashSet<Control>();
            foreach (var n in list)
                ArrangeNode(n, visitingSet);
            return arrangeSize;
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
        }

        private void UpdatePseudoClasses()
        {
            int n = NumberOfPages;
            int idx = SelectedPageIndex;
            PseudoClasses.Set(":first-page", n <= 0 || idx == 0);
            PseudoClasses.Set(":last-page", n <= 0 || idx >= n - 1);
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
