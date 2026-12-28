using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Documents;
using Avalonia.Media;
using Avalonia.Media.Immutable;

namespace FerroUI.Avalonia.Tests;

/// <summary>What the elements of many trees hear of the values they inherit, while handlers give and take away, and elements go elsewhere: for each tree a number made of all that was heard, which a program with
/// the official packages gives too.</summary>
internal static class GivenAtRandom
{
    public const int Count = 240;

    /// <summary>The numbers of the trees, four digits for each.</summary>
    public const string Expected =
        "27532c1cab032c0e279b7cbb4bb6bdac0f8680ab2993439640101bd24f63699f93e3f64a24e7bc1fdb9da1258fe51a93993b50529ed1dccf4e2cf13a7cda0c1db60fc2e5369f15bba3ad5bdafc5ec0a6" +
        "5398558d2f9f80cc223f9f60f148f0a57accad394426e10d9c8ec05628ff20681951e6b4ffb1106cba61f53079149d7e533cfec3ba7c4df2f5f4c55b2a144315563b79640f8d8b3a733711390260d441" +
        "23dbc0ebd3f070d61d57b42a8f3474abb55aff1eea22fc3f8cc1be0b70d4f024405caecc209f82dd755ce2b66a959dc8a6a0e883f1fcb3f173f202c6aa417fa57480eb4166d551363ff13c4c5d395def" +
        "9fe5fe3f688ca3c588efaa82dbb4b32a5e9dec081040a2affd1bd24287dd8f85e9d3cc724e7389ece960721feb58b51db216e141ba5616683e7fa2804ea17ff4c2b77d9a6ac8222c14bb5b6a544fd06a" +
        "afae795eaa9b57858223582444487cd592490c8af7cd080e44ad7bbf2664ca997a65cd82151711e23ddfef76df9c6f3355eeacdbd98de6b71b433a7b6b034be26b79e67ea4f24d456df71d6a2b1242f2" +
        "85a71c2fc08746f527b38bb712e775161c61b1529cd47649e39b4d7f0e646f6d20719e802106eac926a196910ba8cc13f739e305905ad3074739807eef7b9543b62218bedcc8103c5d35b4da5a9ab446";

    /// <summary>Those of three trees with FerroUI, where a handler gives an element a value while those below are told (`docs/porting/DEVIATIONS.md`): each update that begins ends (148 and 228), and an
    /// equal value is no change for those below (46).</summary>
    private static readonly Dictionary<int, string> s_ofFerro = new() { [46] = "f7c5", [148] = "12f5", [228] = "fadb" };

    public static string Say() => string.Concat(Enumerable.Range(0, Count).Select(static seed => Number(Say(seed))));

    /// <summary>The first tree with something else, and what was heard there.</summary>
    public static string? Differs()
    {
        for (int seed = 0; seed < Count; seed++)
            if (Say(seed) is var said && Number(said) != (s_ofFerro.TryGetValue(seed, out var own) ? own : Expected.Substring(seed * 4, 4))) return $"{seed}: {said}";
        return null;
    }

    private static string Number(string said)
    {
        uint number = 2166136261;
        foreach (char one in said) number = (number ^ one) * 16777619;
        return (number >> 16 ^ number & 0xffff).ToString("x4", CultureInfo.InvariantCulture);
    }

    /// <summary>What was heard in one tree: "3 1-2" says that the element 3 heard the value 2 after 1, and "(4)" that it shows 4 by then.</summary>
    public static string Say(int seed)
    {
        IBrush[] brushes = [Brushes.Red, Brushes.Green, Brushes.Blue, Brushes.Yellow, Brushes.Pink, Brushes.Gray];
        string[] texts = ["0", "1", "2", "3", "4", "5"];
        // In the last trees each value is an object of its own, equal to those with the same number.
        if (seed >= 160) return (seed & 1) == 0 ? Say<object?>(seed, StyledElement.DataContextProperty, static i => new Version(1, i)) : Say<IBrush?>(seed, TextElement.ForegroundProperty, i => new ImmutableSolidColorBrush(((ISolidColorBrush)brushes[i]).Color));
        return (seed & 1) == 0 ? Say<object?>(seed, StyledElement.DataContextProperty, i => texts[i]) : Say<IBrush?>(seed, TextElement.ForegroundProperty, i => brushes[i]);
    }

    private static string Say<T>(int seed, StyledProperty<T> property, Func<int, T> value)
    {
        uint state = (uint)seed * 0x9E3779B9 + 0x6C078965;
        int Any(int most)
        {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            return (int)(state % (uint)most);
        }

        List<string> said = [];
        string Name(object? shown)
        {
            for (int i = 0; i < 6; i++)
                if (Equals(value(i), shown)) return $"{i}";
            return "-";
        }

        var all = new StackPanel[10];
        Action? then = null;
        int later = 0;
        for (int i = 0; i < all.Length; i++)
        {
            var one = all[i] = Any(3) == 0 ? new Updated(said) { Name = $"{i}" } : new StackPanel { Name = $"{i}" };
            if (i > 0) all[Any(i)].Children.Add(one);
            one.PropertyChanged += (_, e) =>
            {
                if (e.Property != property) return;
                var now = Name(one.GetValue(property));
                said.Add($"{one.Name} {Name(e.OldValue)}-{Name(e.NewValue)}{(now != Name(e.NewValue) ? $" ({now})" : "")}");
                if (then is not { } act || later-- > 0) return;
                then = null;
                act();
            };
        }

        var window = new Window { Width = 300, Height = 300, Content = all[0] };
        window.Show();
        for (int i = Any(4); i > 0; i--) all[Any(10)].SetValue(property, value(Any(6)));
        for (int round = 0; round < 6; round++)
        {
            var (what, one, given) = (Any(5), all[Any(10)], value(Any(6)));
            later = Any(8);
            then = () =>
            {
                said.Add($"[{what} {one.Name}");
                if (what < 3) one.SetValue(property, given);
                else if (what == 3) one.ClearValue(property);
                else one.SetCurrentValue(property, given);
                said.Add("]");
            };
            var at = all[Any(3)];
            if (Any(6) == 0) at.ClearValue(property);
            else at.SetValue(property, value(Any(6)));
            then = null;
            var (moved, to) = (all[Any(10)], all[Any(10)]);
            if (Any(3) == 0 && moved.Parent is Panel parent && moved != to && !IsAbove(moved, to))
            {
                parent.Children.Remove(moved);
                to.Children.Add(moved);
            }

            said.Add($"then {string.Concat(all.Select(one => Name(one.GetValue(property))))}");
        }

        window.Close();
        return string.Join(", ", said);
    }

    /// <summary>One that says when an update of its data context begins, and when it is over for all below it.</summary>
    private sealed class Updated(List<string> said) : StackPanel
    {
        protected override void OnDataContextBeginUpdate()
        {
            base.OnDataContextBeginUpdate();
            said.Add($"{Name} begins");
        }

        protected override void OnDataContextEndUpdate()
        {
            base.OnDataContextEndUpdate();
            said.Add($"{Name} ends");
        }
    }

    private static bool IsAbove(Control above, Control? one)
    {
        for (; one != null; one = one.Parent as Control)
            if (one == above) return true;
        return false;
    }
}
