using Avalonia.Controls;

namespace Avalonia.UnitTests
{
    /// <summary>What the tests of upstream use of the internals of a navigation page, by the public members that say the same.</summary>
    public static class NavigationCompat
    {
        extension(NavigationPage navigation)
        {
            public object? ModalContent => navigation.ModalStack is { Count: > 0 } over ? over[^1] : null;
            public void SetDrawerPage(DrawerPage drawer) => drawer.Content = navigation;
        }
    }
}
