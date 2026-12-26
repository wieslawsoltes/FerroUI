using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Linq;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Media;
using Avalonia.Input;
using Avalonia.Headless;
using Avalonia.Styling;
using Avalonia.Threading;
using Avalonia.VisualTree;

namespace FerroUI.Avalonia.Tests;

/// <summary>What FerroUI does itself for the items of a control, and what .NET hears of it.</summary>
internal static partial class Program
{
    /// <summary>A list that notes what FerroUI does with its containers.</summary>
    private sealed class NotingList : ListBox
    {
        public readonly List<string> Noted = [];
        protected override Type StyleKeyOverride => typeof(ListBox);
        protected override void PrepareContainerForItemOverride(Control container, object? item, int index)
        {
            Noted.Add($"prepare {index}");
            base.PrepareContainerForItemOverride(container, item, index);
        }

        protected override void ContainerForItemPreparedOverride(Control container, object? item, int index)
        {
            base.ContainerForItemPreparedOverride(container, item, index);
            Noted.Add($"prepared {index} {ReferenceEquals(container.DataContext, item)} {ReferenceEquals((container as ListBoxItem)?.Content, item)}");
        }

        protected override void ClearContainerForItemOverride(Control container)
        {
            Noted.Add($"clear {IndexFromContainer(container)}");
            base.ClearContainerForItemOverride(container);
        }
    }

    private sealed record Row(string Name)
    {
        public override string ToString() => Name;
    }

    /// <summary>The containers of a list show their items, whatever the list says of the type of its items, also when they show another one.</summary>
    private static void TestContainersOfItems()
    {
        var rows = Enumerable.Range(0, 200).Select(static i => new Row($"row {i}")).ToArray();
        foreach (IEnumerable items in new IEnumerable[] { rows.Select(static row => row.Name).ToList(), rows.ToList(), new ArrayList(rows), new ObservableCollection<object>(rows) })
        {
            var all = items.Cast<object>().ToArray();
            var list = new ListBox { ItemsSource = items, Width = 200, Height = 120 };
            var window = new Window { Width = 300, Height = 300, Content = list };
            window.Show();
            var scroll = list.GetVisualDescendants().OfType<ScrollViewer>().First();
            void Look(string when)
            {
                window.UpdateLayout();
                var shown = list.GetRealizedContainers().Cast<ListBoxItem>().ToArray();
                Assert(shown.Length > 2, $"{shown.Length} containers {when}");
                foreach (var one in shown)
                {
                    int index = list.IndexFromContainer(one);
                    Assert(index >= 0 && Equals(one.Content, all[index]) && Equals(one.DataContext, all[index]), $"{when}: the container at {index} has {one.Content} and {one.DataContext}");
                    Assert(one.IsVisible && one.IsEffectivelyVisible, $"{when}: the container at {index} is not visible");
                    Assert(one.GetVisualDescendants().OfType<TextBlock>().Any(text => text.Text == all[index].ToString()), $"{when}: the container at {index} does not show its text");
                }
            }

            Look("at first");
            foreach (int page in new[] { 1, 7, 3, 0 }) { scroll.Offset = new Vector(0, 120 * page); Look($"at page {page}"); }

            // Handlers that come late hear what happens from then on.
            var heard = new List<string>();
            list.ContainerPrepared += (_, e) => heard.Add($"+{e.Index} {Equals(e.Container.DataContext, all[e.Index])}");
            list.ContainerClearing += (_, _) => heard.Add("-");
            scroll.Offset = new Vector(0, 120 * 5);
            Look("with handlers");
            Assert(heard.Count(static one => one.EndsWith("True")) > 2 && heard.Contains("-") && !heard.Any(static one => one.EndsWith("False")), $"The handlers heard {string.Join(", ", heard)}");
            window.Close();
        }

        // A class of an application is asked for each container, in the same order: what it is given, what it shows, that it is ready.
        var noting = new NotingList { ItemsSource = rows, Width = 200, Height = 120 };
        var other = new Window { Width = 300, Height = 300, Content = noting };
        other.Show();
        int prepared = noting.Noted.Count(static one => one.StartsWith("prepared"));
        Assert(prepared > 2 && noting.Noted.Count(static one => one.StartsWith("prepare ")) == prepared && noting.Noted.All(static one => !one.EndsWith("False")), $"The class noted {string.Join(", ", noting.Noted)}");
        for (int i = 0; i < prepared; i++) Assert(noting.Noted.IndexOf($"prepare {i}") < noting.Noted.FindIndex(one => one.StartsWith($"prepared {i} ")), $"The container {i} was ready before it was prepared");
        noting.Noted.Clear();
        noting.ScrollIntoView(100);
        other.UpdateLayout();
        Assert(noting.Noted.Any(static one => one.StartsWith("clear")) && noting.Noted.Any(static one => one.StartsWith("prepared 100 True True")), $"The class noted {string.Join(", ", noting.Noted)}");
        other.Close();

        // Items that are elements are their own containers.
        var own = new ListBox { Items = { "a text", new ListBoxItem { Content = "a container" }, new TextBlock { Text = "an element" } } };
        var last = new Window { Width = 300, Height = 300, Content = own };
        last.Show();
        Assert(ReferenceEquals(own.ContainerFromIndex(1), own.Items[1]) && own.ContainerFromIndex(0) is ListBoxItem { Content: "a text" } && own.ContainerFromIndex(2) is ListBoxItem { Content: TextBlock }, "The items that are containers are their own");
        last.Close();

        // One that is not seen stays in its panel, hidden, and is marked as the others are. One that leaves the items is shown by the control that gets it.
        var kept = Enumerable.Range(0, 40).Select(static row => new ListBoxItem { Content = $"row {row}", Height = 30 }).ToArray();
        var (many, few) = (new ListBox { Width = 200, Height = 120 }, new ListBox { Width = 200, Height = 120 });
        foreach (var row in kept) many.Items.Add(row);
        var both = new Window { Width = 300, Height = 300, Content = new StackPanel { Children = { many, few } } };
        both.Show();
        foreach (int index in new[] { 39, 1, 39, 1 })
        {
            many.SelectedIndex = index;
            both.UpdateLayout();
            Dispatcher.UIThread.RunJobs();
            Assert(many.SelectedIndex == index && kept.All(row => row.IsSelected == (row == kept[index])), $"The row {index} is selected, not {many.SelectedIndex}");
            Assert(kept[index].IsVisible && !kept[40 - index].IsVisible && kept[40 - index].GetVisualParent() is VirtualizingStackPanel, $"The panel shows the row {index}, and has the row {40 - index}");
        }
        many.Items.RemoveAt(39);
        few.Items.Add(kept[39]);
        both.UpdateLayout();
        Assert(kept[39].IsEffectivelyVisible && kept[39].Bounds.Height == 30 && few.IsVisualAncestorOf(kept[39]), "The other control shows the row it gets");
        both.Close();
    }

    /// <summary>Items and the one that is selected, of one data context.</summary>
    private sealed class Choice(params string[] items) : INotifyPropertyChanged
    {
        private string? _selected;
        public event PropertyChangedEventHandler? PropertyChanged;
        public ObservableCollection<string> Items { get; } = new(items);
        public int Written;
        public string? Selected
        {
            get => _selected;
            set { _selected = value; Written++; PropertyChanged?.Invoke(this, new(nameof(Selected))); }
        }
    }

    private sealed class ContextList : ListBox
    {
        public readonly List<string> Noted = [];
        protected override Type StyleKeyOverride => typeof(ListBox);
        protected override void OnDataContextBeginUpdate() { base.OnDataContextBeginUpdate(); Noted.Add($"begin {SelectedItem}"); }
        protected override void OnDataContextEndUpdate() { base.OnDataContextEndUpdate(); Noted.Add($"end {SelectedItem}"); }
        protected override void OnInitialized() { base.OnInitialized(); Noted.Add($"initialized {SelectedIndex}"); }
    }

    /// <summary>Another data context changes the items and the selected one at once: neither the old context nor the new one is written a selection that is none.</summary>
    private static void TestSelectionAcrossDataContexts()
    {
        foreach (var list in new SelectingItemsControl[] { new ListBox(), new ComboBox(), new ContextList(), new TabStrip() })
        {
            list.Bind(ItemsControl.ItemsSourceProperty, new Binding(nameof(Choice.Items)));
            list.Bind(SelectingItemsControl.SelectedItemProperty, new Binding(nameof(Choice.Selected)) { Mode = BindingMode.TwoWay });
            var (first, second) = (new Choice("a", "b", "c") { Selected = "b" }, new Choice("c", "d") { Selected = "d" });
            string name = list.GetType().Name;
            var window = new Window { Width = 300, Height = 300, Content = list, DataContext = first };
            window.Show();
            Assert(list.SelectedIndex == 1 && Equals(list.SelectedItem, "b"), $"{name} has selected {list.SelectedIndex} {list.SelectedItem}");
            var (before, after) = (first.Written, second.Written);
            var heard = new List<string>();
            list.SelectionChanged += (_, e) => heard.Add($"{string.Join("", e.RemovedItems.Cast<object>())}>{string.Join("", e.AddedItems.Cast<object>())} {list.SelectedIndex}");
            window.DataContext = second;
            Assert(list.SelectedIndex == 1 && Equals(list.SelectedItem, "d") && first.Selected == "b" && second.Selected == "d", $"{name} has selected {list.SelectedIndex} {list.SelectedItem} of the second, the first has {first.Selected}, the second {second.Selected}");
            Assert(first.Written == before, $"{name} wrote the old context {first.Written - before} times");
            Assert(heard.Count > 0 && heard[^1].EndsWith(" 1"), $"{name} heard {string.Join(", ", heard)}");
            window.DataContext = first;
            Assert(list.SelectedIndex == 1 && first.Selected == "b" && second.Selected == "d", $"{name} went back to {list.SelectedIndex}, the second has {second.Selected}");
            first.Selected = "a";
            list.SelectedIndex = 2;
            Assert(first.Selected == "c", $"{name} writes what is selected later, not {first.Selected}");
            if (list is ContextList noting) Assert(noting.Noted.Count(static one => one.StartsWith("begin")) == noting.Noted.Count(static one => one.StartsWith("end")) && noting.Noted.Contains("end d"), $"The class noted {string.Join(", ", noting.Noted)}");
            window.Close();
        }

        // An update around the change of the context, and one that ends in it.
        var updated = new ListBox { ItemsSource = new[] { "x", "y", "z" } };
        updated.BeginInit();
        updated.SelectedIndex = 2;
        updated.DataContext = new Choice();
        updated.DataContext = null;
        Assert(updated.SelectedIndex == 2, $"What waits is what is read, not {updated.SelectedIndex}");
        updated.EndInit();
        Assert(updated.SelectedIndex == 2 && Equals(updated.SelectedItem, "z"), $"The end selects {updated.SelectedIndex}");
    }

    /// <summary>What an application marks as selected among the items it puts into a control is selected when the control is initialized.</summary>
    private static void TestMarkedItems()
    {
        static T Shown<T>(T control) where T : Control { new Window { Width = 300, Height = 300, Content = control }.Show(); return control; }
        static void Close(Control control) => (TopLevel.GetTopLevel(control) as Window)?.Close();

        var box = Shown(new ComboBox { Items = { "a", new ComboBoxItem { Content = "b" }, new ComboBoxItem { Content = "c", IsSelected = true }, new ComboBoxItem { Content = "d", IsSelected = true } } });
        Assert(box.SelectedIndex == 2, $"The first one that is marked is selected, not {box.SelectedIndex}");
        Close(box);
        var many = Shown(new ListBox { SelectionMode = SelectionMode.Multiple, Items = { new ListBoxItem { IsSelected = true }, "b", new ListBoxItem { IsSelected = true } } });
        Assert(string.Join(",", many.Selection.SelectedIndexes) == "0,2", $"All that are marked are selected, not {string.Join(",", many.Selection.SelectedIndexes)}");
        Close(many);
        var chosen = Shown(new ComboBox { Items = { new ComboBoxItem(), new ComboBoxItem { IsSelected = true }, new ComboBoxItem() }, SelectedIndex = 2 });
        Assert(chosen.SelectedIndex == 2, $"What is selected already stays, not {chosen.SelectedIndex}");
        Close(chosen);
        // A list shows its items at once, and an item that is shown says itself whether it is selected.
        var listed = Shown(new ListBox { Items = { new ListBoxItem(), new ListBoxItem { IsSelected = true }, new ListBoxItem() }, SelectedIndex = 2 });
        Assert(listed.SelectedIndex == 1, $"The marked item that is shown is selected, not {listed.SelectedIndex}");
        Close(listed);
        var tabs = Shown(new TabControl { Items = { new TabItem { Header = "a" }, new TabItem { Header = "b", IsSelected = true } } });
        Assert(tabs.SelectedIndex == 1 && ReferenceEquals(tabs.SelectedItem, tabs.Items[1]), $"The tab that is marked is selected, not {tabs.SelectedIndex}");
        Close(tabs);
        var first = Shown(new TabControl { Items = { new TabItem { Header = "a" }, new TabItem { Header = "b" } } });
        Assert(first.SelectedIndex == 0, $"The first tab is selected, not {first.SelectedIndex}");
        Close(first);

        // A class that hears of the initialization, a handler, and a value that is set before its item is there.
        var hearing = new ContextList { Items = { new ListBoxItem(), new ListBoxItem { IsSelected = true } } };
        int seen = -2;
        hearing.Initialized += (_, _) => seen = hearing.SelectedIndex;
        Close(Shown(hearing));
        Assert(hearing.Noted.Contains("initialized 1") && seen == -1, $"The class noted {string.Join(", ", hearing.Noted)}, the handler saw {seen}");
        var valued = new ListBox();
        Assert(valued.SelectedIndex == -1, "Nothing is selected of no items");
        valued.SelectedValue = "b";
        valued.Items.Add("a");
        valued.Items.Add("b");
        Close(Shown(valued));
        Assert(valued.SelectedIndex == 1, $"The item with the value is selected, not {valued.SelectedIndex}");
    }

    /// <summary>A list that moves its selection as its keys do.</summary>
    private sealed class MovingList : ListBox
    {
        protected override Type StyleKeyOverride => typeof(ListBox);
        public bool Move(NavigationDirection way) => MoveSelection(way, wrap: true);
    }

    /// <summary>What official tests check with services FerroUI has in another form: a UI thread for each test, no keyboard, and a timer that outlives its press.</summary>
    private static void TestFocusAndSelection()
    {
        static T Shown<T>(T control) where T : Control { new Window { Width = 300, Height = 300, Content = control }.Show(); return control; }
        static Window Of(Control control) => (Window)TopLevel.GetTopLevel(control)!;
        static Point At(Control control) => control.TranslatePoint(new Point(5, 5), Of(control))!.Value;
        static void Click(Control control) { Of(control).MouseMove(At(control)); Of(control).MouseDown(At(control), MouseButton.Left); Of(control).MouseUp(At(control), MouseButton.Left); }

        // Looking for an item that takes the focus ends where none does.
        foreach (var (way, selected) in new[] { (NavigationDirection.Next, 0), (NavigationDirection.First, -1), (NavigationDirection.Last, -1) })
        {
            var moving = Shown(new MovingList { Items = { new ListBoxItem { Focusable = false }, new ListBoxItem { Focusable = false } }, SelectedIndex = selected });
            Assert(!moving.Move(way) && moving.SelectedIndex == selected, $"{way} selects {moving.SelectedIndex}");
            Of(moving).Close();
        }

        // Of equal items the one that is pressed is selected, and that one is brought into view.
        var list = Shown(new ListBox { ItemsSource = new[] { "a", "b", "c", "a", "b", "c" }, SelectionMode = SelectionMode.AlwaysSelected });
        Click(list.ContainerFromIndex(1)!);
        var (pressed, asked) = (list.ContainerFromIndex(3)!, new List<object?>());
        list.AddHandler(Control.RequestBringIntoViewEvent, (_, e) => asked.Add(e.TargetObject), handledEventsToo: true);
        Click(pressed);
        Dispatcher.UIThread.RunJobs();
        Assert(list.SelectedIndex == 3 && list.GetRealizedContainers().Single(static one => one.Classes.Contains(":selected")) == pressed, $"The item at 3 is selected, not {list.SelectedIndex}");
        Assert(asked.Count > 0 && asked.All(one => one == pressed), $"Shown are {string.Join(", ", asked.Select(one => list.IndexFromContainer((Control)one!)))}");
        Of(list).Close();

        // An element that gets the focus is scrolled to where its scroll viewer does that.
        foreach (bool scrolls in new[] { true, false })
        {
            var last = new Button { Height = 900 };
            var viewer = Shown(new ScrollViewer { BringIntoViewOnFocusChange = scrolls, Content = new StackPanel { Children = { new Button { Height = 900 }, last } } });
            last.Focus();
            Of(last).UpdateLayout();
            Assert(last.IsFocused && viewer.Offset.Y > 0 == scrolls, $"The offset is {viewer.Offset.Y} where it scrolls: {scrolls}");
            Of(viewer).Close();
        }

        // A finger gives the focus when it leaves, not when it comes.
        var touched = Shown(new Button { Width = 50, Height = 50 });
        var finger = new Pointer(Pointer.GetNextFreeId(), PointerType.Touch, true);
        touched.RaiseEvent(new PointerPressedEventArgs(touched, finger, Of(touched), default, 0, new(RawInputModifiers.LeftMouseButton, PointerUpdateKind.LeftButtonPressed), KeyModifiers.None));
        Assert(!touched.IsFocused, "The finger is still there");
        touched.RaiseEvent(new PointerReleasedEventArgs(touched, finger, Of(touched), default, 1, new(RawInputModifiers.None, PointerUpdateKind.LeftButtonReleased), KeyModifiers.None, MouseButton.Left));
        Assert(touched.IsFocused, "The finger left");
        Of(touched).Close();

        // A press is held when its time is over, and not when it ended or went away before.
        var held = Shown(new Border { Background = Brushes.Red });
        InputElement.SetIsHoldWithMouseEnabled(held, true);
        var states = new List<HoldingState>();
        held.AddHandler(InputElement.HoldingEvent, (_, e) => states.Add(e.HoldingState));
        foreach (var (what, ends) in new (int, Action<Window>)[] { (0, static window => window.MouseUp(new Point(50, 50), MouseButton.Left)), (0, static window => window.MouseMove(new Point(150, 150))), (1, static _ => { }) })
        {
            Of(held).MouseDown(new Point(50, 50), MouseButton.Left);
            ends(Of(held));
            using var time = new System.Threading.CancellationTokenSource(400);
            Dispatcher.UIThread.MainLoop(time.Token);
            Assert(states.Count(static state => state == HoldingState.Started) == what, $"Held {what} times: {string.Join(", ", states)}");
            Of(held).MouseUp(new Point(50, 50), MouseButton.Left);
        }
        Of(held).Close();

        // An element hears that there are other resources when it comes into the tree of a window, and not while its parent is in none.
        var (below, heard) = (new Border(), 0);
        below.ResourcesChanged += (_, _) => heard++;
        var around = new Decorator { Resources = { { "a", "b" } }, Child = below };
        Assert(heard == 0, $"Its parent is in no tree, heard {heard}");
        var inTree = Shown(new Decorator());
        inTree.Child = around;
        Assert(heard == 1, $"The resources around it are others once, heard {heard}");
        Of(inTree).Close();

        var box = Shown(new AutoCompleteBox { ItemsSource = new[] { "a" }, FilterMode = AutoCompleteFilterMode.Custom });
        Exception? missing = null;
        try { box.Text = "a"; } catch (Exception e) { missing = e; }
        Assert(missing?.GetType() == typeof(Exception), $"A filter of its own is needed, and that is an Exception: {missing?.GetType().Name}");
        Of(box).Close();
    }

    /// <summary>A node of a tree, which may be selected.</summary>
    private sealed class TreeRow : INotifyPropertyChanged
    {
        public string Name { get; init; } = "";
        public ObservableCollection<TreeRow> Children { get; init; } = [];
        public bool IsSelected { get; set { field = value; PropertyChanged?.Invoke(this, new(nameof(IsSelected))); } }
        public event PropertyChangedEventHandler? PropertyChanged;
        public override string ToString() => Name;
    }

    /// <summary>FerroUI selects in a tree, and .NET has the list of what is selected: also when all items of a row, or of the tree, are gone at once.</summary>
    private static void TestSelectionOfATree()
    {
        static TreeRow[] Nodes(ObservableCollection<TreeRow> all) => [.. all.SelectMany(static one => Nodes(one.Children).Prepend(one))];
        static (TreeView, ObservableCollection<TreeRow>) Shown(SelectionMode mode, params string[] selected)
        {
            ObservableCollection<TreeRow> all = [new() { Name = "root", Children = [new() { Name = "one" }, new() { Name = "two", Children = [new() { Name = "leaf" }] }] }, new() { Name = "other" }];
            foreach (var node in Nodes(all)) node.IsSelected = selected.Contains(node.Name);
            var tree = new TreeView { ItemsSource = all, SelectionMode = mode, ItemTemplate = new FuncTreeDataTemplate<TreeRow>(static (one, _) => new TextBlock { Text = one?.Name }, static one => one.Children) };
            if (selected.Length > 0) tree.Styles.Add(new Style(static x => x.OfType<TreeViewItem>()) { Setters = { new Setter(TreeViewItem.IsSelectedProperty, new Binding(nameof(TreeRow.IsSelected))) } });
            new Window { Width = 300, Height = 300, Content = tree }.Show();
            foreach (var row in tree.GetRealizedTreeContainers().OfType<TreeViewItem>().ToArray()) tree.ExpandSubTree(row);
            Dispatcher.UIThread.RunJobs();
            return (tree, all);
        }
        static string Selected(TreeView tree) => $"{tree.SelectedItem}: {string.Join(" ", tree.SelectedItems.Cast<object>())}";
        static void Close(TreeView tree) => ((Window)TopLevel.GetTopLevel(tree)!).Close();

        // The items of a row go one by one, or all at once, and with them those that are selected; the others stay.
        foreach (bool isOne in new[] { true, false })
        {
            var (tree, all) = Shown(SelectionMode.Multiple);
            foreach (var item in new[] { all[1], all[0].Children[1] }) tree.SelectedItems.Add(item);
            List<string> gone = [];
            tree.SelectionChanged += (_, e) => gone.Add($"-{string.Join(" ", e.RemovedItems.Cast<object>())} +{string.Join(" ", e.AddedItems.Cast<object>())}");
            if (isOne) all[0].Children.RemoveAt(1);
            else all[0].Children.Clear();
            Assert(Selected(tree) == "other: other" && string.Join("|", gone) == "-two +", $"Selected are {Selected(tree)} after {string.Join("|", gone)}");
            all.Clear();
            Assert(tree.SelectedItem is null && tree.SelectedItems.Count == 0 && gone[^1] == "-other +", $"Selected are {Selected(tree)} after {string.Join("|", gone)}");
            Close(tree);
        }

        // What is selected stays while a row gets items one by one and has them moved, and goes with an item another one takes the place of, and with the list.
        var (many, first) = Shown(SelectionMode.Multiple);
        var row = first[0];
        while (row.Children.Count < 40) { row.Children.Insert(row.Children.Count / 2, new() { Name = $"{row.Children.Count}" }); if (row.Children.Count % 10 == 0) many.SelectedItems.Add(row.Children[row.Children.Count / 2]); }
        for (int at = 0; at < 10; at++) row.Children.Move(at, 39 - at);
        Dispatcher.UIThread.RunJobs();
        string names = Selected(many);
        Assert(many.SelectedItems.Count == 4 && many.SelectedItems.Cast<object>().All(row.Children.Contains), $"Selected are {names} after items came and moved");
        var third = (TreeRow)many.SelectedItems[2]!;
        row.Children[row.Children.IndexOf(third)] = new() { Name = "another" };
        Assert(many.SelectedItems.Count == 3 && !many.SelectedItems.Contains(third), $"Selected are {Selected(many)} after the third of {names} had another one in its place");
        ((TreeViewItem)many.TreeContainerFromItem(row)!).ItemsSource = new[] { new TreeRow { Name = "of another list" } };
        Assert(many.SelectedItems.Count == 0 && many.SelectedItem is null, $"Selected are {Selected(many)} after the row got another list");
        Close(many);

        // A row below another that is marked by a style is selected as one of the tree itself is.
        var (marked, _) = Shown(SelectionMode.Multiple, "root", "two");
        Assert(Selected(marked) == "root: root two", $"Marked are {Selected(marked)}");
        Close(marked);
        var (single, nodes) = Shown(SelectionMode.Single, "root", "two");
        Assert(Selected(single) == "two: two" && Nodes(nodes).Single(static one => one.IsSelected).Name == "two", $"The last one that is marked is selected: {Selected(single)}");
        Close(single);

        // A row that left the tree still makes rows for its items.
        var (left, model) = Shown(SelectionMode.Single);
        var two = model[0].Children[1];
        model[0].Children.Remove(two);
        two.Children.Add(new() { Name = "new" });
        model[0].Children.Add(two);
        Dispatcher.UIThread.RunJobs();
        Assert(left.TreeContainerFromItem(two) is TreeViewItem { ItemCount: 2 }, "The row is there again with both items");
        Close(left);
    }

    /// <summary>What is not there is not made up: a command that is not found cannot be run, a text that is no date is none, and what cannot be read is the default.</summary>
    private static void TestWhatIsNotThere()
    {
        foreach (var control in new Control[] { new Button { [!Button.CommandProperty] = new Binding("Run") }, new MenuItem { [!MenuItem.CommandProperty] = new Binding("Run") } })
        {
            var window = new Window { Width = 300, Height = 300, Content = control is MenuItem item ? new Menu { Items = { item } } : control };
            window.Show();
            List<bool> enabled = [];
            foreach (var model in new object?[] { new object(), new { Run = new Doing(true) }, new { Run = new Doing(false) }, new object() })
            {
                control.DataContext = model;
                enabled.Add(control.IsEffectivelyEnabled);
            }
            Assert(enabled is [false, true, false, false], $"{control.GetType().Name} is enabled: {string.Join(" ", enabled)}");
            window.Close();
        }

        var dates = new CalendarDatePicker { TextConverter = new DayText() };
        new Window { Width = 300, Height = 300, Content = dates }.Show();
        var box = dates.GetVisualDescendants().OfType<TextBox>().First();
        List<string> read = [];
        foreach (string typed in new[] { "day 3", "day 9", "no day" })
        {
            box.Text = typed;
            box.RaiseEvent(new KeyEventArgs { RoutedEvent = InputElement.KeyDownEvent, Key = Key.Enter });
            read.Add($"{dates.SelectedDate?.Day} {dates.Text}");
        }
        Assert(string.Join(", ", read) == "3 day 3, 9 day 9, 9 day 9", $"The dates are {string.Join(", ", read)}");
        ((Window)TopLevel.GetTopLevel(dates)!).Close();

        var text = new TextBlock();
        var run = new global::Avalonia.Controls.Documents.Run("Hello");
        text.Inlines!.Add(run);
        text.Inlines = null;
        Assert(run.Parent is null, "The text has it no more");
        text.Inlines = [run];
        Assert(run.Parent == text && text.Inlines.Text == "Hello", "The text has it again");

        // Markup that is read when the program runs binds to the items of a list and of a dictionary, and to what a class calls its members, by types.
        var books = (StackPanel)global::Avalonia.Markup.Xaml.AvaloniaRuntimeXamlLoader.Load("<StackPanel xmlns='https://github.com/avaloniaui' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml' " +
            "xmlns:l='clr-namespace:Avalonia.Own.Things' x:DataType='l:Shelf'><TextBlock Text='{CompiledBinding Books[1]}'/><TextBlock Text='{CompiledBinding Places[top]}'/><TextBlock Text='{CompiledBinding AvaloniaNotes}'/></StackPanel>", typeof(global::Avalonia.Own.Things.Shelf).Assembly);
        books.DataContext = new global::Avalonia.Own.Things.Shelf();
        Assert(books.Children is [TextBlock { Text: "second" }, TextBlock { Text: "3" }, TextBlock { Text: "note" }], $"The books are {string.Join(", ", books.Children.Select(static one => ((TextBlock)one).Text))}");

        Assert(Refuses<InvalidOperationException>(static () => new DataTemplates { new global::Avalonia.Markup.Xaml.Templates.DataTemplate() }), "A template without a type can not be found in a list");
        var words = new global::Avalonia.Media.TextFormatting.Unicode.WordBreakEnumerator("two words");
        List<string> parts = [];
        while (words.MoveNext(out var word)) parts.Add($"{word.Offset} {word.Text}");
        Assert(string.Join(", ", parts) == "0 two, 3  , 4 words", $"The words are {string.Join(", ", parts)}");
        Assert(!PixelSize.TryParse("1024x768", out var size) && size == default, $"The size is {size}");
        Assert(!Color.TryParse("no color", out var color) && color == default, $"The color is {color}");

        // What cannot be done for a reason of its own is an Exception, whose text is that of FerroUI alone.
        var (left, right) = (new Border(), new Border());
        RelativePanel.SetRightOf(left, right);
        RelativePanel.SetRightOf(right, left);
        Exception? failure = null;
        try { new RelativePanel { Children = { left, right } }.Measure(new Size(100, 100)); } catch (Exception e) { failure = e; }
        Assert(failure?.GetType() == typeof(Exception) && failure.Message == "RelativePanel error: Circular dependency detected. Layout could not complete.", $"The failure is {failure?.GetType().Name}: {failure?.Message}");
    }

    /// <summary>The theme of FerroUI shows the errors of a control, and gives them to the box in it.</summary>
    private static void TestErrorsShown()
    {
        foreach (var control in new Control[] { new TextBox(), new AutoCompleteBox(), new CalendarDatePicker(), new ComboBox(), new NumericUpDown() })
        {
            string name = control.GetType().Name;
            object[] errors = ["It is wrong", new Row("no row"), 3, "four", "five", "six"];
            var window = new Window { Width = 300, Height = 300, Content = control };
            window.Show();
            DataValidationErrors.SetErrors(control, errors);
            window.UpdateLayout();
            var shown = control.GetVisualDescendants().OfType<DataValidationErrors>().Where(static one => one.Owner is { } owner && DataValidationErrors.GetHasErrors(owner)).ToArray();
            Assert(shown.Any(one => DataValidationErrors.GetErrors(one.Owner!)!.SequenceEqual(errors)), $"{name}: the errors are not those of a control in it");
            var texts = shown.SelectMany(static one => one.GetVisualDescendants().OfType<TextBlock>()).Select(static text => text.Text).ToArray();
            Assert(errors.All(error => texts.Contains(error.ToString())), $"{name} shows {string.Join(", ", texts)}");

            DataValidationErrors.SetErrors(control, new List<object> { "another" });
            window.UpdateLayout();
            texts = shown.SelectMany(static one => one.GetVisualDescendants().OfType<TextBlock>()).Where(static text => text.IsEffectivelyVisible).Select(static text => text.Text).ToArray();
            Assert(texts.Contains("another") && !texts.Contains("four"), $"{name} shows {string.Join(", ", texts)}");
            DataValidationErrors.ClearErrors(control);
            window.UpdateLayout();
            Assert(!shown.Any(static one => DataValidationErrors.GetHasErrors(one.Owner!) || DataValidationErrors.GetErrors(one.Owner!)?.Any() == true), $"{name} has no errors any more");
            window.Close();
        }

        // What an application gives a box in the template of a control as a current value lasts until that control has another one for it.
        var around = new AutoCompleteBox { Foreground = Brushes.Green };
        var host = new Window { Width = 300, Height = 300, Content = around };
        host.Show();
        var box = around.GetVisualDescendants().OfType<TextBox>().First();
        List<string> colors = [$"{box.Foreground}"];
        box.PropertyChanged += (_, e) => { if (e.Property == TextBox.ForegroundProperty) colors.Add($"{e.OldValue} to {e.NewValue}"); };
        box.SetCurrentValue(TextBox.ForegroundProperty, Brushes.Red);
        around.Foreground = Brushes.Blue;
        Assert(string.Join(", ", colors) == "Green, Green to Red, Red to Blue" && Equals(box.Foreground, Brushes.Blue), $"The colors are {string.Join(", ", colors)} and {box.Foreground}");

        // Who hears a current value hears it once, with the one before, and may write again meanwhile. The box follows in FerroUI.
        colors.Clear();
        List<string> heard = [];
        around.PropertyChanged += (_, e) =>
        {
            if (e.Property != AutoCompleteBox.ForegroundProperty) return;
            heard.Add($"{e.OldValue} to {e.NewValue}, set: {around.IsSet(AutoCompleteBox.ForegroundProperty)}, shown: {around.Foreground}");
            if (Equals(e.NewValue, Brushes.Red)) around.SetCurrentValue(AutoCompleteBox.ForegroundProperty, Brushes.Yellow);
        };
        around.SetCurrentValue(AutoCompleteBox.ForegroundProperty, Brushes.Red);
        Assert(string.Join("; ", heard) == "Blue to Red, set: True, shown: Red; Red to Yellow, set: True, shown: Yellow", $"A current value is heard as {string.Join("; ", heard)}");
        Assert(Equals(around.Foreground, Brushes.Yellow) && Equals(box.Foreground, Brushes.Yellow) && colors[^1].EndsWith(" to Yellow", StringComparison.Ordinal), $"The box follows with {string.Join(", ", colors)}, and shows {box.Foreground}");
        host.Close();
    }

    /// <summary>What a tab shows has the data context of the tab, by a binding of either of them, and that of no other one for a moment.</summary>
    private static void TestDataOfTabs()
    {
        foreach (bool isOnTab in new[] { true, false })
        {
            (TabItem Tab, UserControl View, TextBlock Text) Made(string path)
            {
                var text = new TextBlock { [!TextBlock.TextProperty] = new Binding("Name") };
                var view = new UserControl { Content = text };
                var tab = new TabItem { Header = path, Content = view };
                (isOnTab ? tab : (Control)view).Bind(StyledElement.DataContextProperty, new Binding(path));
                return (tab, view, text);
            }

            var (one, two) = (Made("One"), Made("Two"));
            var tabs = new TabControl { DataContext = new { One = new Row("one"), Two = new Row("two") }, Items = { one.Tab, two.Tab } };
            var window = new Window { Width = 300, Height = 300, Content = tabs };
            window.Show();
            Assert(one.View.DataContext is Row { Name: "one" } && one.Text.Text == "one", $"The first tab shows {one.View.DataContext ?? "nothing"} {one.Text.Text}");
            List<object?> seen = [];
            two.View.DataContextChanged += (_, _) => seen.Add(two.View.DataContext);
            tabs.SelectedIndex = 1;
            window.UpdateLayout();
            Assert(two.View.DataContext is Row { Name: "two" } && two.Text.Text == "two", $"The second tab shows {two.View.DataContext ?? "nothing"} {two.Text.Text}");
            Assert(!isOnTab || seen.All(static data => data is Row { Name: "two" }), $"The second tab had {string.Join(", ", seen.Select(static data => data ?? "nothing"))}");
            tabs.SelectedIndex = 0;
            window.UpdateLayout();
            Assert(one.View.DataContext is Row { Name: "one" } && one.Text.Text == "one", $"The first tab shows {one.View.DataContext ?? "nothing"} {one.Text.Text} again");
            window.Close();
        }
    }

    private sealed class Doing(bool can) : System.Windows.Input.ICommand
    {
        public event EventHandler? CanExecuteChanged { add { } remove { } }
        public bool CanExecute(object? parameter) => can;
        public void Execute(object? parameter) { }
    }

    /// <summary>The days of one month as texts.</summary>
    private sealed class DayText : global::Avalonia.Data.Converters.IValueConverter
    {
        public object? Convert(object? value, Type targetType, object? parameter, System.Globalization.CultureInfo culture) => value is DateTime date ? $"day {date.Day}" : null;
        public object? ConvertBack(object? value, Type targetType, object? parameter, System.Globalization.CultureInfo culture)
            => targetType == typeof(DateTime?) && value is string text && int.TryParse(text.Replace("day ", ""), out int day) ? new DateTime(2024, 5, day) : AvaloniaProperty.UnsetValue;
    }
}
