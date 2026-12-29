using FerroUI;
using FerroUI.Controls.ApplicationLifetimes;
using FerroUI.Markup.Xaml;
using ControlCatalog.ViewModels;

namespace ControlCatalog;

public partial class App : Application
{
    public override void Initialize()
    {
        FerroXamlLoader.Load(this);
    }

    public override void OnFrameworkInitializationCompleted()
    {
        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop)
        {
            desktop.MainWindow = new MainWindow { DataContext = new CatalogViewModel() };
        }
        else if (ApplicationLifetime is ISingleViewApplicationLifetime singleView)
        {
            singleView.MainView = new Views.MainView { DataContext = new CatalogViewModel() };
        }
        base.OnFrameworkInitializationCompleted();
    }
}
