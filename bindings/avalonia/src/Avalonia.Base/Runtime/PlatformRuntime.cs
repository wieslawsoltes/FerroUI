#nullable enable
using Avalonia.Input.Platform;

namespace Avalonia.Platform
{
    /// <summary>The settings of the platform, which are asked of FerroUI; a class of an application says what it overrides.</summary>
    public unsafe partial class DefaultPlatformSettings
    {
        private static DefaultPlatformSettings? s_current;
        private static PlatformHotkeyConfiguration? s_hotkeys;
        private static bool s_isWatched;

        /// <summary>The settings of the application.</summary>
        internal static IPlatformSettings Current => AvaloniaLocator.Current.GetService<IPlatformSettings>() ?? (s_current ??= new DefaultPlatformSettings());

        private static T Read<T>(FerroPlatform setting, PointerType type = default) => (T)new DescribedReader(FerroImports.PlatformSetting<double>((int)setting, (int)type)).Value()!;

        /// <summary>Whether there is a platform, whose changes are heard from then on.</summary>
        private static bool Watch() => s_isWatched || (s_isWatched = FerroImports.PlatformWatch(&OnChangedCalled) == 0);

        private static void OnChanged()
        {
            if (Current is DefaultPlatformSettings own) Dispatcher.UIThread.Post(() => own.OnColorValuesChanged(own.GetColorValues()));
        }

        /// <summary>The gestures of the platform, which are kept as soon as there is one.</summary>
        private static PlatformHotkeyConfiguration Hotkeys() => new PlatformHotkeyConfiguration(FerroImports.Hotkeys<int>(0, 0, 0, 0)) is var keys && Watch() ? s_hotkeys = keys : keys;

        public virtual Size GetTapSize(PointerType type) => Read<Size>(FerroPlatform.TapSize, type);
        public virtual Size GetDoubleTapSize(PointerType type) => Read<Size>(FerroPlatform.DoubleTapSize, type);
        public virtual TimeSpan GetDoubleTapTime(PointerType type) => Read<TimeSpan>(FerroPlatform.DoubleTapTime, type);
        public virtual TimeSpan HoldWaitDuration => Read<TimeSpan>(FerroPlatform.HoldTime);
        public PlatformHotkeyConfiguration HotkeyConfiguration => AvaloniaLocator.Current.GetService<PlatformHotkeyConfiguration>() ?? s_hotkeys ?? Hotkeys();
        public virtual string PreferredApplicationLanguage => FerroImports.PlatformLanguage<byte>() is { Length: > 0 } language ? Encoding.UTF8.GetString(language) : System.Globalization.CultureInfo.InstalledUICulture.Name;

        public virtual PlatformColorValues GetColorValues()
        {
            Watch();
            return Read<PlatformColorValues>(FerroPlatform.Colors);
        }
    }
}
