using Avalonia;
using Avalonia.Controls;
using Avalonia.Media;

namespace ControlCatalog.Pages;

public partial class ButtonsPage : UserControl
{
    public ButtonsPage() => InitializeComponent();
}

public partial class InputsAndRangesPage : UserControl
{
    public InputsAndRangesPage() => InitializeComponent();
}

public partial class LayoutPanelsPage : UserControl
{
    public LayoutPanelsPage() => InitializeComponent();
}

public partial class CollectionsPage : UserControl
{
    public CollectionsPage() => InitializeComponent();
}

public partial class BindingsAndStylesPage : UserControl
{
    public BindingsAndStylesPage() => InitializeComponent();
}

public partial class ColorPickerAndDrawingPage : UserControl
{
    public ColorPickerAndDrawingPage() => InitializeComponent();
}

public partial class FerroBackendsAndCratesPage : UserControl
{
    public FerroBackendsAndCratesPage() => InitializeComponent();
}

/// <summary>
/// Custom Avalonia Control overriding MeasureOverride and Render(DrawingContext),
/// automatically registered with FerroUI via `ferro_class_register` and rendered natively by Vello/Skia.
/// </summary>
public sealed class CatalogCustomCanvas : Control
{
    public int RenderCount { get; private set; }

    protected override Size MeasureOverride(Size availableSize) => new(260, 200);

    public override void Render(DrawingContext context)
    {
        RenderCount++;
        context.DrawRectangle(Brushes.AliceBlue, new Pen(Brushes.SteelBlue, 2), new Rect(4, 4, 252, 192), 10, 10);
        context.DrawRectangle(Brushes.DodgerBlue, null, new Rect(20, 24, 90, 56), 6, 6);
        context.DrawEllipse(Brushes.OrangeRed, new Pen(Brushes.DarkRed, 2), new Rect(140, 22, 92, 92));
        context.DrawLine(new Pen(Brushes.SeaGreen, 3), new Point(20, 168), new Point(240, 128));
        using (context.PushOpacity(0.75))
        {
            context.DrawRectangle(Brushes.MediumPurple, null, new Rect(30, 110, 110, 44), 8, 8);
        }
    }
}
