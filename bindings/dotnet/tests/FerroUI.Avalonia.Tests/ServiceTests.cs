using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Threading;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Animation;
using Avalonia.Controls;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Controls.Converters;
using Avalonia.Controls.Documents;
using Avalonia.Controls.Notifications;
using Avalonia.Controls.Presenters;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Selection;
using Avalonia.Data;
using Avalonia.Headless;
using Avalonia.Input;
using Avalonia.Input.Platform;
using Avalonia.Input.Raw;
using Avalonia.Input.TextInput;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.Controls.Templates;
using Avalonia.Media;
using Avalonia.Media.Fonts;
using Avalonia.Input.GestureRecognizers;
using Avalonia.Media.Imaging;
using Avalonia.Platform;
using Avalonia.Platform.Storage;
using Avalonia.Styling;
using Avalonia.Threading;
using FerroUI.Avalonia.Interop;
using Avalonia.VisualTree;

namespace FerroUI.Avalonia.Tests;

internal static partial class Program
{
    /// <summary>What a task gives, with the work of the dispatcher and of the thread pool it waits for.</summary>
    private static T Wait<T>(Task<T> task)
    {
        bool ended = SpinWait.SpinUntil(() => { Dispatcher.UIThread.RunJobs(); return task.IsCompleted; }, TimeSpan.FromSeconds(10));
        Assert(ended, "The task has not ended");
        return task.GetAwaiter().GetResult();
    }

    private static void Wait(Task task) => Wait(task.ContinueWith(ended => { ended.GetAwaiter().GetResult(); return true; }, TaskContinuationOptions.ExecuteSynchronously));

    private static void TestPlatformServices()
    {
        var target = new Border { Width = 100, Height = 100, Background = Brushes.Red };
        var window = new Window { Width = 200, Height = 100, Content = target };
        window.Show();
        Dispatcher.UIThread.RunJobs();

        // The clipboard: text, bytes of the application, files, and what only this process has.
        var clipboard = window.Clipboard!;
        Wait(clipboard.SetTextAsync("grüße"));
        Assert(Wait(clipboard.TryGetTextAsync()) == "grüße", "The text is on the clipboard");
        var own = DataFormat.CreateBytesApplicationFormat("ferroui-tests.bytes");
        var named = DataFormat.CreateStringApplicationFormat("ferroui-tests.text");
        var inProcess = DataFormat.CreateInProcessFormat<Border>("ferroui-tests.object");
        var path = Path.Combine(Path.GetTempPath(), $"ferroui-{Guid.NewGuid():N}.txt");
        File.WriteAllText(path, "content");
        var data = new DataTransfer();
        var item = new DataTransferItem();
        item.Set(own, [1, 2, 3]);
        item.Set(named, "name");
        item.Set(inProcess, target);
        data.Add(item);
        data.Add(DataTransferItem.CreateFile(Wait(window.StorageProvider.TryGetFileFromPathAsync(path))!));
        Wait(clipboard.SetDataAsync(data));
        var read = Wait(clipboard.TryGetDataAsync())!;
        Assert(read.Contains(own) && read.Contains(named) && read.Contains(DataFormat.File) && !read.Contains(inProcess), $"The formats: {string.Join(", ", read.Formats)}");
        Assert(Wait(read.TryGetValueAsync(own))!.SequenceEqual(new byte[] { 1, 2, 3 }), "The bytes of the application");
        Assert(Wait(read.TryGetValueAsync(named)) == "name", "The text of the application");
        Assert(Wait(read.TryGetFileAsync())!.TryGetLocalPath() == path, "The file");
        Assert(ReferenceEquals(Wait(clipboard.TryGetInProcessDataAsync()), data), "The data of this process");
        Wait(clipboard.ClearAsync());
        Assert(Wait(clipboard.TryGetTextAsync()) is null && Wait(clipboard.TryGetInProcessDataAsync()) is null, "The clipboard is empty");

        // Storage items.
        var file = Wait(window.StorageProvider.TryGetFileFromPathAsync(path))!;
        using (var stream = new StreamReader(Wait(file.OpenReadAsync()))) Assert(stream.ReadToEnd() == "content", "The content of the file");
        Assert(file.Name == Path.GetFileName(path) && Wait(file.GetBasicPropertiesAsync()).Size == 7, "The properties of the file");
        Assert(Wait(window.StorageProvider.OpenFileBookmarkAsync(Wait(file.SaveBookmarkAsync())!))!.TryGetLocalPath() == path, "The bookmark of the file");
        Wait(file.DeleteAsync());
        Assert(!File.Exists(path) && Wait(window.StorageProvider.TryGetFileFromPathAsync(path)) is null, "The file is gone");
        Assert(Wait(window.StorageProvider.OpenFilePickerAsync(new FilePickerOpenOptions { FileTypeFilter = [new("Text") { Patterns = ["*.txt"] }] })).Count == 0, "Nothing is picked");

        // A drag: the target sees the data and its position, and says what a drop does.
        var log = new List<string>();
        DragDrop.SetAllowDrop(target, true);
        DragDrop.AddDragEnterHandler(target, (_, e) => log.Add($"enter {e.GetPosition(target)}"));
        DragDrop.AddDragOverHandler(target, (_, e) => { log.Add($"over {e.DragEffects} {e.DataTransfer.TryGetText()}"); e.DragEffects = DragDropEffects.Link; });
        target.AddHandler(DragDrop.DropEvent, (_, e) => log.Add($"drop {e.KeyModifiers} {ReferenceEquals(e.DataTransfer.TryGetValue(inProcess), target)}"));
        var dragged = new DataTransfer();
        var carried = new DataTransferItem();
        carried.SetText("dragged");
        carried.Set(inProcess, target);
        dragged.Add(carried);
        window.DragDrop(new Point(100, 50), RawDragEventType.DragEnter, dragged, DragDropEffects.Copy | DragDropEffects.Link);
        window.DragDrop(new Point(100, 50), RawDragEventType.DragOver, dragged, DragDropEffects.Copy | DragDropEffects.Link);
        window.DragDrop(new Point(100, 50), RawDragEventType.Drop, dragged, DragDropEffects.Copy | DragDropEffects.Link, RawInputModifiers.Control);
        Assert(string.Join("; ", log) == "enter 50, 50; over Copy, Link dragged; drop Control True", $"The events of a drag: {string.Join("; ", log)}");
        window.Close();
    }

    private static void TestLayers()
    {
        var target = new Border { Width = 100, Height = 40, Background = Brushes.Red };
        var inner = new MenuItem { Header = "Inner" };
        var menu = new MenuItem { Header = "Outer", Items = { inner } };
        var button = new Button { Content = "Open", Flyout = new MenuFlyout { Items = { menu } } };
        var window = new Window { Width = 300, Height = 200, Content = new StackPanel { Children = { target, button } } };
        window.Show();
        Dispatcher.UIThread.RunJobs();

        // The content of a flyout over the window is below the window.
        button.Flyout.ShowAt(button);
        Dispatcher.UIThread.RunJobs();
        Assert(window.GetVisualDescendants().Contains(menu), "The items of a menu are below the window");
        Assert(menu.GetVisualAncestors().OfType<OverlayPopupHost>().Any() && TopLevel.GetTopLevel(menu) == window, "The host of the popup is between them");
        menu.IsSubMenuOpen = true;
        Dispatcher.UIThread.RunJobs();
        Assert(window.GetVisualDescendants().Contains(inner), "And so are those of the menu in it");
        button.Flyout.Hide();
        Dispatcher.UIThread.RunJobs();
        Assert(!menu.IsAttachedToVisualTree() && !window.GetVisualDescendants().OfType<OverlayPopupHost>().Any(), "Nothing is left of them");

        // What an application puts over the content.
        var layer = OverlayLayer.GetOverlayLayer(target)!;
        var over = new Border { Width = 20, Height = 20, Background = Brushes.Lime };
        Canvas.SetLeft(over, 100);
        Canvas.SetTop(over, 50);
        layer.Children.Add(over);
        Dispatcher.UIThread.RunJobs();
        Assert(ReferenceEquals(OverlayLayer.GetOverlayLayer(window), layer) && layer.AvailableSize.Width == 300, $"There is one layer, as large as the window: {layer.AvailableSize}");
        Assert(over.IsAttachedToVisualTree() && over.TranslatePoint(default, window) == new Point(100, 50), $"The element is at its place: {over.TranslatePoint(default, window)}");
        Assert(PixelAt(window, 110, 60) == Colors.Lime, $"And is drawn: {PixelAt(window, 110, 60)}");
        layer.Children.Remove(over);
        Dispatcher.UIThread.RunJobs();
        Assert(!over.IsAttachedToVisualTree() && PixelAt(window, 110, 60) != Colors.Lime, "And gone");

        // An adorner follows the element it adorns.
        var adorner = new Border { BorderBrush = Brushes.Blue, BorderThickness = new Thickness(4) };
        var adorners = AdornerLayer.GetAdornerLayer(target)!;
        AdornerLayer.SetAdornedElement(adorner, target);
        adorners.Children.Add(adorner);
        Dispatcher.UIThread.RunJobs();
        var corner = target.TranslatePoint(default, window)!.Value;
        Assert(adorner.Bounds.Size == target.Bounds.Size && PixelAt(window, (int)corner.X + 1, (int)corner.Y + 1) == Colors.Blue, $"The adorner is over its element: {adorner.Bounds}");
        window.Close();
    }

    private static void TestSpans()
    {
        // The inlines of a span are children of it, have its data, and make the text wider.
        var run = new global::Avalonia.Controls.Documents.Run();
        run.Bind(global::Avalonia.Controls.Documents.Run.TextProperty, new Binding("Name"));
        var bold = new Bold { Inlines = { run } };
        var block = new TextBlock { DataContext = new { Name = "bound" }, Inlines = { "a ", bold } };
        var window = new Window { Width = 400, Height = 60, Content = new StackPanel { Orientation = Orientation.Horizontal, Children = { block } } };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        Assert(run.Text == "bound" && ReferenceEquals(run.Parent, bold) && ReferenceEquals(bold.Parent, block), $"The run has the data of the block: {run.Text}, {run.Parent}, {bold.Parent}");
        Assert(block.Inlines!.Text == "a bound", $"The text of the inlines: {block.Inlines.Text}");
        double narrow = block.Bounds.Width;
        bold.Inlines.Add(" and more");
        Dispatcher.UIThread.RunJobs();
        Assert(narrow > 20 && block.Bounds.Width > narrow + 20, $"The text grows with the span: {narrow}, {block.Bounds.Width}");
        bold.Inlines.Clear();
        Dispatcher.UIThread.RunJobs();
        Assert(block.Bounds.Width < narrow && run.Parent is null, $"And shrinks: {block.Bounds.Width}");
        window.Close();

        // Columns that share their size.
        Grid Row(double width) => new() { ColumnDefinitions = { new(GridLength.Star), new(GridLength.Auto) { SharedSizeGroup = "last" } }, Children = { new TextBlock { Text = "x", Background = Brushes.Red }, new Border { Width = width, Height = 10, [Grid.ColumnProperty] = 1 } } };
        Grid first = Row(30), second = Row(80);
        var list = new StackPanel { Children = { first, second } };
        Grid.SetIsSharedSizeScope(list, true);
        window = new Window { Width = 300, Height = 60, Content = list };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        Assert(first.ColumnDefinitions[1].ActualWidth == 80 && first.Children[0].Bounds == new Rect(0, 0, 220, first.Bounds.Height), $"The columns have one width: {first.ColumnDefinitions[1].ActualWidth}, {first.Children[0].Bounds}");
        window.Close();

        // Limits and changed sizes reach the grid, and what a splitter does comes back.
        var splitter = new GridSplitter { Background = Brushes.Blue, ResizeDirection = GridResizeDirection.Columns, [Grid.ColumnProperty] = 1 };
        var grid = new Grid { ColumnDefinitions = { new(new GridLength(50)) { MinWidth = 80 }, new(new GridLength(10)), new(GridLength.Star) }, Children = { splitter } };
        window = new Window { Width = 300, Height = 60, Content = grid };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        Assert(grid.ColumnDefinitions[0].ActualWidth == 80 && grid.ColumnDefinitions[2].ActualWidth == 210, $"The limit counts: {grid.ColumnDefinitions[0].ActualWidth}, {grid.ColumnDefinitions[2].ActualWidth}");
        grid.ColumnDefinitions[0].Width = new GridLength(100);
        Dispatcher.UIThread.RunJobs();
        Assert(grid.ColumnDefinitions[0].ActualWidth == 100 && splitter.Bounds.X == 100, $"A new size counts: {splitter.Bounds}");
        window.MouseMove(new Point(105, 30));
        window.MouseDown(new Point(105, 30), MouseButton.Left);
        window.MouseMove(new Point(135, 30), RawInputModifiers.LeftMouseButton);
        window.MouseUp(new Point(135, 30), MouseButton.Left);
        Dispatcher.UIThread.RunJobs();
        Assert(grid.ColumnDefinitions[0].Width == new GridLength(130) && splitter.Bounds.X == 130, $"The splitter changes the column: {grid.ColumnDefinitions[0].Width}, {splitter.Bounds}");
        window.Close();
    }

    private static void TestThreading()
    {
        Assert(SynchronizationContext.Current is AvaloniaSynchronizationContext, $"The thread has the context of the dispatcher: {SynchronizationContext.Current}");
        int thread = Environment.CurrentManagedThreadId, after = 0;
        async Task<int> Work() { await Task.Delay(5); after = Environment.CurrentManagedThreadId; return 7; }
        var work = Work();
        for (int i = 0; i < 400 && !work.IsCompleted; i++) { Thread.Sleep(1); Dispatcher.UIThread.RunJobs(); }
        Assert(work.IsCompleted && work.Result == 7 && after == thread, $"An await goes on in the same thread: {thread}, {after}");

        var order = new List<string>();
        async Task Yields() { order.Add("a"); await Dispatcher.Yield(DispatcherPriority.Background); order.Add("c"); }
        _ = Yields();
        Dispatcher.UIThread.Post(() => order.Add("b"), DispatcherPriority.Normal);
        Dispatcher.UIThread.RunJobs();
        Assert(string.Join("", order) == "abc", $"A yield lets the others go first: {string.Join("", order)}");
        Assert(Dispatcher.UIThread.Invoke(() => 3, DispatcherPriority.Send, CancellationToken.None, TimeSpan.FromSeconds(1)) == 3, "A call with a limit");

        Exception? seen = null;
        DispatcherUnhandledExceptionEventHandler handler = (_, e) => { seen = e.Exception; e.Handled = true; };
        Dispatcher.UIThread.UnhandledException += handler;
        Dispatcher.UIThread.Post(() => throw new InvalidOperationException("job"));
        Dispatcher.UIThread.RunJobs();
        Dispatcher.UIThread.UnhandledException -= handler;
        Assert(seen?.Message == "job", "The application hears of an exception and handles it");

        using (var stop = new CancellationTokenSource())
        {
            bool ran = false;
            Dispatcher.UIThread.Post(() => { ran = true; stop.Cancel(); });
            Dispatcher.UIThread.MainLoop(stop.Token);
            Assert(ran, "The loop runs until it is cancelled");
        }
        TestJobsInOrder();
    }

    /// <summary>Jobs that post others, at random priorities, run as those of a plain list do, and jobs of several threads all run, each thread's in its order.</summary>
    private static void TestJobsInOrder()
    {
        DispatcherPriority[] all = [DispatcherPriority.Background, DispatcherPriority.Input, DispatcherPriority.Default, DispatcherPriority.Normal, DispatcherPriority.Send];
        var random = new Random(5);
        for (int round = 0; round < 50; round++)
        {
            // What each job posts is known before, so that the list knows it as well.
            var jobs = Enumerable.Range(0, 200).Select(_ => all[random.Next(round % 2 == 0 ? 2 : all.Length)]).ToArray();
            var posts = Enumerable.Range(0, jobs.Length).Select(_ => random.Next(3)).ToArray();
            int posted = 0, placed = 0;
            var ran = new List<int>();
            var expected = new List<int>();
            var waiting = new List<int>();
            void Post(int count) { for (; count > 0 && posted < jobs.Length; count--) { int job = posted++; Dispatcher.UIThread.Post(() => { ran.Add(job); Post(posts[job]); }, jobs[job]); } }
            void Place(int count) { for (; count > 0 && placed < jobs.Length; count--) waiting.Add(placed++); }
            Post(20);
            Place(20);
            Dispatcher.UIThread.RunJobs();
            while (waiting.Count != 0)
            {
                int job = waiting.OrderByDescending(one => (int)jobs[one]).ThenBy(one => one).First();
                waiting.Remove(job);
                expected.Add(job);
                Place(posts[job]);
            }
            Assert(ran.SequenceEqual(expected), $"Jobs run by their priority and then as they came, round {round}: {string.Join(" ", ran)}, not {string.Join(" ", expected)}");
        }

        // One that fails ends it at once: the others wait for the next call, whatever their priority is.
        var done = new List<string>();
        Dispatcher.UIThread.Post(() => done.Add("low"), DispatcherPriority.Background);
        Dispatcher.UIThread.Post(() => done.Add("first"), DispatcherPriority.Normal);
        Dispatcher.UIThread.Post(() => throw new InvalidOperationException("a job"), DispatcherPriority.Normal);
        Dispatcher.UIThread.Post(() => done.Add("last"), DispatcherPriority.Normal);
        string? failure = null;
        try { Dispatcher.UIThread.RunJobs(); }
        catch (InvalidOperationException e) { failure = e.Message; }
        Assert(failure == "a job" && done is ["first"], $"The jobs end with one that fails: {failure}, {string.Join(" ", done)}");
        Dispatcher.UIThread.RunJobs();
        Assert(done is ["first", "last", "low"], $"The jobs after it run with the next call: {string.Join(" ", done)}");

        var seen = Enumerable.Range(0, 4).Select(_ => new List<int>()).ToArray();
        var threads = seen.Select(list => new Thread(() => { for (int i = 0; i < 5000; i++) { int job = i; Dispatcher.UIThread.Post(() => list.Add(job), DispatcherPriority.Normal); } })).ToArray();
        foreach (var thread in threads) thread.Start();
        while (threads.Any(static thread => thread.IsAlive)) Dispatcher.UIThread.RunJobs();
        Dispatcher.UIThread.RunJobs();
        Assert(seen.All(static list => list.SequenceEqual(Enumerable.Range(0, 5000))), $"All jobs of all threads run, in their order: {string.Join(" ", seen.Select(static list => list.Count))}");
    }

    /// <summary>Another job may follow at once, also where it has another priority: it finds what it would find after a look at the queue of FerroUI, and nothing
    /// that waits is later for it. What is expected is what the official packages do.</summary>
    private static void TestWhatAJobFinds()
    {
        // What the official packages answer.
        string[] expected =
        [
            "a:one bde-DE:two cfr-FR fr-FR",
            "heard first heard second after",
            "heard last thrown last normal default",
            "beside job0:flows then0:flows job1:flows then1:flows job2:flows then2:flows below yielded:flows told:flows",
            "outer waits inner ends back next",
            "first second moved third Aborted",
            "2 ticks between the jobs",
        ];
        var parts = JobTrace.Parts().ToList();
        Assert(parts.Count == expected.Length, $"Every part of the jobs ran: {parts.Count}");
        foreach (var (part, wanted) in parts.Zip(expected)) Assert(part == wanted, $"The jobs saw: {part}, not {wanted}");
    }

    private static void TestNotifications()
    {
        var window = new Window { Width = 400, Height = 300, Content = new Border { Background = Brushes.White } };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        var manager = new WindowNotificationManager(window) { MaxItems = 2 };
        Dispatcher.UIThread.RunJobs();
        int closed = 0;
        var first = new Notification("Title", "Message", NotificationType.Success, TimeSpan.Zero, onClose: () => closed++);
        manager.Show(first);
        Dispatcher.UIThread.RunJobs();
        var cards = window.GetVisualDescendants().OfType<NotificationCard>().ToList();
        Assert(cards.Count == 1 && cards[0].NotificationType == NotificationType.Success && cards[0].Bounds.Width > 20, $"The card is in the window: {cards.Count}, {cards.FirstOrDefault()?.Bounds}, {manager.Parent}, {manager.Bounds}, {manager.Template}, {Application.Current?.Styles.Count}, {string.Join(" ", manager.GetVisualDescendants())}");
        manager.Close(first);
        // A loop, as an application has: running the jobs alone starts no timer that is due, and the last frame of an animation may
        // come from one.
        for (int i = 0; i < 800 && closed == 0; i++)
        {
            using var stop = new CancellationTokenSource(5);
            Dispatcher.UIThread.MainLoop(stop.Token);
            AvaloniaHeadlessPlatform.ForceRenderTimerTick();
        }
        Assert(closed == 1, $"It is closed: {closed}, closing {cards[0].IsClosing}, closed {cards[0].IsClosed}, opacity {cards[0].Opacity}");
        window.Close();

        var model = new SelectionModel<string> { SingleSelect = false, Source = new[] { "a", "b", "c" } };
        int changes = 0;
        model.SelectionChanged += (_, _) => changes++;
        using (model.BatchUpdate()) { model.Select(0); model.Select(2); }
        Assert(changes == 1 && model.SelectedIndexes.SequenceEqual([0, 2]), $"A batch is one change: {changes}");

        // What nobody hears of is not told. It is the same afterwards, and for who hears the next change.
        var list = new ListBox { ItemsSource = new[] { "a", "b", "c" } };
        var read = new List<object?>();
        foreach (int index in new[] { 1, 2, 7 })
        {
            list.SelectedIndex = index;
            read.AddRange([list.SelectedIndex, list.SelectedItem, list.SelectedValue]);
        }
        Assert(read.SequenceEqual([1, "b", "b", 2, "c", "c", -1, null, null]), $"A selection is read: {string.Join(" ", read)}");
        var heard = new List<object?>();
        list.PropertyChanged += (_, e) => { if (e.Property.Name.StartsWith("Selected")) heard.AddRange([e.Property.Name, e.OldValue, e.NewValue]); };
        list.SelectedItem = "a";
        Assert(heard.SequenceEqual(["SelectedIndex", -1, 0, "SelectedItem", null, "a", "SelectedValue", null, "a"]), $"The next one is told: {string.Join(" ", heard)}");
    }

    private static void TestEventsOfControls()
    {
        var log = new List<string>();
        var box = new TextBox();
        box.TextChanging += (_, e) => log.Add("changing " + box.Text);
        box.TextChanged += (_, e) => log.Add("changed " + box.Text + (ReferenceEquals(e.Source, box) ? "" : " of another"));
        var expander = new Expander { Header = "Header", Content = "Content" };
        bool stop = true;
        expander.Expanding += (_, e) => { log.Add("expanding"); e.Cancel = stop; };
        expander.Expanded += (_, _) => log.Add("expanded");
        expander.Collapsing += (_, _) => log.Add("collapsing");
        var split = new SplitView { Pane = "Pane", Content = "Content" };
        split.PaneOpening += (_, _) => log.Add("opening");
        split.PaneOpened += (_, _) => log.Add("opened");
        split.PaneClosing += (_, e) => { log.Add("closing"); e.Cancel = stop; };
        var window = new Window { Width = 300, Height = 300, Content = new StackPanel { Children = { box, expander, split } } };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        void Expect(string what, Action action, params string[] expected)
        {
            log.Clear();
            action();
            Dispatcher.UIThread.RunJobs();
            // The template of the theme writes the state back, and each write announces it again.
            Assert(log.Distinct().SequenceEqual(expected), $"{what}: {string.Join(", ", log)}");
        }
        Expect("A text that is set", () => box.Text = "a", "changing a", "changed a");
        Expect("A text that is typed", () => { box.Focus(); box.CaretIndex = 1; window.KeyTextInput("b"); }, "changing ab", "changed ab");
        stop = false;
        Expect("An expander that opens", () => expander.IsExpanded = true, "expanding", "expanded");
        Expect("And closes", () => expander.IsExpanded = false, "collapsing");
        stop = true;
        Expect("An expander that may not open", () => expander.IsExpanded = true, "expanding");
        Assert(!expander.IsExpanded, "It stays closed");
        stop = true;
        Expect("A pane that opens", () => split.IsPaneOpen = true, "opening", "opened");
        Expect("A pane that may not close", () => split.IsPaneOpen = false, "closing");
        Assert(split.IsPaneOpen, "It stays open");
        var number = new NumericUpDown { FormatString = "F0", Increment = 0.5m };
        ((StackPanel)window.Content!).Children.Add(number);
        number.ValueChanged += (_, e) => log.Add($"{e.OldValue} to {e.NewValue}");
        Dispatcher.UIThread.RunJobs();
        Expect("A number", () => number.Value = 10.11m, " to 10.11".Replace("10.11", 10.11m.ToString()));
        Assert(number.Text == "10", $"The text of a number: {number.Text}");
        number.FormatString = "F2";
        Assert(number.Text == 10.11m.ToString("F2"), $"And with another format: {number.Text}");
        var pips = new PipsPager { NumberOfPages = 5 };
        ((StackPanel)window.Content!).Children.Add(pips);
        pips.SelectedIndexChanged += (_, e) => log.Add($"page {e.OldIndex} to {e.NewIndex}");
        Dispatcher.UIThread.RunJobs();
        Expect("A page", () => pips.SelectedPageIndex = 2, "page 0 to 2");
        window.Close();
        // A refresh goes on until each handler that took it is done, whoever raised it.
        var (visualizer, taken) = (new RefreshVisualizer(), new List<RefreshCompletionDeferral>());
        void Refreshing(object? sender, RefreshRequestedEventArgs e) => taken.Add(e.GetDeferral());
        object? State() => visualizer.GetValue((AvaloniaProperty)RefreshVisualizer.RefreshVisualizerStateProperty);
        visualizer.RequestRefresh();
        Assert(Equals(State(), RefreshVisualizerState.Idle), $"Nobody took the refresh: {State()}");
        visualizer.RefreshRequested += Refreshing;
        visualizer.RefreshRequested += Refreshing;
        visualizer.RequestRefresh();
        Assert(taken.Count == 2 && Equals(State(), RefreshVisualizerState.Refreshing), $"{taken.Count} took the refresh: {State()}");
        taken[0].Complete();
        Assert(Equals(State(), RefreshVisualizerState.Refreshing), $"One is not done: {State()}");
        taken[1].Complete();
        Assert(Equals(State(), RefreshVisualizerState.Idle), $"All are done: {State()}");
        taken.Clear();
        int over = 0;
        visualizer.RaiseEvent(new RefreshRequestedEventArgs(() => over++, RefreshVisualizer.RefreshRequestedEvent));
        Assert(taken.Count == 2 && ReferenceEquals(taken[0], taken[1]) && ReferenceEquals(taken[0].Get(), taken[0]) && over == 0, "The arguments of an application go to the handlers");
        for (int i = 0; i < 3; i++) taken[0].Complete();
        Assert(over == 1, $"What an application does at the end is done once: {over}");
    }

    private static void TestRefusedValues()
    {
        var border = new Border();
        foreach (var value in new[] { -1, double.NaN })
        {
            try { border.MinWidth = value; }
            catch (ArgumentException) { continue; }
            throw new Exception($"MinWidth takes {value}");
        }
        border.Width = double.NaN;
        border[!Layoutable.MinHeightProperty] = border[!Layoutable.HeightProperty];
        Assert(border.MinHeight == 0, $"A binding gives the default instead: {border.MinHeight}");
        border.Height = 20;
        Assert(border.MinHeight == 20, $"And then the value: {border.MinHeight}");
        var styled = new Border { Styles = { new Style(static x => x.Is<Border>()) { Setters = { new Setter(Layoutable.MinWidthProperty, new Binding("Width") { RelativeSource = new RelativeSource(RelativeSourceMode.Self) }) } } } };
        var window = new Window { Content = styled };
        window.Show();
        Assert(styled.MinWidth == 0, $"As one of a style does: {styled.MinWidth}");
        window.Close();
    }

    private static void TestCarousels()
    {
        foreach (IPageTransition? transition in new IPageTransition?[]
        {
            null, new PageSlide(TimeSpan.FromMilliseconds(1)), new CrossFade(TimeSpan.FromMilliseconds(1)),
            new CompositePageTransition { PageTransitions = { new PageSlide(TimeSpan.FromMilliseconds(1), PageSlide.SlideAxis.Vertical), new CrossFade(TimeSpan.FromMilliseconds(1)) } },
        })
        {
            var pages = new[] { Colors.Red, Colors.Green, Colors.Blue }.Select(static color => new Border { Background = new SolidColorBrush(color) }).ToArray();
            var carousel = new Carousel { PageTransition = transition, Width = 100, Height = 100 };
            foreach (var page in pages) carousel.Items.Add(page);
            var window = new Window { Width = 100, Height = 100, Content = carousel };
            window.Show();
            foreach (int index in new[] { 0, 1, 2, 1, 0, 2, 0 })
            {
                carousel.SelectedIndex = index;
                for (int tick = 0; tick < 4; tick++)
                {
                    // Timers of the dispatcher, which move an animation on, need a loop.
                    using (var loop = new CancellationTokenSource(20)) Dispatcher.UIThread.MainLoop(loop.Token);
                    AvaloniaHeadlessPlatform.ForceRenderTimerTick();
                }
                Dispatcher.UIThread.RunJobs();
                var color = PixelAt(window, 50, 50);
                Assert(color == ((SolidColorBrush)pages[index].Background!).Color, $"{transition?.GetType().Name}: page {index} shows {color}");
            }
            window.Close();
        }
        var alone = new Window { Content = "Text" };
        alone.Show();
        Assert(alone.Presenter is { Child: TextBlock { Text: "Text" } }, "A window has its presenter");
        alone.Close();
    }

    private static unsafe int Alive(long* numbers, int capacity)
    {
        var library = System.Runtime.InteropServices.NativeLibrary.Load(FerroUI.Avalonia.Interop.FerroNative.LoadedLibraryPath!);
        return ((delegate* unmanaged[Cdecl]<long*, int, int>)System.Runtime.InteropServices.NativeLibrary.GetExport(library, "ferro_avalonia_alive"))(numbers, capacity);
    }

    private static void TestNewestGo()
    {
        // The objects .NET and FerroUI have for each other: the second number.
        static unsafe long Shared()
        {
            long* numbers = stackalloc long[32];
            Alive(numbers, 32);
            return numbers[1];
        }

        [System.Runtime.CompilerServices.MethodImpl(System.Runtime.CompilerServices.MethodImplOptions.NoInlining)]
        static void Make(int count, int collected)
        {
            for (int i = 1; i <= count; i++)
            {
                _ = new Control();
                if (i % collected == 0) GC.Collect(0);
            }
        }

        static void Settle()
        {
            GC.WaitForPendingFinalizers();
            Dispatcher.UIThread.RunJobs();
        }

        GC.Collect();
        Settle();
        long before = Shared();
        // A collection comes while what the one before it took is looked for.
        Make(100_000, 1000);
        GC.Collect(0);
        Settle();
        Assert(Shared() < before + 20_000, $"Those a collection took go, however soon the next one comes: {before}, {Shared()}");
        // The collector sees small objects, but is asked to come before what FerroUI has for them is far from the processor.
        int collections = GC.CollectionCount(0);
        Make(60_000, int.MaxValue);
        Settle();
        Assert(GC.CollectionCount(0) - collections >= 3 && Shared() < before + 40_000, $"The collector comes for many new ones: {GC.CollectionCount(0) - collections} times, {before}, {Shared()}");
    }

    private static void TestTextsAreReleased()
    {
        // The texts FerroUI has, as `ferro_avalonia_alive` counts them: the last of its numbers.
        static unsafe long Texts()
        {
            long* numbers = stackalloc long[32];
            return numbers[Alive(numbers, 32) - 1];
        }

        [System.Runtime.CompilerServices.MethodImpl(System.Runtime.CompilerServices.MethodImplOptions.NoInlining)]
        static void Make(int count)
        {
            for (int i = 0; i < count; i++)
            {
                var text = new FormattedText("text " + i, CultureInfo.InvariantCulture, FlowDirection.LeftToRight, Typeface.Default, 12, Brushes.Black);
                var layout = new global::Avalonia.Media.TextFormatting.TextLayout("lines of text", Typeface.Default, 12, Brushes.Black, maxWidth: 40, textWrapping: TextWrapping.Wrap);
                Assert(text.Width > 0 && layout.TextLines.Count > 1 && layout.TextLines[0].Width > 0, "The texts are measured");
            }
        }

        static void Collect()
        {
            for (int i = 0; i < 3; i++)
            {
                GC.Collect();
                GC.WaitForPendingFinalizers();
                Dispatcher.UIThread.RunJobs();
            }
        }

        Make(1);
        Collect();
        long before = Texts();
        Make(50);
        long made = Texts();
        Collect();
        long after = Texts();
        Assert(made >= before + 100, $"The texts are counted: {before}, {made}");
        Assert(after <= before, $"The texts nobody has are released: {before}, {made}, {after}");
    }

    private static void TestTextOfInlines()
    {
        // Texts are added to the text of a simple block; the first element makes runs of it.
        var block = new TextBlock { Text = "a" };
        block.Inlines!.Add("b");
        Assert(block.Text == "ab" && block.Inlines.Count == 0, $"A text is added to the text: '{block.Text}', {block.Inlines.Count}");
        block.Inlines.Add(new Run("c"));
        Assert(string.IsNullOrEmpty(block.Text) && block.Inlines.Count == 2 && block.Inlines.Text == "abc", $"The text is a run before others: '{block.Text}', {block.Inlines.Count}, '{block.Inlines.Text}'");
        block.Inlines.Add("d");
        Assert(block.Inlines.Count == 3 && block.Inlines.Text == "abcd", $"A text beside runs is a run: {block.Inlines.Count}, '{block.Inlines.Text}'");
        var window = new Window { Width = 200, Height = 100, Content = block };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        Assert(block.DesiredSize.Width > 0, "The runs are measured");
        window.Close();
    }

    private static void TestBuiltPartsLive()
    {
        // FerroUI asks a template for the frame of the focus and alone has it in its tree.
        var built = new List<WeakReference>();
        var button = new Button { Content = "First" };
        button.FocusAdorner = new FuncTemplate<Control>(() =>
        {
            var frame = new Border { BorderBrush = Brushes.Red, BorderThickness = new Thickness(2) };
            built.Add(new WeakReference(frame));
            return frame;
        });
        var other = new Button { Content = "Second" };
        var window = new Window { Width = 200, Height = 100, Content = new StackPanel { Children = { button, other } } };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        button.Focus(NavigationMethod.Tab);
        Dispatcher.UIThread.RunJobs();
        Assert(built.Count == 1, $"The frame is built: {built.Count}");
        for (int i = 0; i < 3; i++)
        {
            GC.Collect();
            GC.WaitForPendingFinalizers();
            Dispatcher.UIThread.RunJobs();
        }
        Assert(built[0].IsAlive, "The frame lives while it is shown");
        window.Close();
    }

    /// <summary>A cell as an application writes one, whose class hears its data context.</summary>
    private sealed class HearingCell : Border
    {
        public static int Heard;
        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == DataContextProperty) Heard++;
        }
    }

    /// <summary>Nothing about a panel may take more than its share when it has more children: four times as many take about four
    /// times as long. A search in a list for each child takes sixteen times as long; the limit is in between.</summary>
    private static void TestManyChildren()
    {
        const int Few = 4000, Factor = 4;
        Dictionary<string, double> Measure(int count)
        {
            var times = new Dictionary<string, double>();
            void Time(string what, Action action)
            {
                long from = System.Diagnostics.Stopwatch.GetTimestamp();
                action();
                double took = System.Diagnostics.Stopwatch.GetElapsedTime(from).TotalMilliseconds;
                times[what] = Math.Min(took, times.GetValueOrDefault(what, double.MaxValue));
            }
            for (int round = 0; round < 3; round++)
            {
                var canvas = new Canvas();
                var window = new Window { Width = 400, Height = 300, Resources = { ["Some"] = "thing" } };
                window.Show();
                Time("adding children", () =>
                {
                    for (int i = 0; i < count; i++) canvas.Children.Add(new Border { Width = 2, Height = 2, [Canvas.LeftProperty] = i % 400, [Canvas.TopProperty] = i / 400 });
                });
                Time("showing the panel", () => window.Content = canvas);
                Time("laying it out", () => { Dispatcher.UIThread.RunJobs(); window.UpdateLayout(); });
                Time("a resource", () => window.Resources["Other"] = "thing");
                Time("a data context", () => window.DataContext = new object());
                Time("an inherited value", () => window.FontSize = 20 + round);
                Time("a class", () => canvas.Classes.Add("some"));
                Time("walking the tree", () => Assert(canvas.GetVisualDescendants().Count() == count, "All are in the tree"));
                Time("taking the panel away", () => window.Content = null);
                Time("removing half from the end", () => { for (int i = count - 1; i >= count / 2; i--) canvas.Children.RemoveAt(i); });
                Time("clearing it", () => canvas.Children.Clear());
                // A text is a value FerroUI has beside the one of .NET: each cell hears of both as one change.
                var cells = new Canvas();
                for (int i = 0; i < count; i++) cells.Children.Add(new HearingCell { [!Border.TagProperty] = new Binding() });
                window.Content = cells;
                HearingCell.Heard = 0;
                Time("a text as the data context of cells that hear it", () => window.DataContext = $"text {round}");
                Assert(HearingCell.Heard == count && cells.Children.All(cell => Equals(((Border)cell).Tag, $"text {round}")), $"Each cell hears it once: {HearingCell.Heard} of {count}");
                window.Content = null;
                window.Close();
                Dispatcher.UIThread.RunJobs();
            }
            return times;
        }
        var few = Measure(Few);
        var many = Measure(Few * Factor);
        var bad = many.Where(entry => entry.Value > 5 && entry.Value > few[entry.Key] * Factor * 3).Select(entry => $"{entry.Key} {few[entry.Key]:F1} to {entry.Value:F1} ms").ToArray();
        Assert(bad.Length == 0, $"{Factor} times the children take more than {Factor * 3} times as long: {string.Join("; ", bad)}");
    }

    private static void TestWhatIsAtAPlace()
    {
        Border Box(double left, double top, IBrush brush) => new() { Width = 100, Height = 100, Background = brush, [Canvas.LeftProperty] = left, [Canvas.TopProperty] = top };
        var (first, second, far) = (Box(0, 0, Brushes.Red), Box(50, 50, Brushes.Blue), Box(250, 250, Brushes.Green));
        var canvas = new Canvas { Children = { first, second, far } };
        var window = new Window { Width = 400, Height = 400, Content = canvas };
        window.Show();
        Dispatcher.UIThread.RunJobs();

        Assert(canvas.GetVisualAt(new Point(75, 75)) == second, $"The one on top is found: {canvas.GetVisualAt(new Point(75, 75))}");
        var both = canvas.GetVisualsAt(new Point(75, 75)).ToList();
        Assert(both.IndexOf(second) == 0 && both.IndexOf(first) == 1, $"All are found, the one on top first: {string.Join(", ", both)}");
        Assert(canvas.GetVisualAt(new Point(75, 75), visual => visual != second) == first, "One that does not count is left out");

        // Of the elements that take input, one that takes none leaves the place to what is below it, and so does a disabled one unless it is asked for.
        Assert(canvas.InputHitTest(new Point(75, 75)) == second && canvas.GetInputElementsAt(new Point(75, 75)).First() == second, "The one that has the input");
        second.IsHitTestVisible = false;
        Assert(canvas.InputHitTest(new Point(75, 75)) == first && canvas.GetVisualAt(new Point(75, 75)) == second, "One that takes no input is seen, but has none");
        (second.IsHitTestVisible, second.IsEnabled) = (true, false);
        Assert(canvas.InputHitTest(new Point(75, 75)) == first && canvas.InputHitTest(new Point(75, 75), enabledElementsOnly: false) == second, "A disabled one");
        second.IsEnabled = true;
        Assert(canvas.InputHitTest(new Point(75, 75), visual => visual != second) == first, "The filter of the caller counts beside that of FerroUI");
        Assert(canvas.InputHitTest(new RectangleGeometry(new Rect(240, 240, 120, 120)))?.VisualHit == far, "The first that has input and meets a shape");

        // The bounds of the circle meet the far box, the circle does not.
        var circle = new EllipseGeometry(new Rect(100, 100, 170, 170));
        var met = canvas.GetVisualsAt(circle).Select(hit => hit.VisualHit).ToList();
        Assert(met.Contains(second) && !met.Contains(far) && !met.Contains(first), $"A shape meets what it touches: {string.Join(", ", met)}");
        Assert(canvas.GetVisualAt(new RectangleGeometry(new Rect(240, 240, 120, 120)))?.VisualHit == far, "The first a shape meets");

        var source = first.GetPresentationSource();
        Assert(source != null && source == window.GetPresentationSource() && source.RootVisual == window && source.RenderScaling == window.RenderScaling, "All in a window have its source");
        Assert(first.GetLayoutManager() != null && first.GetPlatformSettings() != null, "The source has the layout and the settings");
        window.Close();
        Assert(first.GetPresentationSource() is null, "What is shown nowhere has no source");
    }

    /// <summary>A change of the selection looks at the items it is about, not at all of them: with a hundred times the items it takes about
    /// as long. A look at each item takes a hundred times as long; the limit is in between.</summary>
    private static void TestSelectingOfMany()
    {
        static double Measure(int count)
        {
            var list = new ListBox { ItemsSource = Enumerable.Range(0, count).Select(static i => $"item {i}").ToList() };
            double least = double.MaxValue;
            for (int round = 0; round < 40; round++)
            {
                long from = System.Diagnostics.Stopwatch.GetTimestamp();
                for (int i = 0; i < 20; i++) list.SelectedIndex = (round * 20 + i) * 7 % count;
                least = Math.Min(least, System.Diagnostics.Stopwatch.GetElapsedTime(from).TotalMicroseconds / 20);
            }
            Assert(Equals(list.SelectedItem, $"item {list.SelectedIndex}"), $"The item of index {list.SelectedIndex}, got {list.SelectedItem}");
            return least;
        }
        Measure(1000);
        var (few, many) = (Measure(1000), Measure(100_000));
        Assert(many < few * 5, $"Selecting one of 100 000 items takes {many:0.0} microseconds, one of 1000 {few:0.0}");
    }

    /// <summary>Rows come and go without being used again, as in a list that does not recycle them. The collector has to hear how
    /// much each takes in FerroUI, or those that are gone wait for it by the tens of thousands.</summary>
    private static void TestElementsThatLeft()
    {
        const int Rows = 1500, Shown = 60, Columns = 100;
        // The collector waits the longer the more an application holds.
        var held = new byte[2_000_000][];
        for (int i = 0; i < held.Length; i++) held[i] = new byte[100];
        var made = new List<WeakReference>(Rows * Columns);
        var panel = new StackPanel();
        var window = new Window { Width = 400, Height = 300, Content = panel };
        window.Show();
        int most = 0;
        long heap = 0;
        for (int row = 0; row < Rows; row++)
        {
            var line = new StackPanel { Orientation = Orientation.Horizontal };
            for (int column = 0; column < Columns; column++)
            {
                var tile = new Border { Width = 2, Height = 2 };
                made.Add(new WeakReference(tile));
                line.Children.Add(tile);
            }
            panel.Children.Add(line);
            if (row >= Shown) panel.Children.RemoveAt(0);
            if (row % 10 == 0) Dispatcher.UIThread.RunJobs();
            if (row % 100 == 99) (most, heap) = (Math.Max(most, made.Count(static tile => tile.IsAlive)), Math.Max(heap, GC.GetTotalMemory(false)));
        }
        window.Close();
        // The collector lets what it was told of, 4 KB for an element, grow to a third of what the program holds. Up to an eighth of all are not told yet.
        long allowed = (Shown * Columns + heap / 3 / 4096 * 5 / 4) * 8 / 7;
        Console.WriteLine($"      at most {most:N0} of {made.Count:N0} tiles lived, {Shown * Columns:N0} were shown, {allowed:N0} are allowed with {heap / 1_000_000} MB");
        GC.KeepAlive(held);
        Assert(most < allowed && allowed < 50_000, $"{most:N0} tiles lived at a time, where {Shown * Columns:N0} were shown");
    }

    private static void TestOneQueue()
    {
        var ui = Dispatcher.UIThread;
        var ran = new List<string>();
        ui.Post(() => ran.Add("background"), DispatcherPriority.Background);
        ui.Post(() => { ran.Add("normal"); ui.Post(() => ran.Add("sent"), DispatcherPriority.Send); });
        ui.Post(() => ran.Add("input"), DispatcherPriority.Input);
        ui.Post(() => ran.Add("normal too"));
        ui.RunJobs(DispatcherPriority.Input);
        Assert(ran.SequenceEqual(["normal", "sent", "normal too", "input"]), $"Down to a priority: {string.Join(", ", ran)}");
        ui.RunJobs();
        Assert(ran[^1] == "background" && ran.Count == 5, $"And the rest: {string.Join(", ", ran)}");

        ran.Clear();
        ui.Post(() => throw new InvalidOperationException("of a job"));
        ui.Post(() => ran.Add("after it"));
        bool isThrown = false;
        try { ui.RunJobs(); }
        catch (InvalidOperationException e) when (e.Message == "of a job") { isThrown = true; }
        Assert(isThrown && ran.Count == 0, "What a job throws reaches who runs the jobs, before the next job");
        ui.RunJobs();
        Assert(ran.Count == 1, "The next job still runs");

        // A loop inside a job: the timers of both sides run in it.
        ui.Post(() =>
        {
            var frame = new DispatcherFrame();
            DispatcherTimer.RunOnce(() => frame.Continue = false, TimeSpan.FromMilliseconds(5));
            ui.PushFrame(frame);
            ran.Add("loop over");
        });
        ui.RunJobs();
        Assert(ran[^1] == "loop over", "A loop inside a job ends");

        // A timer from before the loop ticks in it, and one that a job starts there. They tick by the time that is over, not by the time they are heard of.
        ran.Clear();
        void Once(string name, int milliseconds, DispatcherPriority priority = default) =>
            DispatcherTimer.RunOnce(() => ran.Add(name), TimeSpan.FromMilliseconds(milliseconds), priority);
        ui.Post(() =>
        {
            var frame = new DispatcherFrame();
            Once("due", 1);
            Thread.Sleep(5);
            ui.Post(() => { Once("later", 60); Once("in the loop", 1); });
            DispatcherTimer.RunOnce(() => frame.Continue = false, TimeSpan.FromMilliseconds(120));
            ui.PushFrame(frame);
            ran.Add("loop over");
        });
        ui.RunJobs();
        Assert(ran.SequenceEqual(["due", "in the loop", "later", "loop over"]), $"Timers of a loop inside a job: {string.Join(", ", ran)}");

        // The same in a loop of the system, a message box for example: the platform calls while the job that opened it runs, also for the timers.
        var inside = new List<string>();
        var thread = new Thread(() =>
        {
            var system = new SystemLoop();
            var own = NewDispatcher(system);
            void Tick(string name, int milliseconds)
            {
                var timer = new DispatcherTimer(TimeSpan.FromMilliseconds(milliseconds), DispatcherPriority.Send, own);
                timer.Tick += (_, _) => { inside.Add($"{name} at {system.Now}"); timer.Stop(); };
                timer.Start();
            }
            own.Post(() =>
            {
                Tick("timer", 5);
                own.Post(() => { inside.Add("posted"); Tick("timer of a job", 3); });
                Task.Run(() => own.Post(() => inside.Add("posted by another thread"))).Wait();
                system.Run();
                inside.Add("loop over");
            });
            own.Post(() => inside.Add("next"));
            system.Run();
        });
        thread.Start();
        thread.Join();
        Assert(inside.SequenceEqual(["next", "posted", "posted by another thread", "timer of a job at 3", "timer at 5", "loop over"]), $"A loop of the system inside a job: {string.Join(", ", inside)}");

        // A timer that is due at once has its place among the jobs when it starts, by its priority.
        ran.Clear();
        ui.Post(() =>
        {
            void At(string name, DispatcherPriority priority)
            {
                var timer = new DispatcherTimer(priority);
                timer.Tick += (_, _) => { ran.Add(name); timer.Stop(); };
                timer.Start();
            }
            ui.Post(() => ran.Add("job before"));
            At("tick", DispatcherPriority.Default);
            At("lower tick", DispatcherPriority.Background);
            ui.Post(() => ran.Add("job after"));
            ui.Post(() => ran.Add("lower job after"), DispatcherPriority.Background);
            At("higher tick", DispatcherPriority.Send);
        });
        ui.RunJobs();
        Assert(ran.SequenceEqual(["higher tick", "job before", "tick", "job after", "lower tick", "lower job after"]), $"Timers that are due at once: {string.Join(", ", ran)}");

        // A timer ticks until it is stopped: a handler gives it another interval, and another thread starts it again.
        int ticks = 0;
        ui.Post(() =>
        {
            var frame = new DispatcherFrame();
            var timer = new DispatcherTimer(TimeSpan.FromMilliseconds(1), DispatcherPriority.Normal, (sender, _) =>
            {
                var ticking = (DispatcherTimer)sender!;
                if (++ticks == 3) ticking.Interval = TimeSpan.Zero;
                if (ticks == 6) { ticking.Stop(); Task.Run(ticking.Start); }
                if (ticks != 9) return;
                ticking.IsEnabled = false;
                frame.Continue = false;
            });
            ui.PushFrame(frame);
            Assert(!timer.IsEnabled && timer.Interval == TimeSpan.Zero, "The timer has what its handler gave it");
        });
        ui.RunJobs();
        ui.RunJobs();
        Assert(ticks == 9, $"A timer that was stopped ticks no more, got {ticks} ticks");

        // Many timers start in one job. A tick stops one whose own waits already, starts one that has ticked, and one that it stops at once.
        var heard = new List<int>();
        ui.Post(() =>
        {
            var frame = new DispatcherFrame();
            var never = new DispatcherTimer(DispatcherPriority.Send) { Interval = TimeSpan.FromTicks(1) };
            never.Tick += (_, _) => heard.Add(-1);
            var all = new DispatcherTimer[40];
            for (int i = 0; i < all.Length; i++)
            {
                int number = i;
                all[i] = new() { Interval = TimeSpan.FromMilliseconds(1) };
                all[i].Tick += (_, _) =>
                {
                    if (number == 0 && heard.Count > 0) frame.Continue = false;
                    heard.Add(number);
                    all[number].Stop();
                    if (number == 3) all[4].Stop();
                    if (number == 5) all[0].Start();
                    if (number != 6) return;
                    never.Start();
                    never.Stop();
                };
            }
            foreach (var timer in all) timer.Start();
            ui.PushFrame(frame);
        });
        ui.RunJobs();
        ui.RunJobs();
        Assert(heard.SequenceEqual([.. Enumerable.Range(0, 40).Where(static number => number != 4), 0]), $"The ticks of many timers: {string.Join(", ", heard)}");

        // Another thread stops a timer that is due, and starts it again, while a job runs: the tick is one from before, though the dispatcher has not heard of it.
        int early = 0;
        var again = new DispatcherTimer(DispatcherPriority.Send) { Interval = TimeSpan.FromMilliseconds(1) };
        again.Tick += (_, _) => early++;
        ui.Post(again.Start);
        ui.Post(() =>
        {
            early = 0;
            Thread.Sleep(5);
            Task.Run(() => { again.Stop(); again.Interval = TimeSpan.FromHours(1); again.Start(); }).Wait();
        });
        ui.RunJobs();
        Assert(early == 0 && again.IsEnabled, $"A timer that another thread starts again has its whole time, got {early} ticks");
        again.Tick += (_, _) => again.Stop();
        again.Interval = TimeSpan.Zero;
        ui.RunJobs();
        Assert(early == 0 && again.IsEnabled, $"It is due now, but there is no job after which anybody looks at the timers, got {early} ticks");
        ui.Post(static () => { });
        ui.RunJobs();
        Assert(early == 1 && !again.IsEnabled, $"It ticks after the next job, got {early} ticks");

        // A timer that is due ticks after the job that runs next or runs already, before the others that wait, and after none where there is none.
        void Due(string expected, Action<DispatcherTimer> start, params DispatcherPriority[] waiting)
        {
            ran.Clear();
            var timer = new DispatcherTimer(DispatcherPriority.Send) { Interval = TimeSpan.FromMilliseconds(1) };
            timer.Tick += (_, _) => { ran.Add("tick"); timer.Stop(); };
            foreach (var priority in waiting) ui.Post(() => ran.Add("job"), priority);
            start(timer);
            ui.RunJobs();
            timer.Stop();
            ui.RunJobs();
            Assert(string.Join(", ", ran) == expected, $"A timer that is due with {waiting.Length} jobs: {string.Join(", ", ran)}, not {expected}");
        }
        foreach (var start in new Action<DispatcherTimer>[]
        {
            static timer => { timer.Start(); Thread.Sleep(5); },
            static timer => { timer.Interval = TimeSpan.FromHours(1); timer.Start(); timer.Interval = TimeSpan.Zero; },
        })
        {
            Due("", start);
            Due("job, tick", start, DispatcherPriority.Background);
            Due("job, tick, job", start, DispatcherPriority.Background, DispatcherPriority.Background);
            Due("job, tick, job", start, DispatcherPriority.Send, DispatcherPriority.Normal);
            Due("job, starts, tick, job", timer => ui.Post(() => { start(timer); ran.Add("starts"); }), DispatcherPriority.Send, DispatcherPriority.Background);
        }

        // Jobs that wait run at once, one after the other. A timer that was due before the first one ticks after that one, and one that is due in another one after it.
        void Row(string expected, Action<DispatcherTimer> before, Action<DispatcherTimer> within, int pause = 0)
        {
            ran.Clear();
            var timer = new DispatcherTimer(DispatcherPriority.Send) { Interval = TimeSpan.FromMilliseconds(100) };
            timer.Tick += (_, _) => { ran.Add("tick"); timer.Stop(); };
            ui.Post(() => before(timer));
            ui.RunJobs();
            Thread.Sleep(pause);
            ui.Post(() => ran.Add("first"));
            ui.Post(() => { ran.Add("second"); within(timer); });
            for (int i = 0; i < 3; i++) ui.Post(() => ran.Add("job"));
            ui.RunJobs();
            timer.Stop();
            Assert(string.Join(", ", ran) == expected, $"A timer among jobs that follow each other: {string.Join(", ", ran)}, not {expected}");
        }
        Row("first, tick, second, job, job, job", static timer => timer.Start(), static _ => { }, 130);
        Row("first, second, tick, job, job, job", static timer => timer.Start(), static _ => Thread.Sleep(130));
        Row("first, second, tick, job, job, job", static timer => timer.Start(), static timer => timer.Interval = TimeSpan.Zero);
        Row("first, second, tick, job, job, job", static _ => { }, static timer => { timer.Interval = TimeSpan.Zero; timer.Start(); });
        Row("first, second, tick, job, job, job", static _ => { }, static timer => { timer.Interval = TimeSpan.FromMilliseconds(1); timer.Start(); Thread.Sleep(5); });
        Row("first, second, job, job, job", static timer => timer.Start(), static _ => { });

        foreach (var mode in new[] { ShutdownMode.OnLastWindowClose, ShutdownMode.OnMainWindowClose, ShutdownMode.OnExplicitShutdown })
        {
            // What still waits when the application ends belongs to this round.
            var seen = new List<string>();
            var list = new ListBox { ItemsSource = new[] { "one", "two" }, IsTextSearchEnabled = true };
            var pressed = new Border { Height = 40, Background = Brushes.Red };
            var held = new TaskCompletionSource();
            InputElement.SetIsHoldWithMouseEnabled(pressed, true);
            pressed.Holding += (_, e) => { if (e.HoldingState == HoldingState.Started) held.TrySetResult(); };
            var (main, other) = (new Window { Title = "main", Content = new StackPanel { Children = { pressed, list } } }, new Window { Title = "other" });
            using var life = new ClassicDesktopStyleApplicationLifetime { ShutdownMode = mode, MainWindow = main };
            life.Exit += (_, e) => seen.Add($"exit {e.ApplicationExitCode}");
            main.Opened += async (_, _) =>
            {
                other.Show();
                await Task.Delay(1);
                seen.Add($"open {life.Windows.Count}");
                // The search waits a second for another letter.
                list.RaiseEvent(new TextInputEventArgs { RoutedEvent = InputElement.TextInputEvent, Text = "t" });
                Assert(list.SelectedIndex == 1 && Timers(null).Count > 0, "The list looks for what is typed, with a timer of FerroUI");
                // Each dispatcher has the press that is held anew. The second one still waits when the application ends.
                var point = pressed.TranslatePoint(new Point(5, 5), main)!.Value;
                main.MouseDown(point, MouseButton.Left);
                await Task.WhenAny(held.Task, Task.Delay(5000));
                Assert(held.Task.IsCompleted, "A press is held");
                main.MouseUp(point, MouseButton.Left);
                main.MouseDown(point, MouseButton.Left);
                main.Close();
                await Task.Delay(1);
                seen.Add($"open {life.Windows.Count}");
                if (mode == ShutdownMode.OnLastWindowClose) other.Close();
                else if (mode == ShutdownMode.OnExplicitShutdown) life.Shutdown(7);
            };
            int code = life.Start([]);
            string expected = mode switch
            {
                ShutdownMode.OnLastWindowClose => "open 2, open 1, exit 0",
                ShutdownMode.OnMainWindowClose => "open 2, exit 0",
                _ => "open 2, open 1, exit 7",
            };
            Assert(string.Join(", ", seen).Equals(expected) && code == (mode == ShutdownMode.OnExplicitShutdown ? 7 : 0), $"{mode}: {string.Join(", ", seen)}, code {code}");
            // The dispatcher ends with the application. The next one has its own.
            ResetDispatcher(null);
            UseFerro(null);
            Assert(Timers(null).Count == 0, "The timers of FerroUI end with the dispatcher too");
            SynchronizationContext.SetSynchronizationContext(null);
            AvaloniaSynchronizationContext.InstallIfNeeded();
            Dispatcher.UIThread.RunJobs();
        }
        Environment.ExitCode = 0;
    }

    [System.Runtime.CompilerServices.UnsafeAccessor(System.Runtime.CompilerServices.UnsafeAccessorKind.StaticMethod, Name = "ResetForUnitTests")]
    private static extern void ResetDispatcher(Dispatcher? ofType);

    [System.Runtime.CompilerServices.UnsafeAccessor(System.Runtime.CompilerServices.UnsafeAccessorKind.StaticMethod, Name = "SnapshotTimersForUnitTests")]
    private static extern List<DispatcherTimer> Timers(Dispatcher? ofType);

    [System.Runtime.CompilerServices.UnsafeAccessor(System.Runtime.CompilerServices.UnsafeAccessorKind.StaticMethod, Name = "UseFerro")]
    private static extern void UseFerro(Dispatcher? ofType);

    [System.Runtime.CompilerServices.UnsafeAccessor(System.Runtime.CompilerServices.UnsafeAccessorKind.Constructor)]
    private static extern Dispatcher NewDispatcher(IDispatcherImpl? impl);

    /// <summary>A platform of the system: it calls once for all that asked it since it did. Its clock goes to the next time it is asked for when nothing else is to do.</summary>
    private sealed class SystemLoop : IDispatcherImpl
    {
        private int _asked;
        private long? _due;
        public bool CurrentThreadIsLoopThread => true;
        public event Action? Signaled;
        public event Action? Timer;
        public long Now { get; private set; }
        public void Signal() => Interlocked.Increment(ref _asked);
        public void UpdateTimer(long? dueTimeInMs) => _due = dueTimeInMs;

        /// <summary>A loop of the system, which ends when nobody has asked for a call.</summary>
        public void Run()
        {
            while (true)
            {
                if (Interlocked.Exchange(ref _asked, 0) != 0) { Signaled?.Invoke(); continue; }
                if (_due is not { } due) return;
                (_due, Now) = (null, Math.Max(Now, due));
                Timer?.Invoke();
            }
        }
    }

    private static Color PixelAt(Window window, int x, int y)
    {
        using var frame = window.CaptureRenderedFrame()!;
        using var locked = frame.Lock();
        unsafe
        {
            var pixel = (byte*)locked.Address + y * locked.RowBytes + x * 4;
            return locked.Format == PixelFormats.Rgba8888 ? Color.FromArgb(pixel[3], pixel[0], pixel[1], pixel[2]) : Color.FromArgb(pixel[3], pixel[2], pixel[1], pixel[0]);
        }
    }

    /// <summary>What .NET sets of the media FerroUI has, and what changes there .NET is told.</summary>
    private static void TestMediaInFerro()
    {
        int changes = 0;
        var group = new TransformGroup();
        group.Changed += (_, _) => changes++;
        var move = new TranslateTransform(1, 2);
        group.Children.Add(move);
        move.X = 5;
        Assert(changes == 2 && group.Value == Matrix.CreateTranslation(5, 2), $"A part of a group of transforms changes the group: {changes} changes");

        var geometries = new GeometryGroup();
        var box = new RectangleGeometry(new Rect(0, 0, 10, 10));
        geometries.Children.Add(box);
        box.Rect = new Rect(0, 0, 20, 20);
        Assert(geometries.Bounds == new Rect(0, 0, 20, 20), $"A group of geometries has the bounds of its parts: {geometries.Bounds}");
        var line = new PolylineGeometry([new Point(0, 0), new Point(5, 5)], isFilled: false);
        line.Points.Add(new Point(20, 2));
        Assert(line.Bounds == new Rect(0, 0, 20, 5), $"A point that is added is one of the geometry: {line.Bounds}");

        var child = new Border { Width = 20, Height = 20, Background = Brushes.Red, RenderTransformOrigin = RelativePoint.TopLeft, RenderTransform = new MatrixTransform(Matrix.CreateTranslation(30, 40)) };
        var window = new Window { Width = 100, Height = 100, Content = new Canvas { Children = { child } } };
        window.Show();
        Assert(child.TranslatePoint(default, window) == new Point(30, 40), $"A matrix moves an element: {child.TranslatePoint(default, window)}");
        Assert(window.GetVisualsAt(new Point(35, 45)).Contains(child), "An element is found where its transform puts it");
        window.Close();

        using var target = new RenderTargetBitmap(new PixelSize(40, 40));
        using (var context = target.CreateDrawingContext())
        {
            context.DrawRectangle(Brushes.Red, null, new Rect(0, 0, 20, 20));
            using (context.PushTransform(Matrix.CreateTranslation(20, 20))) context.DrawRectangle(Brushes.Blue, null, new RoundedRect(new Rect(0, 0, 20, 20), 8, 8, 0, 0));
            using (context.PushClip(new Rect(0, 20, 10, 10))) context.DrawGeometry(Brushes.Lime, null, new RectangleGeometry(new Rect(0, 20, 20, 20)));
        }
        var pixels = new byte[40 * 40 * 4];
        unsafe { fixed (byte* first = pixels) target.CopyPixels(new PixelRect(0, 0, 40, 40), (nint)first, pixels.Length, 160); }
        bool IsSet(int x, int y) => pixels[(y * 40 + x) * 4 + 3] != 0;
        Assert(IsSet(10, 10) && IsSet(30, 30) && IsSet(21, 38) && !IsSet(20, 20) && !IsSet(30, 10), "The shapes of a drawing: two corners are round, two are not");
        Assert(IsSet(5, 25) && !IsSet(15, 25) && !IsSet(5, 35), "A clip ends with its scope and cuts a geometry");
    }

    private sealed class StepAnimator : InterpolatingAnimator<double>
    {
        public static int Steps;
        public override double Interpolate(double progress, double oldValue, double newValue) { Steps++; return progress < 1 ? 7 : newValue; }
    }

    private sealed class LateEasing : global::Avalonia.Animation.Easings.Easing
    {
        public int Steps;
        public override double Ease(double progress) { Steps++; return progress < 1 ? 0 : 1; }
    }

    private sealed class JumpTransition : InterpolatingTransitionBase<double>
    {
        protected override double Interpolate(double progress, double from, double to) => progress < 1 ? 7 : to;
    }

    /// <summary>An object with a brush and a property of each type of numbers.</summary>
    private sealed class Gauge : Control
    {
        public static readonly StyledProperty<IBrush?> FillProperty = AvaloniaProperty.Register<Gauge, IBrush?>("Fill", Brushes.Red);
        public static readonly StyledProperty<float> LevelProperty = AvaloniaProperty.Register<Gauge, float>(nameof(Level));
        public static readonly StyledProperty<byte> ByteProperty = AvaloniaProperty.Register<Gauge, byte>("Byte", 1);
        public static readonly StyledProperty<short> ShortProperty = AvaloniaProperty.Register<Gauge, short>("Short", 1);
        public static readonly StyledProperty<ushort> UShortProperty = AvaloniaProperty.Register<Gauge, ushort>("UShort", 1);
        public static readonly StyledProperty<uint> UIntProperty = AvaloniaProperty.Register<Gauge, uint>("UInt", 1);
        public static readonly StyledProperty<ulong> ULongProperty = AvaloniaProperty.Register<Gauge, ulong>("ULong", 1);
        public static readonly StyledProperty<decimal> DecimalProperty = AvaloniaProperty.Register<Gauge, decimal>("Decimal", 1);
        public float Level { get => GetValue(LevelProperty); set => SetValue(LevelProperty, value); }
    }

    private static void TestAnimations()
    {
        var target = new Border { Width = 10, Height = 10, Opacity = 0.25, Background = Brushes.Red };
        var gauge = new Gauge();
        var window = new Window { Width = 100, Height = 100, Content = new StackPanel { Children = { target, gauge } } };
        window.Show();
        // The clock of the animations ticks with the frames, and a timer starts the next one.
        bool Until(Func<bool> done)
        {
            for (int i = 0; i < 2000 && !done(); i++)
            {
                using var stop = new CancellationTokenSource(5);
                Dispatcher.UIThread.MainLoop(stop.Token);
                AvaloniaHeadlessPlatform.ForceRenderTimerTick();
            }
            return done();
        }
        void Play(Task run, [System.Runtime.CompilerServices.CallerArgumentExpression(nameof(run))] string of = "") { Assert(Until(() => run.IsCompleted), $"{of} has not ended"); run.GetAwaiter().GetResult(); }
        Animation Of(AvaloniaProperty property, object? from, object? to, FillMode fill = FillMode.Forward) => new()
        {
            Duration = TimeSpan.FromMilliseconds(60), FillMode = fill,
            Children = { new KeyFrame { Cue = new Cue(0), Setters = { new Setter(property, from) } }, new KeyFrame { KeyTime = TimeSpan.FromMilliseconds(60), Setters = { new Setter(property, to) } } },
        };
        var seen = new List<double>();
        target.PropertyChanged += (_, e) => { if (e.Property == Layoutable.WidthProperty) seen.Add((double)e.NewValue!); };
        var run = Of(Layoutable.WidthProperty, 20.0, 80.0).RunAsync(target);
        Assert(!run.IsCompleted, "An animation takes its time");
        Play(run);
        Assert(target.Width == 80 && seen.Count > 0 && seen.TrueForAll(width => width is >= 20 and <= 80), $"The width grows to the last key frame: {string.Join(", ", seen)}");
        Play(Of(Visual.OpacityProperty, 1.0, 0.5, FillMode.None).RunAsync(target));
        Assert(target.Opacity == 0.25, $"An animation that fills nothing leaves the value as it was: {target.Opacity}");
        var background = Of(Border.BackgroundProperty, Brushes.Red, new SolidColorBrush(Colors.Blue), FillMode.None);
        background.Duration = TimeSpan.FromMinutes(1);
        using (var later = new CancellationTokenSource())
        {
            run = background.RunAsync(target, later.Token);
            Assert(Until(() => target.Background is ISolidColorBrush { Color: var now } && now != Colors.Red && now != Colors.Blue), $"The animated brush is read: {target.Background}");
            later.Cancel();
            Play(run);
        }
        Assert(target.Background == Brushes.Red, $"After it the value below is read again: {target.Background}");
        Play(Of(Border.BackgroundProperty, Brushes.Red, new SolidColorBrush(Colors.Blue)).RunAsync(target));
        Play(Of(Gauge.LevelProperty, 1f, 3f).RunAsync(gauge));
        Assert(gauge.Level == 3f, $"A property of an application is animated: {gauge.Level}");
        var filled = Of(Gauge.FillProperty, Brushes.Red, new SolidColorBrush(Colors.Blue));
        int colors = 0;
        gauge.PropertyChanged += (_, e) => { if (e.Property == Gauge.FillProperty && e.NewValue is ISolidColorBrush { Color: var now } && now != Colors.Red && now != Colors.Blue) colors++; };
        Play(filled.RunAsync(gauge));
        Assert(colors > 0 && gauge.GetValue(Gauge.FillProperty) is ISolidColorBrush { Color: var last } && last == Colors.Blue, $"So is a brush of an application, {colors} times between the two");
        gauge.ClearValue(Gauge.FillProperty);
        void Numbers<T>(StyledProperty<T> property, T low, T high) where T : struct, IComparable<T>
        {
            Assert(gauge.GetValue(property).Equals(property.GetDefaultValue(typeof(Gauge))), $"{property.Name} has its default value: {gauge.GetValue(property)}");
            gauge.SetValue(property, high);
            Assert(gauge.GetValue(property).Equals(high), $"{property.Name} is what it was set to: {gauge.GetValue(property)}");
            var steps = new List<T>();
            gauge.PropertyChanged += (_, e) => { if (e.Property == property) steps.Add((T)e.NewValue!); };
            Play(Of(property, low, high, FillMode.None).RunAsync(gauge));
            Assert(gauge.GetValue(property).Equals(high) && steps.Count > 1 && steps.TrueForAll(step => step.CompareTo(low) >= 0 && step.CompareTo(high) <= 0), $"{property.Name} grows from {low} to {high}: {string.Join(", ", steps)}");
        }
        Numbers(Gauge.ByteProperty, (byte)10, (byte)250);
        Numbers(Gauge.ShortProperty, (short)-3000, (short)3000);
        Numbers(Gauge.UShortProperty, (ushort)10, (ushort)60000);
        Numbers(Gauge.UIntProperty, 10u, 4000000000u);
        Numbers(Gauge.ULongProperty, 10ul, 1000000000000ul);
        Numbers(Gauge.DecimalProperty, -1.5m, 2.25m);

        var custom = Of(Layoutable.HeightProperty, 1.0, 50.0);
        foreach (var frame in custom.Children) Animation.SetAnimator(frame.Setters[0], new StepAnimator());
        var late = new LateEasing();
        custom.Easing = late;
        Play(custom.RunAsync(target));
        Assert(target.Height == 50 && StepAnimator.Steps > 0 && late.Steps > 0, $"The animator and the easing of the application are asked: {target.Height}, {StepAnimator.Steps}, {late.Steps}");

        var long_ = Of(Layoutable.WidthProperty, 1.0, 2.0);
        long_.Duration = TimeSpan.FromMinutes(1);
        using var stop = new CancellationTokenSource();
        run = long_.RunAsync(target, stop.Token);
        stop.Cancel();
        Play(run);
        Assert(run.IsCompletedSuccessfully, "An animation that is cancelled has ended");
        long_.IterationCount = IterationCount.Infinite;
        using var end = new CancellationTokenSource();
        Assert(long_.RunAsync(target, end.Token).Exception?.InnerException is InvalidOperationException, "An animation without an end is none to wait for");
        end.Cancel(); // It runs all the same.
        try { Of(Control.TagProperty, "a", "b").RunAsync(target); Assert(false, "An object has no values between two"); } catch (InvalidOperationException) { }

        target.Classes.Add("wide");
        var styled = Of(Layoutable.MinWidthProperty, new Binding("Width") { Source = new Border { Width = 5 } }, 40.0, FillMode.None);
        styled.Duration = TimeSpan.FromMinutes(1); // It grows to the second key frame in 60 milliseconds, and goes back from there.
        target.Styles.Add(new Style(x => x.OfType<Border>().Class("wide")) { Animations = { styled } });
        Assert(Until(() => target.MinWidth > 20), $"The animation of a style runs, from the value of the binding: {target.MinWidth}");
        target.Classes.Remove("wide");
        Assert(target.MinWidth == 0, $"It ends with the style: {target.MinWidth}");

        static T Moves<T>(AvaloniaProperty property) where T : TransitionBase, new() => new() { Property = property, Duration = TimeSpan.FromMilliseconds(200) };
        var moved = new Border
        {
            Width = 10, Height = 5, Background = Brushes.Red,
            Transitions = [Moves<DoubleTransition>(Layoutable.WidthProperty), Moves<BrushTransition>(Border.BackgroundProperty), Moves<JumpTransition>(Layoutable.HeightProperty)],
        };
        window.Styles.Add(new Style(x => x.OfType<Gauge>()) { Setters = { new Setter(Animatable.TransitionsProperty, new Transitions { Moves<DoubleTransition>(Visual.OpacityProperty), Moves<BrushTransition>(Gauge.FillProperty) }) } });
        ((StackPanel)window.Content).Children.Add(moved);
        Assert(Until(() => moved.IsLoaded) && gauge.Transitions?.Count == 2, "A style sets transitions");
        double[] Drawn() => FerroImports.Describe<double>(moved.FerroHandle, FerroIds.Properties.Background).ToArray();
        var before = Drawn();
        (moved.Width, moved.Height, moved.Background) = (50, 20, Brushes.Blue);
        Assert(Until(() => moved.Width is > 10 and < 50 && moved.Height == 7), $"A transition moves the value: {moved.Width}, and one of the application: {moved.Height}");
        var between = Drawn();
        Assert(Until(() => moved.Width == 50 && moved.Height == 20), $"It ends at the new value: {moved.Width}, {moved.Height}");
        Assert(!between.SequenceEqual(before) && Until(() => !Drawn().SequenceEqual(between)) && moved.Background == Brushes.Blue, "FerroUI draws the colors on the way");
        (gauge.Opacity, var fill) = (0, gauge.GetValue(Gauge.FillProperty));
        gauge.SetValue(Gauge.FillProperty, Brushes.Blue);
        Assert(fill == Brushes.Red && Until(() => gauge.Opacity is > 0 and < 1 && gauge.GetValue(Gauge.FillProperty) is ISolidColorBrush { Color: var now } && now != Colors.Red && now != Colors.Blue), $"Those of the style run, for a brush of the application too: {gauge.Opacity}, {gauge.GetValue(Gauge.FillProperty)}");
        Assert(Until(() => gauge.Opacity == 0 && gauge.GetValue(Gauge.FillProperty) == Brushes.Blue), $"They end: {gauge.Opacity}, {gauge.GetValue(Gauge.FillProperty)}");
        moved.Transitions.RemoveAt(0);
        moved.Width = 90;
        Assert(moved.Width == 90, $"One that is taken from the list moves nothing: {moved.Width}");
        window.Close();
    }

    /// <summary>A recognizer of an application: it captures a pointer that moves.</summary>
    private sealed class DragRecognizer : GestureRecognizer
    {
        public List<string> Told { get; } = [];
        public InputElement? On => Target as InputElement;
        public void Take(IPointer pointer) => Capture(pointer);
        protected override void PointerPressed(PointerPressedEventArgs e) => Told.Add($"down {e.GetPosition(null).X}");
        protected override void PointerMoved(PointerEventArgs e) { Told.Add($"move {e.GetPosition(null).X}"); Capture(e.Pointer); }
        protected override void PointerReleased(PointerReleasedEventArgs e) => Told.Add("up");
        protected override void PointerCaptureLost(IPointer pointer) => Told.Add($"lost {pointer.Id}");
    }

    private sealed class Follower : Control
    {
        public static readonly StyledProperty<IBrush?> FillProperty = AvaloniaProperty.Register<Follower, IBrush?>(nameof(Fill));

        static Follower() => AffectsRender<Follower>(FillProperty);

        public IBrush? Fill { get => GetValue(FillProperty); set => SetValue(FillProperty, value); }
        public List<WeakReference> Told { get; } = new();
        public int Drawn { get; set; }

        protected override void OnPointerMoved(PointerEventArgs e)
        {
            Told.Add(new WeakReference(e));
            base.OnPointerMoved(e);
        }

        public override void Render(DrawingContext context)
        {
            Drawn++;
            context.DrawRectangle(Fill, null, new Rect(Bounds.Size));
        }
    }

    private static void TestGesturesAndFonts()
    {
        var target = new Border { Width = 100, Height = 100, Background = Brushes.Red };
        var (drag, scroll) = (new DragRecognizer(), new ScrollGestureRecognizer { CanVerticallyScroll = true });
        target.GestureRecognizers.Add(drag);
        target.GestureRecognizers.Add(scroll);
        Assert(target.GestureRecognizers.Count == 2 && target.GestureRecognizers.SequenceEqual([drag, scroll]) && drag.On == target && drag.Parent == target, "An element has the recognizers it was given");
        var window = new Window { Width = 100, Height = 100, Content = target };
        window.Show();
        var pointer = new Pointer(77, PointerType.Touch, true);
        target.RaiseEvent(new PointerPressedEventArgs(target, pointer, window, new Point(5, 5), 0, new PointerPointProperties(RawInputModifiers.LeftMouseButton, PointerUpdateKind.LeftButtonPressed), KeyModifiers.None));
        target.RaiseEvent(new PointerEventArgs(InputElement.PointerMovedEvent, target, pointer, window, new Point(6, 5), 1, new PointerPointProperties(RawInputModifiers.LeftMouseButton, PointerUpdateKind.Other), KeyModifiers.None));
        target.RaiseEvent(new PointerEventArgs(InputElement.PointerMovedEvent, target, pointer, window, new Point(7, 5), 2, new PointerPointProperties(RawInputModifiers.LeftMouseButton, PointerUpdateKind.Other), KeyModifiers.None));
        Assert(string.Join(", ", drag.Told) == "down 5, move 6", $"A recognizer captures the pointer, whose events are its own from then on: {string.Join(", ", drag.Told)}");
        Assert(target.GestureRecognizers.Remove(drag) && drag.On is null && target.GestureRecognizers.Single() == scroll, "A recognizer leaves its element");
        pointer.Capture(null);
        Assert(new NavigationPage().GestureRecognizers.OfType<SwipeGestureRecognizer>().Count() == 1, "A control shows the recognizers FerroUI gave it");

        var scrolled = new List<Vector>();
        target.ScrollGesture += (_, e) => { scrolled.Add(e.Delta); e.ShouldEndScrollGesture = e.Delta.Y > 1; };
        var gesture = new ScrollGestureEventArgs(ScrollGestureEventArgs.GetNextFreeId(), new Vector(0, 2));
        target.RaiseEvent(gesture);
        Assert(scrolled.SequenceEqual([new Vector(0, 2)]) && gesture.ShouldEndScrollGesture, "The handler of a gesture ends it");
        window.Close();

        // The arguments of an event are let go with its route, also where only an override hears it.
        var follower = new Follower { Width = 100, Height = 100, Fill = Brushes.Red };
        var followed = new Window { Width = 100, Height = 100, Content = follower };
        followed.Show();
        using (followed.CaptureRenderedFrame()) { }
        [MethodImpl(MethodImplOptions.NoInlining)]
        void Move()
        {
            for (int x = 10; x < 13; x++) followed.MouseMove(new Point(x, 10));
        }
        Move();
        GC.Collect();
        Assert(follower.Told.Count == 3 && follower.Told.TrueForAll(static e => !e.IsAlive), $"An event ends, got {follower.Told.Count}, {follower.Told.Count(static e => e.IsAlive)} are kept");

        // A brush that changes draws the element again; one it had before does not.
        var (first, second) = (new SolidColorBrush(Colors.Red), new SolidColorBrush(Colors.Green));
        follower.Fill = first;
        follower.Fill = second;
        follower.Drawn = 0;
        using (followed.CaptureRenderedFrame()) { }
        int drawn = follower.Drawn;
        first.Color = Colors.Blue;
        using (followed.CaptureRenderedFrame()) { }
        Assert(drawn == 1 && follower.Drawn == 1, $"A brush the element no longer has does not draw it, got {drawn}, {follower.Drawn}");
        second.Color = Colors.Blue;
        using (followed.CaptureRenderedFrame()) { }
        Assert(follower.Drawn == 2, $"The brush of an element draws it again, got {follower.Drawn}");
        followed.Close();

        var (inner, asked) = (new Border { Width = 40, Height = 20 }, new List<(object?, Rect)>());
        var outer = new Canvas { Children = { inner } };
        var shown = new Window { Width = 100, Height = 100, Content = outer };
        outer.AddHandler(Control.RequestBringIntoViewEvent, (_, e) => { asked.Add((e.TargetObject, e.TargetRect)); e.Handled = true; });
        shown.Show();
        inner.Width = 50;
        inner.BringIntoView(); // Before the layout: it is asked at the end of it.
        Assert(asked.Count == 0, "Where an element is, is known after the layout");
        inner.UpdateLayout();
        inner.BringIntoView(new Rect(1, 2, 3, 4));
        Assert(asked.Count == 2 && asked[0] == (inner, new Rect(0, 0, 50, 20)) && asked[1] == (inner, new Rect(1, 2, 3, 4)), $"An element asks to be shown: {string.Join("; ", asked)}");

        // The position of a pointer is one in the root of the tree, whichever element of it the arguments name and wherever that moves to.
        var (places, finger) = (new List<Point>(), new Pointer(78, PointerType.Touch, true));
        outer.PointerMoved += (_, e) => places.AddRange([e.GetPosition(null), e.GetPosition(inner), e.GetPosition(outer)]);
        foreach (double left in (double[])[30, 10])
        {
            Canvas.SetLeft(inner, left);
            shown.UpdateLayout();
            inner.RaiseEvent(new PointerEventArgs(InputElement.PointerMovedEvent, inner, finger, inner, new Point(35, 5), 3, PointerPointProperties.None, KeyModifiers.None));
        }
        Assert(places.SequenceEqual([new Point(35, 5), new Point(5, 5), new Point(35, 5), new Point(35, 5), new Point(25, 5), new Point(35, 5)]), $"The position is one in the root: {string.Join("; ", places)}");
        Assert(new PointerEventArgs(InputElement.PointerMovedEvent, inner, finger, inner, new Point(35, 5), 3, PointerPointProperties.None, KeyModifiers.None).GetPosition(new Border()) == default, "In no tree there is no position");
        shown.Close();

        var system = FontManager.Current.SystemFonts;
        Assert(system.Count > 0 && system[0].Name.Length > 0 && system.Count() == system.Count, "The fonts of the system are a list");
        Assert(FontManager.Current.TryMatchCharacter('a', FontStyle.Normal, FontWeight.Bold, FontStretch.Normal, null, null, out var match) && match.Weight == FontWeight.Bold, "A font for a character has the weight that is asked for");
        var empty = new EmbeddedFontCollection(new Uri("fonts:Empty"), new Uri("avares://FerroUI.Avalonia.Tests/None"));
        FontManager.Current.AddFontCollection(empty);
        Assert(empty.Count == 0 && !empty.TryGetGlyphTypeface("None", FontStyle.Normal, FontWeight.Normal, FontStretch.Normal, out _), "A collection without fonts finds none");
        FontManager.Current.RemoveFontCollection(empty.Key);

        var path = PathGeometry.Parse("M1,2 L3,4 5,6 Z");
        Assert(path.Figures is [{ IsClosed: true, StartPoint: { X: 1, Y: 2 }, Segments: { Count: > 0 } segments }] && segments[0] is LineSegment { Point: { X: 3, Y: 4 } }, $"The figures of a path FerroUI read are there: {path.Figures?.Count}");
        path.Figures!.Add(new PathFigure { StartPoint = new Point(50, 50), Segments = { new LineSegment { Point = new Point(60, 70) } } });
        Assert(path.Bounds == new Rect(1, 2, 59, 68), $"A figure that is added is one of the path: {path.Bounds}");
        var copy = (PolylineGeometry)new PolylineGeometry([new Point(0, 0), new Point(5, 5)], true, FillRule.NonZero).Clone();
        Assert(copy is { FillRule: FillRule.NonZero, IsFilled: true, Points: [_, { X: 5, Y: 5 }] }, $"A copy of a polyline has its points and its rule: {copy.FillRule}, {copy.Points.Count}");
        Assert(new Animation() is { IterationCount: { Value: 1 }, SpeedRatio: 1 }, "An animation runs once");
    }

    /// <summary>Keys, gestures and points have their tables and rules in FerroUI, and their types in .NET.</summary>
    private static void TestKeysAndPoints()
    {
        Assert(PhysicalKey.Slash.ToQwertyKey() == Key.OemQuestion && PhysicalKey.A.ToQwertyKeySymbol() == "a" && PhysicalKey.Digit1.ToQwertyKeySymbol(true) == "!" && PhysicalKey.F1.ToQwertyKeySymbol() is null, "Physical keys");
        Assert(Key.Tab.ToNavigationDirection(KeyModifiers.Shift) == NavigationDirection.Previous && Key.A.ToNavigationDirection() is null, "The direction of a key");
        Assert(NavigationDirection.Next.IsTab() && !NavigationDirection.Next.IsDirectional() && NavigationDirection.PageDown.IsDirectional(), "Kinds of directions");
        Assert(PointerUpdateKind.XButton1Released.GetMouseButton() == MouseButton.XButton1 && PointerUpdateKind.Other.GetMouseButton() == MouseButton.None, "The button of a change");

        Assert(KeyGesture.Parse("Ctrl++") is { Key: Key.OemPlus, KeyModifiers: KeyModifiers.Control } && KeyGesture.Parse(" shift + Cmd+a").ToString() == "Shift+Cmd+A", "Gestures are read and written");
        foreach (var key in Enum.GetValues<Key>()) Assert(new KeyGesture(key).ToString() == key.ToString(), $"The name of {key}: {new KeyGesture(key)}");
        Refuses<ArgumentException>(() => KeyGesture.Parse("Ctrl+Nothing"), "A name that is no key");
        Refuses<FormatException>(() => new KeyGesture(Key.A).ToString("x", null), "A format that is none");
        Assert(new KeyGesture(Key.Add).Matches(new KeyEventArgs { Key = Key.OemPlus }) && !new KeyGesture(Key.Add).Matches(null), "Keys of the number pad");

        var names = new KeyGestureFormatInfo(new Dictionary<Key, string> { [Key.Left] = "to the\nleft", [Key.A] = "" }, ctrl: "C", shift: "S");
        Assert(names.FormatKey(Key.Left) == "to the\nleft" && names.FormatKey(Key.A) == "" && names.FormatKey(Key.D1) == "1" && names is { Ctrl: "C", Shift: "S", Meta: "Cmd", Alt: "Alt" }, "The names of a format");
        Assert(new KeyGesture(Key.Left, KeyModifiers.Control | KeyModifiers.Shift).ToString("p", names) == "C+S+to the\nleft", "A gesture in the names of a format");
        Assert(new KeyGesture(Key.A, KeyModifiers.Meta).ToString("p", KeyGestureFormatInfo.Apple) == "\u2318+A", "A gesture in the names of Apple");
        Assert(KeyGestureFormatInfo.GetInstance(names) == names && names.GetFormat(typeof(string)) is null && KeyGestureFormatInfo.Invariant.FormatKey(Key.D1) == "D1", "A format gives itself");
        Assert(new KeyGestureFormatInfo(new Dictionary<Key, string>()).FormatKey(Key.Left) == "Left Arrow" && new KeyGestureFormatInfo().FormatKey(Key.Left) == "Left", "Names nobody gave");

        var keys = new PlatformHotkeyConfiguration(KeyModifiers.Meta, wholeWordTextActionModifiers: KeyModifiers.Alt);
        Assert(keys is { CommandModifiers: KeyModifiers.Meta, SelectionModifiers: KeyModifiers.Shift, WholeWordTextActionModifiers: KeyModifiers.Alt }, "The modifiers of the gestures");
        Assert(keys.Copy.SequenceEqual([new(Key.C, KeyModifiers.Meta), new(Key.Insert, KeyModifiers.Control)]) && keys.PageLeft.SequenceEqual([new(Key.PageUp, KeyModifiers.Shift)]), "The gestures of modifiers");
        Assert(new PlatformHotkeyConfiguration().Redo.SequenceEqual([new(Key.Y, KeyModifiers.Control), new(Key.Z, KeyModifiers.Control | KeyModifiers.Shift)]), "The gestures without modifiers of its own");
        Assert(PlatformHotkeyConfiguration.Apple.MoveCursorToTheStartOfLine.SequenceEqual([new(Key.Home), new(Key.Left, KeyModifiers.Meta)]), "The gestures of Apple");

        Assert(new PointerPointProperties() == PointerPointProperties.None && !new PointerPointProperties().IsLeftButtonPressed && new PointerPointProperties().Pressure == 0.5f, "Properties of no point");
        var pen = new PointerPointProperties(RawInputModifiers.RightMouseButton | RawInputModifiers.PenEraser, PointerUpdateKind.RightButtonPressed, 1, 0.25f, 2, 3);
        Assert(pen is { IsRightButtonPressed: true, IsEraser: true, IsLeftButtonPressed: false, Pressure: 0.25f, Twist: 1, XTilt: 2, YTilt: 3, PointerUpdateKind: PointerUpdateKind.RightButtonPressed }, "Properties of a pen");
        Assert(new RawPointerPoint { Position = new(3, 4) } is { Pressure: 0.5f, ContactRect: { X: 3, Y: 4, Width: 0 } } && new RawSizeEventArgs(3, 4).Size == new Size(3, 4), "Raw events");
    }

    /// <summary>An element whose class says itself whether it is enabled, and whether it is mirrored.</summary>
    private sealed class Asked : Button
    {
        internal int Times;
        internal bool? Says;
        protected override bool IsEnabledCore { get { Times++; return Says ?? base.IsEnabledCore; } }
        protected override bool BypassFlowDirectionPolicies => Says ?? base.BypassFlowDirectionPolicies;
        internal void Ask() => UpdateIsEffectivelyEnabled();
        internal new void InvalidateMirrorTransform() => base.InvalidateMirrorTransform();
        internal void Mirror(bool value) => HasMirrorTransform = value;
    }

    /// <summary>FerroUI asks an override that answers, and a move has all its points.</summary>
    private static void TestAskedMembersAndPoints()
    {
        bool can = false;
        var command = new InputCommand(() => { }, () => can);
        var (inner, asked) = (new Border { Width = 20, Height = 20 }, new Asked { Width = 60, Height = 60 });
        asked.Content = inner;
        var outer = new Canvas { Background = Brushes.Red, Children = { asked } };
        var window = new Window { Width = 100, Height = 100, Content = outer, FlowDirection = FlowDirection.RightToLeft };
        window.Show();
        Assert(asked is { IsEffectivelyEnabled: true, Times: > 0 } && inner.IsEffectivelyEnabled && asked.HasMirrorTransform == outer.HasMirrorTransform, "An override is asked, and says what its class does");
        asked.Says = false;
        asked.Ask();
        Assert(!asked.IsEffectivelyEnabled && !inner.IsEffectivelyEnabled && asked.IsEnabled, "What an override says is so for the element and what is in it");
        asked.Says = true;
        asked.Ask();
        asked.InvalidateMirrorTransform();
        Assert(asked.IsEffectivelyEnabled && inner.IsEffectivelyEnabled && asked.HasMirrorTransform != outer.HasMirrorTransform, "It says another thing later");
        (asked.Says, asked.Command) = (null, command);
        Assert(!asked.IsEffectivelyEnabled, "A button is as its command where its class does not say another thing");
        can = true;
        command.Changed();
        Assert(asked.IsEffectivelyEnabled, "The command can run now");
        asked.InvalidateMirrorTransform();
        Assert(asked.HasMirrorTransform == outer.HasMirrorTransform, "The override asks its class again");
        asked.Mirror(!outer.HasMirrorTransform);
        Assert(asked.HasMirrorTransform != outer.HasMirrorTransform, "A class says itself whether it is mirrored");
        Assert(Visual.BoundsProperty.IsReadOnly && Visual.HasMirrorTransformProperty.IsReadOnly && TopLevel.ClientSizeProperty.IsReadOnly && WindowBase.OwnerProperty.IsReadOnly
            && Refuses<ArgumentException>(() => asked.SetValue(Visual.BoundsProperty, new Rect(1, 2, 3, 4))), "What only a class can set is no value of a binding or a style");
        var scrolls = new ScrollGestureRecognizer();
        scrolls.SetValue(ScrollGestureRecognizer.OffsetProperty, new Vector(1, 2));
        scrolls.SetValue(ScrollGestureRecognizer.ExtentProperty, new Size(3, 4));
        Assert(scrolls is { Offset: { X: 1, Y: 2 }, Extent: { Width: 3, Height: 4 }, Viewport: null }, "The template of a scroll viewer sets what the class of its recognizer only shows");

        PointerEventArgs? last = null;
        (Point Place, PointerPoint Current, IReadOnlyList<PointerPoint> All) moved = default;
        Canvas.SetLeft(asked, 10);
        window.UpdateLayout();
        outer.PointerMoved += (_, e) => (last, moved) = (e, (e.GetPosition(asked), e.GetCurrentPoint(asked), e.GetIntermediatePoints(asked)));
        window.MouseMove(new Point(40, 30));
        Assert(moved.All is [.., var end] && end.Position == moved.Place && end.Properties == moved.Current.Properties && end.Pointer == moved.Current.Pointer, $"The last point of a move is the one of the event: {string.Join("; ", moved.All.Select(static point => point.Position))}, {moved.Place}");
        Assert(last!.GetIntermediatePoints(asked) is [{ } only] && only.Position == moved.Place, "After the route the one of the event is left");
        var made = new PointerEventArgs(InputElement.PointerMovedEvent, outer, new Pointer(79, PointerType.Touch, true), window, new Point(3, 4), 5, PointerPointProperties.None, KeyModifiers.None);
        Assert(made.GetIntermediatePoints(null) is [{ Position: { X: 3, Y: 4 } }], "Arguments an application makes have their own point");
        window.Close();
    }

    private sealed class Captured(int id) : Pointer(id, PointerType.Touch, true)
    {
        internal readonly List<IInputElement?> Given = [];
        protected override void PlatformCapture(IInputElement? element) => Given.Add(element);
    }

    /// <summary>The key bindings around the focus come before the event of the key; a handler that goes is called once more by the event under way; and a
    /// platform hears of a captured pointer where it changes hands.</summary>
    private static void TestKeyBindingsAndCaptures()
    {
        var log = new List<string>();
        KeyBinding Bound(Key key, string name) => new() { Gesture = new KeyGesture(key), Command = new InputCommand(() => log.Add(name)) };
        var (inner, other) = (new Button { Width = 40, Height = 20 }, new Border { Width = 40, Height = 20 });
        var panel = new StackPanel { Children = { inner, other } };
        var window = new Window { Width = 100, Height = 100, Content = panel };
        window.Show();
        inner.Focus();
        inner.KeyBindings.Add(Bound(Key.F6, "inner"));
        panel.KeyBindings.Add(Bound(Key.F6, "outer"));
        panel.KeyBindings.Add(Bound(Key.F7, "outer"));
        inner.AddHandler(InputElement.KeyDownEvent, (_, e) => log.Add($"{e.Key} {e.Handled}"), RoutingStrategies.Tunnel, handledEventsToo: true);
        void Press(Key key, PhysicalKey at, string expected)
        {
            log.Clear();
            window.KeyPress(key, RawInputModifiers.None, at, null);
            Assert(string.Join(", ", log) == expected, $"{expected} expected of a key, got {string.Join(", ", log)}");
        }
        Press(Key.F6, PhysicalKey.F6, "inner, F6 True");
        Press(Key.F7, PhysicalKey.F7, "outer, F7 True");
        Press(Key.F8, PhysicalKey.F8, "F8 False");
        log.Clear();
        inner.RaiseEvent(new KeyEventArgs { RoutedEvent = InputElement.KeyDownEvent, Key = Key.F6 });
        Assert(log is ["F6 False"], $"A key an application raises is no key of the keyboard, got {string.Join(", ", log)}");

        log.Clear();
        void Second(object? sender, RoutedEventArgs e) => log.Add("second");
        void First(object? sender, RoutedEventArgs e)
        {
            log.Add("first");
            inner.RemoveHandler(Button.ClickEvent, First);
            inner.RemoveHandler(Button.ClickEvent, Second);
        }
        inner.AddHandler(Button.ClickEvent, First);
        inner.AddHandler(Button.ClickEvent, Second);
        inner.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        inner.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        Assert(log is ["first", "second"], $"Handlers that go are called by the event under way alone, got {string.Join(", ", log)}");

        using var pointer = new Captured(81);
        pointer.Capture(inner);
        pointer.Capture(inner);
        Assert(pointer.Captured == inner, "The element has the pointer");
        pointer.Capture(other);
        pointer.Capture(null);
        Assert(pointer.Captured is null && pointer.Given.SequenceEqual([inner, other, null]), $"The platform hears each change once, got {pointer.Given.Count}");
        window.Close();
    }

    private sealed class OwnPointer : IPointer
    {
        public int Id => 82;
        public PointerType Type => PointerType.Pen;
        public bool IsPrimary => true;
        public IInputElement? Captured { get; private set; }
        public void Capture(IInputElement? control) => Captured = control;
    }

    /// <summary>A pointer is FerroUI's, whoever made it: the arguments of its events have the object the application made or was told, one of a class of the
    /// application too. A focus manager gives the focus to an element and takes it.</summary>
    private sealed class TellingPointer() : Pointer(GetNextFreeId(), PointerType.Mouse, true)
    {
        public readonly List<IInputElement?> Told = [];
        protected override void PlatformCapture(IInputElement? element) => Told.Add(element);
    }

    private static void TestPointersAndFocus()
    {
        var target = new Button { Width = 40, Height = 20, HorizontalAlignment = HorizontalAlignment.Center };
        var window = new Window { Width = 100, Height = 100, Content = target };
        window.Show();
        var told = new List<IPointer>();
        target.AddHandler(InputElement.PointerMovedEvent, (_, e) => told.Add(e.Pointer), handledEventsToo: true);
        var (made, own) = (new Pointer(Pointer.GetNextFreeId(), PointerType.Pen, false), new OwnPointer());
        foreach (var pointer in (IPointer[])[made, own])
            target.RaiseEvent(new PointerEventArgs(InputElement.PointerMovedEvent, target, pointer, window, new Point(50, 50), 0, PointerPointProperties.None, KeyModifiers.None));
        window.MouseMove(new Point(50, 50));
        window.MouseMove(new Point(51, 50));
        Assert(told is [_, _, Pointer { Type: PointerType.Mouse, IsPrimary: true } mouse, _] && told[0] == made && told[1] == own && told[3] == mouse, $"An event has the pointer it is of, got {told.Count}");
        Assert(made is { Type: PointerType.Pen, IsPrimary: false, IsGestureRecognitionSkipped: false } && made.Id != told[2].Id, "A pointer has what it was made with, and a number of its own");
        made.IsGestureRecognitionSkipped = true;
        made.Capture(target);
        Assert(made.IsGestureRecognitionSkipped && made.Captured == target, "A pointer has what it was given");
        made.Dispose();
        Assert(made.Captured is null && !made.IsGestureRecognitionSkipped, "A pointer that is gone has nothing");

        var (telling, taker) = (new TellingPointer(), new DragRecognizer());
        window.GestureRecognizers.Add(taker);
        telling.Capture(target);
        telling.Capture(target);
        taker.Take(telling);
        Assert(telling.Captured is null && telling.Told.SequenceEqual([target, window]), $"A pointer of an application is told who has it for the platform, a recognizer too, got {telling.Told.Count}");
        telling.Capture(null);
        Assert(telling.Told is [_, _, null], "And that nobody has it");

        var focus = window.FocusManager!;
        Assert(focus.Focus(target) && target.IsFocused && focus.GetFocusedElement() == target, "The element gets the focus");
        Assert(!focus.Focus(null) && !target.IsFocused, "No element has it");
        window.Close();
    }

    private sealed class OwnKeyboard : KeyboardDevice
    {
        public void Say(string name) => RaisePropertyChanged(name);
    }

    private static void TestInputDevices()
    {
        var (first, second) = (new Button(), new Button());
        var window = new Window { Width = 100, Height = 100, Content = new StackPanel { Children = { first, second } } };
        window.Show();
        var keyboard = new OwnKeyboard();
        keyboard.Say("Nobody");
        var told = new List<string?>();
        System.ComponentModel.PropertyChangedEventHandler hears = (sender, e) => told.Add(sender == keyboard ? e.PropertyName : null);
        keyboard.PropertyChanged += hears;
        keyboard.SetFocusedElement(first, NavigationMethod.Tab, KeyModifiers.None);
        Assert(keyboard.FocusedElement == first && first.IsFocused, "A keyboard has the element that got its focus");
        second.GettingFocus += (_, e) => e.TryCancel();
        keyboard.SetFocusedElement(second, NavigationMethod.Tab, KeyModifiers.None);
        Assert(keyboard.FocusedElement == first && !second.IsFocused, "A handler stops the change");
        keyboard.SetFocusedElement(null, NavigationMethod.Unspecified, KeyModifiers.None);
        Assert(keyboard.FocusedElement is null && !first.IsFocused, "No element has the focus");
        keyboard.Say("Own");
        Assert(told.SequenceEqual(["FocusedElement", "FocusedElement", "Own"]), $"The names of what changed, got {string.Join(", ", told)}");
        keyboard.PropertyChanged -= hears;
        keyboard.Say("Nobody");
        Assert(told.Count == 3, "A handler that went hears nothing");
        using (new MouseDevice(new Pointer(Pointer.GetNextFreeId(), PointerType.Mouse, true))) { }
        using (new TouchDevice()) { }
        using (new PenDevice(releasePointerOnPenUp: true)) { }
        using (var own = new OwnMouse()) Assert(((IFerroOwned)own).FerroHandle != 0, "A device of a class of an application is one of FerroUI");
        window.Close();
    }

    /// <summary>A device of an application, which gives its base class nothing.</summary>
    private sealed class OwnMouse : MouseDevice;

    /// <summary>A client of an application, as a text control of its own has one.</summary>
    private sealed class OwnTextClient(Visual view) : TextInputMethodClient
    {
        public readonly List<string> Told = [];
        public override Visual TextViewVisual => view;
        public override bool SupportsPreedit => true;
        public override bool SupportsSurroundingText => true;
        public override string SurroundingText => "one two";
        public override Rect CursorRectangle => new(1, 2, 0, 16);
        public override TextSelection Selection { get; set; } = new(4, 7);
        public override void SetPreeditText(string? preeditText) => Told.Add(preeditText ?? "none");
    }

    /// <summary>A text control of an application.</summary>
    private sealed class OwnTextControl : Control
    {
        public readonly OwnTextClient Client;
        static OwnTextControl() => TextInputMethodClientRequestedEvent.AddClassHandler<OwnTextControl>((control, e) => e.Client = control.Client);
        public OwnTextControl() => Client = new(this);
    }

    private static void TestTextInputClients()
    {
        var (box, control) = (new TextBox { Text = "abcdef", CaretIndex = 2 }, new OwnTextControl());
        var panel = new StackPanel { Children = { box, control } };
        var window = new Window { Width = 200, Height = 100, Content = panel };
        window.Show();
        TextInputMethodClient? Ask(Interactive of, TextInputMethodClient? before = null)
        {
            var e = new TextInputMethodClientRequestedEventArgs { RoutedEvent = InputElement.TextInputMethodClientRequestedEvent, Client = before };
            of.RaiseEvent(e);
            return e.Client;
        }

        Assert(Ask(control) == control.Client && Ask(control) == control.Client, "The client of a control of an application is its object");
        Assert(Ask(panel) is null, "A panel has no text");
        Assert(Ask(panel, control.Client) == control.Client, "A client nobody changes stays");
        var client = Ask(box)!;
        Assert(client is { SupportsPreedit: true, SupportsSurroundingText: true, SurroundingText: "abcdef", TextViewVisual: TextPresenter } && client.Selection == new TextSelection(2, 2), $"The client of a text box, got {client.SurroundingText}, {client.Selection}, {client.TextViewVisual}");
        var told = new List<string>();
        client.SelectionChanged += (sender, _) => told.Add(sender == client ? $"{client.Selection.Start} {client.Selection.End}" : "another");
        client.Selection = new(1, 3);
        Assert(box.SelectionStart == 1 && box.SelectionEnd == 3 && told.SequenceEqual(["1 3"]), $"The input method selects and hears it once, got {box.SelectionStart}, {box.SelectionEnd}: {string.Join(", ", told)}");
        client.SetPreeditText("か", 1);
        Assert(client.TextViewVisual is TextPresenter { PreeditText: "か" }, "A text that is not there yet is shown");
        client.SetPreeditText(null);
        client.ExecuteContextMenuAction(ContextMenuAction.SelectAll);
        Assert(box.SelectedText == "abcdef", $"The menu of the input method selects all, got {box.SelectedText}");
        void None(object? sender, TextInputMethodClientRequestedEventArgs e) => e.Client = null;
        box.TextInputMethodClientRequested += None;
        Assert(Ask(box) is null, "A handler takes the client away");
        box.TextInputMethodClientRequested -= None;
        window.RaiseEvent(new TextInputMethodClientRequeryRequestedEventArgs { RoutedEvent = InputMethod.TextInputMethodClientRequeryRequestedEvent });
        window.Close();
    }

    private static void Refuses<T>(Action action, string what) where T : Exception
    {
        try { action(); }
        catch (T) { return; }
        Assert(false, what);
    }

    private static void TestConverters()
    {
        var culture = CultureInfo.InvariantCulture;
        object? Scrolls(double offset, string end) => new MenuScrollingVisibilityConverter().Convert([ScrollBarVisibility.Auto, offset, 200.0, 100.0], typeof(bool), end, culture);
        Assert(Scrolls(0, "0") is false && Scrolls(0, "100") is true && Scrolls(100, "100") is false, "The arrows of a menu");
        var gesture = new KeyGesture(Key.X, KeyModifiers.Control);
        Assert(new PlatformKeyGestureConverter().Convert(gesture, typeof(string), null, culture) as string == gesture.ToString("p", null), "The text of a gesture");
        Assert(new CornerRadiusFilterConverter { Filter = Corners.TopLeft | Corners.TopRight, Scale = 2 }.Convert(new CornerRadius(3), typeof(CornerRadius), null, culture) is CornerRadius { TopLeft: 6, BottomLeft: 0 }, "Filtered corners");
        Assert(new StringFormatConverter().Convert(["{0}-{1}", 1, 2], typeof(string), null, culture) as string == "1-2", "A format");
        Assert(new EnumToBoolConverter().Convert(Dock.Left, typeof(bool), Dock.Left, culture) is true, "A value of an enumeration");
        Assert(new MarginMultiplierConverter { Left = true, Indent = 16 }.Convert(2, typeof(Thickness), null, culture) is Thickness { Left: 32, Top: 0 }, "The indent of a level");
    }
}
