// The tests of the C# bindings over the library (no window, no display):
//
//   make -C samples/CApi test-csharp CARGO_FLAGS="--no-default-features --features type-tables"

using System;
using FerroUI.Bindings;

internal static class Program
{
    private static int checks;

    private static void Check(bool condition, string what)
    {
        checks++;
        if (!condition)
        {
            Console.Error.WriteLine("failed: " + what);
            Environment.Exit(1);
        }
    }

    private static void TestValues()
    {
        // Writes chain on the type of the object, through the members of its bases.
        var text = TextBlock.Create().Text("Hello").FontSize(20).Opacity(0.5).IsVisible(false);
        Check(text.Text() == "Hello", "text");
        Check(text.FontSize() == 20, "font size");
        Check(text.Opacity() == 0.5, "a property of a base");
        Check(!text.IsVisible(), "a boolean");

        var longer = new string('x', 500);
        text.Text(longer);
        Check(text.Text() == longer, "a text longer than the first buffer");
        text.Text("Zażółć");
        Check(text.Text() == "Zażółć", "UTF-8 and UTF-16");
        text.Text("");
        Check(text.Text() == "", "an empty text");
        text.Release();

        var button = Button.Create().HorizontalAlignment(HorizontalAlignment.Center);
        Check(button.HorizontalAlignment() == HorizontalAlignment.Center, "an enumeration");
        button.Release();
    }

    private static void TestContentAndChildren()
    {
        var button = Button.Create().Content("Click me");
        Check(button.Content() == "Click me", "content as text");

        var inner = TextBlock.Create();
        button.Content(inner);
        var held = button.ContentObject();
        Check(held.Handle == inner.Handle, "content as an object");
        held.Release();

        var panel = StackPanel.Create().Spacing(4);
        var child = Border.Create();
        panel.AddChild(child);
        panel.RemoveChild(child);
        button.Release();
        inner.Release();
        panel.Release();
        child.Release();
    }

    private static void TestAttachedProperties()
    {
        var grid = Grid.Create();
        var child = Border.Create();
        grid.AddChild(child);
        Grid.SetRow(child, 2);
        Grid.SetColumn(child, 1);
        Check(Grid.GetRow(child) == 2, "attached row");
        Check(Grid.GetColumn(child) == 1, "attached column");
        child.Release();
        grid.Release();
    }

    private static void TestWrappers()
    {
        var border = Border.Create().Width(10);
        var direct = border.As<Control>();
        Check(direct.Handle == border.Handle, "non-boxing struct As<T>");
        Check(direct.Width() == 10, "through direct wrapper");
        var viaObject = FerroObject.From(border).As<Control>();
        Check(viaObject.Handle == border.Handle, "through FerroObject.From");
        var control = ((IFerroObject)border).As<Control>();
        Check(control.Handle == border.Handle, "the same handle");
        Check(control.Width() == 10, "through another wrapper");
        Check(Ferro.IsUiThread, "UI thread check");
        border.Release();
    }

    private static void TestZeroBoxing()
    {
        var panel = StackPanel.Create();
        var grid = Grid.Create();
        var button = Button.Create();
        var child = Border.Create();
        var click = Ferro.EventId("Click");

        // Warm up JIT / P/Invoke stubs before measuring allocations.
        panel.AddChild(child).RemoveChild(child);
        button.Content(child);
        Grid.SetRow(child, 1);
        _ = Grid.GetRow(child);
        _ = child.As<Control>().Width();
        _ = child.Retain();
        child.Release();
        Ferro.Raise(button, click);
        _ = Ferro.IsUiThread;

        var before = GC.GetAllocatedBytesForCurrentThread();
        for (var i = 0; i < 1000; i++)
        {
            panel.AddChild(child);
            panel.RemoveChild(child);
            button.Content(child);
            Grid.SetRow(child, i & 3);
            _ = Grid.GetRow(child);
            _ = child.As<Control>().Width();
            child.Retain().Release();
            Ferro.Raise(button, click);
        }
        var allocated = GC.GetAllocatedBytesForCurrentThread() - before;
        Check(allocated == 0, $"zero boxing allocations (got {allocated} bytes)");

        button.Content(default(FerroObject));
        child.Release();
        button.Release();
        grid.Release();
        panel.Release();
    }

    private static void TestEvents()
    {
        var button = Button.Create();
        var click = Ferro.EventId("Click");
        var clicks = 0;
        button.OnClick(sender =>
        {
            clicks++;
            sender.Content("Clicked");
        });
        Ferro.Raise(button, click);
        Check(clicks == 1, "the handler ran");
        Check(button.Content() == "Clicked", "with its sender");

        var counted = 0;
        using (button.OnClick(_ => counted++))
        {
            Ferro.Raise(button, click);
            Check(counted == 1, "a second handler");
        }
        Ferro.Raise(button, click);
        Check(counted == 1, "disposed");
        Check(clicks == 3, "the first one still runs");

        // What a handler throws stops at the boundary of the C ABI.
        button.OnClick(_ => throw new InvalidOperationException("from the handler"));
        Ferro.Raise(button, click);
        Check(clicks == 4, "after a throw");
        // Dropping the last handle on a subscribed control invokes ReleaseHandler via ferro_release;
        // verify this safely transitions back into managed code.
        var ephemeral = Button.Create();
        ephemeral.OnClick(_ => { });
        ephemeral.Release();

        button.Release();
    }

    private static void TestErrors()
    {
        var border = Border.Create();
        var thrown = false;
        try
        {
            // `Text` is not a property of a border.
            ((IFerroObject)border).As<TextBlock>().Text("no");
        }
        catch (FerroException error)
        {
            thrown = true;
            Check(error.Message.Contains("Text"), "with the message of the library");
        }
        Check(thrown, "a typed error");
        border.Release();
    }

    private static void TestSignals()
    {
        var table = FerroSignalTable.Open(1024);
        Check(table.IsValid && table.Capacity >= 1024, "signal table opened");

        var text = TextBlock.Create();
        var fontSizeProp = Ferro.PropertyId("FontSize");
        var textProp = Ferro.PropertyId("Text");

        var sizeSlot = table.New(FerroSignalKind.Double);
        table.SetDouble(sizeSlot, 18.5);
        using (table.Bind(sizeSlot, text, fontSizeProp))
        {
            Check(text.FontSize() == 18.5, "signal initial bind value");
            table.SetDouble(sizeSlot, 24.0);
            var applied = table.Apply();
            Check(applied >= 1, "signal apply ran");
            Check(text.FontSize() == 24.0, "signal direct store applied");
        }

        var watchSlot = table.New(FerroSignalKind.Double);
        using (table.Watch(watchSlot, text, fontSizeProp))
        {
            Check(table.GetDouble(watchSlot) == 24.0, "watched initial value");
            var v0 = table.GetVersion(watchSlot);
            text.FontSize(30.0);
            Check(table.GetVersion(watchSlot) > v0, "watched version incremented");
            Check(table.TakeChanged(watchSlot), "watched changed bit set");
            Check(!table.TakeChanged(watchSlot), "watched changed bit cleared");
            Check(table.GetDouble(watchSlot) == 30.0, "watched updated value");
        }

        var textSlot = table.New(FerroSignalKind.Text);
        table.SetString(textSlot, "Signal text");
        using (table.Bind(textSlot, text, textProp))
        {
            Check(text.Text() == "Signal text", "text signal bound");
            table.SetString(textSlot, "Updated signal");
            table.Apply();
            Check(text.Text() == "Updated signal", "text signal updated");
            Check(table.GetString(textSlot) == "Updated signal", "text signal read back");
        }

        table.Free(sizeSlot);
        table.Free(watchSlot);
        table.Free(textSlot);
        text.Release();
    }

    private static void TestFramesAndDispatcher()
    {
        var root = Border.Create();
        var textProp = Ferro.PropertyId("Text");
        var clickEvent = Ferro.EventId("Click");

        long lastTag = 0;
        FerroDispatcher.SetHandler((tag, sender, arg) =>
        {
            lastTag = tag;
            return tag * 2;
        });
        Check(FerroDispatcher.Dispatch(21) == 42, "direct frame dispatch");
        Check(lastTag == 21, "dispatcher received tag");

        // Scalar writer + memo reuse.
        FerroFrameWriter.Begin();
        FerroFrameWriter.Open(StackPanel.TypeId, 1);
        FerroFrameWriter.Open(TextBlock.TypeId, 10);
        FerroFrameWriter.Memo(1, 0);
        FerroFrameWriter.SetString(textProp, "Scalar Frame");
        FerroFrameWriter.Close();
        FerroFrameWriter.Close();
        FerroFrameWriter.Commit(root);

        var found = FerroFrameWriter.Find(root, 10);
        Check(found.Handle != 0 && found.As<TextBlock>().Text() == "Scalar Frame", "scalar frame committed");
        found.Release();

        FerroFrameWriter.Begin();
        FerroFrameWriter.Open(StackPanel.TypeId, 1);
        Check(FerroFrameWriter.TryReuse(root, 10, 1, 0, out _), "memo subtree reused");
        FerroFrameWriter.Close();
        FerroFrameWriter.Commit(root);

        // Byte-buffer single-call commit (`ferro_frame_commit_bytes`).
        var buffer = new FerroFrameBuffer();
        buffer.Reset();
        buffer.Open(StackPanel.TypeId, 1);
        buffer.Open(Button.TypeId, 20);
        buffer.SetString(Ferro.PropertyId("Content"), "Byte Frame");
        buffer.On(clickEvent, 77);
        buffer.Close();
        buffer.Close();
        buffer.Commit(root);

        var btn = FerroFrameWriter.Find(root, 20);
        Check(btn.Handle != 0 && btn.As<Button>().Content() == "Byte Frame", "byte-buffer frame committed");
        Ferro.Raise(btn, clickEvent);
        Check(lastTag == 77, "frame event routed via FerroDispatcher");
        btn.Release();

        // Single-dispatcher direct subscription (zero per-handler GCHandle).
        var directBtn = Button.Create();
        var hits = 0;
        using (FerroDispatcher.Subscribe(directBtn, clickEvent, b =>
        {
            hits++;
            b.Content("Dispatched");
        }))
        {
            Ferro.Raise(directBtn, clickEvent);
            Check(hits == 1 && directBtn.Content() == "Dispatched", "FerroDispatcher.Subscribe ran");
        }
        Ferro.Raise(directBtn, clickEvent);
        Check(hits == 1, "FerroDispatcher.Subscribe disposed");

        directBtn.Release();
        FerroFrameWriter.Clear(root);
        root.Release();
    }

    private static void TestJobsTimersAndMarkup()
    {
        var ran = false;
        Ferro.Post(() => ran = true);
        Check(!ran, "posted action queued");
        Ferro.RunJobs();
        Check(ran, "posted action executed by RunJobs");

        var ticks = 0;
        using (var timer = Ferro.StartTimer(2, _ =>
        {
            ticks++;
            return false;
        }))
        {
            var deadline = Environment.TickCount64 + 500;
            while (ticks == 0 && Environment.TickCount64 < deadline)
            {
                System.Threading.Thread.Sleep(5);
                Ferro.Post(static () => { });
                Ferro.RunJobs();
            }
        }
        Check(ticks == 1, "timer ticked once and stopped");

        if (Environment.GetEnvironmentVariable("FERROUI_MARKUP") == "1")
        {
            var root = Ferro.LoadMarkup(
                "<StackPanel xmlns=\"https://github.com/ferroui\" xmlns:x=\"http://schemas.microsoft.com/winfx/2006/xaml\">"
                + "<TextBlock x:Name=\"Greeting\" Text=\"From XAML\" /></StackPanel>");
            var greeting = Ferro.FindMarkup(root, "Greeting");
            Check(greeting.As<TextBlock>().Text() == "From XAML", "markup loaded and found");
            greeting.Release();
            root.Release();
        }
    }

    private static void TestHostedLoop()
    {
        // Before FerroHost.Init(), Pump must fail with FerroException (FERRO_INVALID_STATE).
        var preInitFailed = false;
        try
        {
            FerroHost.Pump(0);
        }
        catch (FerroException)
        {
            preInitFailed = true;
        }
        Check(preInitFailed, "FerroHost.Pump before init fails");

        // On Linux desktop builds without DISPLAY, skip platform-bound hosted init unless explicitly requested.
        if (OperatingSystem.IsLinux()
            && string.IsNullOrEmpty(Environment.GetEnvironmentVariable("DISPLAY"))
            && Environment.GetEnvironmentVariable("FERROUI_TEST_HOSTED") != "1")
        {
            return;
        }

        FerroHost.Init();
        var kind = FerroHost.LoopKind();
        Check(kind == FerroLoopKind.System || kind == FerroLoopKind.Pumped, "FerroHost.LoopKind valid");

        // As a host does (docs/c-abi.md, section 19): set the wake callback first, then pump while
        // NextWake() is 0, and wait only then. Work that another thread posts before the callback
        // is set (the render thread, for example) calls no callback; the drain finds it, since
        // NextWake() is 0 until it ran. One pump is not enough either: a job that posts another
        // job leaves the queue signaled, so such a job is queued here on purpose.
        var wakes = 0;
        FerroHost.SetWake(() => System.Threading.Interlocked.Increment(ref wakes));
        Ferro.Post(static () => Ferro.Post(static () => { }));
        // The wakes counted while the host was waiting: read before NextWake() each time, so a
        // post from another thread after the read is either seen by NextWake() (its signal comes
        // before its wake) or counts a wake after the read.
        var waiting = -1;
        for (var drain = 0; drain < 100; drain++)
        {
            var seen = System.Threading.Volatile.Read(ref wakes);
            if (FerroHost.NextWake() != 0)
            {
                waiting = seen;
                break;
            }
            FerroHost.Pump(0);
        }
        Check(waiting >= 0, "FerroHost drained before waiting");
        var pumped = false;
        var worker = new System.Threading.Thread(() => Ferro.Post(() => pumped = true));
        worker.Start();
        worker.Join();
        var wakeMs = FerroHost.NextWake();
        Check(wakeMs >= 0, "FerroHost.NextWake non-negative");
        FerroHost.Pump(0);
        Check(pumped, "FerroHost.Pump executed posted work");
        Check(System.Threading.Volatile.Read(ref wakes) > waiting, "FerroHost wake callback fired");
        FerroHost.SetWake(null);
        _ = FerroHost.TryGetWaitHandle(out _);
    }

    // Bitmaps belong to the renderer of an application: without one (these tests) they throw with their
    // status, never crash; with one, the whole shared-buffer pattern (docs/c-abi.md, section 32).
    private static void TestImages()
    {
        const int NotSupported = -12;
        try
        {
            var bitmap = Bitmap.Create(8, 8);
            using (var locked = bitmap.Lock())
            {
                Check(locked.Buffer.Width == 8 && locked.Buffer.Stride >= 32, "the memory of a lock");
                locked.Row(0)[0] = 7;
            }
            Check(bitmap.Generation == 2, "a release after a write raises the generation");
            Span<byte> pixel = stackalloc byte[4];
            bitmap.ReadPixels(0, 0, 1, 1, pixel, 4);
            Check(pixel[0] == 7, "read back");
            bitmap.Release();
        }
        catch (FerroException error)
        {
            Check(error.Status == NotSupported, "a bitmap needs a renderer");
        }
        var button = Button.Create();
        var thrown = false;
        try
        {
            using var locked = new BufferLock(button);
        }
        catch (FerroException error)
        {
            thrown = error.Status == NotSupported;
        }
        Check(thrown, "a button has no memory to lock");
        button.Release();
    }

    // The data of the event being handled, from a handler (docs/c-abi.md, section 34).
    private static void TestEventData()
    {
        var button = Button.Create();
        var handled = -1.0;
        var fromSource = false;
        button.OnClick(sender =>
        {
            handled = Event.Value(Event.Handled);
            var source = Event.Source();
            fromSource = source.Handle == sender.Handle;
            source.Release();
            Event.SetHandled();
        });
        Ferro.Raise(button, Ferro.EventId("Click"));
        Check(handled == 0 && fromSource, "the data of the event from a handler");
        Check(double.IsNaN(Event.Value(Event.Key)), "no event outside a handler");
        button.Release();
    }

    // An animation on the manual clock (docs/c-abi.md, section 36).
    private static void TestAnimations()
    {
        KeyFrameAnimation.ClockManual(true);
        var text = TextBlock.Create();
        var opacity = Ferro.PropertyId("Opacity");
        var fade = KeyFrameAnimation.Create(1.0).KeyFrame(0, opacity, 0).KeyFrame(1, opacity, 1).Easing("LinearEasing");
        var run = fade.Start(text);
        KeyFrameAnimation.ClockAdvance(0);
        KeyFrameAnimation.ClockAdvance(0.5);
        Check(Math.Abs(text.Opacity() - 0.5) < 1e-6, "an animation on the manual clock");
        run.Stop();
        Check(text.Opacity() == 1.0, "a stopped run gives the value back");
        KeyFrameAnimation.ClockManual(false);
        fade.Release();
        text.Release();
    }

    private static unsafe void TestModelV2AndTrimmed()
    {
        Check(FerroOperation.HasSymbol("ferro_init"), "HasSymbol finds core export");
        Check(!FerroOperation.HasSymbol("ferro_nonexistent_trimmed_symbol"), "HasSymbol rejects absent export");
        Check(GeneratedApi.FERRO_CONTROLS_CLICK_MODE_PRESS == 1, "model v2 enum constant");
        var thickness = new FerroBaseThickness { left = 1.0, top = 2.0, right = 3.0, bottom = 4.0 };
        Check(thickness.left == 1.0 && thickness.bottom == 4.0, "model v2 struct fields");

        var trimmed = Environment.GetEnvironmentVariable("FERROUI_TRIMMED") == "1";
        if (trimmed)
        {
            Check(!FerroOperation.HasSymbol("ferro_operation_new"), "trimmed library omits operations");
        }

        if (FerroOperation.HasSymbol("ferro_operation_new"))
        {
            using var op = FerroOperation.Create();
            Check(op.Status == FerroOperation.Pending, "operation starts pending");
            op.Progress = 0.5;
            Check(Math.Abs(op.Progress - 0.5) < 1e-6, "operation progress round-trip");
            op.Value = 42;
            op.Complete();
            Check(op.Status == FerroOperation.Ok, "operation completed");
            Check(op.Value == 42, "operation value round-trip");
        }
        else
        {
            var caught = false;
            try
            {
                using var op = FerroOperation.Create();
            }
            catch (FerroException err)
            {
                caught = err.Status == FerroOperation.NotSupported && err.Message.Contains("ferroui.json");
            }
            Check(caught, "trimmed library reports FERRO_NOT_SUPPORTED naming ferroui.json");
        }

        using (var emptySlice = new SliceView<float>(null, 0, sizeof(float), 0))
        {
            Check(emptySlice.AsSpan().IsEmpty, "SliceView ReadOnlySpan");
        }

        if (!FerroOperation.HasSymbol("ferro_border_set_border_thickness"))
        {
            var caught = false;
            try
            {
                _ = GeneratedApi.ferro_border_set_border_thickness(0, thickness);
            }
            catch (FerroException err)
            {
                caught = err.Status == FerroOperation.NotSupported && err.Message.Contains("ferroui.json");
            }
            Check(caught, "absent generated symbol reports FERRO_NOT_SUPPORTED naming ferroui.json");
        }
    }

    private static int Main()
    {
        var trimmed = Environment.GetEnvironmentVariable("FERROUI_TRIMMED") == "1";
        Ferro.Init();
        Ferro.CheckLibrary();
        TestValues();
        TestContentAndChildren();
        TestAttachedProperties();
        TestWrappers();
        TestZeroBoxing();
        TestEvents();
        TestErrors();
        if (!trimmed)
        {
            TestSignals();
            TestFramesAndDispatcher();
            TestJobsTimersAndMarkup();
            TestHostedLoop();
            TestImages();
            TestEventData();
            TestAnimations();
        }
        TestModelV2AndTrimmed();
        Console.WriteLine($"ok: {checks} checks");
        return 0;
    }
}
