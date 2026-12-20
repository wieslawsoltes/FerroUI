using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.CompilerServices;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Data;
using Avalonia.Threading;

namespace FerroUI.Avalonia.Tests;

internal static partial class Program
{
    private class Thing(string name) { public override string ToString() => name; }
    private sealed class Special(string name) : Thing(name);

    /// <summary>An object with direct properties of several kinds that writes down what is done to it.</summary>
    private sealed class Node : AvaloniaObject
    {
        public static readonly DirectProperty<Node, Thing?> ThingProperty = AvaloniaProperty.RegisterDirect<Node, Thing?>("Thing", o => o.Thing, (o, v) => o.Thing = v);
        public static readonly DirectProperty<Node, Thing?> OtherProperty = AvaloniaProperty.RegisterDirect<Node, Thing?>("Other", o => o.Other, (o, v) => o.Other = v);
        public static readonly DirectProperty<Node, Special?> SpecialProperty = AvaloniaProperty.RegisterDirect<Node, Special?>("Special", o => o.Special, (o, v) => o.Special = v);
        public static readonly DirectProperty<Node, int> NumberProperty = AvaloniaProperty.RegisterDirect<Node, int>("Number", o => o.Number, (o, v) => o.Number = v);
        public static readonly DirectProperty<Node, int> TwiceProperty = AvaloniaProperty.RegisterDirect<Node, int>("Twice", o => o.Number * 2);
        public static readonly StyledProperty<Thing?> StyledProperty = AvaloniaProperty.Register<Node, Thing?>("Styled");
        private readonly List<string> _log;
        private readonly string _name;
        private Thing? _thing, _other;
        private Special? _special;
        private int _number;

        public Node(string name, List<string> log)
        {
            (_name, _log) = (name, log);
            PropertyChanged += (_, e) => _log.Add($"{_name}.{e.Property.Name}: {e.OldValue ?? "null"} -> {e.NewValue ?? "null"}");
        }

        public Thing? Thing { get => _thing; set { _log.Add($"{_name}.Thing = {value ?? (object)"null"}"); SetAndRaise(ThingProperty, ref _thing, value); } }
        /// <summary>Refuses null, and throws for one value.</summary>
        public Thing? Other
        {
            get => _other;
            set
            {
                _log.Add($"{_name}.Other = {value ?? (object)"null"}");
                if (value?.ToString() == "t3") throw new InvalidOperationException("not this one");
                SetAndRaise(OtherProperty, ref _other, value ?? _other);
            }
        }
        public Special? Special { get => _special; set { _log.Add($"{_name}.Special = {value ?? (object)"null"}"); SetAndRaise(SpecialProperty, ref _special, value); } }
        /// <summary>Takes no more than 5.</summary>
        public int Number
        {
            get => _number;
            set
            {
                _log.Add($"{_name}.Number = {value}");
                int before = _number;
                if (SetAndRaise(NumberProperty, ref _number, Math.Min(value, 5))) RaisePropertyChanged(TwiceProperty, before * 2, _number * 2);
            }
        }
    }

    /// <summary>The short way of a binding to a direct property does what the long one does, in the same order: both run the same steps by chance.</summary>
    private static void TestDirectBindings()
    {
        (AvaloniaProperty To, AvaloniaProperty From)[] pairs =
        [
            (Node.ThingProperty, Node.ThingProperty), (Node.OtherProperty, Node.ThingProperty), (Node.ThingProperty, Node.OtherProperty), (Node.ThingProperty, Node.SpecialProperty),
            (Node.NumberProperty, Node.NumberProperty), (Node.NumberProperty, Node.TwiceProperty), (Node.ThingProperty, Node.StyledProperty), (Node.OtherProperty, Node.StyledProperty),
        ];
        var things = new Thing?[] { null, new("t1"), new("t2"), new("t3"), new Special("s1"), new Special("s2") };
        int[] isShort = new int[2];
        int stories = int.TryParse(Environment.GetEnvironmentVariable("STORIES"), out int more) ? more : 600;
        for (int seed = 0; seed < stories; seed++)
        {
            var (shorter, longer) = (Story(seed, isLong: false), Story(seed, isLong: true));
            int at = 0;
            while (at < shorter.Count && at < longer.Count && shorter[at] == longer[at]) at++;
            Assert(at == shorter.Count && at == longer.Count, $"Story {seed} differs at {at}: short {shorter.ElementAtOrDefault(at)}, long {longer.ElementAtOrDefault(at)}, after {string.Join(" | ", shorter.Take(at).TakeLast(6))}");
        }
        Assert(isShort[0] > 500 && isShort[1] == 0, $"The short way was taken {isShort[0]} times, and {isShort[1]} times where it must not be");

        List<string> Story(int seed, bool isLong)
        {
            var chance = new Random(seed);
            var log = new List<string>();
            var (target, source, second) = (new Node("target", log), new Node("source", log), new Node("second", log));
            var pair = pairs[chance.Next(pairs.Length)];
            bool isTwoWay = !pair.From.IsReadOnly && pair.To.PropertyType == pair.From.PropertyType && chance.Next(2) == 0;
            // An object bound to itself, by other properties.
            if (pair.To != pair.From && chance.Next(8) == 0) source = target;
            int depth = 0;
            if (chance.Next(3) == 0)
            {
                // Somebody who hears the source changes it again, or the target; before or after the binding hears it.
                bool changesTarget = chance.Next(2) == 0;
                source.PropertyChanged += (_, e) => { if (e.Property == pair.From && depth++ < 2) Try(() => Set(changesTarget ? target : source, changesTarget ? pair.To : pair.From, depth)); };
            }
            if (chance.Next(2) == 0) Set(source, pair.From, chance.Next(6));
            BindingExpressionBase? expression = null;
            Bind(source);
            for (int step = 0; step < 14; step++)
            {
                depth = 0;
                log.Add($"-- {step}");
                switch (chance.Next(11))
                {
                    case < 4: Set(source, pair.From, chance.Next(6)); break;
                    case < 7: Set(target, pair.To, chance.Next(6)); break;
                    case 7: Try(() => expression!.UpdateTarget()); break;
                    case 8: Try(() => expression!.UpdateSource()); break;
                    case 9: Bind(chance.Next(2) == 0 ? second : source); break;
                    default: if (chance.Next(3) == 0) expression!.Dispose(); else Dispatcher.UIThread.RunJobs(); break;
                }
                log.Add($"target {target.GetValue(pair.To) ?? "null"}, source {source.GetValue(pair.From) ?? "null"}, expression {(expression as global::Avalonia.Data.Core.UntypedBindingExpressionBase)?.GetValue() ?? "null"}");
            }
            return log;

            void Bind(Node from) => Try(() =>
            {
                var path = (CompiledBinding)from[!pair.From];
                var binding = new CompiledBinding(path.Path!) { Source = from, Mode = isTwoWay ? BindingMode.TwoWay : BindingMode.OneWay };
                // A value for a failure keeps it from the short way, and nothing fails.
                if (isLong) binding.FallbackValue = pair.To.PropertyType == typeof(int) ? -1 : things[1];
                // Where the first value is refused, the binding is there all the same.
                try { target.Bind(pair.To, binding); }
                finally { expression = BindingOperations.GetBindingExpressionBase(target, pair.To); }
                if (expression!.GetType().Name == "DirectBindingExpression") isShort[isLong ? 1 : 0]++;
            });

            void Set(Node to, AvaloniaProperty property, int value) => Try(() =>
            {
                if (property == Node.TwiceProperty) property = Node.NumberProperty;
                object? given = property == Node.SpecialProperty ? things[value] as Special : property == Node.NumberProperty ? value * 2 - 1 : things[value];
                to.SetValue(property, given);
            });

            void Try(Action action)
            {
                try { action(); }
                catch (InvalidOperationException e) { log.Add(e.Message); }
            }
        }
    }

}
