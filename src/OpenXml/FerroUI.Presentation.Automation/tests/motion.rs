//! Animations, shows and events.

use super::{stage, stage_with};
use ferroui_visualbasic_runtime::Value;
use std::rc::Rc;

const EVENTS: &str = "Public WithEvents App As Application
Public Log As String
Private Sub App_NewPresentation(ByVal Pres As Presentation)
    Log = Log & \"new \" & Pres.Name & \";\"
End Sub
Private Sub App_PresentationNewSlide(ByVal Sld As Slide)
    Log = Log & \"slide \" & Sld.SlideIndex & \";\"
End Sub
Private Sub App_PresentationBeforeSave(ByVal Pres As Presentation, Cancel As Boolean)
    Log = Log & \"before;\"
    Cancel = (Pres.Slides.Count > 2)
End Sub
Private Sub App_PresentationSave(ByVal Pres As Presentation)
    Log = Log & \"saved \" & Pres.Name & \";\"
End Sub
Private Sub App_PresentationClose(ByVal Pres As Presentation)
    Log = Log & \"close \" & Pres.Name & \";\"
End Sub
";

#[test]
fn an_application_raises_events() {
    let stage = stage_with(
        "Dim Own As New Events
        Function Main()
            Set Own.App = Application
            ActivePresentation.Slides.Add 2, ppLayoutBlank
            ActivePresentation.SaveAs \"C:\\one.pptx\"
            Presentations.Add.Close
            ActivePresentation.Slides.Add 1, ppLayoutBlank
            ActivePresentation.Save
            Main = Own.Log & ActivePresentation.Saved
            Set Own.App = Nothing
            ActivePresentation.Slides.Add 1, ppLayoutBlank
            Main = Main & Len(Own.Log)
        End Function",
        EVENTS,
    );
    let log = "slide 2;before;saved one.pptx;new Presentation1;close Presentation1;slide 1;before;";
    assert_eq!(stage.run("Main").to_str().unwrap(), format!("{log}0{}", log.len()));
    assert!(stage.files.get("C:\\one.pptx").is_some());
}

#[test]
fn what_the_user_does_reaches_the_macros() {
    let stage = stage_with(
        "Public Own As New Events
        Sub Begin()
            Set Own.App = Application
        End Sub
        Function Log()
            Log = Own.Log
        End Function",
        "Public WithEvents App As Application
        Public Log As String
        Private Sub App_PresentationOpen(ByVal Pres As Presentation)
            Pres.Slides(1).Shapes(1).TextFrame.TextRange.Text = \"Opened\"
            Log = Log & \"open \" & Pres.Slides.Count
        End Sub",
    );
    stage.run("Begin");
    let deck: Rc<dyn crate::Deck> = stage.deck.clone();
    let object = stage.app.presentation_object(&deck);
    assert_eq!(stage.app.notify("PresentationOpen", &[object.into()]), [1]);
    stage.deck.drive().unwrap();
    stage.app.finish();
    assert_eq!(stage.run("Log").to_str().unwrap(), "open 1");
    assert_eq!(stage.deck.document().slide(0).title().as_deref(), Some("Opened"));
    assert!(stage.app.notify("SlideShowEnd", &[Value::Empty]).is_empty());
}

#[test]
fn films_and_pictures_are_requests() {
    let stage = stage(
        "Function Main()
            With ActivePresentation
                .CreateVideo \"C:\\film.mp4\", True, 3, 1080
                .Slides(1).Export \"C:\\one.png\", \"PNG\", 640, 360
                .ExportAsFixedFormat \"C:\\all.pdf\", ppFixedFormatTypePDF
                .PrintOut 1, 1, , 2
                Main = .CreateVideoStatus = ppMediaTaskStatusDone
            End With
        End Function",
    );
    assert_eq!(stage.run("Main").to_str().unwrap(), "True");
    let wanted =
        ["video C:\\film.mp4 1080 at 30, 3 s", "picture 1 C:\\one.png", "pdf C:\\all.pdf 1", "print 1 x2 as 1"];
    assert_eq!(stage.deck.take_requests(), wanted);
}
