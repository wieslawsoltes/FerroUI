//! The enumerations and constants.

use crate::{Library, Text, Value};

pub(super) fn add(library: &mut Library) {
    library.enumeration(
        "VbAppWinStyle",
        &[
            ("vbHide", 0),
            ("vbNormalFocus", 1),
            ("vbMinimizedFocus", 2),
            ("vbMaximizedFocus", 3),
            ("vbNormalNoFocus", 4),
            ("vbMinimizedNoFocus", 6),
        ],
    );
    library.enumeration("VbCalendar", &[("vbCalGreg", 0), ("vbCalHijri", 1)]);
    library.enumeration("VbCallType", &[("VbMethod", 1), ("VbGet", 2), ("VbLet", 4), ("VbSet", 8)]);
    library.enumeration("VbCompareMethod", &[("vbBinaryCompare", 0), ("vbTextCompare", 1), ("vbDatabaseCompare", 2)]);
    library.enumeration(
        "VbDateTimeFormat",
        &[("vbGeneralDate", 0), ("vbLongDate", 1), ("vbShortDate", 2), ("vbLongTime", 3), ("vbShortTime", 4)],
    );
    library.enumeration(
        "VbDayOfWeek",
        &[
            ("vbUseSystemDayOfWeek", 0),
            ("vbSunday", 1),
            ("vbMonday", 2),
            ("vbTuesday", 3),
            ("vbWednesday", 4),
            ("vbThursday", 5),
            ("vbFriday", 6),
            ("vbSaturday", 7),
        ],
    );
    library.enumeration(
        "VbFileAttribute",
        &[
            ("vbNormal", 0),
            ("vbReadOnly", 1),
            ("vbHidden", 2),
            ("vbSystem", 4),
            ("vbVolume", 8),
            ("vbDirectory", 16),
            ("vbArchive", 32),
            ("vbAlias", 64),
        ],
    );
    library.enumeration(
        "VbFirstWeekOfYear",
        &[("vbUseSystem", 0), ("vbFirstJan1", 1), ("vbFirstFourDays", 2), ("vbFirstFullWeek", 3)],
    );
    library.enumeration("VbIMEStatus", &[("vbIMEModeNoControl", 0), ("vbIMEModeOn", 1), ("vbIMEModeOff", 2)]);
    library.enumeration(
        "VbMsgBoxResult",
        &[("vbOK", 1), ("vbCancel", 2), ("vbAbort", 3), ("vbRetry", 4), ("vbIgnore", 5), ("vbYes", 6), ("vbNo", 7)],
    );
    library.enumeration(
        "VbMsgBoxStyle",
        &[
            ("vbOKOnly", 0),
            ("vbOKCancel", 1),
            ("vbAbortRetryIgnore", 2),
            ("vbYesNoCancel", 3),
            ("vbYesNo", 4),
            ("vbRetryCancel", 5),
            ("vbCritical", 16),
            ("vbQuestion", 32),
            ("vbExclamation", 48),
            ("vbInformation", 64),
            ("vbDefaultButton1", 0),
            ("vbDefaultButton2", 256),
            ("vbDefaultButton3", 512),
            ("vbDefaultButton4", 768),
            ("vbApplicationModal", 0),
            ("vbSystemModal", 4096),
            ("vbMsgBoxHelpButton", 16_384),
            ("vbMsgBoxSetForeground", 65_536),
            ("vbMsgBoxRight", 524_288),
            ("vbMsgBoxRtlReading", 1_048_576),
        ],
    );
    library.enumeration(
        "VbQueryClose",
        &[
            ("vbFormControlMenu", 0),
            ("vbFormCode", 1),
            ("vbAppWindows", 2),
            ("vbAppTaskManager", 3),
            ("vbFormMDIForm", 4),
            ("vbFormOwner", 5),
        ],
    );
    library.enumeration("FormShowConstants", &[("vbModeless", 0), ("vbModal", 1)]);
    library.enumeration(
        "VbStrConv",
        &[
            ("vbUpperCase", 1),
            ("vbLowerCase", 2),
            ("vbProperCase", 3),
            ("vbWide", 4),
            ("vbNarrow", 8),
            ("vbKatakana", 16),
            ("vbHiragana", 32),
            ("vbUnicode", 64),
            ("vbFromUnicode", 128),
        ],
    );
    library.enumeration("VbTriState", &[("vbUseDefault", -2), ("vbTrue", -1), ("vbFalse", 0)]);
    library.enumeration(
        "VbVarType",
        &[
            ("vbEmpty", 0),
            ("vbNull", 1),
            ("vbInteger", 2),
            ("vbLong", 3),
            ("vbSingle", 4),
            ("vbDouble", 5),
            ("vbCurrency", 6),
            ("vbDate", 7),
            ("vbString", 8),
            ("vbObject", 9),
            ("vbError", 10),
            ("vbBoolean", 11),
            ("vbVariant", 12),
            ("vbDataObject", 13),
            ("vbDecimal", 14),
            ("vbByte", 17),
            ("vbLongLong", 20),
            ("vbUserDefinedType", 36),
            ("vbArray", 8192),
        ],
    );
    library.enumeration(
        "ColorConstants",
        &[
            ("vbBlack", 0),
            ("vbRed", 0xFF),
            ("vbGreen", 0xFF00),
            ("vbYellow", 0xFFFF),
            ("vbBlue", 0xFF_0000),
            ("vbMagenta", 0xFF_00FF),
            ("vbCyan", 0xFF_FF00),
            ("vbWhite", 0xFF_FFFF),
        ],
    );
    // The colors of the system are numbers of its list.
    const SYSTEM: i32 = i32::MIN;
    library.enumeration(
        "SystemColorConstants",
        &[
            ("vbScrollBars", SYSTEM),
            ("vbDesktop", SYSTEM + 1),
            ("vbActiveTitleBar", SYSTEM + 2),
            ("vbInactiveTitleBar", SYSTEM + 3),
            ("vbMenuBar", SYSTEM + 4),
            ("vbWindowBackground", SYSTEM + 5),
            ("vbWindowFrame", SYSTEM + 6),
            ("vbMenuText", SYSTEM + 7),
            ("vbWindowText", SYSTEM + 8),
            ("vbTitleBarText", SYSTEM + 9),
            ("vbActiveBorder", SYSTEM + 10),
            ("vbInactiveBorder", SYSTEM + 11),
            ("vbApplicationWorkspace", SYSTEM + 12),
            ("vbHighlight", SYSTEM + 13),
            ("vbHighlightText", SYSTEM + 14),
            ("vbButtonFace", SYSTEM + 15),
            ("vbButtonShadow", SYSTEM + 16),
            ("vbGrayText", SYSTEM + 17),
            ("vbButtonText", SYSTEM + 18),
            ("vbInactiveCaptionText", SYSTEM + 19),
            ("vb3DHighlight", SYSTEM + 20),
            ("vb3DDKShadow", SYSTEM + 21),
            ("vb3DLight", SYSTEM + 22),
            ("vbInfoText", SYSTEM + 23),
            ("vbInfoBackground", SYSTEM + 24),
        ],
    );
    let keys = [
        ("vbKeyLButton", 1),
        ("vbKeyRButton", 2),
        ("vbKeyCancel", 3),
        ("vbKeyMButton", 4),
        ("vbKeyBack", 8),
        ("vbKeyTab", 9),
        ("vbKeyClear", 12),
        ("vbKeyReturn", 13),
        ("vbKeyShift", 16),
        ("vbKeyControl", 17),
        ("vbKeyMenu", 18),
        ("vbKeyPause", 19),
        ("vbKeyCapital", 20),
        ("vbKeyEscape", 27),
        ("vbKeySpace", 32),
        ("vbKeyPageUp", 33),
        ("vbKeyPageDown", 34),
        ("vbKeyEnd", 35),
        ("vbKeyHome", 36),
        ("vbKeyLeft", 37),
        ("vbKeyUp", 38),
        ("vbKeyRight", 39),
        ("vbKeyDown", 40),
        ("vbKeySelect", 41),
        ("vbKeyPrint", 42),
        ("vbKeyExecute", 43),
        ("vbKeySnapshot", 44),
        ("vbKeyInsert", 45),
        ("vbKeyDelete", 46),
        ("vbKeyHelp", 47),
        ("vbKeyMultiply", 106),
        ("vbKeyAdd", 107),
        ("vbKeySeparator", 108),
        ("vbKeySubtract", 109),
        ("vbKeyDecimal", 110),
        ("vbKeyDivide", 111),
        ("vbKeyNumlock", 144),
        ("vbKeyScrollLock", 145),
    ];
    let digits = (0..10).map(|at| (format!("vbKey{at}"), 48 + at));
    let letters = (0..26).map(|at| (format!("vbKey{}", char::from(b'A' + at as u8)), 65 + at));
    let pad = (0..10).map(|at| (format!("vbKeyNumpad{at}"), 96 + at));
    let functions = (1..=16).map(|at| (format!("vbKeyF{at}"), 111 + at));
    let named: Vec<(String, i32)> = digits.chain(letters).chain(pad).chain(functions).collect();
    let mut all = keys.to_vec();
    all.extend(named.iter().map(|(name, value)| (name.as_str(), *value)));
    library.enumeration("KeyCodeConstants", &all);
    library.enumeration("ShiftConstants", &[("vbShiftMask", 1), ("vbCtrlMask", 2), ("vbAltMask", 4)]);

    for (name, text) in [
        ("vbBack", "\u{8}"),
        ("vbCr", "\r"),
        ("vbCrLf", "\r\n"),
        ("vbFormFeed", "\u{c}"),
        ("vbLf", "\n"),
        ("vbNewLine", "\r\n"),
        ("vbNullChar", "\0"),
        ("vbTab", "\t"),
        ("vbVerticalTab", "\u{b}"),
    ] {
        library.constant(name, text);
    }
    library.constant("vbNullString", Value::String(Text::default()));
    library.constant("vbObjectError", Value::Long(-2_147_221_504));
}
