//! Members of the application, workbooks and windows that few macros use, and collections that are
//! always empty here.

use crate::application::{self, Application};
use crate::excel::failed;
use crate::search::CellFormat;
use crate::values::list_from_1;
use crate::workbook::WorkbookObject;
use crate::{keep, Excel};
use ferroui_spreadsheet_core::edit::CUSTOM_LISTS;
use ferroui_visualbasic_runtime::{Call, CallKind, ClassBuilder, Fault, HostObject, Library, Object, Outcome, Value};

/// A collection that has nothing in it: what it would hold is not there in this application.
struct Nothing {
    excel: Excel,
    class: &'static str,
}

impl HostObject for Nothing {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", self.class)
    }
}

/// An object that only keeps settings.
struct Settings {
    excel: Excel,
    class: &'static str,
}

impl HostObject for Settings {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", self.class)
    }
}

type Kept = &'static [(&'static str, &'static str, i32)];

/// The classes of settings with their flags. The part before the dot keeps them apart.
const SETTINGS: [(&str, Kept); 8] = [
    (
        "AutoCorrect",
        &[
            ("AutoCorrect.AutoExpandListRange", "Boolean", 1),
            ("AutoCorrect.AutoFillFormulasInLists", "Boolean", 1),
            ("AutoCorrect.CapitalizeNamesOfDays", "Boolean", 1),
            ("AutoCorrect.CorrectCapsLock", "Boolean", 1),
            ("AutoCorrect.CorrectSentenceCap", "Boolean", 1),
            ("AutoCorrect.DisplayAutoCorrectOptions", "Boolean", 1),
            ("AutoCorrect.ReplaceText", "Boolean", 1),
            ("AutoCorrect.TwoInitialCapitals", "Boolean", 1),
        ],
    ),
    (
        "ErrorCheckingOptions",
        &[
            ("ErrorCheckingOptions.BackgroundChecking", "Boolean", 1),
            ("ErrorCheckingOptions.EmptyCellReferences", "Boolean", 0),
            ("ErrorCheckingOptions.EvaluateToError", "Boolean", 1),
            ("ErrorCheckingOptions.InconsistentFormula", "Boolean", 1),
            ("ErrorCheckingOptions.InconsistentTableFormula", "Boolean", 1),
            ("ErrorCheckingOptions.IndicatorColorIndex", "XlColorIndex", -4105),
            ("ErrorCheckingOptions.ListDataValidation", "Boolean", 1),
            ("ErrorCheckingOptions.NumberAsText", "Boolean", 1),
            ("ErrorCheckingOptions.OmittedCells", "Boolean", 1),
            ("ErrorCheckingOptions.TextDate", "Boolean", 1),
            ("ErrorCheckingOptions.UnlockedFormulaCells", "Boolean", 1),
        ],
    ),
    (
        "SpellingOptions",
        &[
            ("SpellingOptions.DictLang", "Long", 1033),
            ("SpellingOptions.IgnoreCaps", "Boolean", 1),
            ("SpellingOptions.IgnoreFileNames", "Boolean", 1),
            ("SpellingOptions.IgnoreMixedDigits", "Boolean", 1),
            ("SpellingOptions.SuggestMainOnly", "Boolean", 0),
            ("SpellingOptions.GermanPostReform", "Boolean", 1),
        ],
    ),
    ("AutoRecover", &[("AutoRecover.Enabled", "Boolean", 0), ("AutoRecover.Time", "Long", 10)]),
    (
        "MultiThreadedCalculation",
        &[
            ("MultiThreadedCalculation.Enabled", "Boolean", 1),
            ("MultiThreadedCalculation.ThreadCount", "Long", 1),
            ("MultiThreadedCalculation.ThreadMode", "XlThreadMode", 0),
        ],
    ),
    ("Speech", &[("Speech.Direction", "XlSpeakDirection", 0), ("Speech.SpeakCellOnEnter", "Boolean", 0)]),
    (
        "DefaultWebOptions",
        &[
            ("DefaultWebOptions.AllowPNG", "Boolean", 1),
            ("DefaultWebOptions.DownloadComponents", "Boolean", 0),
            ("DefaultWebOptions.Encoding", "MsoEncoding", 65001),
            ("DefaultWebOptions.OrganizeInFolder", "Boolean", 1),
            ("DefaultWebOptions.PixelsPerInch", "Long", 96),
            ("DefaultWebOptions.RelyOnCSS", "Boolean", 1),
            ("DefaultWebOptions.RelyOnVML", "Boolean", 0),
            ("DefaultWebOptions.UpdateLinksOnSave", "Boolean", 1),
            ("DefaultWebOptions.UseLongFileNames", "Boolean", 1),
        ],
    ),
    (
        "WebOptions",
        &[
            ("WebOptions.AllowPNG", "Boolean", 1),
            ("WebOptions.DownloadComponents", "Boolean", 0),
            ("WebOptions.Encoding", "MsoEncoding", 65001),
            ("WebOptions.OrganizeInFolder", "Boolean", 1),
            ("WebOptions.PixelsPerInch", "Long", 96),
            ("WebOptions.RelyOnCSS", "Boolean", 1),
            ("WebOptions.RelyOnVML", "Boolean", 0),
            ("WebOptions.UseLongFileNames", "Boolean", 1),
        ],
    ),
];

/// Empty collections of the application, of workbooks and of worksheets.
const OF_APPLICATION: [&str; 9] = [
    "AddIns",
    "AddIns2",
    "COMAddIns",
    "RecentFiles",
    "ProtectedViewWindows",
    "UsedObjects",
    "ODBCErrors",
    "OLEDBErrors",
    "Watches",
];
const OF_WORKBOOK: [&str; 7] =
    ["Connections", "Queries", "CustomViews", "XmlMaps", "XmlNamespaces", "CustomXMLParts", "PublishObjects"];
const OF_SHEET: [&str; 3] = ["OLEObjects", "QueryTables", "CustomProperties"];

/// Settings of the application without an effect here.
const KEPT: [(&str, &str, i32); 41] = [
    ("AlwaysUseClearType", "Boolean", 0),
    ("AutoFormatAsYouTypeReplaceHyperlinks", "Boolean", 1),
    ("AutoPercentEntry", "Boolean", 1),
    ("CalculationInterruptKey", "XlCalculationInterruptKey", 2),
    ("ChartDataPointTrack", "Boolean", 1),
    ("ConstrainNumeric", "Boolean", 0),
    ("ControlCharacters", "Boolean", 0),
    ("CursorMovement", "Long", 1),
    ("DataEntryMode", "Long", -4146),
    ("DefaultSheetDirection", "Long", -5003),
    ("DeferAsyncQueries", "Boolean", 0),
    ("DisplayDocumentActionTaskPane", "Boolean", 0),
    ("DisplayDocumentInformationPanel", "Boolean", 0),
    ("DisplayExcel4Menus", "Boolean", 0),
    ("DisplayNoteIndicator", "Boolean", 1),
    ("EnableMacroAnimations", "Boolean", 0),
    ("ExtendList", "Boolean", 1),
    ("FeatureInstall", "MsoFeatureInstall", 0),
    ("FileValidation", "MsoFileValidationMode", 0),
    ("FileValidationPivot", "XlFileValidationPivotMode", 0),
    ("FixedDecimal", "Boolean", 0),
    ("FixedDecimalPlaces", "Long", 2),
    ("FlashFill", "Boolean", 1),
    ("FlashFillMode", "Boolean", 0),
    ("FormulaBarHeight", "Long", 1),
    ("GenerateGetPivotData", "Boolean", 1),
    ("GenerateTableRefs", "XlGenerateTableRefs", 1),
    ("HighQualityModeForGraphics", "Boolean", 1),
    ("LargeOperationCellThousandCount", "Long", 33_554),
    ("MapPaperSize", "Boolean", 1),
    ("MeasurementUnit", "XlMeasurementUnits", 0),
    ("MergeInstances", "Boolean", 1),
    ("PromptForSummaryInfo", "Boolean", 0),
    ("RollZoom", "Boolean", 0),
    ("ShowChartTipNames", "Boolean", 1),
    ("ShowChartTipValues", "Boolean", 1),
    ("ShowMenuFloaties", "Boolean", 1),
    ("ShowQuickAnalysis", "Boolean", 1),
    ("ShowSelectionFloaties", "Boolean", 0),
    ("ShowStartupDialog", "Boolean", 1),
    ("ShowToolTips", "Boolean", 1),
];

/// The same of workbooks.
const KEPT_OF_BOOK: [(&str, &str, i32); 22] = [
    ("Workbook.AutoSaveOn", "Boolean", 0),
    ("Workbook.ChartDataPointTrack", "Boolean", 1),
    ("Workbook.CheckCompatibility", "Boolean", 0),
    ("Workbook.ConflictResolution", "XlSaveConflictResolution", 1),
    ("Workbook.ConnectionsDisabled", "Boolean", 0),
    ("Workbook.CreateBackup", "Boolean", 0),
    ("Workbook.DisplayDrawingObjects", "XlDisplayDrawingObjects", -4104),
    ("Workbook.DisplayInkComments", "Boolean", 1),
    ("Workbook.DoNotPromptForConvert", "Boolean", 0),
    ("Workbook.EnableAutoRecover", "Boolean", 1),
    ("Workbook.EnvelopeVisible", "Boolean", 0),
    ("Workbook.Final", "Boolean", 0),
    ("Workbook.ForceFullCalculation", "Boolean", 0),
    ("Workbook.InactiveListBorderVisible", "Boolean", 1),
    ("Workbook.KeepChangeHistory", "Boolean", 0),
    ("Workbook.ReadOnlyRecommended", "Boolean", 0),
    ("Workbook.RemovePersonalInformation", "Boolean", 0),
    ("Workbook.SaveLinkValues", "Boolean", 1),
    ("Workbook.ShowPivotChartActiveFields", "Boolean", 0),
    ("Workbook.ShowPivotTableFieldList", "Boolean", 1),
    ("Workbook.TemplateRemoveExtData", "Boolean", 0),
    ("Workbook.UpdateLinks", "XlUpdateLinks", 1),
];

/// The custom lists with those of macros behind them, in the order of their numbers.
pub(crate) fn custom_lists(excel: &Excel) -> Vec<Vec<String>> {
    let built_in = CUSTOM_LISTS.iter().map(|list| list.iter().map(|&item| item.to_owned()).collect());
    built_in.chain(excel.0.lists.borrow().iter().cloned()).collect()
}

fn texts(value: &Value) -> Outcome<Vec<String>> {
    let Value::Array(list) = value else { return Err(Fault::mismatch()) };
    let texts = list.to_vec().iter().map(Value::to_str).collect::<Outcome<Vec<_>>>()?;
    Ok(texts.into_iter().filter(|text| !text.is_empty()).collect())
}

fn add_list(call: &mut Call<'_>, excel: &Excel) -> Outcome<()> {
    let list = if let Value::Object(Some(_)) = call.argument(0) {
        let range = crate::range::range_argument(call, 0, excel)?;
        let (area, mut items) = (range.only()?, Vec::new());
        range
            .read_sheet(|_, sheet| sheet.cells.for_each_by_row(area, |_, view| items.push(view.value.to_value().to_string())))?;
        items.retain(|text: &String| !text.is_empty());
        items
    } else {
        texts(&call.plain(0)?)?
    };
    if list.is_empty() {
        return Err(Fault::argument());
    }
    if !custom_lists(excel).contains(&list) {
        excel.0.lists.borrow_mut().push(list);
    }
    Ok(())
}

fn nothing(excel: &Excel, class: &'static str) -> Value {
    Object::new(Nothing { excel: excel.clone(), class }).into()
}

fn settings(excel: &Excel, class: &'static str) -> Value {
    Object::new(Settings { excel: excel.clone(), class }).into()
}

/// Properties that give empty collections.
fn add_nothings<T: HostObject>(class: &mut ClassBuilder<'_, T>, names: &[&'static str], excel_of: fn(&T) -> &Excel) {
    for &name in names {
        class.member(CallKind::Get, format!("{name}([Index]) As Object"), move |call| {
            let object = call.this.clone().ok_or_else(|| Fault::error(91))?;
            let excel = excel_of(object.downcast::<T>().ok_or_else(|| Fault::error(438))?);
            if call.has(0) {
                return Err(Fault::error(9));
            }
            Ok(nothing(excel, name))
        });
    }
}

pub(crate) fn add_to_application(class: &mut ClassBuilder<'_, Application>) {
    keep(class, &KEPT, |call| {
        let object = call.this.clone().ok_or_else(|| Fault::error(91))?;
        Ok(object.downcast::<Application>().ok_or_else(|| Fault::error(438))?.0.clone())
    });
    add_nothings(class, &OF_APPLICATION, |this| &this.0);
    class
        .get("AutoCorrect As AutoCorrect", |_, this| Ok(settings(&this.0, "AutoCorrect")))
        .get("ErrorCheckingOptions As ErrorCheckingOptions", |_, this| Ok(settings(&this.0, "ErrorCheckingOptions")))
        .get("SpellingOptions As SpellingOptions", |_, this| Ok(settings(&this.0, "SpellingOptions")))
        .get("AutoRecover As AutoRecover", |_, this| Ok(settings(&this.0, "AutoRecover")))
        .get("MultiThreadedCalculation As MultiThreadedCalculation", |_, this| Ok(settings(&this.0, "MultiThreadedCalculation")))
        .get("Speech As Speech", |_, this| Ok(settings(&this.0, "Speech")))
        .get("DefaultWebOptions As DefaultWebOptions", |_, this| Ok(settings(&this.0, "DefaultWebOptions")))
        .get("FindFormat As CellFormat", |_, this| Ok(Object::new(CellFormat { excel: this.0.clone(), is_new: false }).into()))
        .get("ReplaceFormat As CellFormat", |_, this| Ok(Object::new(CellFormat { excel: this.0.clone(), is_new: true }).into()))
        .get("CustomListCount As Long", |_, this| Ok(Value::Long(custom_lists(&this.0).len() as i32)))
        .function("GetCustomListContents(ListNum As Long) As Variant", |call, this| {
            let number = usize::try_from(call.long(0)?).unwrap_or(0);
            let list = custom_lists(&this.0).into_iter().nth(number.wrapping_sub(1));
            Ok(list_from_1(list.ok_or_else(Fault::argument)?.into_iter().map(Value::text).collect()))
        })
        .function("GetCustomListNum(ListArray) As Long", |call, this| {
            let wanted = texts(&call.plain(0)?)?;
            let is_same = |list: &Vec<String>| {
                list.len() == wanted.len()
                    && list.iter().zip(&wanted).all(|(own, text)| own.to_lowercase() == text.to_lowercase())
            };
            let at = custom_lists(&this.0).iter().position(is_same);
            at.map(|at| Value::Long(at as i32 + 1)).ok_or_else(|| failed("There is no such custom list."))
        })
        .method("AddCustomList(ListArray As Any, [ByRow])", |call, this| add_list(call, &this.0))
        .method("DeleteCustomList(ListNum As Long)", |call, this| {
            let at = usize::try_from(call.long(0)?).ok().and_then(|number| number.checked_sub(CUSTOM_LISTS.len() + 1));
            let mut lists = this.0 .0.lists.borrow_mut();
            match at.filter(|at| *at < lists.len()) {
                Some(at) => {
                    lists.remove(at);
                    Ok(())
                }
                None => Err(failed("Method 'DeleteCustomList' of object '_Application' failed")),
            }
        })
        .function("CheckSpelling(Word As String, [CustomDictionary], [IgnoreUppercase]) As Boolean", |call, this| {
            let word = call.string(0)?;
            let is_ignored = call.flag_or(2, false)? && word.to_uppercase() == word;
            Ok(Value::Boolean(is_ignored || this.0 .0.host.is_spelled(&word)))
        })
        .method("Help([HelpFile], [HelpContextID])", |_, _| Ok(()))
        .method("CheckAbort([KeepAbort])", |_, _| Ok(()))
        .get("ActivePrinter As String", |_, _| Ok(Value::text("")))
        .set("ActivePrinter(Value As String)", |_, _| Ok(()))
        .get("AltStartupPath As String", |_, _| Ok(Value::text("")))
        .set("AltStartupPath(Value As String)", |_, _| Ok(()))
        .get("StartupPath As String", |_, _| Ok(Value::text("")))
        .get("TemplatesPath As String", |_, _| Ok(Value::text("")))
        .get("LibraryPath As String", |_, _| Ok(Value::text("")))
        .get("UserLibraryPath As String", |_, _| Ok(Value::text("")))
        .get("NetworkTemplatesPath As String", |_, _| Ok(Value::text("")))
        .get("OrganizationName As String", |_, _| Ok(Value::text("")))
        .get("ProductCode As String", |_, _| Ok(Value::text("{00000000-0000-0000-0000-000000000000}")))
        .get("CalculationVersion As Long", |_, _| Ok(Value::Long(191_029)))
        .get("Hinstance As Long", |_, _| Ok(Value::Long(0)))
        .get("HinstancePtr As Variant", |_, _| Ok(Value::LongLong(0)))
        .get("IsSandboxed As Boolean", |_, _| Ok(Value::FALSE))
        .get("MathCoprocessorAvailable As Boolean", |_, _| Ok(Value::TRUE))
        .get("MouseAvailable As Boolean", |_, _| Ok(Value::TRUE))
        .get("CanPlaySounds As Boolean", |_, _| Ok(Value::FALSE))
        .get("CanRecordSounds As Boolean", |_, _| Ok(Value::FALSE))
        .get("ArbitraryXMLSupportAvailable As Boolean", |_, _| Ok(Value::FALSE));
}

pub(crate) fn add_to_workbook(class: &mut ClassBuilder<'_, WorkbookObject>) {
    fn link_at(call: &mut Call<'_>, this: &WorkbookObject) -> Outcome<usize> {
        let name = call.string(0)?;
        let at = this.excel.read(&this.book, |workbook| {
            workbook.external.iter().position(|own| {
                let target = own.shown_target();
                target.eq_ignore_ascii_case(&name) || target.ends_with(&*name)
            })
        })?;
        at.ok_or_else(|| failed("There is no such link."))
    }
    keep(class, &KEPT_OF_BOOK, |call| {
        let object = call.this.clone().ok_or_else(|| Fault::error(91))?;
        Ok(object.downcast::<WorkbookObject>().ok_or_else(|| Fault::error(438))?.excel.clone())
    });
    add_nothings(class, &OF_WORKBOOK, |this| &this.excel);
    class
        .get("WebOptions As WebOptions", |_, this| Ok(settings(&this.excel, "WebOptions")))
        .get("CommandBars As Object", |call, this| {
            call.machine.invoke(&application::object(&this.excel), "commandbars", CallKind::Get, &[])
        })
        .get("CalculationVersion As Long", |_, _| Ok(Value::Long(191_029)))
        .get("AccuracyVersion As Long", |_, _| Ok(Value::Long(0)))
        .get("CaseSensitive As Boolean", |_, _| Ok(Value::FALSE))
        .get("UseWholeCellCriteria As Boolean", |_, _| Ok(Value::TRUE))
        .get("UseWildcards As Boolean", |_, _| Ok(Value::TRUE))
        .get("Excel8CompatibilityMode As Boolean", |_, _| Ok(Value::FALSE))
        .get("IsInplace As Boolean", |_, _| Ok(Value::FALSE))
        .get("MultiUserEditing As Boolean", |_, _| Ok(Value::FALSE))
        .get("VBASigned As Boolean", |_, _| Ok(Value::FALSE))
        .get("WriteReserved As Boolean", |_, _| Ok(Value::FALSE))
        .get("WriteReservedBy As String", |_, _| Ok(Value::text("")))
        .get("RevisionNumber As Long", |_, _| Ok(Value::Long(0)))
        .function("LinkInfo(Name As String, LinkInfo As XlLinkInfo, [Type], [EditionRef]) As Variant", |call, this| {
            link_at(call, this)?;
            // The values of a link are those of the file until it is read again: an old link.
            Ok(Value::Long(if call.long(1)? == 3 { 3 } else { 1 }))
        })
        .method("ChangeLink(Name As String, NewName As String, [Type As XlLinkType])", |call, this| {
            let (at, new) = (link_at(call, this)?, call.string(1)?);
            this.excel.write(&this.book, |workbook| workbook.change_link(at, &new))
        })
        .method("UpdateLink([Name], [Type])", |call, this| {
            let wanted = if call.has(0) { vec![link_at(call, this)?] } else { Vec::new() };
            let targets: Vec<String> =
                this.excel.read(&this.book, |workbook| workbook.external.iter().map(|own| own.shown_target()).collect())?;
            for (at, target) in targets.iter().enumerate().filter(|(at, _)| wanted.is_empty() || wanted.contains(at)) {
                let name = target.rsplit(['/', '\\']).next().unwrap_or(target);
                let books = this.excel.0.host.books();
                let Some(other) = books.into_iter().find(|book| book.name().eq_ignore_ascii_case(name)) else {
                    return Err(failed(format!("'{name}' is not open. Open it to update the link.")));
                };
                this.excel.settled(call.machine, &other, |_| ())?;
                let from = this.excel.read(&other, Clone::clone)?;
                this.excel.write(&this.book, |workbook| workbook.update_link(at, &from))?;
            }
            Ok(())
        })
        .method("BreakLink(Name As String, Type As XlLinkType)", |call, this| {
            let at = link_at(call, this)?;
            this.excel.settled(call.machine, &this.book, |_| ())?;
            this.excel.change(&this.book, |workbook| workbook.break_link(at))
        })
        .method("RunAutoMacros(Which As XlRunAutoMacro)", |call, _| {
            let name = match call.long(0)? {
                1 => "Auto_Open",
                2 => "Auto_Close",
                3 => "Auto_Activate",
                4 => "Auto_Deactivate",
                _ => return Err(Fault::argument()),
            };
            match call.machine.plan_named(name, Vec::new()) {
                Some(planned) => Err(Fault::after(vec![planned], |_, _| Ok(Value::Empty))),
                None => Ok(()),
            }
        });
}

pub(crate) fn add_to_sheet(class: &mut ClassBuilder<'_, crate::sheets::SheetObject>) {
    add_nothings(class, &OF_SHEET, |this| &this.place.excel);
    keep(
        class,
        &[
            ("Worksheet.EnableAutoFilter", "Boolean", 0),
            ("Worksheet.EnableCalculation", "Boolean", 1),
            ("Worksheet.EnableFormatConditionsCalculation", "Boolean", 1),
            ("Worksheet.EnableOutlining", "Boolean", 0),
            ("Worksheet.EnablePivotTable", "Boolean", 0),
            ("Worksheet.DisplayPageBreaks", "Boolean", 0),
            ("Worksheet.EnableSelection", "XlEnableSelection", 0),
            ("Worksheet.TransitionExpEval", "Boolean", 0),
            ("Worksheet.TransitionFormEntry", "Boolean", 0),
        ],
        |call| {
            let object = call.this.clone().ok_or_else(|| Fault::error(91))?;
            Ok(object.downcast::<crate::sheets::SheetObject>().ok_or_else(|| Fault::error(438))?.place.excel.clone())
        },
    );
}

fn replacements(call: &mut Call<'_>, this: &Settings) -> Outcome {
    let list = this.excel.0.replacements.borrow();
    if call.has(0) {
        let at = usize::try_from(call.long(0)? - 1).ok();
        let (what, new) = at.and_then(|at| list.get(at)).ok_or_else(|| Fault::error(9))?;
        return Ok(list_from_1(vec![Value::text(what.clone()), Value::text(new.clone())]));
    }
    let text = |row: usize, column: usize| if column == 0 { &list[row].0 } else { &list[row].1 };
    let table = ferroui_visualbasic_runtime::Array::table(list.len(), 2, |row, column| Value::text(text(row, column).clone()));
    Ok(Value::Array(std::rc::Rc::new(table)))
}

pub(crate) fn add(library: &mut Library) {
    for (name, list) in SETTINGS {
        library.class::<Settings>(name, |class| {
            crate::common(class, |this| &this.excel, |this| application::object(&this.excel));
            keep(class, list, |call| {
                let object = call.this.clone().ok_or_else(|| Fault::error(91))?;
                Ok(object.downcast::<Settings>().ok_or_else(|| Fault::error(438))?.excel.clone())
            });
            match name {
                "AutoCorrect" => {
                    class
                        .function("AddReplacement(What As String, Replacement As String) As Variant", |call, this| {
                            let (what, new) = (call.string(0)?, call.string(1)?);
                            let mut list = this.excel.0.replacements.borrow_mut();
                            list.retain(|(known, _)| *known != what);
                            list.push((what, new));
                            list.sort();
                            Ok(Value::TRUE)
                        })
                        .function("DeleteReplacement(What As String) As Variant", |call, this| {
                            let what = call.string(0)?;
                            let mut list = this.excel.0.replacements.borrow_mut();
                            let count = list.len();
                            list.retain(|(known, _)| *known != what);
                            if list.len() == count {
                                return Err(failed("DeleteReplacement method of AutoCorrect class failed"));
                            }
                            Ok(Value::TRUE)
                        })
                        .get("ReplacementList([Index]) As Variant", replacements);
                }
                "Speech" => {
                    class.method("Speak(Text As String, [SpeakAsync], [SpeakXML], [Purge])", |call, this| {
                        this.excel.0.host.speak(&call.string(0)?);
                        Ok(())
                    });
                }
                "AutoRecover" => {
                    class.get("Path As String", |_, _| Ok(Value::text(""))).set("Path(Value As String)", |_, _| Ok(()));
                }
                "DefaultWebOptions" | "WebOptions" => {
                    class.get("FolderSuffix As String", |_, _| Ok(Value::text("_files")));
                }
                _ => {}
            }
        });
    }
    for name in OF_APPLICATION.into_iter().chain(OF_WORKBOOK).chain(OF_SHEET) {
        library.class::<Nothing>(name, |class| {
            crate::common(class, |this| &this.excel, |this| application::object(&this.excel));
            class
                .get("Count As Long", |_, _| Ok(Value::Long(0)))
                .get("Item(Index) As Object", |_, _| Err(Fault::error(9)))
                .is_default()
                .items(|_, _| Ok(crate::listed(Vec::new())));
        });
    }
}
