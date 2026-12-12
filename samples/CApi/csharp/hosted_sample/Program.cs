// Host-driven CoreCLR loop sample for FerroUI C# bindings (docs/c-abi-languages.md, section 10.3).
//
// Demonstrates FerroHost.Init / LoopKind / SetWake / Pump / NextWake with a minimal core-only
// manifest (`"abi": []`, zero signals/frames/controls ABI dependencies). In a real desktop or
// mobile CoreCLR host (e.g., .NET on Android over CoreCLR), pass the host's native view handle
// to FerroHost.CreateView(nativeParent, FerroViewKind.Android / NSView / Hwnd / X11) and attach
// the root control via view.As<ContentControl>().Content(root).
//
//   make -C samples/CApi test-csharp-hosted

using System;
using System.Threading;
using FerroUI.Bindings;

internal static class Program
{
    private static int Main()
    {
        try
        {
            FerroHost.Init();
            if (!Ferro.IsUiThread)
            {
                throw new InvalidOperationException("expected UI thread after FerroHost.Init()");
            }

            var loopKind = FerroHost.LoopKind();
            if (loopKind != FerroLoopKind.System && loopKind != FerroLoopKind.Pumped)
            {
                throw new InvalidOperationException($"unexpected loop kind: {loopKind}");
            }

            // Drain any startup queue signal so SetWake observes fresh background work cleanly.
            FerroHost.Pump(0);
            var wakeCount = 0;
            var postedRan = false;
            var labelText = string.Empty;

            FerroHost.SetWake(() => Interlocked.Increment(ref wakeCount));
            try
            {
                using var posted = new ManualResetEventSlim(false);
                var worker = new Thread(() =>
                {
                    Ferro.Post(() =>
                    {
                        var title = TextBlock.Create().Text("Hosted CoreCLR").FontSize(20);
                        var action = Button.Create().Content("Continue");
                        var root = StackPanel.Create().Spacing(8).AddChild(title).AddChild(action);
                        labelText = title.Text();
                        root.Release();
                        action.Release();
                        title.Release();
                        postedRan = true;
                    });
                    posted.Set();
                });
                worker.Start();
                posted.Wait();
                worker.Join();

                FerroHost.Pump(0);
                var nextWake = FerroHost.NextWake();

                if (!postedRan || labelText != "Hosted CoreCLR")
                {
                    throw new InvalidOperationException("posted UI work did not complete during FerroHost.Pump(0)");
                }
                if (Volatile.Read(ref wakeCount) <= 0)
                {
                    throw new InvalidOperationException("hosted wake callback did not fire on cross-thread Ferro.Post");
                }
                if (nextWake < 0)
                {
                    throw new InvalidOperationException($"invalid next wake value: {nextWake}");
                }

                Console.WriteLine($"hosted_sample: ok (loop={loopKind}, wake={Volatile.Read(ref wakeCount)}, text={labelText})");
                return 0;
            }
            finally
            {
                FerroHost.SetWake(null);
            }
        }
        catch (Exception error)
        {
            Console.Error.WriteLine($"hosted_sample: FAILED: {error}");
            return 1;
        }
    }
}
