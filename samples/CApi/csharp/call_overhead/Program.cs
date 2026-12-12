// The cost of calls through the C ABI of FerroUI from C# (docs/c-abi.md, sections 13-14):
// mirrors samples/CApi/call_overhead.c over FerroUI.Bindings (property writes/reads, single
// dispatcher, scalar and byte-buffer frames, memoized reuse, and direct shared-memory signals).
//
//   make -C samples/CApi bench-csharp CARGO_FLAGS="--release --no-default-features --features type-tables" PROFILE=release
//
// CALL_OVERHEAD_FILTER filters cases by comma-separated substrings of "<group>/<name>".
// CALL_OVERHEAD_GATE=1 prints CAPI {...} JSON lines for scripts/perf/gate.py --only capi.

using System;
using System.Diagnostics;
using System.Globalization;
using FerroUI.Bindings;

internal static class Program
{
    private const int Samples = 9;

    private static TextBlock textBlock;
    private static Border root;
    private static long fontSizeProp;
    private static long textProp;
    private static double sink;
    private static readonly string[] Labels = new string[100];
    private static readonly string[] Texts = { "Hello, World!", "Clicked 1 time" };
    private static readonly FerroFrameBuffer FrameBuffer = new(8192);
    private static FerroSignalTable signals;
    private static long sizeSlot;
    private static readonly TextBlock[] Blocks = new TextBlock[100];
    private static readonly long[] Slots = new long[100];

    private static double Measure(Action<long> run, long iterations)
    {
        var samples = new double[Samples];
        var tickNs = 1_000_000_000.0 / Stopwatch.Frequency;
        for (long i = 0; i < iterations; i++)
        {
            run(i);
        }
        for (var s = 0; s < Samples; s++)
        {
            var start = Stopwatch.GetTimestamp();
            for (long i = 0; i < iterations; i++)
            {
                run(i);
            }
            var elapsed = Stopwatch.GetTimestamp() - start;
            samples[s] = (elapsed * tickNs) / iterations;
        }
        Array.Sort(samples);
        return samples[Samples / 2];
    }

    private static bool Selected(string group, string name)
    {
        var filter = Environment.GetEnvironmentVariable("CALL_OVERHEAD_FILTER");
        if (string.IsNullOrEmpty(filter))
        {
            return true;
        }
        var key = group + "/" + name;
        foreach (var raw in filter.Split(','))
        {
            var part = raw.Trim();
            if (part.Length > 0 && key.Contains(part, StringComparison.Ordinal))
            {
                return true;
            }
        }
        return false;
    }

    private static void Run(string group, string name, Action<long> op, long iterations)
    {
        if (!Selected(group, name))
        {
            return;
        }
        var value = Measure(op, iterations);
        Console.WriteLine(string.Format(CultureInfo.InvariantCulture, "{0,-48} {1,9:F1} ns/op", name, value));
        var gate = Environment.GetEnvironmentVariable("CALL_OVERHEAD_GATE");
        if (!string.IsNullOrEmpty(gate) && gate != "0")
        {
            Console.WriteLine(string.Format(
                CultureInfo.InvariantCulture,
                "CAPI {{\"language\":\"csharp\",\"group\":\"{0}\",\"name\":\"{1}\",\"abi\":{2:F3}}}",
                group, name, value));
        }
    }

    private static void WriteFontSize(long i) => textBlock.FontSize((i & 1) != 0 ? 13.0 : 12.0);

    private static void ReadFontSize(long i) => sink = textBlock.FontSize();

    private static void CallDispatcher(long i) => sink = FerroDispatcher.Dispatch(i & 1);

    private static void Frame100Scalar(long i)
    {
        FerroFrameWriter.Begin();
        FerroFrameWriter.Open(StackPanel.TypeId, 0);
        for (var n = 0; n < 100; n++)
        {
            FerroFrameWriter.Open(TextBlock.TypeId, n + 1);
            FerroFrameWriter.SetString(textProp, n == 0 ? Texts[i & 1] : Labels[n]);
            FerroFrameWriter.Close();
        }
        FerroFrameWriter.Close();
        FerroFrameWriter.Commit(root);
    }

    private static void Frame100Bytes(long i)
    {
        FrameBuffer.Reset();
        FrameBuffer.Open(StackPanel.TypeId, 0);
        for (var n = 0; n < 100; n++)
        {
            FrameBuffer.Open(TextBlock.TypeId, n + 1);
            FrameBuffer.SetString(textProp, n == 0 ? Texts[i & 1] : Labels[n]);
            FrameBuffer.Close();
        }
        FrameBuffer.Close();
        FrameBuffer.Commit(root);
    }

    private static void MemoFrame100(long i)
    {
        FerroFrameWriter.Begin();
        FerroFrameWriter.Open(StackPanel.TypeId, 0);
        for (var n = 0; n < 100; n++)
        {
            var version = n == 0 ? (i & 1) + 1 : 1;
            if (FerroFrameWriter.TryReuse(root, n + 1, version, 0, out _))
            {
                continue;
            }
            FerroFrameWriter.Open(TextBlock.TypeId, n + 1);
            FerroFrameWriter.Memo(version, 0);
            FerroFrameWriter.SetString(textProp, n == 0 ? Texts[i & 1] : Labels[n]);
            FerroFrameWriter.Close();
        }
        FerroFrameWriter.Close();
        FerroFrameWriter.Commit(root);
    }

    private static void SignalStore(long i)
    {
        signals.SetDouble(sizeSlot, (i & 1) != 0 ? 13.0 : 12.0);
        signals.Apply();
    }

    private static void Setters100(long i)
    {
        var value = (i & 1) != 0 ? 13.0 : 12.0;
        for (var n = 0; n < 100; n++)
        {
            Blocks[n].FontSize(value);
        }
    }

    private static void Signals100(long i)
    {
        var value = (i & 1) != 0 ? 13.0 : 12.0;
        for (var n = 0; n < 100; n++)
        {
            signals.SetDouble(Slots[n], value);
        }
        signals.Apply();
    }

    private static void SignalLoad(long i) => sink = signals.GetDouble(sizeSlot);

    private static int Main()
    {
        Ferro.Init();
        Ferro.CheckLibrary();
        fontSizeProp = Ferro.PropertyId("FontSize");
        textProp = Ferro.PropertyId("Text");
        textBlock = TextBlock.Create();
        root = Border.Create();
        for (var n = 0; n < 100; n++)
        {
            Labels[n] = "Item " + n.ToString(CultureInfo.InvariantCulture);
        }
        FerroDispatcher.SetHandler((tag, _, _) => tag);

        Console.WriteLine($"call_overhead (C#): the median of {Samples} samples");
        Run("calls", "write FontSize (double)", WriteFontSize, 500_000);
        Run("calls", "read FontSize with a fallback", ReadFontSize, 500_000);
        Run("events", "call the frame dispatcher", CallDispatcher, 500_000);
        Run("frames", "frame: 100 text blocks, one changes", Frame100Scalar, 5_000);
        FerroFrameWriter.Clear(root);
        Run("frames", "frame: 100 text blocks, one changes (bytes)", Frame100Bytes, 5_000);
        FerroFrameWriter.Clear(root);
        Run("frames", "frame: 100 memo text blocks, one changes", MemoFrame100, 5_000);
        FerroFrameWriter.Clear(root);

        signals = FerroSignalTable.Open(1024);
        sizeSlot = signals.New(FerroSignalKind.Double);
        signals.SetDouble(sizeSlot, 12.0);
        signals.Bind(sizeSlot, textBlock, fontSizeProp);
        signals.Apply();
        Run("signals", "signal: a store and an apply (FontSize)", SignalStore, 500_000);

        for (var n = 0; n < 100; n++)
        {
            Blocks[n] = TextBlock.Create();
            Slots[n] = signals.New(FerroSignalKind.Double);
            signals.SetDouble(Slots[n], 12.0);
            signals.Bind(Slots[n], Blocks[n], fontSizeProp);
        }
        signals.Apply();
        Run("signals", "100 setter calls", Setters100, 5_000);
        Run("signals", "signal: 100 stores and one apply", Signals100, 5_000);

        var watched = signals.New(FerroSignalKind.Double);
        signals.Watch(watched, textBlock, fontSizeProp);
        sizeSlot = watched;
        Run("signals", "signal: a load of a watched value", SignalLoad, 500_000);

        if (double.IsNaN(sink))
        {
            Console.Error.WriteLine("unexpected NaN");
        }
        return 0;
    }
}
