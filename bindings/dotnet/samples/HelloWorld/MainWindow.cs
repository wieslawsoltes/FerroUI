using Avalonia.Controls;
using Avalonia.Layout;

/// <summary>A window with a text and a button: the smallest application that does something.</summary>
internal sealed class MainWindow : Window
{
    public MainWindow()
    {
        (Title, Width, Height) = ("Hello, World!", 400, 240);
        var text = new TextBlock { Text = "Hello, World!", FontSize = 24, HorizontalAlignment = HorizontalAlignment.Center };
        var button = new Button { Content = "Click me", HorizontalAlignment = HorizontalAlignment.Center };
        int clicks = 0;
        button.Click += (_, _) => text.Text = $"Clicked {++clicks} times";
        Content = new StackPanel { Spacing = 12, VerticalAlignment = VerticalAlignment.Center, Children = { text, button } };
        App.CloseAfter(this, () => $"a button of {button.Bounds.Width:0}x{button.Bounds.Height:0}");
    }
}
