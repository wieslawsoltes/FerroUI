using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text.Json;

namespace FerroUI.Avalonia.Benchmarks;

/// <summary>The time of an operation for each thing: the fastest round, the middle one, and the middle half of them.</summary>
internal sealed record Timed(double Least, double Middle, double Quarter, double ThreeQuarters, double Bytes);

/// <summary>Times each operation in turns and compares it with the times of a file. A difference counts when the middle halves do not meet and the
/// fastest rounds differ by a twentieth. Times are for judging: they fail nothing.</summary>
internal static class Times
{
    private static readonly JsonSerializerOptions s_format = new() { WriteIndented = true };

    public static int Measure(string file, string? only, double seconds, bool write)
    {
        const int Size = 1000;
        var known = File.Exists(file) ? JsonSerializer.Deserialize<SortedDictionary<string, Timed>>(File.ReadAllText(file))! : [];
        var operations = Operations.All.Where(o => only is null || o.Name.Contains(only, StringComparison.OrdinalIgnoreCase)).ToArray();
        var results = operations.ToDictionary(static o => o.Name, static _ => (Times: new List<double>(), Bytes: new List<double>()));
        // The run time optimizes code that ran often, a moment later and beside it.
        for (int i = 0; i < 4; i++)
        {
            foreach (var operation in operations)
            {
                var (run, end) = operation.Make(100);
                for (int round = 0; round < 12; round++) run();
                end();
            }
            System.Threading.Thread.Sleep(120);
        }
        long until = Stopwatch.GetTimestamp() + (long)(seconds * Stopwatch.Frequency);
        // In turns, each in short bursts: what the machine does meanwhile meets all of them.
        while (Stopwatch.GetTimestamp() < until || results.Values.Any(static r => r.Times.Count < 12))
            foreach (var operation in operations)
            {
                var (run, end) = operation.Make(Size);
                run(); run();
                long burst = Stopwatch.GetTimestamp() + Stopwatch.Frequency / 100;
                int rounds = 0;
                do
                {
                    long bytes = GC.GetAllocatedBytesForCurrentThread(), from = Stopwatch.GetTimestamp();
                    run();
                    double took = Stopwatch.GetElapsedTime(from).TotalNanoseconds;
                    results[operation.Name].Times.Add(took / (Size * operation.Per));
                    results[operation.Name].Bytes.Add((GC.GetAllocatedBytesForCurrentThread() - bytes) / (Size * operation.Per));
                } while (++rounds < 3 || rounds < 50 && Stopwatch.GetTimestamp() < burst);
                end();
            }
        Alive.Settle();
        Console.WriteLine($"{"ns for each thing, of " + Size,-66} {"least",10} {"middle",10} {"middle half",20} {"bytes",8}   before");
        foreach (var (name, (times, bytes)) in results)
        {
            times.Sort();
            bytes.Sort();
            var now = new Timed(times[0], times[times.Count / 2], times[times.Count / 4], times[times.Count * 3 / 4], bytes[bytes.Count / 2]);
            string note = "";
            if (known.TryGetValue(name, out var before))
            {
                bool isApart = now.Quarter > before.ThreeQuarters || now.ThreeQuarters < before.Quarter;
                bool isReal = isApart && Math.Abs(now.Least / before.Least - 1) > .05;
                note = $"{before.Least,10:0.0}  {(now.Least / before.Least - 1) * 100:+0;-0;0} %{(isReal ? now.Least > before.Least ? " SLOWER" : " faster" : " within the noise")}";
            }
            Console.WriteLine($"{name,-66} {now.Least,10:0.0} {now.Middle,10:0.0} {$"{now.Quarter:0.0} to {now.ThreeQuarters:0.0}",20} {now.Bytes,8:0}   {note}");
            if (write) known[name] = now;
        }
        if (write) File.WriteAllText(file, JsonSerializer.Serialize(known, s_format) + "\n");
        return 0;
    }
}
