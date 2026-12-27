using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text.Json;

namespace FerroUI.Avalonia.Budgets;

/// <summary>What an operation may cost for each thing, for a small and a larger number of them.</summary>
internal sealed record Budget(double Calls, double Callbacks, double Bytes);

/// <summary>The time of an operation for each thing: the fastest round, the middle one, and the middle half of them. And the instructions the thread ran for
/// it: the fewest of a round, and those of all rounds together, which have the collections and what is given back after them.</summary>
internal sealed record Timed(double Least, double Middle, double Quarter, double ThreeQuarters, double Bytes, double FewestInstructions = 0, double Instructions = 0);

/// <summary>The instructions the calling thread ran up to now, where the system counts them for a thread (macOS on Apple silicon), else 0. What else the machine
/// does changes a time and not this count.</summary>
internal static class Retired
{
    /// <summary>Asks for the pair of the instructions and the cycles.</summary>
    private const int InstructionsAndCycles = 1;
    private static readonly ulong[] s_counts = new ulong[2];
    private static readonly bool s_isCounted = OperatingSystem.IsMacOS() && RuntimeInformation.ProcessArchitecture == Architecture.Arm64;

    [DllImport("libSystem.dylib")] private static extern int thread_selfcounts(int kind, [Out] ulong[] counts, nint bytes);

    public static ulong Now() => s_isCounted && thread_selfcounts(InstructionsAndCycles, s_counts, 2 * sizeof(ulong)) == 0 ? s_counts[0] : 0;
    /// <summary>The instructions since a count, without what asking takes itself. That is asked for here each time, with nothing between two questions: at the start of the
    /// program it would be the share of code the run time has not optimized yet, thousands of instructions more than the questions of a measurement take.</summary>
    public static double Since(ulong before)
    {
        ulong now = Now(), own = ulong.MaxValue;
        for (int i = 0; i < 3; i++) { ulong from = Now(); own = Math.Min(own, Now() - from); }
        return Math.Max(0, (double)(now - before) - own);
    }
}

/// <summary>Times each operation in turns and compares it with the times of a file. A difference counts when the middle halves do not meet and the
/// fastest rounds differ by a twentieth. Times are for judging: they fail nothing.</summary>
internal static class Times
{
    private static readonly JsonSerializerOptions s_format = new() { WriteIndented = true };

    public static int Measure(string file, string? only, double seconds, bool write)
    {
        var known = File.Exists(file) ? JsonSerializer.Deserialize<SortedDictionary<string, Timed>>(File.ReadAllText(file))! : [];
        var results = Sample(only is null ? Operations.All : Operations.Find(only), seconds);
        Console.WriteLine($"{"ns for each thing, of " + Size,-66} {"least",10} {"middle",10} {"middle half",20} {"bytes",8} {"instructions",13} {"in all",9}   before");
        foreach (var (name, samples) in results)
        {
            var now = samples.Timed;
            string note = "";
            if (known.TryGetValue(name, out var before))
            {
                bool isApart = now.Quarter > before.ThreeQuarters || now.ThreeQuarters < before.Quarter;
                bool isReal = isApart && Math.Abs(now.Least / before.Least - 1) > .05;
                note = $"{before.Least,10:0.0}  {(now.Least / before.Least - 1) * 100:+0;-0;0} %{(isReal ? now.Least > before.Least ? " SLOWER" : " faster" : " within the noise")}";
            }
            Console.WriteLine($"{name,-66} {now.Least,10:0.0} {now.Middle,10:0.0} {$"{now.Quarter:0.0} to {now.ThreeQuarters:0.0}",20} {now.Bytes,8:0} {now.FewestInstructions,13:0.0} {now.Instructions,9:0.0}   {note}");
            if (write) known[name] = now;
        }
        if (write) File.WriteAllText(file, JsonSerializer.Serialize(known, s_format) + "\n");
        return 0;
    }

    /// <summary>How many things an operation is done to: fewer of them lie in the nearest memory of the processor, with all that belongs to them.</summary>
    public static int Size { get; set; } = 1000;

    /// <summary>Times the operations in turns for a number of seconds.</summary>
    public static SortedDictionary<string, Samples> Sample(Operation[] operations, double seconds)
    {
        var results = new SortedDictionary<string, Samples>(StringComparer.Ordinal);
        foreach (var operation in operations) results[operation.Name] = new([], []);
        // The run time optimizes code that ran often, a moment later and beside it.
        for (int i = 0; i < 4; i++)
        {
            foreach (var operation in operations)
            {
                var made = operation.Make(100);
                for (int round = 0; round < 12; round++) { made.Before(); made.Run(); }
                made.End();
            }
            System.Threading.Thread.Sleep(120);
        }
        long until = Stopwatch.GetTimestamp() + (long)(seconds * Stopwatch.Frequency);
        // In turns, each in short bursts: what the machine does meanwhile meets all of them.
        while (Stopwatch.GetTimestamp() < until || results.Values.Any(static r => r.Times.Count < 12))
            foreach (var operation in operations)
            {
                var made = operation.Make(Size);
                for (int i = 0; i < 2; i++) { made.Before(); made.Run(); }
                long burst = Stopwatch.GetTimestamp() + Stopwatch.Frequency / 100;
                int rounds = 0;
                do
                {
                    made.Before();
                    long bytes = GC.GetAllocatedBytesForCurrentThread();
                    ulong instructions = Retired.Now();
                    long from = Stopwatch.GetTimestamp();
                    made.Run();
                    // Not as a TimeSpan: that has steps of 100 ns, a tenth of one for each of a thousand things.
                    double took = (Stopwatch.GetTimestamp() - from) * 1e9 / Stopwatch.Frequency;
                    results[operation.Name].Instructions.Add(Retired.Since(instructions) / (Size * operation.Per));
                    results[operation.Name].Times.Add(took / (Size * operation.Per));
                    results[operation.Name].Bytes.Add((GC.GetAllocatedBytesForCurrentThread() - bytes) / (Size * operation.Per));
                } while (++rounds < 3 || rounds < 50 && Stopwatch.GetTimestamp() < burst);
                made.End();
            }
#if !OFFICIAL
        Alive.Settle();
#endif
        return results;
    }

    /// <summary>Times the operations and adds what they took to a file.</summary>
    public static int AddSamples(string file, string? only, double seconds, bool isAlone)
    {
        var operations = Operations.Find(only);
        if (!operations.All(static one => one.IsAlone)) operations = [.. operations.Where(one => one.IsAlone == isAlone)];
        if (operations.Length == 0) return 0;
        var all = File.Exists(file) ? JsonSerializer.Deserialize<SortedDictionary<string, Samples>>(File.ReadAllText(file))! : [];
        foreach (var (name, samples) in Sample(operations, seconds))
            if (all.TryGetValue(name, out var before)) { before.Times.AddRange(samples.Times); before.Bytes.AddRange(samples.Bytes); before.Instructions.AddRange(samples.Instructions); }
            else all[name] = samples;
        File.WriteAllText(file, JsonSerializer.Serialize(all));
        return 0;
    }

    /// <summary>The operations beside the official packages: what each took, what it calls, and how many times as fast it is.</summary>
    public static int Compare(string ours, string official, string counts)
    {
        static SortedDictionary<string, T> Read<T>(string file) => JsonSerializer.Deserialize<SortedDictionary<string, T>>(File.ReadAllText(file))!;
        var (mine, theirs, counted) = (Read<Samples>(ours), Read<Samples>(official), Read<Budget>(counts));
        var slower = new List<(double Factor, string Line)>();
        Console.WriteLine($"{"for each thing, of " + Size,-62} {"least ns",10} {"middle",10} {"calls",7} {"of .NET",8} {"bytes",8} | {"official",10} {"middle",10} {"bytes",8} | {"instructions",13} {"in all",9} | {"official",9} {"in all",9}");
        foreach (var operation in Operations.Every.Where(o => mine.ContainsKey(o.Name) && theirs.ContainsKey(o.Name)))
        {
            var (now, other) = (mine[operation.Name].Timed, theirs[operation.Name].Timed);
            counted.TryGetValue($"{operation.Name} ({Size})", out var budget);
            double factor = other.Least / now.Least;
            string words = factor >= 1.05 ? $"{factor:0.0}x faster" : factor > .95 ? "the same" : $"{factor:0.0#}x slower";
            string line = $"{operation.Name,-62} {now.Least,10:0} {now.Middle,10:0} {budget?.Calls,7:0.#} {budget?.Callbacks,8:0.#} {now.Bytes,8:0} | {other.Least,10:0} {other.Middle,10:0} {other.Bytes,8:0} | {now.FewestInstructions,13:0} {now.Instructions,9:0} | {other.FewestInstructions,9:0} {other.Instructions,9:0}   {words}";
            Console.WriteLine(line);
            if (factor <= .95) slower.Add((factor, line));
        }
        Console.WriteLine(slower.Count == 0 ? "None is slower than the official packages." : $"Slower than the official packages ({slower.Count}), the slowest first:");
        foreach (var (_, line) in slower.OrderBy(static s => s.Factor)) Console.WriteLine(line);
        return 0;
    }
}

/// <summary>What the rounds of an operation took and allocated, for each thing.</summary>
internal sealed record Samples(List<double> Times, List<double> Bytes)
{
    public List<double> Instructions { get; init; } = [];

    [System.Text.Json.Serialization.JsonIgnore]
    public Timed Timed
    {
        get
        {
            Times.Sort();
            Bytes.Sort();
            return new(Times[0], Times[Times.Count / 2], Times[Times.Count / 4], Times[Times.Count * 3 / 4], Bytes[Bytes.Count / 2], Instructions.DefaultIfEmpty().Min(), Instructions.DefaultIfEmpty().Average());
        }
    }
}
