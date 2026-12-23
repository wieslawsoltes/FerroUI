using System;
using System.Collections.Generic;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Platform;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Shapes;
using Avalonia.Controls.Templates;
using Avalonia.Headless;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Media;
using Avalonia.Platform;
using Avalonia.Threading;

namespace FerroUI.Avalonia.Tests;

/// <summary>Members that take values or answer with them, which FerroUI has and an application overrides.</summary>
internal static partial class Program
{
    private sealed class EvenNumber : NumericUpDown
    {
        protected override Type StyleKeyOverride => typeof(NumericUpDown);
        protected override decimal? OnCoerceValue(decimal? baseValue) => base.OnCoerceValue(baseValue) is { } value ? value - value % 2 : null;
        protected override decimal OnCoerceMaximum(decimal baseValue) => Math.Min(base.OnCoerceMaximum(baseValue), 100.5m);
    }

    private sealed class OpenExpander : Expander
    {
        public bool Stays = true;
        protected override Type StyleKeyOverride => typeof(Expander);
        protected override bool OnCoerceIsExpanded(bool value) => base.OnCoerceIsExpanded(value) || Stays;
    }

    private sealed class DoubledTrack : Track
    {
        public override double ValueFromDistance(double horizontal, double vertical) => 2 * base.ValueFromDistance(horizontal, vertical) + 1;
    }

    private sealed class NotingMenu : ContextMenu
    {
        public int Closed;
        protected override Type StyleKeyOverride => typeof(ContextMenu);
        public override void Close()
        {
            Closed++;
            base.Close();
        }
    }

    /// <summary>An override is asked with the value and answers with another, and <c>base</c> is what FerroUI does.</summary>
    private static void TestMembersWithValues()
    {
        var number = new EvenNumber { Minimum = -10, Maximum = 1000, Value = 7.5m };
        Assert(number.Value == 6m, $"the value is {number.Value}, not 6");
        number.Value = null;
        Assert(number.Value is null, $"no value is {number.Value}");
        Assert(number.Maximum == 100.5m, $"the maximum is {number.Maximum}, not 100.5");
        number.Value = 5000m;
        Assert(number.Value == 5000m, $"the range does not coerce a value that is set: {number.Value}, not 5000");
        number.ClipValueToMinMax = true;
        number.Maximum = 50.5m;
        Assert(number.Value == 50m, $"a new range clips the value, which the override gets: {number.Value}, not 50");

        var expander = new OpenExpander { IsExpanded = true };
        expander.IsExpanded = false;
        Assert(expander.IsExpanded, "an expander that stays open closed");
        expander.Stays = false;
        expander.IsExpanded = false;
        Assert(!expander.IsExpanded, "an expander that may close stayed open");

        Assert(new Track().ValueFromDistance(0, 0) * 2 + 1 == new DoubledTrack().ValueFromDistance(0, 0), "a track of an application answers as the one of FerroUI");

        var menu = new NotingMenu { Items = { new MenuItem { Header = "one" } } };
        var window = new Window { Width = 100, Height = 100, ContextMenu = menu };
        window.Show();
        menu.Open(window);
        Assert(menu.IsOpen, "the menu did not open");
        menu.Close();
        Assert(!menu.IsOpen && menu.Closed == 1, $"the menu is {(menu.IsOpen ? "open" : "closed")} after {menu.Closed} calls");
        window.Close();
    }

    private sealed class OwnHandle : INativeControlHostDestroyableControlHandle
    {
        public int Destroyed;
        public nint Handle => 42;
        public string? HandleDescriptor => "Own";
        public void Destroy() => Destroyed++;
    }

    private sealed class OwnHost : NativeControlHost
    {
        public readonly List<IPlatformHandle> Destroyed = [];
        public void Destroy(IPlatformHandle handle) => DestroyNativeControlCore(handle);

        protected override void DestroyNativeControlCore(IPlatformHandle control)
        {
            Destroyed.Add(control);
            base.DestroyNativeControlCore(control);
        }
    }

    /// <summary>A handle an application made is destroyed by FerroUI as the platform's own would be, and one that says no more than which control it is, is not.</summary>
    private static void TestHandlesOfNativeControls()
    {
        var host = new OwnHost();
        var handle = new OwnHandle();
        host.Destroy(handle);
        Assert(handle.Destroyed == 1 && ReferenceEquals(host.Destroyed[0], handle), $"the control was destroyed {handle.Destroyed} times");
        host.Destroy(new PlatformHandle(7, "Plain"));
        Assert(host.Destroyed.Count == 2, "a plain handle did not reach the host");
        Assert(!host.TryUpdateNativeControlPosition(), "a host without a window has a control to place");
    }

    /// <summary>What the members of the classes below were called for, in turn.</summary>
    private static readonly List<string> s_told = [];
    private static string Told()
    {
        string all = string.Join(", ", s_told);
        s_told.Clear();
        return all;
    }

    private sealed class ToldExpander : Expander
    {
        public bool Refuses;
        protected override Type StyleKeyOverride => typeof(Expander);
        protected override void OnExpanding(CancelRoutedEventArgs eventArgs)
        {
            eventArgs.Cancel = Refuses;
            s_told.Add("expanding");
            base.OnExpanding(eventArgs);
        }

        protected override void OnExpanded(RoutedEventArgs eventArgs) { s_told.Add("expanded"); base.OnExpanded(eventArgs); }
    }

    private sealed class ToldSplitView : SplitView
    {
        protected override Type StyleKeyOverride => typeof(SplitView);
        protected override void OnPaneClosing(CancelRoutedEventArgs args) { base.OnPaneClosing(args); s_told.Add($"closing {args.Cancel}"); }
    }

    private sealed class ToldThumb : Thumb
    {
        protected override void OnDragStarted(VectorEventArgs e) { s_told.Add($"started {e.Vector}"); base.OnDragStarted(e); }
        protected override void OnDragDelta(VectorEventArgs e) => s_told.Add($"moved {e.Vector}");
    }

    private sealed class ToldItem : MenuItem
    {
        public void Click(RoutedEventArgs e) => OnClick(e);
        protected override void OnClick(RoutedEventArgs e) { s_told.Add("click"); base.OnClick(e); }
    }

    private sealed class ToldBox : AutoCompleteBox
    {
        protected override Type StyleKeyOverride => typeof(AutoCompleteBox);
        protected override void OnTextChanged(TextChangedEventArgs e) { s_told.Add($"text {Text}"); base.OnTextChanged(e); }
    }

    private sealed class ToldNumber : NumericUpDown
    {
        public void Spin(SpinEventArgs e) => OnSpin(e);
        protected override Type StyleKeyOverride => typeof(NumericUpDown);
        protected override void OnSpin(SpinEventArgs e) { s_told.Add($"spin {e.Direction}"); base.OnSpin(e); }
        protected override void OnFormatStringChanged(string? oldValue, string? newValue) { s_told.Add($"format {oldValue}>{newValue}"); base.OnFormatStringChanged(oldValue, newValue); }
        protected override void OnIncrementChanged(decimal oldValue, decimal newValue) { s_told.Add($"increment {oldValue}>{newValue}"); base.OnIncrementChanged(oldValue, newValue); }
        protected override void OnIsReadOnlyChanged(bool oldValue, bool newValue) { s_told.Add($"readonly {oldValue}>{newValue}"); base.OnIsReadOnlyChanged(oldValue, newValue); }
        protected override void OnMaximumChanged(decimal oldValue, decimal newValue) { s_told.Add($"maximum {newValue}"); base.OnMaximumChanged(oldValue, newValue); }
        protected override void OnValueChanged(decimal? oldValue, decimal? newValue) { s_told.Add($"value {oldValue}>{newValue}"); base.OnValueChanged(oldValue, newValue); }
        protected override void OnNumberFormatChanged(System.Globalization.NumberFormatInfo? oldValue, System.Globalization.NumberFormatInfo? newValue) { s_told.Add($"numbers {newValue?.NumberDecimalSeparator}"); base.OnNumberFormatChanged(oldValue, newValue); }
    }

    /// <summary>A member that takes an event is called with it, and what it changes in it goes back.</summary>
    private static void TestMembersWithEvents()
    {
        s_told.Clear();
        int heard = 0;
        var expander = new ToldExpander { Refuses = true };
        expander.Expanding += (_, _) => heard++;
        expander.IsExpanded = true;
        Assert(!expander.IsExpanded && heard == 1 && Told() == "expanding", $"an expander that refuses is {(expander.IsExpanded ? "expanded" : "collapsed")}, and its event came {heard} times");
        expander.Refuses = false;
        expander.IsExpanded = true;
        // `OnExpanded` waits until what is running, a click for example, is done.
        string told = Told();
        Assert(expander.IsExpanded && told == "expanding", $"an expander was told {told}");
        Dispatcher.UIThread.RunJobs();
        told = Told();
        Assert(told == "expanded", $"an expander was told {told} afterwards");

        var split = new ToldSplitView { IsPaneOpen = true };
        split.PaneClosing += static (_, e) => e.Cancel = true;
        split.IsPaneOpen = false;
        told = Told();
        Assert(split.IsPaneOpen && told == "closing True", $"a pane was told {told}");

        new ToldThumb().RaiseEvent(new VectorEventArgs { RoutedEvent = Thumb.DragStartedEvent, Vector = new Vector(1, 2) });
        new ToldThumb().RaiseEvent(new VectorEventArgs { RoutedEvent = Thumb.DragDeltaEvent, Vector = new Vector(3, 4) });
        told = Told();
        Assert(told == "started 1, 2, moved 3, 4", $"a thumb was told {told}");

        int ran = 0;
        var item = new ToldItem { Command = new OwnCommand(() => ran++) };
        item.RaiseEvent(new RoutedEventArgs(MenuItem.ClickEvent));
        item.Click(new RoutedEventArgs());
        told = Told();
        Assert(told == "click, click" && ran == 2, $"an item was told {told}, and its command ran {ran} times");

        // The member is called for the text of the part, which has none until the box gives it an empty one.
        var box = new ToldBox { Template = new FuncControlTemplate<ToldBox>((_, scope) => new TextBox { Name = "PART_TextBox" }.RegisterInNameScope(scope)) };
        box.ApplyTemplate();
        box.Text = "one";
        told = Told();
        Assert(told == "text , text one", $"a box was told {told}");

        var number = new ToldNumber { Value = 1, Increment = 2 };
        number.Spin(new SpinEventArgs(SpinDirection.Increase));
        told = Told();
        Assert(number.Value == 3 && told == "value >1, increment 1>2, spin Increase, value 1>3", $"a number is {number.Value} and was told {told}");
        (number.FormatString, number.IsReadOnly, number.Maximum, number.NumberFormat) = ("F2", true, 10, new System.Globalization.NumberFormatInfo { NumberDecimalSeparator = "," });
        told = Told();
        Assert(told == "format >F2, readonly False>True, maximum 10, numbers ,", $"a number was told {told}");
        // It writes its text once it is initialized, which it is in a tree.
        Assert(string.IsNullOrEmpty(number.Text), $"the text of a number outside a tree is {number.Text}");
        number.BeginInit();
        _ = new Window { Content = number };
        number.EndInit();
        Assert(number.Text == "3,00", $"the text of a number is {number.Text}");
    }

    private sealed class OwnCommand(Action does) : System.Windows.Input.ICommand
    {
        public bool Can = true;
        public event EventHandler? CanExecuteChanged { add { } remove { } }
        public bool CanExecute(object? parameter) => Can;
        public object? Last;
        public void Execute(object? parameter) { Last = parameter; does(); }
    }

    /// <summary>A box that has a command, though no class of FerroUI it is of has one.</summary>
    private sealed class CommandBox(System.Windows.Input.ICommand command) : TextBox, ICommandSource
    {
        protected override Type StyleKeyOverride => typeof(TextBox);
        public System.Windows.Input.ICommand Command => command;
        public object? CommandParameter { get; set; }
        public void CanExecuteChanged(object sender, EventArgs e) { }
    }

    private sealed class LoudBox : TextBox
    {
        protected override Type StyleKeyOverride => typeof(TextBox);
        protected override string? CoerceText(string? value) => base.CoerceText(value)?.ToUpperInvariant();
    }

    private sealed class ShiftedCanvas : Canvas
    {
        protected override void ArrangeChild(Control child, Size finalSize)
        {
            if (child is Border) child.Arrange(new Rect(finalSize.Width - 10, 0, 10, 10));
            else base.ArrangeChild(child, finalSize);
        }
    }

    private sealed class TurnedPanel : StackPanel
    {
        public IInputElement? From(NavigationDirection direction, Control? from) => base.GetControlInDirection(direction, from);
        protected override IInputElement? GetControlInDirection(NavigationDirection direction, Control? from)
            => base.GetControlInDirection(direction switch { NavigationDirection.First => NavigationDirection.Last, NavigationDirection.Last => NavigationDirection.First, _ => direction }, from);
    }

    private sealed class ToldSpinner : ButtonSpinner
    {
        protected override Type StyleKeyOverride => typeof(ButtonSpinner);
        protected override void OnAllowSpinChanged(bool oldValue, bool newValue) { s_told.Add($"allow {oldValue}>{newValue}"); base.OnAllowSpinChanged(oldValue, newValue); }
        protected override void OnValidSpinDirectionChanged(ValidSpinDirections oldValue, ValidSpinDirections newValue) { s_told.Add($"directions {oldValue}>{newValue}"); base.OnValidSpinDirectionChanged(oldValue, newValue); }
    }

    private sealed class ToldSplitButton : ToggleSplitButton
    {
        protected override void OnIsCheckedChanged() { s_told.Add($"checked {IsChecked}"); base.OnIsCheckedChanged(); }
    }

    private sealed class ToldWindow : Window
    {
        protected override Type StyleKeyOverride => typeof(Window);
        protected override void IsVisibleChanged(AvaloniaPropertyChangedEventArgs e) { s_told.Add($"visible {e.OldValue}>{e.NewValue}"); base.IsVisibleChanged(e); }
    }

    private sealed class ToldControl : TemplatedControl
    {
        protected override void OnTemplateChanged(AvaloniaPropertyChangedEventArgs e) { s_told.Add($"template {ReferenceEquals(e.NewValue, Template)}"); base.OnTemplateChanged(e); }
    }

    private sealed class ToldPicker : DatePicker
    {
        protected override Type StyleKeyOverride => typeof(DatePicker);
        protected override void OnSelectedDateChanged(object? sender, DatePickerSelectedValueChangedEventArgs e) { s_told.Add($"date {e.OldDate?.Year}>{e.NewDate?.Year}"); base.OnSelectedDateChanged(sender, e); }
    }

    private sealed class ToldShape : Path
    {
        protected override void OnGeometryChanged(object? sender, EventArgs e) { s_told.Add($"geometry {sender is Geometry}"); base.OnGeometryChanged(sender, e); }
    }

    /// <summary>Members that take texts, elements and changes of a property, or give an element.</summary>
    private static void TestMembersWithElements()
    {
        s_told.Clear();
        Assert(new LoudBox { Text = "small" }.Text == "SMALL", "the text of an own box is as it was set");

        var (moved, stays) = (new Border(), new TextBlock { Width = 5, Height = 5 });
        Canvas.SetLeft(stays, 7);
        var canvas = new ShiftedCanvas { Width = 100, Height = 50, Children = { moved, stays } };
        canvas.Measure(Size.Infinity);
        canvas.Arrange(new Rect(0, 0, 100, 50));
        Assert(moved.Bounds.X == 90 && stays.Bounds.X == 7, $"the children of a canvas are at {moved.Bounds} and {stays.Bounds}");

        var (first, last) = (new Button(), new Button());
        var panel = new TurnedPanel { Children = { first, last } };
        Assert(ReferenceEquals(((INavigableContainer)panel).GetControl(NavigationDirection.First, null, false), last), "the first of a turned panel is not its last");
        Assert(ReferenceEquals(panel.From(NavigationDirection.Next, first), last) && panel.From(NavigationDirection.Previous, first) is null, "the way through a panel is another one");

        var spinner = new ToldSpinner { AllowSpin = false, ValidSpinDirection = ValidSpinDirections.Increase };
        string told = Told();
        Assert(told == "allow True>False, directions Increase, Decrease>Increase" || told == "allow True>False, directions None>Increase", $"a spinner was told {told}");

        _ = new ToldSplitButton { IsChecked = true };
        told = Told();
        Assert(told == "checked True", $"a button was told {told}");

        _ = new ToldControl { Template = new FuncControlTemplate(static (_, _) => new Border()) };
        told = Told();
        Assert(told == "template True", $"a control was told {told}");

        int heard = 0;
        var picker = new ToldPicker();
        picker.SelectedDateChanged += (_, _) => heard++;
        picker.SelectedDate = new DateTimeOffset(new DateTime(2020, 1, 1));
        told = Told();
        Assert(told == "date >2020" && heard == 1, $"a picker was told {told}, and its event came {heard} times");

        var ellipse = new EllipseGeometry { RadiusX = 5, RadiusY = 5 };
        var window = new ToldWindow { Width = 100, Height = 100, Content = new ToldShape { Data = ellipse, Fill = Brushes.Red } };
        Told();
        window.Show();
        told = Told();
        Assert(told.Contains("visible False>True"), $"a window was told {told}");
        ellipse.RadiusX = 9;
        told = Told();
        Assert(told.Contains("geometry True"), $"a shape was told {told}");
        window.Close();
        Told();
    }

    /// <summary>A control asks its command again when it is told that this can change.</summary>
    private static void TestCommandSources()
    {
        foreach (var (source, says) in new (ICommandSource, Action<System.Windows.Input.ICommand>)[] { Of(new Button()), Of(new MenuItem()), Of(new SplitButton()) })
        {
            var command = new OwnCommand(static () => { });
            says(command);
            var window = new Window { Content = source, Width = 100, Height = 100 };
            window.Show();
            Assert(source.IsEffectivelyEnabled, $"a {source.GetType().Name} whose command can run is not enabled");
            command.Can = false;
            source.CanExecuteChanged(command, EventArgs.Empty);
            Assert(!source.IsEffectivelyEnabled, $"a {source.GetType().Name} did not ask its command again");
            window.Close();
        }

        int runs = 0;
        var own = new OwnCommand(() => runs++);
        var box = new CommandBox(own) { CommandParameter = "own" };
        HotKeyManager.SetHotKey(box, new KeyGesture(Key.J, KeyModifiers.Control));
        var shown = new Window { Content = box, Width = 100, Height = 100 };
        shown.Show();
        void Press() => shown.KeyPress(Key.J, RawInputModifiers.Control, PhysicalKey.J, null);
        Press();
        Assert(runs == 1 && own.Last is "own", $"The hot key of a class of an application runs its command, got {runs} with {own.Last}");
        own.Can = false;
        Press();
        (own.Can, box.IsEnabled) = (true, false);
        Press();
        Assert(runs == 1, $"and does not when that cannot run, or the element is not enabled, got {runs}");
        box.IsEnabled = true;
        Press();
        Assert(runs == 2, $"but does again, got {runs}");
        shown.Close();

        static (ICommandSource, Action<System.Windows.Input.ICommand>) Of(Control control)
            => ((ICommandSource)control, command => control.SetValue(control is Button ? Button.CommandProperty : control is MenuItem ? MenuItem.CommandProperty : SplitButton.CommandProperty, command));
    }
}
