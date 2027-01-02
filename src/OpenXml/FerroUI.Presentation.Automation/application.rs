//! `Application`

use crate::place::DeckPlace;
use crate::powerpoint::failed;
use crate::{common, details, flag, keep, presentations, project, show, state, windows, Member, PowerPoint};
use ferroui_visualbasic_host::drawing::{smart_art_colors, smart_art_layouts, smart_art_styles};
use ferroui_visualbasic_host::{parse_macro_name, FileDialog};
use ferroui_visualbasic_runtime::{Call, CallKind, Connections, Fault, HostObject, Library, Object, Outcome, Value};
use std::any::Any;

pub(crate) struct Application(PowerPoint);

impl HostObject for Application {
    fn class(&self) -> (&'static str, &'static str) {
        (crate::LIBRARY, "Application")
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        (other as &dyn Any).is::<Self>()
    }

    fn connections(&self) -> Option<&Connections> {
        Some(&self.0 .0.connections)
    }
}

impl Member for Application {
    fn app(&self) -> &PowerPoint {
        &self.0
    }

    fn parent(&self) -> Object {
        object(&self.0)
    }
}

/// The object of the application.
pub(crate) fn object(app: &PowerPoint) -> Object {
    Object::new(Application(app.clone()))
}

fn cannot_run(name: &str) -> Fault {
    failed(format_args!("Application.Run : Invalid request.  Sub or function not defined: {name}"))
}

impl Application {
    fn active(&self) -> Outcome<DeckPlace> {
        self.0.active_deck()
    }

    /// `Run(MacroName, Arguments…)`
    fn run(&self, call: &mut Call<'_>) -> Outcome {
        let arguments: Vec<Value> = call.list(1).to_vec();
        let name = parse_macro_name(&call.string(0)?);
        let arguments = if arguments.is_empty() { name.arguments } else { arguments };
        let decks = self.0.host().decks();
        let other = match &name.document {
            Some(document) => {
                let found = decks.iter().find(|deck| deck.name().eq_ignore_ascii_case(document));
                Some(found.ok_or_else(|| cannot_run(&name.name))?.clone())
            }
            None => None,
        };
        let home = project::home_of(call.machine).map(|deck| deck.id());
        if other.as_ref().is_none_or(|deck| Some(deck.id()) == home) {
            if let Some(planned) = call.machine.plan_named(&name.name, arguments.clone()) {
                return Err(Fault::after(vec![planned], |_, mut finished| {
                    Ok(finished.pop().map(|last| last.result).unwrap_or_default())
                }));
            }
        }
        // A macro of another presentation runs at once.
        for deck in other.map_or(decks, |deck| vec![deck]).iter().filter(|deck| Some(deck.id()) != home) {
            let Some(macros) = deck.macros() else { continue };
            if macros.compilation().program.procedure_named(&name.name).is_some() {
                return macros.call_function(&name.name, arguments);
            }
        }
        Err(cannot_run(&name.name))
    }
}

/// The events with what the procedures for them get.
const EVENTS: [&str; 25] = [
    "AfterNewPresentation(ByVal Pres As Presentation)",
    "AfterPresentationOpen(ByVal Pres As Presentation)",
    "AfterShapeSizeChange(ByVal shp As Shape)",
    "ColorSchemeChanged(ByVal SldRange As SlideRange)",
    "NewPresentation(ByVal Pres As Presentation)",
    "PresentationBeforeClose(ByVal Pres As Presentation, Cancel As Boolean)",
    "PresentationBeforeSave(ByVal Pres As Presentation, Cancel As Boolean)",
    "PresentationClose(ByVal Pres As Presentation)",
    "PresentationCloseFinal(ByVal Pres As Presentation)",
    "PresentationNewSlide(ByVal Sld As Slide)",
    "PresentationOpen(ByVal Pres As Presentation)",
    "PresentationPrint(ByVal Pres As Presentation)",
    "PresentationSave(ByVal Pres As Presentation)",
    "SlideSelectionChanged(ByVal SldRange As SlideRange)",
    "SlideShowBegin(ByVal Wn As SlideShowWindow)",
    "SlideShowEnd(ByVal Pres As Presentation)",
    "SlideShowNextBuild(ByVal Wn As SlideShowWindow)",
    "SlideShowNextClick(ByVal Wn As SlideShowWindow, ByVal nEffect As Effect)",
    "SlideShowNextSlide(ByVal Wn As SlideShowWindow)",
    "SlideShowOnNext(ByVal Wn As SlideShowWindow)",
    "SlideShowOnPrevious(ByVal Wn As SlideShowWindow)",
    "WindowActivate(ByVal Pres As Presentation, ByVal Wn As DocumentWindow)",
    "WindowBeforeDoubleClick(ByVal Sel As Selection, Cancel As Boolean)",
    "WindowBeforeRightClick(ByVal Sel As Selection, Cancel As Boolean)",
    "WindowDeactivate(ByVal Pres As Presentation, ByVal Wn As DocumentWindow)",
];

pub(crate) fn add(library: &mut Library) {
    library.class::<Application>("Application", |class| {
        common(class);
        EVENTS.iter().for_each(|event| {
            class.event(event);
        });
        class
            .event("WindowSelectionChange(ByVal Sel As Selection)")
            .is_global()
            .get("Name As String", |_, _| Ok(Value::text("Microsoft PowerPoint")))
            .is_default()
            .get("Version As String", |_, _| Ok(Value::text("16.0")))
            .get("Build As String", |_, _| Ok(Value::text("16.0.17000")))
            .get("ProductCode As String", |_, _| Ok(Value::text("{90160000-000F-0000-1000-0000000FF1CE}")))
            .get("OperatingSystem As String", |_, _| {
                let name = if cfg!(target_os = "macos") { "Macintosh (64-bit) 14.0" } else { "Windows (64-bit) NT 10.00" };
                Ok(Value::text(name))
            })
            .get("Path As String", |_, _| Ok(Value::text("")))
            .get("Caption As String", |_, this| {
                Ok(Value::text(this.0.appearance().caption.unwrap_or_else(|| "PowerPoint".into())))
            })
            .set("Caption(Value As String)", |call, this| {
                let text = call.string(0)?;
                this.0.change_appearance(|own| own.caption = Some(text).filter(|text| !text.is_empty()));
                Ok(())
            })
            .get("Visible As MsoTriState", |_, _| Ok(state(true)))
            .set("Visible(Value As MsoTriState)", |call, _| {
                // PowerPoint shows its window and refuses to hide it.
                match flag(call, 0, || Ok(true))? {
                    true => Ok(()),
                    false => Err(failed("Hiding the application window is not allowed.")),
                }
            })
            .get("DisplayAlerts As PpAlertLevel", |_, this| {
                Ok(Value::Long(if this.0 .0.shows_alerts.get() { 2 } else { 1 }))
            })
            .set("DisplayAlerts(Value As PpAlertLevel)", |call, this| {
                this.0 .0.shows_alerts.set(call.long(0)? != 1);
                Ok(())
            })
            .get("Presentations As Presentations", |_, this| Ok(presentations::all(&this.0).into()))
            .get("ActivePresentation As Presentation", |_, this| Ok(presentations::object(&this.active()?).into()))
            .get("Windows As DocumentWindows", |_, this| Ok(windows::all(&this.0, None).into()))
            .get("ActiveWindow As DocumentWindow", |_, this| {
                let place = this.active()?;
                if !place.deck.has_window() {
                    return Err(failed(
                        "Application (unknown member) : Invalid request.  There is no currently active document window.",
                    ));
                }
                Ok(windows::window(&place).into())
            })
            .get("SlideShowWindows As SlideShowWindows", |_, this| Ok(show::all(&this.0).into()))
            .get("Active As MsoTriState", |_, _| Ok(state(true)))
            .method("Activate", |_, _| Ok(()))
            .function("Run(MacroName As String, ParamArray safeArrayOfParams) As Variant", |call, this| this.run(call))
            .method("Quit", |_, this| {
                this.0.host().quit();
                Ok(())
            })
            .method("StartNewUndoEntry", |_, this| {
                this.0.end_steps();
                Ok(())
            })
            .method("Help([HelpFile As String], [ContextID As Long])", |_, _| Ok(()))
            .get("SmartArtLayouts As SmartArtLayouts", |_, this| Ok(smart_art_layouts(object(&this.0)).into()))
            .get("SmartArtQuickStyles As SmartArtQuickStyles", |_, this| Ok(smart_art_styles(object(&this.0)).into()))
            .get("SmartArtColors As SmartArtColors", |_, this| Ok(smart_art_colors(object(&this.0)).into()))
            .get("CommandBars As CommandBars", |_, this| Ok(Object::new(this.0 .0.bars.clone()).into()))
            .get("FileDialog(Type As MsoFileDialogType) As FileDialog", |call, _| {
                Ok(FileDialog::object(call.long(0)?)?.into())
            })
            .get("IsSandboxed As Boolean", |_, _| Ok(Value::FALSE))
            .get("Options As Options", |_, this| Ok(Object::new(Options(this.0.clone())).into()));
        for (name, what) in [("AddIns", "AddIns"), ("COMAddIns", "COMAddIns"), ("ProtectedViewWindows", "ProtectedViewWindows")] {
            class.member(CallKind::Get, format!("{name} As Object"), move |call| {
                Ok(details::empty_list(crate::this::<Application>(call)?.app(), what).into())
            });
        }
        keep(
            class,
            &[
                ("Left", "Single", 0),
                ("Top", "Single", 0),
                ("Width", "Single", 960),
                ("Height", "Single", 540),
                ("WindowState", "PpWindowState", 3),
                ("ShowWindowsInTaskbar", "MsoTriState", -1),
                ("ShowStartupDialog", "MsoTriState", -1),
                ("FeatureInstall", "MsoFeatureInstall", 0),
                ("DisplayGridLines", "MsoTriState", 0),
                ("DisplayGuides", "MsoTriState", 0),
                ("AutomationSecurity", "MsoAutomationSecurity", 1),
                ("ChartDataPointTrack", "Boolean", 1),
                ("DisplayDocumentInformationPanel", "Boolean", 0),
            ],
        );
    });
    library.class::<Options>("Options", |class| {
        common(class);
        keep(class, &[("DisplayPasteOptions", "MsoTriState", -1)]);
    });
    details::add_empty_list(library, &["AddIns", "COMAddIns", "ProtectedViewWindows"]);
}

struct Options(PowerPoint);
crate::host_object!(Options, "Options");

impl Member for Options {
    fn app(&self) -> &PowerPoint {
        &self.0
    }

    fn parent(&self) -> Object {
        object(&self.0)
    }
}
