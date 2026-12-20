using System.Globalization;
using System.Linq;
using System.Text;

namespace FerroUI.Avalonia.Interop;

/// <summary>FerroUI writes and reads numbers and dates as .NET does. It gets the conventions themselves: those of a region may have
/// another language, and a user changes them.</summary>
public static unsafe class FerroCulture
{
    private const char Values = '\u001f', Parts = '\u001e';
    private static CultureInfo? s_formatting, s_language;

    /// <summary>Sends the culture of this thread if it is another one than before. Controls take it when they are first used, so it
    /// goes before all else; and after each job, which may have changed it.</summary>
    public static void Send()
    {
        var (formatting, language) = (CultureInfo.CurrentCulture, CultureInfo.CurrentUICulture);
        if (ReferenceEquals(formatting, s_formatting) && ReferenceEquals(language, s_language)) return;
        (s_formatting, s_language) = (formatting, language);
        var bytes = Encoding.UTF8.GetBytes(Describe(formatting, language));
        fixed (byte* text = bytes) FerroImports.SetCulture(text, bytes.Length);
    }

    /// <summary>Gives a property of an object the conventions for numbers.</summary>
    public static void Give(ulong target, long property, NumberFormatInfo numbers)
    {
        var bytes = Encoding.UTF8.GetBytes(string.Join(Values, Numbers(numbers)));
        fixed (byte* text = bytes) FerroNative.Check(FerroImports.SetNumberFormat(target, property, text, bytes.Length));
    }

    private static string Text(int value) => value.ToString(CultureInfo.InvariantCulture);

    private static string[] Numbers(NumberFormatInfo n)
    {
        static string Several(params int[] values) => string.Join(Parts, values.Select(Text));
        return
        [
            n.CurrencyDecimalSeparator, n.CurrencyGroupSeparator, n.CurrencySymbol, n.NaNSymbol, n.NegativeInfinitySymbol, n.NegativeSign,
            n.NumberDecimalSeparator, n.NumberGroupSeparator, n.PercentDecimalSeparator, n.PercentGroupSeparator, n.PercentSymbol,
            n.PerMilleSymbol, n.PositiveInfinitySymbol, n.PositiveSign,
            Text(n.CurrencyDecimalDigits), Text(n.CurrencyNegativePattern), Text(n.CurrencyPositivePattern), Text(n.NumberDecimalDigits),
            Text(n.NumberNegativePattern), Text(n.PercentDecimalDigits), Text(n.PercentNegativePattern), Text(n.PercentPositivePattern),
            Several(n.CurrencyGroupSizes), Several(n.NumberGroupSizes), Several(n.PercentGroupSizes),
        ];
    }

    /// <summary>The values in the order <c>managed_culture.rs</c> reads them.</summary>
    private static string Describe(CultureInfo formatting, CultureInfo language)
    {
        var d = formatting.DateTimeFormat;
        string[] dates = d.Calendar is not GregorianCalendar ? ["0"] :
        [
            "1", d.ShortDatePattern, d.LongDatePattern, d.ShortTimePattern, d.LongTimePattern, d.MonthDayPattern, d.YearMonthPattern,
            d.AMDesignator, d.PMDesignator, d.DateSeparator, d.TimeSeparator, Text((int)d.FirstDayOfWeek), Text((int)d.CalendarWeekRule),
            .. new[]
            {
                d.DayNames, d.AbbreviatedDayNames, d.ShortestDayNames, d.MonthNames, d.AbbreviatedMonthNames, d.MonthGenitiveNames,
                d.AbbreviatedMonthGenitiveNames,
            }.Select(static names => string.Join(Parts, names)),
        ];
        return string.Join(Values, [formatting.Name, language.Name, .. Numbers(formatting.NumberFormat), .. dates]);
    }
}
