using System.Globalization;

namespace FerroUI.Avalonia.Interop;

/// <summary>FerroUI writes and reads numbers and dates as .NET does. It gets the conventions themselves: those of a region may have
/// another language, and a user changes them.</summary>
public static unsafe partial class FerroCulture
{
    [ThreadStatic] private static CultureInfo? t_formatting, t_language;

    /// <summary>Tells FerroUI the culture of this thread if it is another one than before: before all else, after each job, and whenever FerroUI is about to
    /// write or read something with it. FerroUI asks for the conventions when it first does.</summary>
    public static void Send()
    {
        var (formatting, language) = (CultureInfo.CurrentCulture, CultureInfo.CurrentUICulture);
        if (ReferenceEquals(formatting, t_formatting) && ReferenceEquals(language, t_language)) return;
        (t_formatting, t_language) = (formatting, language);
        FerroImports.SetCulture(formatting.Name + "\u001f" + language.Name, &OnAsked, &OnFormats);
    }

    /// <summary>Tells FerroUI the conventions of the culture with a name, or for none those of this thread.</summary>
    private static void Give(string name)
    {
        CultureInfo culture;
        try { culture = name.Length == 0 ? t_formatting! : CultureInfo.GetCultureInfo(name); }
        catch (CultureNotFoundException) { return; }
        object[] dates = culture.DateTimeFormat is { Calendar: GregorianCalendar } known ? [1, .. ValuesOf(known)] : [0];
        FerroImports.SetConventions(Text([.. ValuesOf(culture.NumberFormat), .. dates]));
    }

    /// <summary>Gives a property of an object the conventions for numbers.</summary>
    public static void Give(ulong target, long property, NumberFormatInfo numbers) => FerroNative.Check(FerroImports.SetNumberFormat(target, property, Text(ValuesOf(numbers))));

    /// <summary>The culture a text is written or read in, for one call; 0 for the one of FerroUI.</summary>
    public static ulong Of(IFormatProvider? provider)
    {
        if (provider is null) return 0;
        if (provider is CultureInfo culture && !ReferenceEquals(culture, CultureInfo.CurrentCulture)) return FerroImports.Culture(culture.Name);
        Send();
        return FerroImports.Culture(null);
    }

    private static string Text(object[] values) => string.Join('\u001f', Array.ConvertAll(values, static value => value switch
    {
        string text => text,
        string[] names => string.Join('\u001e', names),
        int[] numbers => string.Join('\u001e', numbers),
        _ => Convert.ToInt32(value, CultureInfo.InvariantCulture).ToString(CultureInfo.InvariantCulture),
    }));
}
