//! The standard library, as programs use it.

use super::prints;

#[test]
fn functions_for_texts() {
    prints(
        r#"
        Debug.Print Left("Hello", 2); Right("Hello", 3); Mid("Hello", 2, 3); Mid("Hello", 4); UCase("aé"); LCase("AB")
        Debug.Print Trim("  a b "); "|"; LTrim("  a "); "|"; RTrim(" a  "); "|"; Len("abc"); LenB("abc"); Space(3); "|"
        Debug.Print InStr("Hello", "l"); InStr(4, "Hello", "l"); InStr("Hello", "L"); InStr(1, "Hello", "L", vbTextCompare); InStrRev("Hello", "l"); InStr("a", "")
        Debug.Print Replace("aXbxc", "x", "-"); Replace("aXbxc", "x", "-", , , vbTextCompare); Replace("aaa", "a", "b", 2, 1); StrReverse("abc")
        Debug.Print String(3, "x"); String(2, 65); StrComp("a", "B"); StrComp("a", "A", 1); StrConv("hello world", vbProperCase)
        Debug.Print Val(" 12.5abc"); Val("&HFF"); Val("x"); Str(5); Str(-5); Hex(255); Oct(8); CStr(1.5); CStr(True)
        Debug.Print Join(Filter(Array("ab", "cd", "ac"), "a"), ","); Join(Split("a  b"), "|"); Asc("é"); Chr(233)
        Debug.Print Left$("abc", 1); Mid$("abc", 2, 1); IsNull(Left(Null, 1)); TypeName(Left("a", 1))
        "#,
        r#"
        HelloellloAÉab
        a b|a | a| 3  6    |
         3  4  0  3  4  1
        aXb-ca-b-cbacba
        xxxAA 1  0 Hello World
         12.5  255  0  5-5FF101.5True
        ab,aca||b 233 é
        abTrueString
        "#,
    );
}

#[test]
fn formats() {
    prints(
        r##"
        Debug.Print Format(1234.567, "#,##0.00"); "|"; Format(0.5, "0%"); "|"; Format(-5, "0;(0)"); "|"; Format(5, "000"); "|"; Format(1234.5, "Currency")
        Debug.Print Format(#3/4/2024 5:06:07 PM#, "yyyy-mm-dd hh:nn:ss"); "|"; Format(#3/4/2024#, "d mmm yy dddd"); "|"; Format(#5:06:07 PM#, "h:mm AM/PM")
        Debug.Print Format("abc", ">"); Format("abc", "@@@@@"); "|"; Format(12345.678, "0.00E+00"); "|"; Format(True, "Yes/No"); "|"; Format(1.005, "Fixed")
        Debug.Print FormatNumber(1234.5, 1); FormatPercent(0.256, 1); FormatCurrency(-3); FormatDateTime(#3/4/2024#, vbShortDate)
        Debug.Print Round(2.5); Round(3.5); Round(1.2345, 2); Int(-1.5); Fix(-1.5); Abs(-3); Sgn(-2); Sqr(16)
        Debug.Print MonthName(3); MonthName(3, True); WeekdayName(1); Partition(7, 0, 20, 5)
        "##,
        r#"
        1,234.57|50%|(5)|005|$1,234.50
        2024-03-04 17:06:07|4 Mar 24 Monday|5:06 PM
        ABC  abc|1.23E+04|Yes|1.01
        1,234.525.6%($3.00)3/4/2024
         2  4  1.23 -2 -1  3 -1  4
        MarchMarSunday 5: 9
        "#,
    );
}

#[test]
fn dates() {
    prints(
        r#"
        Dim d As Date: d = DateSerial(2024, 2, 29)
        Debug.Print d; Year(d); Month(d); Day(d); Weekday(d); Weekday(d, vbMonday); DatePart("q", d); DatePart("y", d); DatePart("ww", d)
        Debug.Print DateAdd("yyyy", 1, d); DateAdd("m", 1, #1/31/2024#); DateAdd("d", -1, #3/1/2023#); DateAdd("h", 25, d)
        Debug.Print DateDiff("d", #1/1/2024#, d); DateDiff("m", #12/31/2023#, #1/1/2024#); DateDiff("yyyy", #12/31/2023#, #1/1/2024#); DateDiff("h", d, d + 1.5)
        Debug.Print Hour(#5:06:07 PM#); Minute(#5:06:07 PM#); Second(#5:06:07 PM#); TimeSerial(25, 0, 0); DateSerial(2024, 14, 0)
        Debug.Print Now; Date; Time; Timer
        Debug.Print CDate("March 4, 2024"); DateValue("3/4/2024 5:00"); TimeValue("17:30"); IsDate("abc"); IsDate("1/2/2024"); CDbl(#1/1/1900#)
        Debug.Print d + 1; d - #2/1/2024#; TypeName(d + 1); TypeName(d - d); #1/1/2024# > #12/31/2023#
        "#,
        r#"
        2/29/2024 2024  2  29  5  4  1  60  9
        2/28/20252/29/20242/28/20233/1/2024 1:00:00 AM
         59  1  1  36
         17  6  7 12/31/1899 1:00:00 AM1/31/2025
        3/15/2024 1:45:30 PM3/15/20241:45:30 PM 49530
        3/4/20243/4/20245:30:00 PMFalseTrue 2
        3/1/2024 28 DateDoubleTrue
        "#,
    );
}

#[test]
fn other_functions() {
    prints(
        r#"
        Debug.Print IIf(1 > 2, "a", "b"); Choose(2, "x", "y", "z"); Switch(False, 1, True, 2); IsNull(Choose(5, 1)); IsNumeric("1e5"); IsNumeric("x")
        Debug.Print IsEmpty(Empty); IsArray(Array()); IsObject(Nothing); IsError(CVErr(2042)); VarType("a"); VarType(1&); VarType(Array(1)); TypeName(Array(1)); TypeName(Nothing)
        Debug.Print Format(Pmt(0.05 / 12, 360, -200000), "0.00"); Format(FV(0.05, 10, -100), "0.00"); Format(NPV(0.1, Array(100, 200)), "0.00"); Format(IRR(Array(-100, 60, 60)), "0.0000")
        Debug.Print Format(Sin(1), "0.0000"); Format(Atn(1) * 4, "0.00000"); Exp(0); Log(1); RGB(1, 2, 3); QBColor(4)
        Debug.Print Environ("USER"); MsgBox("Go on?", vbYesNo) = vbOK; InputBox("Name", , "usual")
        Rnd -1: Randomize 5: Dim a: a = Rnd: Rnd -1: Randomize 5: Debug.Print a = Rnd; a >= 0 And a < 1
        Debug.Print CInt(2.5); CLng("&H10"); CBool("True"); CBool(2); CDbl("1,234.5"); CVar(5); Fix(2.7)
        Dim o As Object: Debug.Print VarPtr(o) = 0; Len(5&); Len(1#); Error(11)
        "#,
        r#"
        by 2 TrueTrueFalse
        TrueTrueTrueTrue 8  3  8204 Variant()Nothing
        1073.641257.79256.200.1307
        0.84153.14159 1  0  197121  128
        [Go on?]
        testerTrueusual
        TrueTrue
         2  16 TrueTrue 1234.5  5  2
        True 4  8 Division by zero
        "#,
    );
}
