using System;
using System.Diagnostics;
using System.Globalization;
using System.Text.Json;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Headless;
using Avalonia.Markup.Xaml;
using Avalonia.Media;
using FerroUI.Avalonia.Backends;
using FerroUI.Avalonia.Interop;

namespace FerroUI.Avalonia.Benchmarks;

internal sealed class BenchApp : Application { }

internal static class Program
{
    private readonly record struct BenchResult(string Name, double MedianNs, double P95Ns, double OpsPerSec, long AllocBytesPerOp);

    private static unsafe int Main()
    {
        AppBuilder.Configure<BenchApp>()
            .UseFerroUI(o =>
            {
                o.Windowing = FerroWindowingBackend.Headless;
                o.Renderer = FerroRenderingBackend.VelloCpu;
                o.Theme = FerroThemeKind.Fluent;
            })
            .SetupWithoutStarting();

        Console.WriteLine($"FerroUI.Avalonia .NET 11 Shared-Memory & Shim Benchmark Suite (.NET {Environment.Version})");
        Console.WriteLine($"Native library: {FerroNative.LoadedLibraryPath}");
        Console.WriteLine();

        var results = new BenchResult[10];

        // 1. Direct leaf C ABI GetF64Or (SuppressGCTransition)
        var slider = new Slider { Minimum = 0, Maximum = 1000, Value = 123.45 };
        ulong sliderHandle = slider.FerroHandle;
        double sink = 0;
        results[0] = Measure("capi_get_f64_leaf", warmup: 20_000, iters: 200_000, rounds: 9, () =>
        {
            sink += FerroNative.Api->GetF64Or(sliderHandle, FerroIds.Properties.Value, 0.0);
        });

        // 2. Direct C ABI SetF64 (safe GC transition)
        double v = 0;
        results[1] = Measure("capi_set_f64_direct", warmup: 10_000, iters: 100_000, rounds: 9, () =>
        {
            v += 0.001;
            FerroNative.Api->SetF64(sliderHandle, FerroIds.Properties.Value, v);
        });

        // 3. Shared-Memory Signal Write ONLY (lock-free Volatile/Interlocked, ZERO P/Invoke!)
        using var signal = slider.BindSharedSignal(global::Avalonia.Controls.Primitives.RangeBase.ValueProperty);
        double sv = 0;
        results[2] = Measure("shared_signal_write_only", warmup: 50_000, iters: 500_000, rounds: 9, () =>
        {
            sv += 0.001;
            signal.Write(sv);
        });
        signal.Apply();

        // 4. Shared-Memory Signal Batch (1,000 writes + 1 Apply() — amortized ns/op!)
        var multiSliders = new Slider[100];
        var multiSignals = new FerroSharedSignalHandle<double>[100];
        for (int i = 0; i < 100; i++)
        {
            multiSliders[i] = new Slider { Minimum = 0, Maximum = 1000 };
            multiSignals[i] = multiSliders[i].BindSharedSignal(global::Avalonia.Controls.Primitives.RangeBase.ValueProperty);
        }
        results[3] = Measure("shared_signal_100_batch_apply", warmup: 500, iters: 5_000, rounds: 9, () =>
        {
            for (int i = 0; i < 100; i++) multiSignals[i].Write(i + 0.5);
            multiSignals[0].Apply();
        }, opsPerIter: 100);
        foreach (var s in multiSignals) s.Dispose();

        // 5. Shared-Memory Command Ring Batch (100 SetF64 + 1 Flush — amortized ns/op!)
        var ring = FerroSharedRing.GetOrInit();
        results[4] = Measure("shared_ring_100_set_f64_flush", warmup: 500, iters: 5_000, rounds: 9, () =>
        {
            using (ring.BeginBatch())
            {
                for (int i = 0; i < 100; i++)
                    ring.EnqueueSetF64(multiSliders[i].FerroHandle, FerroIds.Properties.Value, i * 1.25);
            }
        }, opsPerIter: 100);

        // 6. Avalonia Shim Property Roundtrip (TextBlock.Text UTF-16 -> native SetStr16)
        var tb = new TextBlock { Text = "Hello" };
        string[] texts = ["FerroUI.Avalonia #0", "FerroUI.Avalonia #1"];
        int ti = 0;
        results[5] = Measure("avalonia_textblock_text_utf16", warmup: 5_000, iters: 50_000, rounds: 9, () =>
        {
            tb.Text = texts[(ti++) & 1];
        });

        // 7. Single-Trampoline FerroDispatcher Event Roundtrip (Rust Raise -> [UnmanagedCallersOnly] -> C# Click)
        var btn = new Button { Content = "Bench" };
        int clicks = 0;
        btn.Click += (_, _) => clicks++;
        ulong btnHandle = btn.FerroHandle;
        results[6] = Measure("dispatcher_event_roundtrip", warmup: 5_000, iters: 50_000, rounds: 9, () =>
        {
            FerroNative.Api->Raise(btnHandle, FerroIds.Events.Click);
        });

        // 8. Shared-Memory Frame Commit (50-node tree in 1 ferro_frame_commit_bytes call)
        var frameHost = new Border();
        var frameBuf = new FerroSharedFrameBuffer(16384);
        results[7] = Measure("shared_frame_50_nodes_commit", warmup: 50, iters: 500, rounds: 7, () =>
        {
            frameBuf.Reset();
            frameBuf.Open(FerroIds.Types.StackPanel, 1);
            for (int i = 0; i < 50; i++)
            {
                frameBuf.Open(FerroIds.Types.TextBlock, 100 + i);
                frameBuf.Text16(FerroIds.Properties.Text, "Row");
                frameBuf.Close();
            }
            frameBuf.Close();
            frameBuf.Commit(frameHost.FerroHandle);
        });

        // 9. Batched XAML Materialization (10 controls via AvaloniaRuntimeXamlLoader + FerroSharedRing)
        const string sampleXaml = """
            <StackPanel xmlns="https://github.com/avaloniaui" Spacing="8" Margin="8">
              <TextBlock Text="Bench Title" FontSize="18" />
              <Button Content="One" Width="120" Height="32" />
              <Button Content="Two" Width="120" Height="32" />
              <CheckBox Content="Check" IsChecked="True" />
              <Slider Minimum="0" Maximum="100" Value="50" />
              <ProgressBar Minimum="0" Maximum="100" Value="75" />
            </StackPanel>
            """;
        results[8] = Measure("xaml_parse_and_materialize_7_nodes", warmup: 50, iters: 500, rounds: 7, () =>
        {
            _ = AvaloniaRuntimeXamlLoader.Parse<StackPanel>(sampleXaml);
        });

        // 10. Full Headless Layout + Vello Render + Zero-Copy Framebuffer Capture (800x600)
        var win = new Window
        {
            Title = "Benchmark Window",
            Width = 800,
            Height = 600,
            Background = Brushes.WhiteSmoke,
            Content = new StackPanel
            {
                Margin = new Thickness(20),
                Spacing = 12,
                Children =
                {
                    new TextBlock { Text = "FerroUI Vello Headless Render Benchmark", FontSize = 22, Foreground = Brushes.Navy },
                    new Button { Content = "Primary Action", Width = 180, Height = 36 },
                    new ProgressBar { Value = 68, Maximum = 100, Height = 12 },
                    new CheckBox { Content = "Zero-Copy Framebuffer", IsChecked = true },
                }
            }
        };
        win.Show();
        results[9] = Measure("headless_vello_render_800x600_capture", warmup: 3, iters: 20, rounds: 5, () =>
        {
            using var bmp = win.CaptureRenderedFrame();
        });

        GC.KeepAlive(sink);
        GC.KeepAlive(clicks);

        // Emit standard FerroUI CAPI {...} gate protocol lines (compatible with scripts/perf/gate.py)
        Console.WriteLine("--- FerroUI Perf Gate Protocol (CAPI JSON) ---");
        foreach (var r in results)
        {
            var payload = JsonSerializer.Serialize(new
            {
                bench = r.Name,
                lang = "csharp-net11",
                median_ns = Math.Round(r.MedianNs, 2),
                p95_ns = Math.Round(r.P95Ns, 2),
                ops_per_sec = Math.Round(r.OpsPerSec, 1),
                alloc_bytes_per_op = r.AllocBytesPerOp,
            });
            Console.WriteLine($"CAPI {payload}");
        }

        Console.WriteLine();
        Console.WriteLine("| Benchmark | Median (ns/op) | P95 (ns/op) | Throughput (ops/s) | Alloc (B/op) |");
        Console.WriteLine("|---|---:|---:|---:|---:|");
        foreach (var r in results)
        {
            Console.WriteLine(string.Format(
                CultureInfo.InvariantCulture,
                "| `{0}` | {1:N2} | {2:N2} | {3:N0} | {4:N0} |",
                r.Name, r.MedianNs, r.P95Ns, r.OpsPerSec, r.AllocBytesPerOp));
        }

        return 0;
    }

    private static BenchResult Measure(string name, int warmup, int iters, int rounds, Action body, int opsPerIter = 1)
    {
        for (int i = 0; i < warmup; i++) body();

        var samples = new double[rounds];
        long allocSample = 0;
        for (int r = 0; r < rounds; r++)
        {
            long allocStart = GC.GetAllocatedBytesForCurrentThread();
            long t0 = Stopwatch.GetTimestamp();
            for (int i = 0; i < iters; i++) body();
            long elapsed = Stopwatch.GetTimestamp() - t0;
            long allocEnd = GC.GetAllocatedBytesForCurrentThread();
            double ns = (elapsed * 1_000_000_000.0) / Stopwatch.Frequency;
            samples[r] = ns / ((double)iters * opsPerIter);
            if (r == rounds - 1)
                allocSample = Math.Max(0, (allocEnd - allocStart) / ((long)iters * opsPerIter));
        }

        Array.Sort(samples);
        double median = samples[rounds / 2];
        double p95 = samples[(int)Math.Min(rounds - 1, Math.Ceiling(rounds * 0.95) - 1)];
        double opsPerSec = median > 0 ? 1_000_000_000.0 / median : 0;
        return new BenchResult(name, median, p95, opsPerSec, allocSample);
    }
}
