//! Hidden inherent shims called by compiled XAML (`__markup_new_*`, `__markup_parse`,
//! `__markup_get_*`, `__markup_set_*`, `__markup_field_*`, `__markup_static_get_*`,
//! `__markup_flags`) so `ferroui-platform-core` types stay 100% compatible with
//! pre-compiled XAML outputs while keeping zero `ferroui-base` dependencies.

#![allow(non_snake_case, clippy::all)]

use std::rc::Rc;

use crate::utilities::{
    CultureInfo, DateTime, DateTimeKind, DateTimeOffset, DayOfWeek, Decimal, FormatError, NumberFormatInfo,
    NumberParseError, NumberStyles, SignedDuration, Uri, UriFormatError, UriKind,
};

impl SignedDuration {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        Self::parse(text.as_str())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_1(a0: i64) -> Self {
        Self::from_ticks(a0)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_FromTicks_0(a0: i64) -> Self {
        Self::from_ticks(a0)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_FromSeconds_1(a0: f64) -> Self {
        Self::from_seconds(a0)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_FromMilliseconds_2(a0: f64) -> Self {
        Self::from_milliseconds(a0)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_FromMinutes_3(a0: f64) -> Self {
        Self::from_minutes(a0)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Ticks(this: &Self) -> i64 {
        this.ticks()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_TotalSeconds(this: &Self) -> f64 {
        this.total_seconds()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_TotalMilliseconds(this: &Self) -> f64 {
        this.total_milliseconds()
    }
}

impl DateTime {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        Self::parse(text.as_str(), &CultureInfo::invariant_culture())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_field_MinValue() -> Self {
        Self::MIN_VALUE
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_field_MaxValue() -> Self {
        Self::MAX_VALUE
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Now() -> Self {
        Self::now()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_UtcNow() -> Self {
        Self::utc_now()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Today() -> Self {
        Self::today()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Date(this: &Self) -> Self {
        this.date()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Day(this: &Self) -> i32 {
        this.day()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_DayOfWeek(this: &Self) -> DayOfWeek {
        this.day_of_week()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_DayOfYear(this: &Self) -> i32 {
        this.day_of_year()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Hour(this: &Self) -> i32 {
        this.hour()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Kind(this: &Self) -> DateTimeKind {
        this.kind()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Millisecond(this: &Self) -> i32 {
        this.millisecond()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Minute(this: &Self) -> i32 {
        this.minute()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Month(this: &Self) -> i32 {
        this.month()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Second(this: &Self) -> i32 {
        this.second()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Ticks(this: &Self) -> i64 {
        this.ticks()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_TimeOfDay(this: &Self) -> SignedDuration {
        this.time_of_day()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Year(this: &Self) -> i32 {
        this.year()
    }
}

impl DateTimeOffset {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        Self::parse(text.as_str(), &CultureInfo::invariant_culture())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
}

impl Decimal {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, NumberParseError> {
        Self::parse(text.as_str())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
}

impl CultureInfo {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, FormatError> {
        if text.is_empty() {
            return Ok(CultureInfo::from_locale(crate::utilities::Locale::UNKNOWN));
        }
        crate::utilities::Locale::try_from_str(text.as_str())
            .map(CultureInfo::from_locale)
            .map_err(|_| FormatError::from_string(format!("Culture IETF Name {text} is not a recognized IETF name.")))
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_InvariantCulture() -> Self {
        Self::invariant_culture()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_CurrentCulture() -> Self {
        Self::current_formatting()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Name(this: &Self) -> String {
        this.name().to_string()
    }
}

impl Uri {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, UriFormatError> {
        Self::new(text.as_str(), UriKind::RelativeOrAbsolute)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0(a0: String) -> Result<Self, UriFormatError> {
        Self::new(&a0, UriKind::Absolute)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_1(a0: String, a1: UriKind) -> Result<Self, UriFormatError> {
        Self::new(&a0, a1)
    }
}

impl NumberFormatInfo {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Rc<Self> {
        Rc::new(Self::new())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_CurrencyDecimalDigits(this: &Rc<Self>) -> i32 {
        this.currency_decimal_digits()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_set_CurrencyDecimalDigits(this: &Rc<Self>, value: i32) {
        this.set_currency_decimal_digits(value);
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_CurrencyNegativePattern(this: &Rc<Self>) -> i32 {
        this.currency_negative_pattern()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_set_CurrencyNegativePattern(this: &Rc<Self>, value: i32) {
        this.set_currency_negative_pattern(value);
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_CurrencyPositivePattern(this: &Rc<Self>) -> i32 {
        this.currency_positive_pattern()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_set_CurrencyPositivePattern(this: &Rc<Self>, value: i32) {
        this.set_currency_positive_pattern(value);
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_NumberDecimalDigits(this: &Rc<Self>) -> i32 {
        this.number_decimal_digits()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_set_NumberDecimalDigits(this: &Rc<Self>, value: i32) {
        this.set_number_decimal_digits(value);
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_NumberNegativePattern(this: &Rc<Self>) -> i32 {
        this.number_negative_pattern()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_set_NumberNegativePattern(this: &Rc<Self>, value: i32) {
        this.set_number_negative_pattern(value);
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_PercentDecimalDigits(this: &Rc<Self>) -> i32 {
        this.percent_decimal_digits()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_set_PercentDecimalDigits(this: &Rc<Self>, value: i32) {
        this.set_percent_decimal_digits(value);
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_PercentNegativePattern(this: &Rc<Self>) -> i32 {
        this.percent_negative_pattern()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_set_PercentNegativePattern(this: &Rc<Self>, value: i32) {
        this.set_percent_negative_pattern(value);
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_PercentPositivePattern(this: &Rc<Self>) -> i32 {
        this.percent_positive_pattern()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_set_PercentPositivePattern(this: &Rc<Self>, value: i32) {
        this.set_percent_positive_pattern(value);
    }
}

impl NumberStyles {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_flags(value: i64) -> Self {
        Self::from_bits_retain(value as i32)
    }
}

impl crate::platform::RuntimePlatformInfo {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_FormFactor(this: &Self) -> crate::platform::FormFactorType {
        this.form_factor()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_IsDesktop(this: &Self) -> bool {
        this.is_desktop
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_IsMobile(this: &Self) -> bool {
        this.is_mobile
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_IsTV(this: &Self) -> bool {
        this.is_tv
    }
}

impl dyn crate::platform::IRuntimePlatform {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_GetRuntimeInfo_0(this: &Rc<Self>) -> crate::platform::RuntimePlatformInfo {
        this.get_runtime_info()
    }
}

impl crate::utilities::EventArgs {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_field_Empty() -> Self {
        Self::EMPTY
    }
}

impl crate::utilities::CancelEventArgs {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::new()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Cancel(this: &Self) -> bool {
        this.cancel()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_set_Cancel(this: &Self, value: bool) {
        this.set_cancel(value);
    }
}
