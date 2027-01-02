//! `Presentations` and `Presentation`

use crate::host::{OpenRequest, PrintRequest, SaveRequest, VideoRequest};
use crate::place::{DeckPlace, SheetKey};
use crate::powerpoint::failed;
use crate::{
    application, common, count, details, emu, flag, host_object, keep, listed, masters, place_of, points, show, slides,
    state, windows, Deck, Member, PowerPoint,
};
use ferroui_presentation::model::{PasteLook, Presentation, SizeMode, ThemeFile};
use ferroui_visualbasic_host::DocumentProperties;
use ferroui_visualbasic_runtime::{Call, Fault, Library, Machine, Object, Outcome, Value};
use std::rc::Rc;

/// `Presentations`
struct Presentations(PowerPoint);
host_object!(Presentations, "Presentations");

impl Member for Presentations {
    fn app(&self) -> &PowerPoint {
        &self.0
    }

    fn parent(&self) -> Object {
        application::object(&self.0)
    }
}

/// `Presentation`
pub(crate) struct PresentationObject(pub DeckPlace);
host_object!(PresentationObject, "Presentation", |this, other| this.0.is(&other.0));

impl Member for PresentationObject {
    fn app(&self) -> &PowerPoint {
        &self.0.app
    }

    fn parent(&self) -> Object {
        all(&self.0.app)
    }
}

/// `PageSetup`
struct PageSetup(DeckPlace);
host_object!(PageSetup, "PageSetup");

impl Member for PageSetup {
    fn app(&self) -> &PowerPoint {
        &self.0.app
    }

    fn parent(&self) -> Object {
        object(&self.0)
    }
}

pub(crate) fn all(app: &PowerPoint) -> Object {
    Object::new(Presentations(app.clone()))
}

pub(crate) fn object(place: &DeckPlace) -> Object {
    Object::new(PresentationObject(place.clone()))
}

/// Reads a file that a macro names.
pub(crate) fn read_file(machine: &Machine, path: &str) -> Outcome<Vec<u8>> {
    let files = machine.environment().files().ok_or_else(|| Fault::error(70))?;
    files.read(path)
}

/// Reads the presentation of a file that a macro names.
pub(crate) fn read_presentation(machine: &Machine, path: &str) -> Outcome<Presentation> {
    Presentation::open(read_file(machine, path)?).map_err(failed)
}

/// The sizes of slides by the numbers of `PpSlideSizeType`, in points.
const SIZES: [(i32, f64, f64); 13] = [
    (1, 720.0, 540.0),
    (2, 720.0, 540.0),
    (3, 780.0, 540.0),
    (4, 810.0, 540.0),
    (5, 720.0, 540.0),
    (6, 576.0, 72.0),
    (8, 959.24, 719.24),
    (9, 1007.72, 755.79),
    (10, 852.94, 639.68),
    (11, 564.05, 423.04),
    (12, 877.04, 657.78),
    (13, 580.96, 435.72),
    (15, 720.0, 405.0),
];

impl Presentations {
    fn places(&self) -> Vec<DeckPlace> {
        let place = |deck: Rc<dyn Deck>| DeckPlace { app: self.0.clone(), deck };
        self.0.host().decks().into_iter().map(place).collect()
    }

    fn add(&self, call: &mut Call<'_>) -> Outcome {
        let has_window = call.flag_or(0, true)?;
        let deck = self.0.host().create_deck(has_window).map_err(failed)?;
        let new: Value = object(&DeckPlace { app: self.0.clone(), deck }).into();
        for event in ["NewPresentation", "AfterNewPresentation"] {
            self.0.raise(call.machine, event, std::slice::from_ref(&new));
        }
        Ok(new)
    }

    fn open(&self, call: &mut Call<'_>) -> Outcome {
        let request = OpenRequest {
            path: call.string(0)?,
            is_read_only: call.flag_or(1, false)?,
            is_untitled: call.flag_or(2, false)?,
            has_no_window: !call.flag_or(3, true)?,
        };
        let deck = self.0.host().open_deck(&request).map_err(|error| {
            let path = &request.path;
            failed(format_args!("Presentations (unknown member) : PowerPoint could not open the file {path}. {error}"))
        })?;
        let new: Value = object(&DeckPlace { app: self.0.clone(), deck }).into();
        for event in ["PresentationOpen", "AfterPresentationOpen"] {
            self.0.raise(call.machine, event, std::slice::from_ref(&new));
        }
        Ok(new)
    }
}

impl PresentationObject {
    fn path(&self) -> String {
        let (folder, name) = (self.0.deck.folder(), self.0.deck.name());
        if folder.is_empty() {
            return name;
        }
        let separator = if folder.contains('/') || folder.starts_with("http") { '/' } else { '\\' };
        format!("{folder}{separator}{name}")
    }

    fn save(&self, call: &mut Call<'_>, request: SaveRequest) -> Outcome {
        let (place, this) = (self.0.clone(), Value::from(object(&self.0)));
        let arguments = [this.clone()];
        self.0.app.ask(call.machine, "PresentationBeforeSave", &arguments, move |machine| {
            place.deck.save(&request).map_err(failed)?;
            place.app.raise(machine, "PresentationSave", &[this]);
            Ok(Value::Empty)
        })
    }

    fn close(&self, call: &mut Call<'_>) -> Outcome {
        let (place, this) = (self.0.clone(), Value::from(object(&self.0)));
        let arguments = [this.clone()];
        self.0.app.ask(call.machine, "PresentationBeforeClose", &arguments, move |machine| {
            for event in ["PresentationClose", "PresentationCloseFinal"] {
                place.app.raise(machine, event, std::slice::from_ref(&this));
            }
            place.app.forget(place.deck.id());
            place.deck.close().map_err(failed)?;
            Ok(Value::Empty)
        })
    }

    /// Takes the look of a file: a theme, a template or another presentation.
    fn apply_look(&self, machine: &Machine, path: &str) -> Outcome<()> {
        apply_look(&self.0, machine, path, None)
    }

    /// The slides of an argument with the first and the one with the last of them.
    fn slides_between(&self, call: &mut Call<'_>, at: usize) -> Outcome<Vec<usize>> {
        let all = self.0.slide_count()?;
        let (first, last) = (call.long_or(at, 1)?, call.long_or(at + 1, all as i32)?);
        let first = usize::try_from(first - 1).unwrap_or(0);
        let last = usize::try_from(last).unwrap_or(0).min(all);
        Ok((first..last.max(first)).collect())
    }

    fn print(&self, call: &mut Call<'_>) -> Outcome<()> {
        let choice = details::print_choice(&self.0)?;
        let mut slides = choice.slides;
        if call.has(0) || call.has(1) {
            slides = self.slides_between(call, 0)?;
        }
        if !choice.with_hidden {
            self.0.read(|document| slides.retain(|slide| !document.slide(*slide).is_hidden()))?;
        }
        let request = PrintRequest {
            slides,
            path: call.optional_text(2)?.map(|text| text.to_str()),
            copies: u32::try_from(call.long_or(3, choice.copies)?).unwrap_or(1).max(1),
            is_collated: call.flag_or(4, choice.is_collated)?,
            output: choice.output,
        };
        self.0.deck.print(&request).map_err(failed)?;
        self.0.app.raise(call.machine, "PresentationPrint", &[object(&self.0).into()]);
        Ok(())
    }
}

/// The arguments of `SaveAs`: a file, which gets the extension of its kind when it has none, and its
/// kind.
fn save_request(call: &mut Call<'_>, is_copy: bool) -> Outcome<SaveRequest> {
    let (mut path, format) = (call.string(0)?, call.has(1).then(|| call.long(1)).transpose()?);
    let mut request = SaveRequest { path: None, format, is_copy };
    let name = &path[path.rfind(['/', '\\']).map_or(0, |at| at + 1)..];
    if name.is_empty() {
        return Err(Fault::argument());
    }
    if !name.contains('.') {
        path = format!("{path}.{}", request.extension());
    }
    request.path = Some(path);
    Ok(request)
}

/// Gives slides, or the whole presentation, the look of a file.
pub(crate) fn apply_look(place: &DeckPlace, machine: &Machine, path: &str, slides: Option<&[usize]>) -> Outcome<()> {
    let bytes = read_file(machine, path)?;
    let source = Presentation::open(bytes.clone());
    place.edit(|editor| {
        let (chosen, slide) = (editor.selected_slides().to_vec(), editor.slide());
        if let (Some(slides), Some(first)) = (slides, slides.and_then(|slides| slides.first())) {
            editor.select_slides(slides, *first);
        }
        let is_done = match &source {
            Ok(source) => editor.apply_design(source, slides.is_some()),
            Err(_) => match ThemeFile::open(bytes) {
                Ok(theme) => editor.apply_theme_file(&theme, slides.is_some()),
                Err(_) => false,
            },
        };
        if let Some(slide) = slide {
            editor.select_slides(&chosen, slide);
        }
        is_done.then_some(()).ok_or_else(|| failed("The theme or template could not be applied."))
    })?
}

pub(crate) fn add(library: &mut Library) {
    library.class::<Presentations>("Presentations", |class| {
        common(class);
        class
            .function("Item(Index) As Presentation", |call, this| {
                let places = this.places();
                let at = place_of(call, 0, "Presentations", places.len(), |at| places[at].deck.name())?;
                Ok(object(&places[at]).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(count(this.0.host().decks().len())))
            .function("Add([WithWindow As MsoTriState]) As Presentation", |call, this| this.add(call))
            .function(
                "Open(FileName As String, [ReadOnly As MsoTriState], [Untitled As MsoTriState], [WithWindow As MsoTriState]) As Presentation",
                |call, this| this.open(call),
            )
            .function(
                "Open2007(FileName As String, [ReadOnly As MsoTriState], [Untitled As MsoTriState], [WithWindow As MsoTriState], [OpenAndRepair As MsoTriState]) As Presentation",
                |call, this| this.open(call),
            )
            .function("CanCheckOut(FileName As String) As Boolean", |_, _| Ok(Value::FALSE))
            .items(|_, this| Ok(listed(this.places().iter().map(|place| object(place).into()).collect())));
    });
    library.class::<PresentationObject>("Presentation", |class| {
        common(class);
        class
            .get("Name As String", |_, this| Ok(Value::text(this.0.deck.name())))
            .is_default()
            .get("FullName As String", |_, this| Ok(Value::text(this.path())))
            .get("Path As String", |_, this| Ok(Value::text(this.0.deck.folder())))
            .get("ReadOnly As MsoTriState", |_, this| Ok(state(this.0.deck.is_read_only())))
            .get("Saved As MsoTriState", |_, this| Ok(state(!this.0.editor(|editor| editor.is_modified())?)))
            .set("Saved(Value As MsoTriState)", |call, this| {
                let is_saved = flag(call, 0, || Ok(!this.0.editor(|editor| editor.is_modified())?))?;
                this.0.editor(|editor| if is_saved { editor.mark_saved() } else { editor.mark_changed() })
            })
            .function("Save", |call, this| this.save(call, SaveRequest::default()))
            .function(
                "SaveAs(FileName As String, [FileFormat As PpSaveAsFileType], [EmbedTrueTypeFonts As MsoTriState])",
                |call, this| {
                    let request = save_request(call, false)?;
                    this.save(call, request)
                },
            )
            .function(
                "SaveCopyAs(FileName As String, [FileFormat As PpSaveAsFileType], [EmbedTrueTypeFonts As MsoTriState])",
                |call, this| {
                    let request = save_request(call, true)?;
                    this.0.deck.save(&request).map_err(failed).map(|()| Value::Empty)
                },
            )
            .function("Close", |call, this| this.close(call))
            .method(
                "ExportAsFixedFormat(Path As String, FixedFormatType As PpFixedFormatType, [Intent As PpFixedFormatIntent], \
                 [FrameSlides As MsoTriState], [HandoutOrder As PpPrintHandoutOrder], [OutputType As PpPrintOutputType], \
                 [PrintHiddenSlides As MsoTriState], [PrintRange], [RangeType As PpPrintRangeType], [SlideShowName As String], \
                 [IncludeDocProperties As Boolean], [KeepIRMSettings As Boolean], [DocStructureTags As Boolean], \
                 [BitmapMissingFonts As Boolean], [UseISO19005_1 As Boolean], [ExternalExporter])",
                |call, this| {
                    let (path, with_hidden) = (call.string(0)?, call.flag_or(6, false)?);
                    let is_shown = |document: &Presentation| {
                        (0..document.slide_count()).filter(|at| with_hidden || !document.slide(*at).is_hidden()).collect()
                    };
                    let slides: Vec<usize> = this.0.read(is_shown)?;
                    this.0.deck.export(&path, &slides).map_err(failed)
                },
            )
            .method(
                "PrintOut([From As Long], [To As Long], [PrintToFile As String], [Copies As Long], [Collate As MsoTriState])",
                |call, this| this.print(call),
            )
            .get("Slides As Slides", |_, this| Ok(slides::all(&this.0).into()))
            .get("SlideMaster As Master", |_, this| Ok(masters::master(&this.0, 0)?.into()))
            .get("NotesMaster As Master", |_, this| {
                this.0.change(|document| {
                    document.ensure_notes_master();
                    Ok(())
                })?;
                Ok(masters::of_key(&this.0.sheet(SheetKey::NotesMaster)).into())
            })
            .get("HandoutMaster As Master", |_, this| {
                this.0.change(|document| {
                    document.ensure_handout_master();
                    Ok(())
                })?;
                Ok(masters::of_key(&this.0.sheet(SheetKey::HandoutMaster)).into())
            })
            .get("HasHandoutMaster As Boolean", |_, this| {
                Ok(Value::Boolean(this.0.read(|document| document.handout_master().is_some())?))
            })
            .get("HasNotesMaster As Boolean", |_, this| {
                Ok(Value::Boolean(this.0.read(|document| document.notes_master().is_some())?))
            })
            .get("HasTitleMaster As MsoTriState", |_, _| Ok(state(false)))
            .get("Designs As Designs", |_, this| Ok(masters::designs(&this.0).into()))
            .get("PageSetup As PageSetup", |_, this| Ok(Object::new(PageSetup(this.0.clone())).into()))
            .get("SlideShowSettings As SlideShowSettings", |_, this| Ok(show::settings(&this.0).into()))
            .get("SlideShowWindow As SlideShowWindow", |_, this| {
                if this.0.deck.show().is_none() {
                    return Err(failed(
                        "Presentation (unknown member) : Invalid request.  There is no slide show view for this presentation.",
                    ));
                }
                Ok(show::window(&this.0).into())
            })
            .get("Windows As DocumentWindows", |_, this| Ok(windows::all(&this.0.app, Some(&this.0)).into()))
            .function("NewWindow As DocumentWindow", |_, this| {
                this.0.app.host().activate(&*this.0.deck);
                Ok(windows::window(&this.0).into())
            })
            .get("Tags As Tags", |_, this| Ok(details::tags(&this.0, details::TagsOf::Presentation).into()))
            .get("SectionProperties As SectionProperties", |_, this| Ok(details::sections(&this.0).into()))
            .get("Guides As Guides", |_, this| Ok(details::guides(&this.0).into()))
            .get("Fonts As Fonts", |_, this| Ok(details::fonts(&this.0).into()))
            .get("PrintOptions As PrintOptions", |_, this| Ok(details::print_options(&this.0).into()))
            .get("BuiltInDocumentProperties As Object", |_, this| this.properties(false))
            .get("CustomDocumentProperties As Object", |_, this| this.properties(true))
            .get("TemplateName As String", |_, this| {
                Ok(Value::text(this.0.read(|document| document.theme(0).name().to_owned())?))
            })
            .method("ApplyTemplate(FileName As String)", |call, this| {
                let path = call.string(0)?;
                this.apply_look(call.machine, &path)
            })
            .method("ApplyTheme(themeName As String)", |call, this| {
                let path = call.string(0)?;
                this.apply_look(call.machine, &path)
            })
            .method("ApplyTemplate2(FileName As String, VariantGUID As String)", |call, this| {
                let path = call.string(0)?;
                this.apply_look(call.machine, &path)
            })
            .method(
                "FollowHyperlink(Address As String, [SubAddress As String], [NewWindow As Boolean], [AddHistory As Boolean], \
                 [ExtraInfo As String], [Method As Long], [HeaderInfo As String])",
                |call, this| {
                    let address = call.string(0)?;
                    this.0.deck.follow(&address).map_err(failed)
                },
            )
            .method(
                "Export(Path As String, FilterName As String, [ScaleWidth As Long], [ScaleHeight As Long])",
                |call, this| slides::export_all(call, &this.0),
            )
            .get("Final As Boolean", |_, this| Ok(Value::Boolean(this.0.read(Presentation::is_final)?)))
            .set("Final(Value As Boolean)", |call, this| {
                let is_final = call.flag(0)?;
                this.0.change(|document| {
                    document.set_final(is_final);
                    Ok(())
                })
            })
            .get("Password As String", |_, this| {
                let has_one = this.0.read(|document| document.password().is_some())?;
                Ok(Value::text(if has_one { "********" } else { "" }))
            })
            .set("Password(Value As String)", |call, this| {
                let password = call.string(0)?;
                this.0.change(|document| {
                    document.set_password(Some(password.as_str()).filter(|password| !password.is_empty()));
                    Ok(())
                })
            })
            .get("WritePassword As String", |_, this| {
                Ok(Value::text(if this.0.read(Presentation::has_write_password)? { "********" } else { "" }))
            })
            .set("WritePassword(Value As String)", |call, this| {
                let password = call.string(0)?;
                this.0.change(|document| {
                    document.set_write_password(Some(password.as_str()).filter(|password| !password.is_empty()));
                    Ok(())
                })
            })
            .get("HasVBProject As Boolean", |_, this| {
                Ok(Value::Boolean(this.0.deck.macros().is_some_and(|macros| macros.project().is_some())))
            })
            .get("InMergeMode As Boolean", |_, _| Ok(Value::FALSE))
            .get("IsFullyDownloaded As Boolean", |_, _| Ok(Value::TRUE))
            .get("VBASigned As MsoTriState", |_, _| Ok(state(false)))
            .method(
                "CreateVideo(FileName As String, [UseTimingsAndNarrations As Boolean = True], [DefaultSlideDuration As Long = 5], \
                 [VertResolution As Long = 720], [FramesPerSecond As Long = 30], [Quality As Long = 85])",
                |call, this| {
                    let (path, uses_timings) = (call.string(0)?, call.flag_or(1, true)?);
                    let mut whole = |at, usual, highest| {
                        let value = u32::try_from(call.long_or(at, usual)?).map_err(|_| Fault::argument())?;
                        (1..=highest).contains(&value).then_some(value).ok_or_else(Fault::argument)
                    };
                    let (seconds, height) = (f64::from(whole(2, 5, 86_400)?), whole(3, 720, 8_192)?);
                    let (frames_per_second, quality) = (whole(4, 30, 120)?, whole(5, 85, 100)?);
                    let request = VideoRequest { path, uses_timings, seconds, height, frames_per_second, quality };
                    this.0.deck.create_video(&request).map_err(failed)
                },
            )
            .get("CreateVideoStatus As PpMediaTaskStatus", |_, this| Ok(Value::Long(this.0.deck.video_status() as i32)))
            .method("UpdateLinks", |_, _| Ok(()))
            .method("AddToFavorites", |_, _| Ok(()));
        keep(
            class,
            &[
                ("GridDistance", "Single", 6),
                ("SnapToGrid", "MsoTriState", -1),
                ("DisplayComments", "MsoTriState", -1),
                ("LayoutDirection", "PpDirection", 1),
                ("DefaultLanguageID", "MsoLanguageID", 1033),
                ("RemovePersonalInformation", "MsoTriState", 0),
                ("EnvelopeVisible", "MsoTriState", 0),
                ("ChartDataPointTrack", "Boolean", 1),
                ("AutoSaveOn", "Boolean", 0),
            ],
        );
    });
    library.class::<PageSetup>("PageSetup", |class| {
        common(class);
        class
            .get("SlideWidth As Single", |_, this| Ok(points(this.0.read(Presentation::slide_size)?.0)))
            .set("SlideWidth(Value As Single)", |call, this| {
                let width = emu(call.number(0)?);
                this.resize(|(_, height)| (width, height))
            })
            .get("SlideHeight As Single", |_, this| Ok(points(this.0.read(Presentation::slide_size)?.1)))
            .set("SlideHeight(Value As Single)", |call, this| {
                let height = emu(call.number(0)?);
                this.resize(|(width, _)| (width, height))
            })
            .get("SlideOrientation As MsoOrientation", |_, this| {
                let (width, height) = this.0.read(Presentation::slide_size)?;
                Ok(Value::Long(if height > width { 2 } else { 1 }))
            })
            .set("SlideOrientation(Value As MsoOrientation)", |call, this| {
                let is_portrait = call.long(0)? == 2;
                this.resize(
                    |(width, height)| if (height > width) == is_portrait { (width, height) } else { (height, width) },
                )
            })
            .get("SlideSize As PpSlideSizeType", |_, this| {
                let (width, height) = this.0.read(Presentation::slide_size)?;
                let is_it = |size: &&(i32, f64, f64)| {
                    (emu(size.1) - width.max(height)).abs() < 200 && (emu(size.2) - width.min(height)).abs() < 200
                };
                Ok(Value::Long(SIZES.iter().find(is_it).map_or(7, |size| size.0)))
            })
            .set("SlideSize(Value As PpSlideSizeType)", |call, this| {
                let number = call.long(0)?;
                let size = SIZES.iter().find(|size| size.0 == number);
                match size {
                    Some(size) => this.resize(|_| (emu(size.1), emu(size.2))),
                    None if number == 7 => Ok(()),
                    None => Err(Fault::argument()),
                }
            })
            .get("FirstSlideNumber As Long", |_, this| Ok(Value::Long(this.0.read(Presentation::first_number)?)))
            .set("FirstSlideNumber(Value As Long)", |call, this| {
                let number = call.long(0)?;
                if !(0..=9999).contains(&number) {
                    return Err(Fault::argument());
                }
                this.0.edit(|editor| editor.set_first_number(number)).map(drop)
            })
            .get("NotesOrientation As MsoOrientation", |_, this| {
                let (width, height) = this.0.read(Presentation::notes_size)?;
                Ok(Value::Long(if height > width { 2 } else { 1 }))
            });
    });
}

impl PresentationObject {
    fn properties(&self, is_custom: bool) -> Outcome {
        let store = self.0.deck.properties(is_custom).unwrap_or_else(|| details::properties(&self.0, is_custom));
        Ok(Object::new(DocumentProperties::new(store)).into())
    }
}

impl PageSetup {
    fn resize(&self, size: impl FnOnce((i64, i64)) -> (i64, i64)) -> Outcome<()> {
        let old = self.0.read(Presentation::slide_size)?;
        let (width, height) = size(old);
        if !(914_400..=51_206_400).contains(&width) || !(914_400..=51_206_400).contains(&height) {
            return Err(failed("PageSetup (unknown member) : The specified value is out of range."));
        }
        if (width, height) != old {
            // A macro that changes one side after the other does not want the shapes smaller in between.
            self.0.edit(|editor| editor.set_slide_size(width, height, SizeMode::Keep))?;
        }
        Ok(())
    }
}

/// How slides of another presentation look when a macro inserts them.
pub(crate) const INSERTED: PasteLook = PasteLook::Destination;
