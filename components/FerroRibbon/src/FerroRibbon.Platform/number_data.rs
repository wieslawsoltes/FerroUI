//! System ICU locale conventions for FerroUI's existing native number formatter.
//! ICU supplies data; no numeric formatter or general culture runtime lives here.
//! In the browser the same conventions come from the browser's number formats
//! (browser_text.js), or with the `browser-icu` feature from the Emscripten ICU port.
use ferroui_base::utilities::NumberFormatInfo;
#[cfg(not(ferroribbon_intl))]
use std::{
    ffi::{CString, c_char, c_void},
    ptr::NonNull,
};

#[derive(Debug)]
pub enum NativeNumberDataError {
    InvalidLocale,
    Icu {
        operation: &'static str,
        status: i32,
    },
    InvalidData(&'static str),
    UnsupportedPattern(String),
    InvalidUtf16,
    Allocation,
    /// The browser's number formats failed (its message).
    #[cfg(ferroribbon_intl)]
    Browser(String),
}
impl std::fmt::Display for NativeNumberDataError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "native number conventions: {self:?}")
    }
}
impl std::error::Error for NativeNumberDataError {}
#[cfg(not(ferroribbon_intl))]
#[repr(C)]
struct UNumberFormat {
    _opaque: [u8; 0],
}
// Stable ICU C ABI. Declarations/enum values checked against ICU76.1 unum.h;
// the operating system supplies the actual version and locale data at runtime.
#[cfg(not(ferroribbon_intl))]
#[cfg_attr(target_os = "macos", link(name = "icucore"))]
#[cfg_attr(target_os = "windows", link(name = "icu", kind = "raw-dylib"))]
unsafe extern "C" {
    #[cfg_attr(target_os = "emscripten", link_name = "unum_open_68")]
    #[cfg_attr(target_os = "linux", link_name = "fr_icu_unum_open")]
    fn unum_open(
        style: i32,
        pattern: *const u16,
        length: i32,
        locale: *const c_char,
        parse_error: *mut c_void,
        status: *mut i32,
    ) -> *mut UNumberFormat;
    #[cfg_attr(target_os = "emscripten", link_name = "unum_close_68")]
    #[cfg_attr(target_os = "linux", link_name = "fr_icu_unum_close")]
    fn unum_close(format: *mut UNumberFormat);
    #[cfg_attr(target_os = "emscripten", link_name = "unum_getAttribute_68")]
    #[cfg_attr(target_os = "linux", link_name = "fr_icu_unum_getAttribute")]
    fn unum_getAttribute(format: *const UNumberFormat, attribute: i32) -> i32;
    #[cfg_attr(target_os = "emscripten", link_name = "unum_getSymbol_68")]
    #[cfg_attr(target_os = "linux", link_name = "fr_icu_unum_getSymbol")]
    fn unum_getSymbol(
        format: *const UNumberFormat,
        symbol: i32,
        buffer: *mut u16,
        capacity: i32,
        status: *mut i32,
    ) -> i32;
    #[cfg_attr(target_os = "emscripten", link_name = "unum_toPattern_68")]
    #[cfg_attr(target_os = "linux", link_name = "fr_icu_unum_toPattern")]
    fn unum_toPattern(
        format: *const UNumberFormat,
        localized: i8,
        buffer: *mut u16,
        capacity: i32,
        status: *mut i32,
    ) -> i32;
}
#[cfg(not(ferroribbon_intl))]
struct Format(NonNull<UNumberFormat>);
#[cfg(not(ferroribbon_intl))]
impl Drop for Format {
    fn drop(&mut self) {
        unsafe { unum_close(self.0.as_ptr()) };
    }
}
#[cfg(not(ferroribbon_intl))]
fn check(operation: &'static str, status: i32) -> Result<(), NativeNumberDataError> {
    if status > 0 {
        Err(NativeNumberDataError::Icu { operation, status })
    } else {
        Ok(())
    }
}
// Buffers own UTF-16 only for the duration of each native call. Retry a reported
// overflow using ICU's required length; never truncate or manufacture a value.
#[cfg(not(ferroribbon_intl))]
fn text(
    operation: &'static str,
    mut read: impl FnMut(*mut u16, i32, *mut i32) -> i32,
) -> Result<String, NativeNumberDataError> {
    let mut buffer = vec![0; 64];
    loop {
        let capacity = buffer
            .len()
            .try_into()
            .map_err(|_| NativeNumberDataError::Allocation)?;
        let mut status = 0;
        let length = read(buffer.as_mut_ptr(), capacity, &mut status);
        let length =
            usize::try_from(length).map_err(|_| NativeNumberDataError::InvalidData(operation))?;
        if status == 15 || length >= buffer.len() {
            let capacity = length
                .checked_add(1)
                .ok_or(NativeNumberDataError::Allocation)?;
            buffer
                .try_reserve_exact(capacity.saturating_sub(buffer.len()))
                .map_err(|_| NativeNumberDataError::Allocation)?;
            buffer.resize(capacity, 0);
            continue;
        }
        check(operation, status)?;
        return String::from_utf16(&buffer[..length])
            .map_err(|_| NativeNumberDataError::InvalidUtf16);
    }
}
#[cfg(not(ferroribbon_intl))]
impl Format {
    fn new(locale: &CString, style: i32) -> Result<Self, NativeNumberDataError> {
        let mut status = 0;
        // SAFETY: ICU copies locale/pattern input. Acquire any returned handle
        // before checking status so every exit path closes it exactly once.
        let raw = unsafe {
            unum_open(
                style,
                std::ptr::null(),
                0,
                locale.as_ptr(),
                std::ptr::null_mut(),
                &mut status,
            )
        };
        let handle = NonNull::new(raw).map(Self);
        check("open number conventions", status)?;
        handle.ok_or(NativeNumberDataError::Allocation)
    }
    fn symbol(&self, symbol: i32) -> Result<String, NativeNumberDataError> {
        // SAFETY: format and writable buffer live across this call; ICU receives
        // the exact capacity in UTF-16 units and reports the required length.
        text("number symbol", |b, c, s| unsafe {
            unum_getSymbol(self.0.as_ptr(), symbol, b, c, s)
        })
    }
    fn attribute(&self, attribute: i32) -> i32 {
        unsafe { unum_getAttribute(self.0.as_ptr(), attribute) }
    }
    fn groups(&self) -> Result<Vec<i32>, NativeNumberDataError> {
        let first = self.attribute(10);
        let next = self.attribute(15);
        if !(0..=9).contains(&first) || !(0..=9).contains(&next) {
            return Err(NativeNumberDataError::InvalidData("group sizes"));
        }
        Ok(if next == 0 || next == first {
            vec![first]
        } else {
            vec![first, next]
        })
    }
    fn digits(&self) -> Result<i32, NativeNumberDataError> {
        let n = self.attribute(6);
        if (0..=99).contains(&n) {
            Ok(n)
        } else {
            Err(NativeNumberDataError::InvalidData("decimal digits"))
        }
    }
    /// The shape of the positive or negative pattern: 'n' for the number, 'C' for the
    /// currency, one space, and the signs, parentheses and percent signs in their order.
    fn shape(&self, negative: bool) -> Result<Shape, NativeNumberDataError> {
        let raw = text("number pattern", |b, c, s| unsafe {
            unum_toPattern(self.0.as_ptr(), 0, b, c, s)
        })?;
        let (positive, explicit_negative) = raw
            .split_once(';')
            .map_or((raw.as_str(), None), |(p, n)| (p, Some(n)));
        let selected = if negative {
            explicit_negative.unwrap_or(positive)
        } else {
            positive
        };
        let mut pattern = String::new();
        let mut number = false;
        let mut currency = false;
        let mut space = false;
        for ch in selected.chars() {
            match ch {
                '#' | '0' if !number => {
                    pattern.push('n');
                    number = true;
                }
                '¤' if !currency => {
                    pattern.push('C');
                    currency = true;
                }
                ' ' | '\u{a0}' if !space => {
                    pattern.push(' ');
                    space = true;
                }
                '-' | '(' | ')' | '%' => pattern.push(ch),
                _ => {}
            }
        }
        // An omitted negative subpattern has ICU's automatic minus prefix.
        if negative && explicit_negative.is_none() && !pattern.contains(['-', '(', ')']) {
            pattern.insert(0, '-');
        }
        Ok(Shape {
            shape: pattern,
            raw,
        })
    }
}
/// A pattern shape and the pattern it was read from.
struct Shape {
    shape: String,
    raw: String,
}
impl Shape {
    fn index(&self, patterns: &[&str]) -> Result<i32, NativeNumberDataError> {
        patterns
            .iter()
            .position(|p| *p == self.shape)
            .map(|n| n as i32)
            .ok_or_else(|| NativeNumberDataError::UnsupportedPattern(self.raw.clone()))
    }
}
/// The conventions of the number, currency and percent formats of a locale, as ICU (or the
/// browser) has them.
struct Conventions {
    decimal: String,
    group: String,
    groups: Vec<i32>,
    digits: i32,
    number_negative: Shape,
    currency_digits: i32,
    currency_decimal: String,
    currency_group: String,
    currency_groups: Vec<i32>,
    currency_symbol: String,
    currency_positive: Shape,
    currency_negative: Shape,
    percent: String,
    percent_positive: Shape,
    percent_negative: Shape,
    per_mille: String,
    nan: String,
    infinity: String,
    negative: String,
    positive: String,
}
impl Conventions {
    #[cfg(not(ferroribbon_intl))]
    fn read(locale: &str) -> Result<Self, NativeNumberDataError> {
        #[cfg(target_os = "emscripten")]
        check("load browser ICU data", crate::browser_icu::initialize())?;
        #[cfg(target_os = "windows")]
        let windows_digits = windows_fraction_digits(locale);
        let locale = CString::new(locale).map_err(|_| NativeNumberDataError::InvalidLocale)?;
        let number = Format::new(&locale, 1)?;
        let currency = Format::new(&locale, 2)?;
        let percent = Format::new(&locale, 3)?;
        let digits = number.digits()?;
        #[cfg(target_os = "windows")]
        let digits = windows_digits.unwrap_or(digits);
        Ok(Self {
            decimal: number.symbol(0)?,
            group: number.symbol(1)?,
            groups: number.groups()?,
            digits,
            number_negative: number.shape(true)?,
            currency_digits: currency.digits()?,
            currency_decimal: currency.symbol(10)?,
            currency_group: currency.symbol(17)?,
            currency_groups: currency.groups()?,
            currency_symbol: currency.symbol(8)?,
            currency_positive: currency.shape(false)?,
            currency_negative: currency.shape(true)?,
            percent: number.symbol(3)?,
            percent_positive: percent.shape(false)?,
            percent_negative: percent.shape(true)?,
            per_mille: number.symbol(12)?,
            nan: number.symbol(15)?,
            infinity: number.symbol(14)?,
            negative: number.symbol(6)?,
            positive: number.symbol(7)?,
        })
    }
    /// The fields of `ferroRibbonNumberConventions`, in its order.
    #[cfg(any(ferroribbon_intl, test))]
    fn parse(fields: &str) -> Result<Self, NativeNumberDataError> {
        let fields = fields.split('\0').collect::<Vec<_>>();
        let [
            decimal,
            group,
            groups,
            number_negative,
            currency_digits,
            currency_decimal,
            currency_group,
            currency_groups,
            currency_symbol,
            currency_positive,
            currency_negative,
            percent,
            percent_positive,
            percent_negative,
            nan,
            infinity,
            negative,
            positive,
            digits,
            per_mille,
        ] = fields[..]
        else {
            return Err(NativeNumberDataError::InvalidData(
                "browser number conventions",
            ));
        };
        let sizes = |value: &str| {
            value
                .split(',')
                .map(|n| n.parse::<i32>().ok().filter(|n| (0..=9).contains(n)))
                .collect::<Option<Vec<_>>>()
                .ok_or(NativeNumberDataError::InvalidData("group sizes"))
        };
        let digits_of = |value: &str| {
            value
                .parse::<i32>()
                .ok()
                .filter(|n| (0..=99).contains(n))
                .ok_or(NativeNumberDataError::InvalidData("decimal digits"))
        };
        let shape = |value: &str| Shape {
            shape: value.to_owned(),
            raw: value.to_owned(),
        };
        Ok(Self {
            decimal: decimal.to_owned(),
            group: group.to_owned(),
            groups: sizes(groups)?,
            digits: digits_of(digits)?,
            number_negative: shape(number_negative),
            currency_digits: digits_of(currency_digits)?,
            currency_decimal: currency_decimal.to_owned(),
            currency_group: currency_group.to_owned(),
            currency_groups: sizes(currency_groups)?,
            currency_symbol: currency_symbol.to_owned(),
            currency_positive: shape(currency_positive),
            currency_negative: shape(currency_negative),
            percent: percent.to_owned(),
            percent_positive: shape(percent_positive),
            percent_negative: shape(percent_negative),
            per_mille: per_mille.to_owned(),
            nan: nan.to_owned(),
            infinity: infinity.to_owned(),
            negative: negative.to_owned(),
            positive: positive.to_owned(),
        })
    }
    #[cfg(ferroribbon_intl)]
    fn read(locale: &str) -> Result<Self, NativeNumberDataError> {
        if locale.contains('\0') {
            return Err(NativeNumberDataError::InvalidLocale);
        }
        let fields = crate::browser_text::number_conventions(locale, REGION_CURRENCIES).map_err(
            |error| NativeNumberDataError::Browser(crate::browser_text::message(&error)),
        )?;
        Self::parse(&fields)
    }
    fn into_number_format(self) -> Result<NumberFormatInfo, NativeNumberDataError> {
        // Percent precision/grouping use the number conventions in the source
        // product's culture format, not the ICU percent renderer's default precision.
        Ok(NumberFormatInfo::new()
            .with_number_decimal_digits(self.digits)
            .with_number_decimal_separator(self.decimal.clone())
            .with_number_group_separator(self.group.clone())
            .with_number_group_sizes(&self.groups)
            .with_number_negative_pattern(
                self.number_negative
                    .index(&["(n)", "-n", "- n", "n-", "n -"])?,
            )
            .with_currency_decimal_digits(self.currency_digits)
            .with_currency_decimal_separator(self.currency_decimal)
            .with_currency_group_separator(self.currency_group)
            .with_currency_group_sizes(&self.currency_groups)
            .with_currency_symbol(self.currency_symbol)
            .with_currency_positive_pattern(
                self.currency_positive.index(&["Cn", "nC", "C n", "n C"])?,
            )
            .with_currency_negative_pattern(self.currency_negative.index(&[
                "(Cn)", "-Cn", "C-n", "Cn-", "(nC)", "-nC", "n-C", "nC-", "-n C", "-C n", "n C-",
                "C n-", "C -n", "n- C", "(C n)", "(n C)", "C- n",
            ])?)
            .with_percent_decimal_digits(self.digits)
            .with_percent_decimal_separator(self.decimal)
            .with_percent_group_separator(self.group)
            .with_percent_group_sizes(&self.groups)
            .with_percent_symbol(self.percent)
            .with_per_mille_symbol(self.per_mille)
            .with_percent_positive_pattern(
                self.percent_positive.index(&["n %", "n%", "%n", "% n"])?,
            )
            .with_percent_negative_pattern(self.percent_negative.index(&[
                "-n %", "-n%", "-%n", "%-n", "%n-", "n-%", "n%-", "-% n", "n %-", "% n-", "% -n",
                "n- %",
            ])?)
            .with_nan_symbol(self.nan)
            .with_negative_infinity_symbol(format!("{}{}", self.negative, self.infinity))
            .with_positive_infinity_symbol(self.infinity)
            .with_negative_sign(self.negative)
            .with_positive_sign(self.positive))
    }
}
#[cfg(target_os = "windows")]
fn windows_fraction_digits(locale: &str) -> Option<i32> {
    const LOCALE_NAME_MAX_LENGTH: usize = 85;
    const LOCALE_IDIGITS: u32 = 0x11;
    const LOCALE_RETURN_NUMBER: u32 = 0x2000_0000;

    #[link(name = "kernel32", kind = "raw-dylib")]
    unsafe extern "system" {
        fn GetUserDefaultLocaleName(name: *mut u16, capacity: i32) -> i32;
        fn GetLocaleInfoEx(name: *const u16, kind: u32, result: *mut u16, capacity: i32) -> i32;
    }

    let mut name = [0_u16; LOCALE_NAME_MAX_LENGTH];
    // The array has the Win32 maximum locale-name capacity, including the NUL.
    let length = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
    if length <= 0
        || !String::from_utf16(&name[..length as usize - 1])
            .ok()?
            .eq_ignore_ascii_case(locale)
    {
        return None;
    }

    let mut digits = 0_u32;
    // A null locale name selects the user default. With LOCALE_RETURN_NUMBER,
    // Win32 writes a DWORD and reports its size in UTF-16 units.
    let written = unsafe {
        GetLocaleInfoEx(
            std::ptr::null(),
            LOCALE_IDIGITS | LOCALE_RETURN_NUMBER,
            (&mut digits as *mut u32).cast(),
            2,
        )
    };
    (written == 2 && digits <= 99).then_some(digits as i32)
}

/// The conventions of `locale` as the fields of `ferroRibbonNumberConventions`, for the
/// parity table of the browser.
#[cfg(all(test, target_os = "macos"))]
pub(crate) fn conventions_fields(locale: &str) -> Result<Vec<String>, NativeNumberDataError> {
    let c = Conventions::read(locale)?;
    let sizes = |groups: &[i32]| {
        groups
            .iter()
            .map(i32::to_string)
            .collect::<Vec<_>>()
            .join(",")
    };
    Ok(vec![
        c.decimal,
        c.group,
        sizes(&c.groups),
        c.number_negative.shape,
        c.currency_digits.to_string(),
        c.currency_decimal,
        c.currency_group,
        sizes(&c.currency_groups),
        c.currency_symbol,
        c.currency_positive.shape,
        c.currency_negative.shape,
        c.percent,
        c.percent_positive.shape,
        c.percent_negative.shape,
        c.nan,
        c.infinity,
        c.negative,
        c.positive,
        c.digits.to_string(),
        c.per_mille,
    ])
}

/// The currency of each region and its fraction digits, as ICU has them: what ICU's currency
/// format of a locale with that region uses. The browser has no table of its own; the desktop
/// test `region_currencies_are_those_of_icu` keeps this one equal to ICU's.
#[cfg(any(ferroribbon_intl, all(test, target_os = "macos")))]
const REGION_CURRENCIES: &str = concat!(
    "ACSHP2 ADEUR2 AEAED2 AFAFN0 AGXCD2 AIXCD2 ALALL0 AMAMD2 AOAOA2 AQXXX2 ARARS2 ASUSD2 ",
    "ATEUR2 AUAUD2 AWAWG2 AXEUR2 AZAZN2 BABAM2 BBBBD2 BDBDT2 BEEUR2 BFXOF0 BGEUR2 BHBHD3 ",
    "BIBIF0 BJXOF0 BLEUR2 BMBMD2 BNBND2 BOBOB2 BQUSD2 BRBRL2 BSBSD2 BTBTN2 BVNOK2 BWBWP2 ",
    "BYBYN2 BZBZD2 CACAD2 CCAUD2 CDCDF2 CFXAF0 CGXAF0 CHCHF2 CIXOF0 CKNZD2 CLCLP0 CMXAF0 ",
    "CNCNY2 COCOP0 CPXXX2 CRCRC2 CUCUP2 CVCVE2 CWXCG2 CXAUD2 CYEUR2 CZCZK2 DEEUR2 DGUSD2 ",
    "DJDJF0 DKDKK2 DMXCD2 DODOP2 DZDZD2 EAEUR2 ECUSD2 EEEUR2 EGEGP2 EHMAD2 ERERN2 ESEUR2 ",
    "ETETB2 FIEUR2 FJFJD2 FKFKP2 FMUSD2 FODKK2 FREUR2 GAXAF0 GBGBP2 GDXCD2 GEGEL2 GFEUR2 ",
    "GGGBP2 GHGHS2 GIGIP2 GLDKK2 GMGMD2 GNGNF0 GPEUR2 GQXAF0 GREUR2 GSGBP2 GTGTQ2 GUUSD2 ",
    "GWXOF0 GYGYD2 HKHKD2 HMAUD2 HNHNL2 HREUR2 HTHTG2 HUHUF0 ICEUR2 IDIDR0 IEEUR2 ILILS2 ",
    "IMGBP2 ININR2 IOUSD2 IQIQD0 IRIRR0 ISISK0 ITEUR2 JEGBP2 JMJMD2 JOJOD3 JPJPY0 KEKES2 ",
    "KGKGS2 KHKHR2 KIAUD2 KMKMF0 KNXCD2 KPKPW0 KRKRW0 KWKWD3 KYKYD2 KZKZT2 LALAK0 LBLBP0 ",
    "LCXCD2 LICHF2 LKLKR2 LRLRD2 LSZAR2 LTEUR2 LUEUR2 LVEUR2 LYLYD3 MAMAD2 MCEUR2 MDMDL2 ",
    "MEEUR2 MFEUR2 MGMGA0 MHUSD2 MKMKD2 MLXOF0 MMMMK0 MNMNT2 MOMOP2 MPUSD2 MQEUR2 MRMRU2 ",
    "MSXCD2 MTEUR2 MUMUR2 MVMVR2 MWMWK2 MXMXN2 MYMYR2 MZMZN2 NANAD2 NCXPF0 NEXOF0 NFAUD2 ",
    "NGNGN2 NINIO2 NLEUR2 NONOK2 NPNPR2 NRAUD2 NUNZD2 NZNZD2 OMOMR3 PAPAB2 PEPEN2 PFXPF0 ",
    "PGPGK2 PHPHP2 PKPKR0 PLPLN2 PMEUR2 PNNZD2 PRUSD2 PSILS2 PTEUR2 PWUSD2 PYPYG0 QAQAR2 ",
    "REEUR2 RORON2 RSRSD0 RURUB2 RWRWF0 SASAR2 SBSBD2 SCSCR2 SDSDG2 SESEK2 SGSGD2 SHSHP2 ",
    "SIEUR2 SJNOK2 SKEUR2 SLSLE2 SMEUR2 SNXOF0 SOSOS0 SRSRD2 SSSSP2 STSTN2 SVUSD2 SXXCG2 ",
    "SYSYP0 SZSZL2 TAGBP2 TCUSD2 TDXAF0 TFEUR2 TGXOF0 THTHB2 TJTJS2 TKNZD2 TLUSD2 TMTMT2 ",
    "TNTND3 TOTOP2 TRTRY2 TTTTD2 TVAUD2 TWTWD2 TZTZS2 UAUAH2 UGUGX0 UMUSD2 USUSD2 UYUYU2 ",
    "UZUZS2 VAEUR2 VCXCD2 VEVED2 VGUSD2 VIUSD2 VNVND0 VUVUV0 WFXPF0 WSWST2 XKEUR2 YEYER0 ",
    "YTEUR2 ZAZAR2 ZMZMW2 ZWZWG2",
);

/// Reads live OS/ICU conventions into FerroUI's actual NumberFormatInfo. The
/// returned value is owned; no ICU pointer or process/thread locale is retained.
pub fn native_number_format(locale: &str) -> Result<NumberFormatInfo, NativeNumberDataError> {
    if locale.is_empty() {
        return Err(NativeNumberDataError::InvalidLocale);
    }
    Conventions::read(locale)?.into_number_format()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(target_os = "emscripten"))]
    use serde_json::json;
    #[cfg(not(target_os = "emscripten"))]
    fn values(n: &NumberFormatInfo) -> serde_json::Value {
        json!({"CurrencyDecimalDigits":n.currency_decimal_digits(),"CurrencyDecimalSeparator":n.currency_decimal_separator(),"CurrencyGroupSeparator":n.currency_group_separator(),"CurrencyGroupSizes":n.currency_group_sizes(),"CurrencyNegativePattern":n.currency_negative_pattern(),"CurrencyPositivePattern":n.currency_positive_pattern(),"CurrencySymbol":n.currency_symbol(),"NaNSymbol":n.nan_symbol(),"NegativeInfinitySymbol":n.negative_infinity_symbol(),"NegativeSign":n.negative_sign(),"NumberDecimalDigits":n.number_decimal_digits(),"NumberDecimalSeparator":n.number_decimal_separator(),"NumberGroupSeparator":n.number_group_separator(),"NumberGroupSizes":n.number_group_sizes(),"NumberNegativePattern":n.number_negative_pattern(),"PercentDecimalDigits":n.percent_decimal_digits(),"PercentDecimalSeparator":n.percent_decimal_separator(),"PercentGroupSeparator":n.percent_group_separator(),"PercentGroupSizes":n.percent_group_sizes(),"PercentNegativePattern":n.percent_negative_pattern(),"PercentPositivePattern":n.percent_positive_pattern(),"PercentSymbol":n.percent_symbol(),"PerMilleSymbol":n.per_mille_symbol(),"PositiveInfinitySymbol":n.positive_infinity_symbol(),"PositiveSign":n.positive_sign()})
    }
    /// The fields of a culture whose value the operating system owns and changes between its
    /// releases. They must be present and are not compared with the record.
    #[cfg(not(target_os = "emscripten"))]
    fn system_owned_fields(name: &str) -> &'static [&'static str] {
        match name {
            "de-AT" => &["NumberGroupSeparator", "PercentGroupSeparator"],
            "ar-SA" => &["CurrencySymbol"],
            _ => &[],
        }
    }
    /// The fallback of a locale the system does not know (`zz`) is the system's, so no value
    /// recorded for it is asserted: digits, group sizes, patterns and symbols. Its symbols and
    /// separators must be present; that its numbers format and parse back is tested with the
    /// formatter, in `native_locale_provider_formats_the_whole_source_number_corpus`.
    #[cfg(not(target_os = "emscripten"))]
    fn assert_usable_fallback(values: &serde_json::Value) {
        for field in [
            "CurrencyDecimalSeparator",
            "CurrencyGroupSeparator",
            "CurrencySymbol",
            "NaNSymbol",
            "NegativeInfinitySymbol",
            "NegativeSign",
            "NumberDecimalSeparator",
            "NumberGroupSeparator",
            "PercentDecimalSeparator",
            "PercentGroupSeparator",
            "PercentSymbol",
            "PerMilleSymbol",
            "PositiveInfinitySymbol",
            "PositiveSign",
        ] {
            assert!(
                values[field].as_str().is_some_and(|value| !value.is_empty()),
                "zz {field}"
            );
        }
    }
    #[test]
    #[cfg(not(target_os = "emscripten"))]
    #[cfg_attr(
        any(target_os = "linux", target_os = "windows"),
        ignore = "requires the source number corpus for this host"
    )]
    fn native_conventions_match_source_culture_data_without_runtime_tables() {
        #[cfg(target_os = "macos")]
        let cultures = serde_json::from_str::<serde_json::Value>(include_str!(
            "../../tests/fixtures/native-numbers.json"
        ))
        .unwrap()["cultures"]
            .clone();
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        let cultures: serde_json::Value = serde_json::from_slice(
            &std::fs::read(
                std::env::var_os("FERRORIBBON_NATIVE_NUMBER_CORPUS")
                    .expect("path to the source oracle output"),
            )
            .unwrap(),
        )
        .unwrap();
        let mut differences = Vec::new();
        for row in cultures.as_array().unwrap() {
            let name = row["name"].as_str().unwrap();
            let data = native_number_format(name).unwrap();
            let mut actual = values(&data);
            if name == "zz" {
                assert_usable_fallback(&actual);
                continue;
            }
            let mut recorded = row["number"].clone();
            for field in system_owned_fields(name) {
                assert!(
                    actual[*field].as_str().is_some_and(|value| !value.is_empty()),
                    "{name} {field}"
                );
                actual[*field] = serde_json::Value::Null;
                recorded[*field] = serde_json::Value::Null;
            }
            if actual != recorded {
                differences.push(json!({"name":name,"actual":actual,"source":row["number"]}));
            }
        }
        assert!(
            differences.is_empty(),
            "{}",
            serde_json::to_string_pretty(&differences).unwrap()
        );
    }
    #[test]
    fn invalid_inputs_and_owned_mutations_do_not_change_another_read() {
        assert!(matches!(
            native_number_format(""),
            Err(NativeNumberDataError::InvalidLocale)
        ));
        assert!(matches!(
            native_number_format("de\0-DE"),
            Err(NativeNumberDataError::InvalidLocale)
        ));
        let mut first = native_number_format("de-DE").unwrap();
        first.set_negative_sign("custom");
        assert_eq!(native_number_format("de-DE").unwrap().negative_sign(), "-");
    }
    #[test]
    #[cfg(not(ferroribbon_intl))]
    fn native_buffer_growth_preserves_utf16_and_reports_errors() {
        let expected = "😀e\u{301}".repeat(50);
        let units = expected.encode_utf16().collect::<Vec<_>>();
        let mut calls = 0;
        let actual = text("buffer probe", |buffer, capacity, status| {
            calls += 1;
            // SAFETY: text supplies a live status and exactly capacity writable
            // units. The simulated native writer obeys that same ABI contract.
            unsafe {
                if capacity as usize <= units.len() {
                    *status = 15;
                } else {
                    std::ptr::copy_nonoverlapping(units.as_ptr(), buffer, units.len());
                }
            }
            units.len() as i32
        })
        .unwrap();
        assert_eq!(actual, expected);
        assert_eq!(calls, 2);
        assert!(matches!(
            text("failure", |_, _, status| {
                unsafe {
                    *status = 1;
                }
                0
            }),
            Err(NativeNumberDataError::Icu {
                operation: "failure",
                status: 1
            })
        ));
        assert!(matches!(
            text("encoding", |buffer, _, _| {
                unsafe {
                    *buffer = 0xd800;
                }
                1
            }),
            Err(NativeNumberDataError::InvalidUtf16)
        ));
    }
    #[test]
    #[cfg(target_os = "macos")]
    fn region_currencies_are_those_of_icu() {
        #[link(name = "icucore")]
        unsafe extern "C" {
            fn uloc_getISOCountries() -> *const *const c_char;
            fn ucurr_forLocale(
                locale: *const c_char,
                buffer: *mut u16,
                capacity: i32,
                status: *mut i32,
            ) -> i32;
            fn ucurr_getDefaultFractionDigits(currency: *const u16, status: *mut i32) -> i32;
        }
        let mut expected = Vec::new();
        // SAFETY: ICU returns a static, null-terminated list of null-terminated region codes;
        // the buffers and statuses are live across each call.
        unsafe {
            let mut region = uloc_getISOCountries();
            while !(*region).is_null() {
                let code = std::ffi::CStr::from_ptr(*region).to_str().unwrap();
                let locale = CString::new(format!("und_{code}")).unwrap();
                let mut currency = [0_u16; 4];
                let mut status = 0;
                let length =
                    ucurr_forLocale(locale.as_ptr(), currency.as_mut_ptr(), 4, &mut status);
                if status <= 0 && length == 3 {
                    status = 0;
                    let digits = ucurr_getDefaultFractionDigits(currency.as_ptr(), &mut status);
                    assert!(status <= 0, "{code}");
                    let currency = String::from_utf16(&currency[..3]).unwrap();
                    expected.push(format!("{code}{currency}{digits}"));
                }
                region = region.add(1);
            }
        }
        assert_eq!(REGION_CURRENCIES.split(' ').collect::<Vec<_>>(), expected);
    }
    #[test]
    fn browser_conventions_become_the_number_format() {
        let fields = [
            ",", ".", "3", "-n", "2", ",", ".", "3", "\u{20ac}", "n C", "-n C", "%", "n %", "-n %",
            "NaN", "\u{221e}", "-", "+", "3", "\u{2030}",
        ]
        .join("\0");
        let format = Conventions::parse(&fields)
            .unwrap()
            .into_number_format()
            .unwrap();
        assert_eq!(format.currency_positive_pattern(), 3);
        assert_eq!(format.currency_negative_pattern(), 8);
        assert_eq!(format.percent_positive_pattern(), 0);
        assert_eq!(format.negative_infinity_symbol(), "-\u{221e}");
        assert!(matches!(
            Conventions::parse(&fields.replace("n C", "C n -")).unwrap().into_number_format(),
            Err(NativeNumberDataError::UnsupportedPattern(shape)) if shape == "C n -"
        ));
        assert!(matches!(
            Conventions::parse(&fields.replacen("3", "3,x", 1)),
            Err(NativeNumberDataError::InvalidData("group sizes"))
        ));
        assert!(matches!(
            Conventions::parse("1\02"),
            Err(NativeNumberDataError::InvalidData(
                "browser number conventions"
            ))
        ));
    }
}
