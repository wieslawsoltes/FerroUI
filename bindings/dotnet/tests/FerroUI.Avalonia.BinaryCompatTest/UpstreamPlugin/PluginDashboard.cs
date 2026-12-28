using System;
using System.ComponentModel;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Data;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Themes.Fluent;

namespace UpstreamPlugin;

public sealed class PluginViewModel : INotifyPropertyChanged
{
    private string _status = "Compiled strictly against official Avalonia 12.2.1";
    private double _progress = 72.0;

    public string Status
    {
        get => _status;
        set { _status = value; PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Status))); }
    }

    public double Progress
    {
        get => _progress;
        set { _progress = value; PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Progress))); }
    }

    public event PropertyChangedEventHandler? PropertyChanged;
}

public sealed class PluginBadgeControl : Control
{
    public bool Rendered { get; private set; }

    protected override Size MeasureOverride(Size availableSize) => new(140, 36);

    public override void Render(DrawingContext context)
    {
        Rendered = true;
        context.DrawRectangle(Brushes.Teal, new Pen(Brushes.White, 1.5), new Rect(0, 0, 140, 36), 6, 6);
        context.DrawEllipse(Brushes.Gold, null, new Rect(10, 10, 16, 16));
    }
}

public static class PluginDashboard
{
    public static (Window Window, PluginViewModel ViewModel, Button ActionButton, TextBlock StatusText, PluginBadgeControl Badge) Build()
    {
        var vm = new PluginViewModel();
        var statusText = new TextBlock
        {
            FontSize = 18,
            Foreground = Brushes.DarkSlateBlue,
            DataContext = vm,
        };
        statusText.Bind(TextBlock.TextProperty, new Binding(nameof(PluginViewModel.Status)));

        var progressBar = new ProgressBar
        {
            Minimum = 0,
            Maximum = 100,
            Height = 14,
            DataContext = vm,
        };
        progressBar.Bind(ProgressBar.ValueProperty, new Binding(nameof(PluginViewModel.Progress)));

        var actionBtn = new Button
        {
            Content = "Trigger Upstream Plugin",
            Width = 220,
            Height = 38,
        };
        actionBtn.Click += (_, _) =>
        {
            vm.Status = "Clicked inside FerroUI Runtime!";
            vm.Progress = 100.0;
        };

        var badge = new PluginBadgeControl { Width = 140, Height = 36 };
        var colorView = new ColorView { Color = Colors.Coral };
        var grid = new Grid
        {
            ColumnDefinitions = ColumnDefinitions.Parse("*,Auto"),
            RowDefinitions = RowDefinitions.Parse("Auto,Auto,Auto"),
        };
        Grid.SetRow(statusText, 0); Grid.SetColumn(statusText, 0);
        Grid.SetRow(badge, 0); Grid.SetColumn(badge, 1);
        Grid.SetRow(progressBar, 1); Grid.SetColumnSpan(progressBar, 2);
        Grid.SetRow(actionBtn, 2); Grid.SetColumn(actionBtn, 0);
        grid.Children.Add(statusText);
        grid.Children.Add(badge);
        grid.Children.Add(progressBar);
        grid.Children.Add(actionBtn);

        var root = new Border
        {
            Padding = new Thickness(20),
            CornerRadius = new CornerRadius(10),
            Background = Brushes.WhiteSmoke,
            Child = new StackPanel
            {
                Spacing = 12,
                Children =
                {
                    grid,
                    new CheckBox { Content = "Binary Drop-In Verified", IsChecked = true },
                    new Slider { Minimum = 0, Maximum = 100, Value = 50 },
                    new TextBox { Text = "Unmodified Avalonia 12.2.1 Assembly" },
                    colorView,
                }
            }
        };

        var win = new Window
        {
            Title = "Upstream Avalonia 12.2.1 Plugin Running On FerroUI",
            Width = 640,
            Height = 420,
            Background = Brushes.White,
            Content = root,
        };
        win.Styles.Add(new FluentTheme());
        return (win, vm, actionBtn, statusText, badge);
    }
}
