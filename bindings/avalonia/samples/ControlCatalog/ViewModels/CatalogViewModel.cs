using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Runtime.CompilerServices;
using System.Windows.Input;
using Avalonia.Media;
using FerroUI.Avalonia.Crates;
using FerroUI.Avalonia.Interop;

namespace ControlCatalog.ViewModels;

public sealed class RelayCommand(Action<object?> execute, Func<object?, bool>? canExecute = null) : ICommand
{
    public event EventHandler? CanExecuteChanged;
    public bool CanExecute(object? parameter) => canExecute?.Invoke(parameter) ?? true;
    public void Execute(object? parameter) => execute(parameter);
    public void RaiseCanExecuteChanged() => CanExecuteChanged?.Invoke(this, EventArgs.Empty);
}

public sealed class CatalogViewModel : INotifyPropertyChanged
{
    private string _greeting = "Avalonia ControlCatalog running on FerroUI (.NET 11)";
    private string _userInput = "Type here — synced via UTF-16 C ABI";
    private int _clickCount;
    private double _sliderValue = 62.5;
    private bool _isChecked = true;
    private bool _isDarkMode;
    private string _selectedTheme = "Fluent";
    private Color _selectedColor = Colors.CornflowerBlue;

    public CatalogViewModel()
    {
        IncrementCommand = new RelayCommand(_ =>
        {
            ClickCount++;
            Greeting = $"Button clicked {ClickCount} time(s) via ICommand!";
        });
        ResetCommand = new RelayCommand(_ =>
        {
            ClickCount = 0;
            SliderValue = 50.0;
            UserInput = "Reset complete";
            Greeting = "Avalonia ControlCatalog running on FerroUI (.NET 11)";
        });
    }

    public string Greeting { get => _greeting; set => SetField(ref _greeting, value); }
    public string UserInput { get => _userInput; set => SetField(ref _userInput, value); }
    public int ClickCount { get => _clickCount; set => SetField(ref _clickCount, value); }
    public double SliderValue { get => _sliderValue; set => SetField(ref _sliderValue, value); }
    public bool IsChecked { get => _isChecked; set => SetField(ref _isChecked, value); }
    public bool IsDarkMode { get => _isDarkMode; set => SetField(ref _isDarkMode, value); }
    public string SelectedTheme { get => _selectedTheme; set => SetField(ref _selectedTheme, value); }
    public Color SelectedColor { get => _selectedColor; set => SetField(ref _selectedColor, value); }

    public ICommand IncrementCommand { get; }
    public ICommand ResetCommand { get; }

    public string BackendSummary =>
        $"Windowing={FerroBackendHost.ActiveWindowing} | Renderer={FerroBackendHost.ActiveRenderer} | Theme={FerroBackendHost.ActiveTheme} | Crates={FerroWorkspace.TotalCrates} | NativeTypes={FerroWorkspace.NativeRegisteredTypes}";

    public IReadOnlyList<string> Themes { get; } = ["Fluent", "Simple", "WinUI", "Material", "MacOS"];
    public IReadOnlyList<string> SampleItems { get; } = ["Avalonia.Base", "Avalonia.Controls", "Avalonia.Markup.Xaml", "FerroUI Vello", "FerroUI Skia", "FerroUI ProGPU", "FerroDock", "FerroUI TreeDataGrid"];

    public event PropertyChangedEventHandler? PropertyChanged;

    private void SetField<T>(ref T field, T value, [CallerMemberName] string? name = null)
    {
        if (EqualityComparer<T>.Default.Equals(field, value)) return;
        field = value;
        PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(name));
    }
}
