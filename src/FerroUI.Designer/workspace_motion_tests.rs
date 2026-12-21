//! Integration and headless render tests for the Designer Studio Motion Editor bridge.

use crate::DesignerWorkspace;
#[cfg(feature = "render-smoke")]
use ferroui_motion_editor::ActivePopup;

const MOTION_SAMPLE_XAML: &str = r##"<Border xmlns="https://github.com/ferroui" Background="#FF111827" Padding="24">
  <Border.Styles>
    <Style Selector="Border#HeroCard">
      <Style.Animations>
        <!-- ferroui-designer-animation-name: Card%20reveal -->
        <Animation Duration="00:00:01.200" Easing="0.22,1.0,0.36,1.0">
          <KeyFrame Cue="0%">
            <Setter Property="Opacity" Value="0" />
          </KeyFrame>
          <KeyFrame Cue="100%">
            <Setter Property="Opacity" Value="1" />
          </KeyFrame>
        </Animation>
      </Style.Animations>
    </Style>
    <Style Selector="Border#StatusBadge">
      <Style.Animations>
        <!-- ferroui-designer-animation-name: Badge%20spring -->
        <Animation Duration="00:00:00.800" Delay="00:00:00.350" IterationCount="INFINITE" PlaybackDirection="Alternate">
          <Animation.Easing>
            <SpringEasing Mass="1" Stiffness="180" Damping="14" InitialVelocity="0" />
          </Animation.Easing>
          <KeyFrame Cue="0%">
            <Setter Property="Opacity" Value="0.4" />
          </KeyFrame>
          <KeyFrame Cue="100%">
            <Setter Property="Opacity" Value="1" />
          </KeyFrame>
        </Animation>
      </Style.Animations>
    </Style>
  </Border.Styles>
  <StackPanel Spacing="12">
    <Border Name="HeroCard" Width="320" Height="140" Background="#FF1E293B" CornerRadius="12" Padding="16">
      <TextBlock Text="Compositor Hero Card" Foreground="#FFE8EAEE" FontSize="16" />
    </Border>
    <Border Name="StatusBadge" Width="180" Height="42" Background="#FF0F766E" CornerRadius="8" Padding="10">
      <TextBlock Text="Live Compositor" Foreground="#FFFFFFFF" />
    </Border>
  </StackPanel>
</Border>"##;

#[test]
fn motion_studio_projects_authored_xaml_programs_and_setters() {
    let services = ferroui_controls::testing::TestServices::styled_window();
    let _app = ferroui_controls::testing::UnitTestApplication::start(services);
    let workspace =
        DesignerWorkspace::with_uri(MOTION_SAMPLE_XAML, "file:///StudioMotion.xaml".into())
            .unwrap();

    assert!(!workspace.is_motion_studio_visible());
    workspace.set_motion_studio_visible(true);
    assert!(workspace.is_motion_studio_visible());

    let editor = workspace.motion_editor().expect("motion editor created");
    let session = editor.session();
    let s = session.borrow();
    assert_eq!(s.engine.active.timelines.len(), 1);
    assert!(
        s.engine.active.animations.len() >= 2,
        "expected both authored XAML programs to project into MotionEngine"
    );
    assert!(
        s.engine.active.setters.len() >= 2,
        "expected named controls HeroCard & StatusBadge to project as Setters"
    );
    drop(s);

    // Verify bidirectional write-back: edit duration in Motion Editor -> commit -> verify document updated with undo
    {
        let mut s = session.borrow_mut();
        assert!(s.set_animation_param("duration", "1800 ms"));
        assert_eq!(s.engine.dirty_count(), 1);
    }
    let updated = workspace.commit_motion_studio_edits();
    assert!(updated >= 1, "expected at least 1 animation program to sync back to XAML");
    let doc_source = workspace.session.borrow().document().source().to_owned();
    assert!(
        doc_source.contains("0:0:1.8") || doc_source.contains("00:00:01.8"),
        "expected updated duration in document XAML source, got:\n{doc_source}"
    );
    assert!(
        workspace.session.borrow().can_undo(),
        "expected Motion Studio commit to participate in Designer transactional undo"
    );
    // Verify Designer transactional undo restores original 1.2s duration
    workspace.session.borrow_mut().undo().unwrap();
    let undone_source = workspace.session.borrow().document().source().to_owned();
    assert!(
        undone_source.contains("00:00:01.200"),
        "expected undo to restore original duration"
    );
}

#[test]
fn motion_studio_syncs_standalone_animation_edits_and_track_removal() {
    let services = ferroui_controls::testing::TestServices::styled_window();
    let _app = ferroui_controls::testing::UnitTestApplication::start(services);
    let workspace =
        DesignerWorkspace::with_uri(MOTION_SAMPLE_XAML, "file:///StudioMotion.xaml".into())
            .unwrap();
    workspace.set_motion_studio_visible(true);
    let editor = workspace.motion_editor().expect("motion editor created");
    let session = editor.session();

    // Select the standalone Animation object (not the Master Timeline) and edit its duration + tracks
    {
        let mut s = session.borrow_mut();
        let first_id = s.engine.active.animations[0].id.clone();
        s.selected_object = Some(ferroui_motion::MotionObjectRef::animation(first_id));
        s.selected_entry_index = None;
        assert!(s.set_animation_param("duration", "2400 ms"));
        s.add_property("Width", ferroui_motion::MotionValue::Number(360.0));
        s.remove_property("Opacity");
    }

    let updated = workspace.commit_motion_studio_edits();
    assert!(
        updated >= 1,
        "expected standalone animation edits to sync back to XAML"
    );
    let doc_source = workspace.session.borrow().document().source().to_owned();
    assert!(
        doc_source.contains("0:0:2.4") || doc_source.contains("00:00:02.4"),
        "expected standalone animation duration edit (2.4s) in XAML, got:\n{doc_source}"
    );
    let first_style_end = doc_source.find("</Style>").expect("closing Style tag");
    let first_style = &doc_source[..first_style_end];
    assert!(
        first_style.contains("Property=\"Width\""),
        "expected newly added Width track in XAML, got:\n{first_style}"
    );
    assert!(
        !first_style.contains("Property=\"Opacity\""),
        "expected removed Opacity track to be omitted from XAML, got:\n{first_style}"
    );
}

#[cfg(feature = "render-smoke")]
#[test]
fn render_designer_studio_with_integrated_motion_editor_to_png() {
    use ferroui_base::animation::{IClock, IGlobalClock, PlayState, SignedDuration};
    use ferroui_base::media::imaging::{BitmapEncoderOptions, RenderTargetBitmap};
    use ferroui_base::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};
    use ferroui_base::reactive::{IDisposable, IObservable, IObserver, LightweightSubject};
    use ferroui_base::styling::ThemeVariant;
    use ferroui_base::threading::Dispatcher;
    use ferroui_base::{FerroLocator, LocatorExtensions, PixelSize, Visual};
    use ferroui_controls::testing::{TestServices, UnitTestApplication};
    use ferroui_controls::{Application, Control, Window};
    use ferroui_harfbuzz::HarfBuzzTextShaper;
    use ferroui_vello::{VelloOptions, VelloPlatform, VelloRenderingMode};
    use std::cell::Cell;
    use std::path::PathBuf;
    use std::rc::Rc;

    struct StudioRenderClock {
        subject: LightweightSubject<SignedDuration>,
        state: Cell<PlayState>,
    }
    impl IObservable<SignedDuration> for StudioRenderClock {
        fn subscribe(&self, observer: Rc<dyn IObserver<SignedDuration>>) -> Rc<dyn IDisposable> {
            self.subject.subscribe(observer)
        }
    }
    impl IClock for StudioRenderClock {
        fn play_state(&self) -> PlayState {
            self.state.get()
        }
        fn set_play_state(&self, state: PlayState) {
            self.state.set(state);
        }
    }
    impl IGlobalClock for StudioRenderClock {}

    let _locator = FerroLocator::enter_scope();
    VelloPlatform::initialize_with_options(VelloOptions::with_rendering_mode(
        VelloRenderingMode::Cpu,
    ));
    FerroLocator::current_mutable()
        .bind::<dyn ITextShaperImpl>()
        .to_constant(Rc::new(HarfBuzzTextShaper::new()));
    let clock = Rc::new(StudioRenderClock {
        subject: LightweightSubject::new(),
        state: Cell::new(PlayState::Run),
    });
    let mut services = TestServices {
        global_clock: Some(clock),
        render_interface: FerroLocator::current().get_service::<dyn IPlatformRenderInterface>(),
        font_manager_impl: FerroLocator::current().get_service::<dyn IFontManagerImpl>(),
        text_shaper_impl: FerroLocator::current().get_service::<dyn ITextShaperImpl>(),
        ..TestServices::styled_window()
    };
    services.theme = Some(Rc::new(|| {
        ferroui_themes_winui::WinUITheme::new().as_style()
    }));
    let _app = UnitTestApplication::start(services);
    ferroui_themes_winui::register_types();
    if let Some(application) = Application::current() {
        application.set_requested_theme_variant(Some(ThemeVariant::dark()));
    }

    let workspace =
        DesignerWorkspace::with_uri(MOTION_SAMPLE_XAML, "file:///StudioMotion.xaml".into())
            .unwrap();
    workspace.set_motion_studio_visible(true);
    if let Some(editor) = workspace.motion_editor() {
        {
            let sess = editor.session();
            let mut s = sess.borrow_mut();
            s.seek_ms(450.0);
            s.expanded_entries.insert(0);
            s.show_stats = true;
        }
        editor.refresh();
    }

    let window = Window::new();
    window.set_requested_theme_variant(Some(ThemeVariant::dark()));
    window.set_width(1280.0);
    window.set_height(800.0);
    window.set_content(Some(Control::boxed(workspace.control())));
    window.show();
    window.update_layout();
    Dispatcher::ui_thread().run_jobs(None);
    window.update_layout();

    let out_dir = std::env::var_os("FERROUI_DESIGNER_RENDER_OUTPUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("ferroui-designer-renders"));
    std::fs::create_dir_all(&out_dir).unwrap();
    let out_path = out_dir.join("studio-motion-editor.png");

    let rtb = RenderTargetBitmap::new(PixelSize::new(1280, 800));
    let visual = window.clone().upcast::<Visual>();
    rtb.render(&visual);
    rtb.save_to_file(
        out_path.to_str().unwrap(),
        &BitmapEncoderOptions::Png(Default::default()),
    )
    .unwrap();
    let bytes = std::fs::read(&out_path).unwrap();
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    rtb.dispose();

    // Also verify opening the Ease Editor popup inside Studio renders cleanly
    workspace.open_motion_popup(ActivePopup::EaseEditor {
        ease: ferroui_motion::MotionEase::cubic_bezier(0.22, 1.0, 0.36, 1.0),
        target_label: "Card reveal".into(),
    });
    window.update_layout();
    Dispatcher::ui_thread().run_jobs(None);
    window.update_layout();
    window.close();
    window.set_content(None);
}
