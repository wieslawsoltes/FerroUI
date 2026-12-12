#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.Globalization;
using System.Linq;
using System.Reflection;
using System.Windows.Input;
using Avalonia.Collections;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.LogicalTree;
using Avalonia.Media;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Controls
{
    /// <summary>
    /// Base Control runtime: automatically registers custom C# user subclasses overriding
    /// Render/MeasureOverride/ArrangeOverride with FerroUI's native foreign-class bridge
    /// (`ferro_class_register`) so custom Avalonia controls render natively in FerroUI.
    /// </summary>
    public partial class Control
    {
        private bool _isLoaded;
        public bool IsLoaded => _isLoaded;

        protected override ulong CreateNativeFerroHandle()
        {
            if (!FerroNative.IsAvailable) return 0;
            var t = GetType();
            var (isCustom, hasMeasure, hasArrange, hasRender) = InspectCustomOverrides(t);
            if (isCustom)
            {
                FerroNative.EnsureUiInitialized();
                var baseKind = this is Panel ? FerroForeignBase.Panel
                    : this is Decorator ? FerroForeignBase.Decorator
                    : this is ContentControl ? FerroForeignBase.ContentControl
                    : FerroForeignBase.Control;
                var foreignTypeId = FerroForeignClassBridge.GetOrRegisterType(
                    t, baseKind, hasMeasure, hasArrange, hasRender, hasPointer: false, hasKey: false);
                if (foreignTypeId > 0)
                {
                    var h = FerroNative.Create(foreignTypeId);
                    if (h != 0)
                    {
                        FerroForeignClassBridge.AttachInstance(h, new ForeignControlAdapter(this));
                        return h;
                    }
                }
            }
            return base.CreateNativeFerroHandle();
        }

        private sealed class ForeignControlAdapter(Control owner) : IFerroForeignCallbacks
        {
            public (double Width, double Height)? OnNativeMeasure(double aw, double ah)
            {
                var sz = owner.MeasureOverride(new Size(aw, ah));
                return (sz.Width, sz.Height);
            }
            public (double Width, double Height)? OnNativeArrange(double fw, double fh)
            {
                var sz = owner.ArrangeOverride(new Size(fw, fh));
                return (sz.Width, sz.Height);
            }
            public void OnNativeRender(long drawContext) => owner.Render(new FerroDrawingContext(drawContext));
        }

        private static (bool IsCustom, bool HasMeasure, bool HasArrange, bool HasRender) InspectCustomOverrides(Type t)
        {
            if (t.Assembly == typeof(Control).Assembly || t.Assembly == typeof(AvaloniaObject).Assembly)
                return default;
            if (typeof(TopLevel).IsAssignableFrom(t))
                return default;
            if (FerroIds.TypeIdByName.ContainsKey(t.Name))
                return default;
            static bool IsUserOverride(MethodInfo? m) =>
                m != null
                && m.DeclaringType != null
                && m.DeclaringType.Assembly != typeof(Control).Assembly
                && m.DeclaringType.Assembly != typeof(AvaloniaObject).Assembly;

            var render = t.GetMethod(nameof(Render), BindingFlags.Public | BindingFlags.Instance);
            bool hasRender = IsUserOverride(render);
            var measure = t.GetMethod("MeasureOverride", BindingFlags.NonPublic | BindingFlags.Instance);
            bool hasMeasure = IsUserOverride(measure);
            var arrange = t.GetMethod("ArrangeOverride", BindingFlags.NonPublic | BindingFlags.Instance);
            bool hasArrange = IsUserOverride(arrange);
            return (hasRender || hasMeasure || hasArrange, hasMeasure, hasArrange, hasRender);
        }

        public void Focus() => SetPseudoClass(":focus", true);

        internal void SetPseudoClass(string name, bool active)
        {
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable)
                FerroNative.SetPseudoClass(h, name, active);
        }

        internal void MarkLoaded()
        {
            if (_isLoaded) return;
            _isLoaded = true;
            RaiseEvent(new RoutedEventArgs(LoadedEvent, this));
        }
    }

    public partial class Decorator
    {
        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == ChildProperty)
            {
                if (change.OldValue is Control oldC)
                {
                    LogicalChildren.Remove(oldC);
                    DetachVisualChild(oldC);
                }
                if (change.NewValue is Control newC)
                {
                    LogicalChildren.Add(newC);
                    AttachVisualChild(newC);
                    SyncChildToNative(newC);
                }
            }
        }

        private void SyncChildToNative(Control child)
        {
            var ph = FerroHandle;
            var ch = child.FerroHandle;
            if (ph == 0 || ch == 0 || !FerroNative.IsAvailable) return;
            if (FerroIds.PropertyByName.TryGetValue("Child", out var prop))
            {
                var ring = FerroSharedRing.GetOrInit();
                if (ring.IsBatching) ring.EnqueueSetHandle(ph, prop.Id, ch);
                else FerroNative.SetHandle(ph, prop.Id, ch);
            }
        }
    }

    public partial class ContentControl
    {
        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == ContentProperty)
            {
                if (change.OldValue is Control oldC)
                {
                    LogicalChildren.Remove(oldC);
                    DetachVisualChild(oldC);
                }
                if (change.NewValue is Control newC)
                {
                    LogicalChildren.Add(newC);
                    AttachVisualChild(newC);
                }
            }
        }
    }

    public partial class Controls
    {
        public Controls() { }
        public Controls(IEnumerable<Control> items) : base(items) { }
    }

    public abstract partial class Panel
    {
        private readonly Controls _children;

        protected Panel()
        {
            _children = new Controls();
            _children.CollectionChanged += OnChildrenChanged;
        }

        public Controls Children => _children;

        private void OnChildrenChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            var ph = FerroHandle;
            var ring = FerroNative.IsAvailable ? FerroSharedRing.GetOrInit() : null;
            bool useRing = ring != null && ring.IsBatching;

            if (e.OldItems != null)
            {
                foreach (var obj in e.OldItems)
                {
                    if (obj is Control c)
                    {
                        LogicalChildren.Remove(c);
                        DetachVisualChild(c);
                        if (ph != 0 && c.FerroHandle != 0 && FerroNative.IsAvailable)
                        {
                            if (useRing) ring!.EnqueueRemoveChild(ph, c.FerroHandle);
                            else FerroNative.RemoveChild(ph, c.FerroHandle);
                        }
                    }
                }
            }
            if (e.NewItems != null)
            {
                foreach (var obj in e.NewItems)
                {
                    if (obj is Control c)
                    {
                        LogicalChildren.Add(c);
                        AttachVisualChild(c);
                        if (ph != 0 && c.FerroHandle != 0 && FerroNative.IsAvailable)
                        {
                            if (useRing) ring!.EnqueueAddChild(ph, c.FerroHandle);
                            else FerroNative.AddChild(ph, c.FerroHandle);
                        }
                    }
                }
            }
        }
    }

    public readonly partial struct GridLength
    {
        private readonly double _value;
        private readonly GridUnitType _type;

        public GridLength(double value) : this(value, GridUnitType.Pixel) { }
        public GridLength(double value, GridUnitType type) { _value = value; _type = type; }

        public static GridLength Auto => new(0, GridUnitType.Auto);
        public static GridLength Star => new(1, GridUnitType.Star);
        public double Value => _value;
        public GridUnitType GridUnitType => _type;
        public bool IsAbsolute => _type == GridUnitType.Pixel;
        public bool IsAuto => _type == GridUnitType.Auto;
        public bool IsStar => _type == GridUnitType.Star;

        public static GridLength Parse(string s)
        {
            s = s.Trim();
            if (s.Equals("Auto", StringComparison.OrdinalIgnoreCase)) return Auto;
            if (s == "*") return Star;
            if (s.EndsWith('*')) return new(double.Parse(s[..^1], CultureInfo.InvariantCulture), GridUnitType.Star);
            return new(double.Parse(s, CultureInfo.InvariantCulture), GridUnitType.Pixel);
        }

        public static IEnumerable<GridLength> ParseLengths(string s) =>
            s.Split(',', StringSplitOptions.RemoveEmptyEntries).Select(Parse);

        public bool Equals(GridLength other) => _value.Equals(other._value) && _type == other._type;
        public override bool Equals(object? obj) => obj is GridLength gl && Equals(gl);
        public override int GetHashCode() => HashCode.Combine(_value, _type);
        public override string ToString() => _type switch
        {
            GridUnitType.Auto => "Auto",
            GridUnitType.Star => _value == 1 ? "*" : $"{_value.ToString(CultureInfo.InvariantCulture)}*",
            _ => _value.ToString(CultureInfo.InvariantCulture),
        };
        public static bool operator ==(GridLength a, GridLength b) => a.Equals(b);
        public static bool operator !=(GridLength a, GridLength b) => !a.Equals(b);
    }

    public partial class ColumnDefinition
    {
        public ColumnDefinition() { Width = GridLength.Star; }
        public ColumnDefinition(double value, GridUnitType type) { Width = new GridLength(value, type); }
        public ColumnDefinition(GridLength width) { Width = width; }
    }

    public partial class RowDefinition
    {
        public RowDefinition() { Height = GridLength.Star; }
        public RowDefinition(double value, GridUnitType type) { Height = new GridLength(value, type); }
        public RowDefinition(GridLength height) { Height = height; }
    }

    public partial class ColumnDefinitions
    {
        public ColumnDefinitions() { }
        public ColumnDefinitions(string s) { AddRange(GridLength.ParseLengths(s).Select(gl => new ColumnDefinition(gl))); }
        public static ColumnDefinitions Parse(string s) => new(s);
        public override string ToString() => string.Join(",", this.Select(c => c.Width.ToString()));
    }

    public partial class RowDefinitions
    {
        public RowDefinitions() { }
        public RowDefinitions(string s) { AddRange(GridLength.ParseLengths(s).Select(gl => new RowDefinition(gl))); }
        public static RowDefinitions Parse(string s) => new(s);
        public override string ToString() => string.Join(",", this.Select(r => r.Height.ToString()));
    }

    public partial class Grid
    {
        private ColumnDefinitions? _colDefs;
        private RowDefinitions? _rowDefs;

        public ColumnDefinitions ColumnDefinitions
        {
            get => _colDefs ??= CreateColumnDefs();
            set { _colDefs = value; SyncGridDefs("ColumnDefinitions", value?.ToString()); }
        }

        public RowDefinitions RowDefinitions
        {
            get => _rowDefs ??= CreateRowDefs();
            set { _rowDefs = value; SyncGridDefs("RowDefinitions", value?.ToString()); }
        }

        private ColumnDefinitions CreateColumnDefs()
        {
            var d = new ColumnDefinitions();
            d.CollectionChanged += (_, _) => SyncGridDefs("ColumnDefinitions", d.ToString());
            return d;
        }

        private RowDefinitions CreateRowDefs()
        {
            var d = new RowDefinitions();
            d.CollectionChanged += (_, _) => SyncGridDefs("RowDefinitions", d.ToString());
            return d;
        }

        private void SyncGridDefs(string propName, string? spec)
        {
            var h = FerroHandle;
            if (h == 0 || string.IsNullOrEmpty(spec) || !FerroNative.IsAvailable) return;
            if (FerroIds.PropertyByName.TryGetValue(propName, out var prop))
                FerroNative.SetStr16(h, prop.Id, spec);
        }

        public static int GetColumn(Control element) => element.GetValue(ColumnProperty);
        public static void SetColumn(Control element, int value) => element.SetValue(ColumnProperty, value);
        public static int GetRow(Control element) => element.GetValue(RowProperty);
        public static void SetRow(Control element, int value) => element.SetValue(RowProperty, value);
        public static int GetColumnSpan(Control element) => element.GetValue(ColumnSpanProperty);
        public static void SetColumnSpan(Control element, int value) => element.SetValue(ColumnSpanProperty, value);
        public static int GetRowSpan(Control element) => element.GetValue(RowSpanProperty);
        public static void SetRowSpan(Control element, int value) => element.SetValue(RowSpanProperty, value);
    }

    public partial class DockPanel
    {
        public static Dock GetDock(Control control) => control.GetValue(DockProperty);
        public static void SetDock(Control control, Dock value) => control.SetValue(DockProperty, value);
    }

    public partial class Canvas
    {
        public static double GetLeft(AvaloniaObject element) => element.GetValue(LeftProperty);
        public static void SetLeft(AvaloniaObject element, double value) => element.SetValue(LeftProperty, value);
        public static double GetTop(AvaloniaObject element) => element.GetValue(TopProperty);
        public static void SetTop(AvaloniaObject element, double value) => element.SetValue(TopProperty, value);
        public static double GetRight(AvaloniaObject element) => element.GetValue(RightProperty);
        public static void SetRight(AvaloniaObject element, double value) => element.SetValue(RightProperty, value);
        public static double GetBottom(AvaloniaObject element) => element.GetValue(BottomProperty);
        public static void SetBottom(AvaloniaObject element, double value) => element.SetValue(BottomProperty, value);
    }

    public partial class Button
    {
        protected virtual void OnClick()
        {
            var args = new RoutedEventArgs(ClickEvent, this);
            RaiseEvent(args);
            var cmd = Command;
            var param = CommandParameter;
            if (!args.Handled && cmd != null && cmd.CanExecute(param))
                cmd.Execute(param);
        }

        internal void PerformClick() => OnClick();
    }

    public partial class ItemsControl
    {
        private ItemCollection? _items;

        public ItemCollection Items => _items ??= CreateItems();

        private ItemCollection CreateItems()
        {
            var ic = new ItemCollection();
            ic.CollectionChanged += OnItemsCollectionChanged;
            return ic;
        }

        private void OnItemsCollectionChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            var ph = FerroHandle;
            if (e.NewItems != null)
            {
                foreach (var obj in e.NewItems)
                {
                    if (obj is Control c)
                    {
                        LogicalChildren.Add(c);
                        AttachVisualChild(c);
                        if (ph != 0 && c.FerroHandle != 0 && FerroNative.IsAvailable)
                            FerroNative.AddChild(ph, c.FerroHandle);
                    }
                }
            }
            if (e.OldItems != null)
            {
                foreach (var obj in e.OldItems)
                {
                    if (obj is Control c)
                    {
                        LogicalChildren.Remove(c);
                        DetachVisualChild(c);
                        if (ph != 0 && c.FerroHandle != 0 && FerroNative.IsAvailable)
                            FerroNative.RemoveChild(ph, c.FerroHandle);
                    }
                }
            }
        }
    }

    public partial class ItemCollection
    {
        private readonly AvaloniaList<object?> _list = new();
        public int Count => _list.Count;
        public object? this[int index] { get => _list[index]; set => _list[index] = value; }
        public int Add(object? value) { _list.Add(value); return _list.Count - 1; }
        public void Clear() => _list.Clear();
        public bool Contains(object? value) => _list.Contains(value);
        public int IndexOf(object? value) => _list.IndexOf(value);
        public void Insert(int index, object? value) => _list.Insert(index, value);
        public bool Remove(object? value) => _list.Remove(value);
        public void RemoveAt(int index) => _list.RemoveAt(index);
        public IEnumerator GetEnumerator() => _list.GetEnumerator();
        public event NotifyCollectionChangedEventHandler? CollectionChanged
        {
            add => _list.CollectionChanged += value;
            remove => _list.CollectionChanged -= value;
        }
    }

    public partial class TopLevel
    {
        private Size _clientSize;

        public Size ClientSize
        {
            get => _clientSize.Width > 0 || _clientSize.Height > 0
                ? _clientSize
                : new(double.IsNaN(Width) ? 800 : Width, double.IsNaN(Height) ? 600 : Height);
            protected set => _clientSize = value;
        }

        public static TopLevel? GetTopLevel(Visual? visual)
        {
            for (StyledElement? cur = visual; cur != null; cur = cur.Parent)
                if (cur is TopLevel tl) return tl;
            return null;
        }

        protected internal void RaiseClosed() => Closed?.Invoke(this, EventArgs.Empty);
    }

    public partial class Window
    {
        public bool IsShown { get; private set; }

        public override void Show()
        {
            IsShown = true;
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable)
            {
                FerroSharedRing.GetOrInit().Flush();
                double w = double.IsNaN(Width) || Width <= 0 ? 800 : Width;
                double hgt = double.IsNaN(Height) || Height <= 0 ? 600 : Height;
                FerroBackendHost.ShowWindow(h);
                FerroBackendHost.LayoutWindow(h, w, hgt);
            }
            MarkLoaded();
            RaiseEvent(new RoutedEventArgs(LoadedEvent, this));
        }

        public void Close()
        {
            IsShown = false;
            RaiseClosed();
        }

        public override void Hide()
        {
            IsShown = false;
        }

        public void UpdateLayout()
        {
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable)
            {
                FerroSharedRing.GetOrInit().Flush();
                double w = double.IsNaN(Width) || Width <= 0 ? 800 : Width;
                double hgt = double.IsNaN(Height) || Height <= 0 ? 600 : Height;
                FerroBackendHost.LayoutWindow(h, w, hgt);
            }
        }
    }

    public partial class TextBlock
    {
        public TextBlock() { }
    }
}
