using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text.Json;

namespace FerroUI.Avalonia.Budgets;

/// <summary>Counts each operation and compares it with its budget (<c>budgets.json</c>): more is an error, less asks for a lower budget.</summary>
internal static class BudgetTests
{
    private static readonly int[] s_sizes = [100, 1000];
    private static readonly JsonSerializerOptions s_format = new() { WriteIndented = true };

    /// <param name="write">Writes what was counted as the new budgets.</param>
    /// <param name="detail">Names the functions an operation calls.</param>
    /// <param name="counts">A file that takes what was counted.</param>
    public static int Check(string file, string? only, bool write, bool detail, string? counts = null)
    {
        if (!Counting.IsOn) { Console.WriteLine("The counting library is not the one that is loaded (tools/counting/build.py)."); return 2; }
        var budgets = File.Exists(file) ? JsonSerializer.Deserialize<SortedDictionary<string, Budget>>(File.ReadAllText(file))! : [];
        int over = 0, under = 0;
        var all = new SortedDictionary<string, Budget>();
        Console.WriteLine($"{"for each thing",-66} {"calls",18} {"calls of .NET",18} {"bytes of .NET",20}");
        foreach (var operation in Operations.All.Concat(Operations.Styles).Where(o => only is null || o.Name.Contains(only, StringComparison.OrdinalIgnoreCase)))
            foreach (int size in s_sizes)
            {
                var (counted, functions) = Count(operation, size);
                string name = $"{operation.Name} ({size})";
                budgets.TryGetValue(name, out var budget);
                string Column(double now, double? may, double slack, int width)
                {
                    string mark = "";
                    if (may is { } most && now > most + slack) { over++; mark = " MORE"; }
                    else if (may is { } least && now < least - slack) { under++; mark = " less"; }
                    return (mark.Length == 0 ? $"{now:0.##}" : $"{now:0.##}/{may:0.##}{mark}").PadLeft(width);
                }
                Console.WriteLine($"{name,-66} {Column(counted.Calls, budget?.Calls, .005, 18)} {Column(counted.Callbacks, budget?.Callbacks, .005, 18)} {Column(counted.Bytes, budget?.Bytes, 2, 20)}{(budget is null ? " new" : "")}");
                if (detail) foreach (var (function, count) in functions.Take(12)) Console.WriteLine($"      {(double)count / (size * operation.Per),10:0.###} {function}");
                all[name] = counted;
                if (write) budgets[name] = counted;
            }
        if (counts is not null) File.WriteAllText(counts, JsonSerializer.Serialize(all));
        if (write) File.WriteAllText(file, JsonSerializer.Serialize(budgets, s_format) + "\n");
        Console.WriteLine($"{over} over their budget, {under} under it{(under != 0 && !write ? ": lower them with `budgets --write`" : "")}");
        return over == 0 || write ? 0 : 1;
    }

    private static (Budget, List<(string, long)>) Count(Operation operation, int size)
    {
        var made = operation.Make(size);
        // What is done once, for the process or for the class, is no part of it, and neither are the boxes code makes that is not optimized yet.
        for (int i = 0; i < 4; i++)
        {
            for (int round = 0; round < 12; round++) { made.Before(); made.Run(); }
            System.Threading.Thread.Sleep(60);
        }
        Alive.Settle();
        made.Before();
        made.Run();
        made.Before();
        var before = Counting.Now();
        long bytes = GC.GetAllocatedBytesForCurrentThread();
        made.Run();
        bytes = GC.GetAllocatedBytesForCurrentThread() - bytes;
        var (calls, callbacks, functions) = Counting.Since(before);
        made.End();
        Alive.Settle();
        double things = size * operation.Per;
        return (new(Math.Round(calls / things, 3), Math.Round(callbacks / things, 3), Math.Round(bytes / things, 1)), functions);
    }
}
