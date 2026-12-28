using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Threading;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Animation.Easings;
using Avalonia.Controls;
using Avalonia.Headless;
using Avalonia.Media;
using Avalonia.Media.Immutable;
using Avalonia.Platform;
using Avalonia.Rendering;
using Avalonia.Rendering.Composition;
using Avalonia.Rendering.Composition.Animations;
using Avalonia.Threading;

namespace FerroUI.Avalonia.Tests;

/// <summary>The visuals, the brushes and the animations of the composition, which are objects of FerroUI.</summary>
internal static partial class Program
{
    /// <summary>What a task gives that ends with a frame.</summary>
    private static T Frames<T>(Task<T> task)
    {
        bool ended = SpinWait.SpinUntil(() => { Dispatcher.UIThread.RunJobs(); AvaloniaHeadlessPlatform.ForceRenderTimerTick(); return task.IsCompleted; }, TimeSpan.FromSeconds(10));
        Assert(ended, "The task ends with a frame");
        return task.GetAwaiter().GetResult();
    }

    private static void TestVisualsOfComposition()
    {
        var host = new Border { Width = 40, Height = 30, Background = Brushes.Red };
        var window = new Window { Width = 200, Height = 100, Content = host };
        window.Show();
        Dispatcher.UIThread.RunJobs();
        var visual = ElementComposition.GetElementVisual(host)!;
        Assert(visual is CompositionContainerVisual && ReferenceEquals(visual, ElementComposition.GetElementVisual(host)), $"An element has one visual: {visual}");
        var compositor = visual.Compositor;
        Assert(ReferenceEquals(compositor, ElementComposition.GetElementVisual(window)!.Compositor), "The visuals of a window have one compositor");

        var solid = compositor.CreateSolidColorVisual();
        (solid.Color, solid.Size, solid.Offset, solid.Opacity) = (Colors.Blue, new Vector(10, 20), new Vector3D(1, 2, 3), 0.5f);
        Assert((solid.Color, solid.Size, solid.Offset, solid.Opacity) == (Colors.Blue, new Vector(10, 20), new Vector3D(1, 2, 3), 0.5f), $"A visual has what is set: {solid.Size}, {solid.Offset}");
        solid.Orientation = new System.Numerics.Quaternion(0.1f, 0.2f, 0.3f, 0.9f);
        solid.RenderOptions = new RenderOptions { EdgeMode = EdgeMode.Aliased };
        Assert(solid.Orientation == new System.Numerics.Quaternion(0.1f, 0.2f, 0.3f, 0.9f) && solid.RenderOptions.EdgeMode == EdgeMode.Aliased, $"The numbers of a quaternion keep their order: {solid.Orientation}");
        ElementComposition.SetElementChildVisual(host, solid);
        Assert(ReferenceEquals(ElementComposition.GetElementChildVisual(host), solid), "An element gives the visual it was given");

        // The brush .NET set comes back as the object it is, one of the property system, one that does not change, and one of the composition.
        var brush = new SolidColorBrush(Colors.Green);
        foreach (var mask in new IBrush?[] { brush, Brushes.Yellow, compositor.CreateSolidColorBrush(Colors.Green), null })
        {
            solid.OpacityMask = mask;
            Assert(ReferenceEquals(solid.OpacityMask, mask), $"A mask comes back as it was set: {solid.OpacityMask} for {mask}");
        }
        var painted = compositor.CreateSolidColorBrush(Colors.Green);
        Assert(painted.Color == Colors.Green && painted is ISolidColorBrush && painted.Transform is null, $"A brush has its color: {painted.Color}");

        using var picture = Frames(compositor.CreateCompositionVisualSnapshot(visual, 1));
        Assert(picture.PixelSize == new PixelSize(40, 30), $"A picture has the size of the visual: {picture.PixelSize}");
        Assert(Refuses<InvalidOperationException>(() => Frames(compositor.CreateCompositionVisualSnapshot(solid.Compositor.CreateContainerVisual(), 1))), "A visual that is nowhere has no picture");
        Frames(compositor.RequestCompositionBatchCommitAsync().Rendered.ContinueWith(static ended => ended.IsCompletedSuccessfully));
        Assert(Frames(compositor.TryGetCompositionGpuInterop().AsTask()) is null, "What draws in the memory of the process imports no picture of a graphics card");
        Assert(compositor.TryGetRenderInterfaceFeature(typeof(ICompositionGpuInterop)) is { IsCompletedSuccessfully: true, Result: null }, "What is no public feature of a renderer is none");
        Assert(Frames(compositor.TryGetRenderInterfaceFeature(typeof(IExternalObjectsRenderInterfaceContextFeature)).AsTask()) is null, "and what a renderer cannot do is no feature of it");
        ElementComposition.SetElementChildVisual(host, null);
        Assert(ElementComposition.GetElementChildVisual(host) is null, "The visual is taken away again");
        window.Close();
    }

    /// <summary>A timer an application ticks by hand; an eager one ticks as soon as it is started.</summary>
    private sealed class HandTimer(bool isBackground, bool isEager) : IRenderTimer
    {
        private Action<TimeSpan>? _tick;
        public int Started, Stopped;
        public bool RunsInBackground => isBackground;

        public Action<TimeSpan>? Tick
        {
            get => _tick;
            set
            {
                _tick = value;
                if (value is null) Interlocked.Increment(ref Stopped);
                else if (Interlocked.Increment(ref Started) > 0 && isEager) value(TimeSpan.Zero);
            }
        }
    }

    private static void TestLoopsOfTimers()
    {
        foreach (var (isBackground, isEager) in new[] { (false, false), (true, false), (false, true), (true, true) })
        {
            var timer = new HandTimer(isBackground, isEager);
            string which = $"in the background {isBackground}, eager {isEager}";
            using var scope = AvaloniaLocator.EnterScope();
            AvaloniaLocator.CurrentMutable.Bind<IRenderLoop>().ToConstant(RenderLoop.FromTimer(timer));
            Assert(timer.Started == 0, $"A loop without work does not start its timer, {which}");
            // No compositor commits before the batches of all are taken, so that of the headless platform gets its frames, too.
            var compositor = new Compositor(null);
            var rendered = compositor.RequestCompositionBatchCommitAsync().Rendered;
            Dispatcher.UIThread.RunJobs();
            Assert(timer.Started > 0 && (isEager || !rendered.IsCompleted), $"A batch waits for the timer, {which}: {timer.Started}, {rendered.IsCompleted}");
            Assert(SpinWait.SpinUntil(() => { AvaloniaHeadlessPlatform.ForceRenderTimerTick(); timer.Tick?.Invoke(TimeSpan.FromMilliseconds(16)); Dispatcher.UIThread.RunJobs(); return rendered.IsCompleted; }, TimeSpan.FromSeconds(10)), $"A tick renders it, {which}: started {timer.Started}, stopped {timer.Stopped}, {rendered.Status}");
            GC.KeepAlive(compositor);
        }
        Assert(Refuses<ArgumentNullException>(() => RenderLoop.FromTimer(null!)), "A loop has a timer");
    }

    private static void TestListsOfComposition()
    {
        var window = new Window { Width = 200, Height = 100 };
        window.Show();
        var compositor = ElementComposition.GetElementVisual(window)!.Compositor;
        var visuals = compositor.CreateContainerVisual().Children;
        var (first, second, third) = (compositor.CreateContainerVisual(), compositor.CreateSolidColorVisual(), compositor.CreateSurfaceVisual());
        visuals.Add(second);
        visuals.InsertBelow(first, second);
        visuals.InsertAtTop(third);
        Assert(visuals.Count == 3 && visuals.SequenceEqual([first, second, third]) && ReferenceEquals(visuals[1], second) && visuals.IndexOf(third) == 2 && !visuals.IsReadOnly, $"A list has its visuals in their order: {visuals.Count}");
        var all = new CompositionVisual[4];
        visuals.CopyTo(all, 1);
        Assert(all.SequenceEqual([null!, first, second, third]) && Refuses<ArgumentException>(() => visuals.CopyTo(all, 2)), "They are written where they belong, or none is");
        Assert(Refuses<ArgumentOutOfRangeException>(() => _ = visuals[3]) && Refuses<ArgumentOutOfRangeException>(() => visuals.RemoveAt(-1)), "A place that is none is refused");
        Assert(visuals.Remove(second) && !visuals.Contains(second) && !visuals.Remove(second), "A visual is taken out once");

        // FerroUI keeps a visual nobody in .NET holds; it is an object of its class again when it is asked for.
        [MethodImpl(MethodImplOptions.NoInlining)]
        WeakReference Leave() { var one = compositor.CreateSolidColorVisual(); one.Color = Colors.Red; visuals.Add(one); return new(one); }
        var left = Leave();
        for (int i = 0; i < 5 && left.IsAlive; i++) { GC.Collect(); GC.WaitForPendingFinalizers(); Dispatcher.UIThread.RunJobs(); }
        Assert(!left.IsAlive && visuals[2] is CompositionSolidColorVisual { Color: var color } known && color == Colors.Red && ReferenceEquals(known, visuals[2]), $"A visual comes back: {visuals[2]}");
        visuals.RemoveAll();
        Assert(visuals.Count == 0, "The list is empty");

        var move = compositor.CreateVector3DKeyFrameAnimation();
        (move.Target, move.Duration, move.IterationCount) = ("Offset", TimeSpan.FromMilliseconds(200), 3);
        move.InsertKeyFrame(0.5f, new Vector3D(5, 0, 0), new CubicEaseOut());
        move.InsertExpressionKeyFrame(1, "this.FinalValue");
        Assert((move.Target, move.Duration, move.IterationCount) == ("Offset", TimeSpan.FromMilliseconds(200), 3), $"An animation has what is set: {move.Duration}");
        var group = compositor.CreateAnimationGroup();
        group.Add(move);
        var animations = compositor.CreateImplicitAnimationCollection();
        animations["Offset"] = move;
        animations.Insert("Opacity", group);
        Assert(animations.Size == 2 && animations.TryGetValue("Offset", out var found) && ReferenceEquals(found, move) && ReferenceEquals(animations.Lookup("Opacity"), group), "A name has its animation");
        Assert(animations.Lookup("Scale") is null && Refuses<KeyNotFoundException>(() => _ = animations["Scale"]) && Refuses<ArgumentException>(() => animations.Add("Offset", move)), "A name without one is refused, and a second one of a name");
        var pairs = new KeyValuePair<string, ICompositionAnimationBase>[2];
        ((ICollection<KeyValuePair<string, ICompositionAnimationBase>>)animations).CopyTo(pairs, 0);
        Assert(animations.OrderBy(static one => one.Key, StringComparer.Ordinal).Select(static one => one.Value).SequenceEqual([move, group]) && pairs.Select(static one => one.Key).Order(StringComparer.Ordinal).SequenceEqual(["Offset", "Opacity"])
            && animations.Size == 2 && animations.GetView().Count == 2 && ((IDictionary<string, ICompositionAnimationBase>)animations).Keys.Count == 2, "The pairs are given in every way");
        first.ImplicitAnimations = animations;
        first.StartAnimation("Offset", move);
        first.StartAnimationGroup(group);
        first.StopAnimation("Offset");
        Assert(ReferenceEquals(first.ImplicitAnimations, animations) && animations.Remove("Offset") && !animations.HasKey("Offset"), "A visual has the collection it was given");
        window.Close();
    }

    /// <summary>A handler that draws the right half of its visual, and writes down what it is called for.</summary>
    private sealed class Watching : CompositionCustomVisualHandler
    {
        public readonly ConcurrentQueue<string> Seen = new();
        private IImmutableSolidColorBrush _brush = Brushes.Blue;

        public void Ask() => Invalidate();
        public override void OnAnimationFrameUpdate() => Seen.Enqueue($"frame {CompositionNow > TimeSpan.Zero}");

        public override void OnMessage(object message)
        {
            Seen.Enqueue($"message {message}");
            if (message is IImmutableSolidColorBrush brush) _brush = brush;
            if (message is "wrong") throw new NotSupportedException("The handler of an application throws");
            Invalidate();
            RegisterForNextAnimationFrameUpdate();
        }

        public override void OnRender(ImmediateDrawingContext context)
        {
            context.FillRectangle(_brush, new Rect(EffectiveSize.X / 2, 0, EffectiveSize.X / 2, EffectiveSize.Y));
            Seen.Enqueue($"render {EffectiveSize == new Vector(20, 10)} {GetRenderBounds() == new Rect(0, 0, 20, 10)} {RenderClipContains(new Point(15, 5))} {RenderClipIntersectes(new Rect(0, 0, 5, 5))}");
        }
    }

    private static void TestHandlersOfComposition()
    {
        var host = new Border { Width = 40, Height = 30 };
        var window = new Window { Width = 100, Height = 100, Background = Brushes.White, Content = new Canvas { Children = { host } } };
        window.Show();
        var compositor = ElementComposition.GetElementVisual(host)!.Compositor;
        var handler = new Watching();
        Assert(Refuses<InvalidOperationException>(handler.Ask), "A handler without a visual has nothing to draw into");
        Assert(Refuses<ArgumentException>(() => compositor.CreateCustomVisual(null!)), "A visual without a handler is refused");
        var visual = compositor.CreateCustomVisual(handler);
        visual.Size = new Vector(20, 10);
        ElementComposition.SetElementChildVisual(host, visual);
        Assert((PixelAt(window, 5, 5), PixelAt(window, 15, 5), PixelAt(window, 15, 15)) == (Colors.White, Colors.Blue, Colors.White), $"A handler draws its visual: {PixelAt(window, 15, 5)}, {string.Join("; ", handler.Seen)}");
        Assert(handler.Seen.Contains("render True True True True"), $"It has the size and the clip of the visual: {string.Join("; ", handler.Seen)}");
        Assert(Refuses<InvalidOperationException>(handler.Ask), "A handler asks for a frame on the thread that draws only");

        visual.SendHandlerMessage("first");
        visual.SendHandlerMessage("wrong");
        visual.SendHandlerMessage(Brushes.Red);
        Assert(PixelAt(window, 15, 5) == Colors.Red, $"A message changes what is drawn: {PixelAt(window, 15, 5)}");
        Assert(handler.Seen.Where(static one => one.StartsWith("message", StringComparison.Ordinal)).SequenceEqual(["message first", "message wrong", $"message {Brushes.Red}"]), $"The messages come in their order, one that is refused too: {string.Join("; ", handler.Seen)}");
        bool updated = SpinWait.SpinUntil(() => { Dispatcher.UIThread.RunJobs(); AvaloniaHeadlessPlatform.ForceRenderTimerTick(); return handler.Seen.Contains("frame True"); }, TimeSpan.FromSeconds(10));
        Assert(updated, $"The next frame comes to a handler that asked for it: {string.Join("; ", handler.Seen)}");

        // The stops of a gradient are in a list of .NET, with some of the composition among them.
        var solid = compositor.CreateSolidColorVisual();
        (solid.Color, solid.Size) = (Colors.Blue, new Vector(20, 10));
        var mask = compositor.CreateLinearGradientBrush();
        Assert(mask.GradientStops.Count == 0 && ReferenceEquals(mask.GradientStops, mask.GradientStops), "A gradient begins with a list without stops");
        var last = compositor.CreateGradientStop(1, Colors.Black);
        mask.GradientStops.AddRange([new ImmutableGradientStop(0, Colors.Transparent), new ImmutableGradientStop(0.5, Colors.Transparent), new ImmutableGradientStop(0.5, Colors.Black), last]);
        (mask.StartPoint, mask.EndPoint) = (RelativePoint.TopLeft, new RelativePoint(1, 0, RelativeUnit.Relative));
        solid.OpacityMask = mask;
        ElementComposition.SetElementChildVisual(host, solid);
        Assert((PixelAt(window, 5, 5), PixelAt(window, 15, 5)) == (Colors.White, Colors.Blue), $"A gradient has the stops of its list: {PixelAt(window, 5, 5)}, {PixelAt(window, 15, 5)}");
        List<IGradientStop> other = [last];
        mask.GradientStops = other;
        Assert(ReferenceEquals(mask.GradientStops, other) && PixelAt(window, 5, 5) == Colors.Blue, $"And those of another list: {PixelAt(window, 5, 5)}");
        window.Close();
    }
}
