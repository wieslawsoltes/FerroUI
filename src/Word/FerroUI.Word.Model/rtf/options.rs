//! Words that stand for a setting of the document, most of them one of its layout.

use crate::settings::ProtectionKind;

/// A word and the setting it stands for.
pub(super) struct DocumentOption {
    pub word: &'static str,
    pub setting: &'static str,
    /// The word says that the setting is off. Only files of Word have all of these words, so one
    /// that is missing tells nothing in files of other programs.
    pub is_off: bool,
    /// The setting is one of those in `w:compat`.
    pub is_old_layout: bool,
}

const fn on(word: &'static str, setting: &'static str) -> DocumentOption {
    DocumentOption {
        word,
        setting,
        is_off: false,
        is_old_layout: false,
    }
}

const fn off(word: &'static str, setting: &'static str) -> DocumentOption {
    DocumentOption {
        is_off: true,
        ..on(word, setting)
    }
}

const fn old(option: DocumentOption) -> DocumentOption {
    DocumentOption {
        is_old_layout: true,
        ..option
    }
}

/// All words, in the order in which a document has its settings.
pub(super) const OPTIONS: [DocumentOption; 54] = [
    on("rempersonalinfo", "removePersonalInformation"),
    on("margmirror", "mirrorMargins"),
    on("pgbrdrsnap", "alignBordersAndEdges"),
    off("pgbrdrhead", "bordersDoNotSurroundHeader"),
    off("pgbrdrfoot", "bordersDoNotSurroundFooter"),
    on("gutterprl", "gutterAtTop"),
    on("linkstyles", "linkStyles"),
    on("revisions", "trackRevisions"),
    on("hyphauto", "autoHyphenation"),
    on("facingp", "evenAndOddHeaders"),
    on("bookfoldrev", "bookFoldRevPrinting"),
    on("bookfold", "bookFoldPrinting"),
    on("twoonone", "printTwoOnOne"),
    on("fracwidth", "printFractionalCharacterWidth"),
    old(on("notabind", "noTabHangInd")),
    old(on("nocolbal", "noColumnBalance")),
    old(off("dntblnsbdb", "balanceSingleByteDoubleByteWidth")),
    old(off("nospaceforul", "spaceForUL")),
    old(off("noultrlspc", "ulTrailSpace")),
    old(off("noxlattoyen", "doNotLeaveBackslashAlone")),
    old(off("expshrtn", "doNotExpandShiftReturn")),
    old(on("subfontbysize", "subFontBySize")),
    old(on("lytprtmet", "usePrinterMetrics")),
    old(off("ftnlytwnine", "footnoteLayoutLikeWW8")),
    old(off("splytwnine", "shapeLayoutLikeWW8")),
    old(off("alntblind", "alignTablesRowByRow")),
    old(off("useltbaln", "forgetLastTabAlignment")),
    old(off("nolnhtadjtbl", "adjustLineHeightInTable")),
    old(off("htmautsp", "doNotUseHTMLParagraphAutoSpacing")),
    old(off("lytcalctblwd", "layoutRawTableWidth")),
    old(off("lyttblrtgr", "layoutTableRowsApart")),
    old(off("lnbrkrule", "useWord97LineBreakRules")),
    old(off("nobrkwrptbl", "doNotBreakWrappedTables")),
    old(off("snaptogridincell", "doNotSnapToGridInCell")),
    old(off("allowfieldendsel", "selectFldWithFirstOrLastChar")),
    old(off("wrppunct", "doNotWrapTextWithPunct")),
    old(off("asianbrkrule", "doNotUseEastAsianBreakRules")),
    old(off("newtblstyruls", "useWord2002TableStyleRules")),
    old(off("nogrowautofit", "growAutofit")),
    old(on("usenormstyforlist", "useNormalStyleForList")),
    old(on("noindnmbrts", "doNotUseIndentAsNumberingTabStop")),
    old(on("felnbrelev", "useAltKinsokuLineBreakRules")),
    old(on("nocxsptable", "allowSpaceOfSameStyleInTable")),
    old(on("indrlsweleven", "doNotSuppressIndentation")),
    old(on("noafcnsttbl", "doNotAutofitConstrainedTables")),
    old(on("afelev", "autofitToFirstFixedWidthCell")),
    old(on("utinl", "underlineTabInNumList")),
    old(on("hwelev", "displayHangulFixedWidth")),
    old(on("spltpgpar", "splitPgBreakAndParaMark")),
    old(on("notcvasp", "doNotVertAlignCellWithSp")),
    old(on("notbrkcnstfrctbl", "doNotBreakConstrainedForcedTable")),
    old(on("notvatxbx", "doNotVertAlignInTxbx")),
    old(on("krnprsnet", "useAnsiKerningPairs")),
    old(on("cachedcolbal", "cachedColBalance")),
];

/// The kinds of protection: the number newer programs write, and the word of older ones.
pub(super) const PROTECTIONS: [(ProtectionKind, &str); 4] = [
    (ProtectionKind::TrackedChanges, "revprot"),
    (ProtectionKind::Comments, "annotprot"),
    (ProtectionKind::Forms, "formprot"),
    (ProtectionKind::ReadOnly, "readprot"),
];
