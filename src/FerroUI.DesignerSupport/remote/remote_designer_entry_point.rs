use crate::design_window_loader::{DesignLoad, DesignWindowLoader};
use crate::remote::hosted_animation;
use crate::remote::hosted_keyboard;
use crate::remote::hosted_layout_sample;
use crate::remote::hosted_palette;
use crate::remote::hosted_sources;
use crate::remote::hosted_templates;
use crate::remote::file_watcher_transport::FileWatcherTransport;
use crate::remote::html_transport::HtmlWebSocketTransport;
use crate::remote::previewer_windowing_platform::PreviewerWindowingPlatform;
use ferroui_base::threading::{CancellationToken, Dispatcher, DispatcherPriority};
use ferroui_base::utilities::UriRef;
use ferroui_base::Ref;
use ferroui_controls::{AppBuilder, Design, Window};
use ferroui_markup_xaml::xaml_error_scope::with_xaml_errors;
use ferroui_markup_xaml::XamlLoadError;
use ferroui_remote_protocol::designer::{
    DesignKeyboardRequest,
    DesignLayoutSampleRequest,
    DesignKeyframeSelectionRequest,
    DesignPropertyTransitionsRequest,
    DesignAnimationAuthoringRequest, DesignAnimationCurveRequest, DesignAnimationRequestMessage, ExceptionDetails, StartDesignSourceSessionMessage, StartDesignerSessionMessage, UpdateDesignMessage, UpdateDesignResultMessage, UpdateDesignSourcesMessage, UpdateXamlMessage, UpdateXamlResultMessage,
};
use ferroui_remote_protocol::viewport::{
    ClientRenderInfoMessage, ClientSupportedPixelFormatsMessage, ClientViewportAllocatedMessage,
};
use ferroui_remote_protocol::{
    exception_handler, message_handler, BsonTcpTransport, IFerroRemoteTransportConnection, Message, TcpTransportBase,
};
use std::cell::{Cell, RefCell};
use std::net::IpAddr;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;
use url::Url;
use xamlx::XamlError;

ferroui_base::ferro_thread_local! {
    // The static fields of the original. They belong to the UI thread: the
    // handler of the connection posts every message to it.
    static SUPPORTED_PIXEL_FORMATS: RefCell<Option<Message>> = const { RefCell::new(None) };
    static VIEWPORT_ALLOCATED_MESSAGE: RefCell<Option<Message>> = const { RefCell::new(None) };
    static RENDER_INFO_MESSAGE: RefCell<Option<Message>> = const { RefCell::new(None) };
    static LAST_RENDER_SCALING: Cell<f64> = const { Cell::new(1.0) };
    static TRANSPORT: RefCell<Option<Arc<dyn IFerroRemoteTransportConnection>>> = const { RefCell::new(None) };
    static CURRENT_WINDOW: RefCell<Option<Ref<Window>>> = const { RefCell::new(None) };
}

/// The arguments of the previewer.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandLineArgs {
    pub app_path: Option<String>,
    pub transport: Option<Url>,
    pub html_method_listen_uri: Option<Url>,
    pub method: String,
    pub session_id: String,
}

impl CommandLineArgs {
    fn new() -> CommandLineArgs {
        CommandLineArgs {
            app_path: None,
            transport: None,
            html_method_listen_uri: None,
            method: methods::FERRO_REMOTE.to_string(),
            session_id: new_guid().to_string(),
        }
    }
}

/// `RemoteDesignerEntryPoint.Methods`: the ways the XAML is displayed.
pub mod methods {
    pub const FERRO_REMOTE: &str = "ferroui-remote";
    pub const WIN32: &str = "win32";
    pub const HTML: &str = "html";
}

/// The arguments are not the ones of the previewer: what `PrintUsage`
/// answers in the original.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UsageError;

/// `Guid.NewGuid()`: a random identifier of version four, from the random
/// generator of the system.
pub(crate) fn new_guid() -> uuid::Uuid {
    uuid::Uuid::new_v4()
}

/// `Uri.Host` and `Uri.Port` of a URL with an authority that names its
/// port.
fn host_and_port(uri: &Url) -> Option<(String, u16)> {
    host_and_port_or(uri, None)
}

/// `Uri.Host` and `Uri.Port` of a URL with an authority; `default_port` is
/// the port of the scheme, for a URL that names none (the URL standard drops
/// the port of a special scheme that is its default, `http://host:80`).
/// An IPv6 host is its address, without the brackets.
pub(crate) fn host_and_port_or(uri: &Url, default_port: Option<u16>) -> Option<(String, u16)> {
    let host = match uri.host()? {
        // `[::1]:30243`
        url::Host::Ipv6(address) => address.to_string(),
        host => host.to_string(),
    };
    let port = uri.port().or(default_port)?;
    Some((host, port))
}

fn die(error: Option<&str>) -> ! {
    if let Some(error) = error {
        eprintln!("{error}");
    }
    std::process::exit(1)
}

fn log(message: &str) {
    println!("{message}");
}

/// The text `PrintUsage` prints.
fn usage() -> String {
    [
        "Usage: --transport transport_spec --session-id sid --method method app",
        "",
        "--transport: transport used for communication with the IDE",
        "    'tcp-bson' (e. g. 'tcp-bson://127.0.0.1:30243/') - TCP-based transport with BSON serialization of messages defined in FerroUI.Remote.Protocol",
        "    'file' (e. g. 'file://C://my/file.xaml' - pseudo-transport that triggers XAML updates on file changes, useful as a standalone previewer tool, always uses http preview method",
        "",
        "--session-id: session id to be sent to IDE process",
        "",
        "--method: the way the XAML is displayed",
        "    'ferroui-remote' - binary image is sent via transport connection in FrameMessage",
        "    'win32' - XAML is displayed in win32 window (handle could be obtained from UpdateXamlResultMessage), IDE is responsible to use user32!SetParent",
        "    'html' - Previewer starts an HTML server and displays XAML previewer as a web page",
        "",
        "--html-url - endpoint for HTML method to listen on, e. g. http://127.0.0.1:8081",
        "",
        "Example: --transport tcp-bson://127.0.0.1:30243/ --session-id 123 --method ferroui-remote MyApp.exe",
    ]
    .join("\n")
}

fn print_usage() -> ! {
    eprintln!("{}", usage());
    die(None)
}

/// The previewer: the entry point a host binary calls, and the handling of
/// the messages of the IDE.
pub struct RemoteDesignerEntryPoint;

impl RemoteDesignerEntryPoint {
    /// Dispatches the editor's opt-in preview invocation before normal application startup.
    pub fn run_if_requested(build_app: impl FnOnce() -> AppBuilder) {
        let mut args = std::env::args().skip(1);
        if args.next().as_deref() == Some("--ferroui-preview") {
            Self::main(&args.collect::<Vec<_>>(), build_app);
        }
    }

    /// `ParseCommandLineArgs`. Where the original prints the usage and
    /// exits, this returns the error; [`main`](Self::main) prints and exits.
    pub fn parse_command_line_args(args: &[String]) -> Result<CommandLineArgs, UsageError> {
        #[derive(Clone, Copy)]
        enum Next {
            Transport,
            Method,
            HtmlUrl,
            SessionId,
        }

        let mut rv = CommandLineArgs::new();
        let mut next: Option<Next> = None;
        for arg in args {
            if let Some(option) = next.take() {
                match option {
                    Next::Transport => rv.transport = Some(UriRef::parse_absolute(arg).map_err(|_| UsageError)?),
                    Next::Method => rv.method = arg.clone(),
                    Next::HtmlUrl => {
                        rv.html_method_listen_uri = Some(UriRef::parse_absolute(arg).map_err(|_| UsageError)?)
                    }
                    Next::SessionId => rv.session_id = arg.clone(),
                }
            } else if arg == "--transport" {
                next = Some(Next::Transport);
            } else if arg == "--method" {
                next = Some(Next::Method);
            } else if arg == "--html-url" {
                next = Some(Next::HtmlUrl);
            } else if arg == "--session-id" {
                next = Some(Next::SessionId);
            } else if rv.app_path.is_none() {
                rv.app_path = Some(arg.clone());
            } else {
                return Err(UsageError);
            }
        }
        if rv.app_path.is_none() || rv.transport.is_none() {
            return Err(UsageError);
        }

        if next.is_some() {
            return Err(UsageError);
        }
        Ok(rv)
    }

    /// `CreateTransport`: the connection the transport of the arguments
    /// names and, for a transport that enforces one
    /// (`ITransportWithEnforcedMethod`, which only the file watcher is), the
    /// method of the previewer.
    fn create_transport(
        args: &CommandLineArgs,
    ) -> Result<(Arc<dyn IFerroRemoteTransportConnection>, Option<&'static str>), String> {
        let Some(transport) = &args.transport else {
            print_usage()
        };
        if transport.scheme() == "tcp-bson" {
            let (host, port) =
                host_and_port(transport).ok_or_else(|| format!("Invalid URI: no host and port in '{transport}'"))?;
            let address: IpAddr = host.parse().map_err(|_| "An invalid IP address was specified.".to_string())?;
            let connection = BsonTcpTransport::empty().connect(address, port).map_err(|e| e.to_string())?;
            return Ok((connection, None));
        }

        if transport.scheme() == "file" {
            let connection = FileWatcherTransport::new(transport, args.app_path.clone());
            let method = connection.previewer_method();
            return Ok((connection, Some(method)));
        }
        print_usage()
    }

    /// `AppInitializer.ConfigureApp`: gives the builder of the application
    /// the runtime platform and the windowing subsystem of the method, and
    /// sets the application up without starting it.
    fn configure_app(
        transport: Arc<dyn IFerroRemoteTransportConnection>,
        args: &CommandLineArgs,
        builder: &AppBuilder,
    ) -> Result<Arc<dyn IFerroRemoteTransportConnection>, String> {
        let mut transport = transport;
        let builder = builder.use_standard_runtime_platform_subsystem();
        if args.method == methods::FERRO_REMOTE {
            let transport = transport.clone();
            drop(builder.use_windowing_subsystem(move || PreviewerWindowingPlatform::initialize(transport.clone()), ""));
        }
        if args.method == methods::HTML {
            transport = Self::html_transport(transport, args.html_method_listen_uri.as_ref())?;
            let transport = transport.clone();
            drop(builder.use_windowing_subsystem(move || PreviewerWindowingPlatform::initialize(transport.clone()), ""));
        }

        if args.method == methods::WIN32 {
            // `GetInitializer("FerroUI.Win32")`: the original loads the
            // assembly of the Windows platform and calls its parameterless
            // `Win32Platform.Initialize()`, which takes the options the
            // service locator has. The platform is linked on Windows only:
            // elsewhere the method fails as the initializer of the original
            // does where the platform cannot start.
            #[cfg(windows)]
            {
                use ferroui_base::LocatorExtensions;
                drop(builder.use_windowing_subsystem(
                    || {
                        let options = ferroui_base::FerroLocator::current()
                            .get_service::<ferroui_win32::Win32PlatformOptions>();
                        ferroui_win32::Win32Platform::initialize(options.as_deref().cloned().unwrap_or_default());
                    },
                    "Win32",
                ));
            }
            #[cfg(not(windows))]
            return Err("The 'win32' method is not available: the Win32 platform runs on Windows only.".to_string());
        }
        drop(builder.setup_without_starting());
        Ok(transport)
    }

    /// `new HtmlWebSocketTransport(transport, args.HtmlMethodListenUri ??
    /// new Uri("http://localhost:5000"))`: the connection of the `html`
    /// method around the connection to the IDE. What the constructor throws
    /// in the original is the error, which ends the previewer: so does the
    /// default, whose host is a name and not an IP address, in the original
    /// too (`IPAddress.Parse`), so that the method needs `--html-url`.
    fn html_transport(
        transport: Arc<dyn IFerroRemoteTransportConnection>,
        html_method_listen_uri: Option<&Url>,
    ) -> Result<Arc<dyn IFerroRemoteTransportConnection>, String> {
        let listen_uri = match html_method_listen_uri {
            Some(listen_uri) => listen_uri.clone(),
            None => Url::parse("http://localhost:5000").map_err(|_| "Invalid URI".to_string())?,
        };
        let transport = HtmlWebSocketTransport::new(transport, &listen_uri).map_err(|e| e.to_string())?;
        Ok(transport)
    }

    /// `Main`: the entry point of the previewer. It does not return: the
    /// previewer runs until the IDE ends the process, and exits with the
    /// usage when the arguments are not valid.
    ///
    /// Deviation (DEVIATIONS.md, Designer support): the original loads the
    /// assembly of the application from the path in the arguments and finds
    /// the method that builds its application builder by reflection. An
    /// application of the port is linked into its binary, so the binary of
    /// the application is the host of its own previewer: it calls this
    /// function with its arguments and the function that builds its
    /// application builder. The run-time XAML loader is registered by the
    /// host, as the host application of the original does.
    pub fn main(cmdline: &[String], build_app: impl FnOnce() -> AppBuilder) -> ! {
        let mut args = match Self::parse_command_line_args(cmdline) {
            Ok(args) => args,
            Err(UsageError) => print_usage(),
        };
        let (transport, enforced_method) = match Self::create_transport(&args) {
            Ok(transport) => transport,
            Err(error) => die(Some(&error)),
        };
        if let Some(enforced_method) = enforced_method {
            args.method = enforced_method.to_string();
        }
        log("Initializing application in design mode");
        Design::set_is_design_mode(true);
        log("Obtaining AppBuilder instance from the application");
        let app_builder = build_app();
        let transport = match Self::configure_app(transport, &args, &app_builder) {
            Ok(transport) => transport,
            Err(error) => die(Some(&error)),
        };
        hosted_animation::configure(args.transport.as_ref(), args.method == methods::FERRO_REMOTE);
        hosted_palette::configure(args.transport.as_ref(), args.method == methods::FERRO_REMOTE);
        hosted_templates::configure(args.transport.as_ref(), args.method == methods::FERRO_REMOTE);
        let source_snapshots = hosted_sources::requested(args.transport.as_ref(), args.method == methods::FERRO_REMOTE);
        let keyboard_input = hosted_keyboard::configure(args.transport.as_ref(), source_snapshots);
        hosted_layout_sample::configure(args.transport.as_ref(), source_snapshots);
        Self::attach_transport(transport.clone());
        transport.on_exception(exception_handler(|_, e| {
            die(Some(&e.to_string()));
        }));
        transport.start();
        log("Sending preview session identity");
        let session_id = Some(args.session_id);
        if source_snapshots {
            transport.send(Arc::new(StartDesignSourceSessionMessage { session_id, keyboard_input }));
        } else {
            transport.send(Arc::new(StartDesignerSessionMessage { session_id }));
        }

        Dispatcher::ui_thread().main_loop(&CancellationToken::none());
        std::process::exit(0)
    }

    /// `s_transport = transport; transport.OnMessage += OnTransportMessage`.
    /// Called on the UI thread, whose dispatcher the handler posts to.
    pub(crate) fn attach_transport(transport: Arc<dyn IFerroRemoteTransportConnection>) {
        TRANSPORT.with(|slot| *slot.borrow_mut() = Some(transport.clone()));
        // `OnTransportMessage`: runs on the reader thread of the connection
        // and posts the message, which is plain data, to the UI thread.
        let dispatcher = Dispatcher::ui_thread();
        transport.on_message(message_handler(move |_, obj| {
            let arg = obj.clone();
            dispatcher.post(move || Self::on_transport_message(&arg), DispatcherPriority::DEFAULT);
        }));
    }

    fn rebuild_pre_flight() {
        // The original lists the three messages, the ones that have not
        // arrived as null; a window ignores a null message.
        let messages = [&SUPPORTED_PIXEL_FORMATS, &VIEWPORT_ALLOCATED_MESSAGE, &RENDER_INFO_MESSAGE]
            .into_iter()
            .filter_map(|slot| slot.with(|slot| slot.borrow().clone()))
            .collect();
        PreviewerWindowingPlatform::set_pre_flight_messages(messages);
    }

    /// The part of `OnTransportMessage` that runs on the UI thread.
    fn on_transport_message(arg: &Message) {
        if let Some(request) = arg.downcast_ref::<DesignLayoutSampleRequest>() {
            if let Some(transport) = TRANSPORT.with(|slot| slot.borrow().clone()) {
                let window = CURRENT_WINDOW.with(|slot| slot.borrow().clone());
                transport.send(Arc::new(hosted_layout_sample::deliver(request, window)));
            }
            return;
        }
        if let Some(request) = arg.downcast_ref::<DesignKeyboardRequest>() {
            if let Some(transport) = TRANSPORT.with(|slot| slot.borrow().clone()) {
                let window = CURRENT_WINDOW.with(|slot| slot.borrow().clone());
                transport.send(Arc::new(hosted_keyboard::deliver(request, window)));
            }
            return;
        }
        if let Some(request) = arg.downcast_ref::<DesignPropertyTransitionsRequest>() {
            if let Some(transport) = TRANSPORT.with(|slot| slot.borrow().clone()) {
                transport.send(Arc::new(hosted_animation::property_transition_request(request)));
            }
            return;
        }
        if let Some(request) = arg.downcast_ref::<DesignKeyframeSelectionRequest>() {
            if let Some(transport) = TRANSPORT.with(|slot| slot.borrow().clone()) {
                transport.send(Arc::new(hosted_animation::plan_keyframe_selection(request)));
            }
            return;
        }
        if let Some(request) = arg.downcast_ref::<DesignAnimationCurveRequest>() {
            if let Some(transport) = TRANSPORT.with(|slot| slot.borrow().clone()) {
                transport.send(Arc::new(hosted_animation::curve(request)));
            }
            return;
        }
        if let Some(request) = arg.downcast_ref::<DesignAnimationAuthoringRequest>() {
            if let Some(transport) = TRANSPORT.with(|slot| slot.borrow().clone()) {
                transport.send(Arc::new(hosted_animation::plan_keyframe(request)));
            }
            return;
        }
        if let Some(request) = arg.downcast_ref::<DesignAnimationRequestMessage>() {
            let transport = TRANSPORT.with(|slot| slot.borrow().clone());
            if let Some(transport) = transport {
                let window = CURRENT_WINDOW.with(|slot| slot.borrow().clone());
                transport.send(Arc::new(hosted_animation::sample(request, window.as_deref())));
            }
            return;
        }
        if arg.is::<ClientSupportedPixelFormatsMessage>() {
            SUPPORTED_PIXEL_FORMATS.with(|slot| *slot.borrow_mut() = Some(arg.clone()));
            Self::rebuild_pre_flight();
        }
        if arg.is::<ClientRenderInfoMessage>() {
            RENDER_INFO_MESSAGE.with(|slot| *slot.borrow_mut() = Some(arg.clone()));
            Self::rebuild_pre_flight();
        }
        if arg.is::<ClientViewportAllocatedMessage>() {
            VIEWPORT_ALLOCATED_MESSAGE.with(|slot| *slot.borrow_mut() = Some(arg.clone()));
            Self::rebuild_pre_flight();
        }
        let snapshot = arg.downcast_ref::<UpdateDesignSourcesMessage>();
        let versioned = snapshot.map(|snapshot| &snapshot.update).or_else(|| arg.downcast_ref::<UpdateDesignMessage>());
        let source = versioned.map(|update| &update.source).or_else(|| arg.downcast_ref::<UpdateXamlMessage>());
        if let Some(xaml) = source {
            // Keep the last valid preview alive until a replacement was successfully built.
            let current_window = CURRENT_WINDOW.with(|slot| slot.borrow().clone());
            if let Some(current_window) = &current_window {
                LAST_RENDER_SCALING.set(current_window.render_scaling());
            }
            let Some(transport) = TRANSPORT.with(|slot| slot.borrow().clone()) else {
                return;
            };
            let revision = versioned.map(|update| update.revision);
            hosted_layout_sample::clear();
            let mut layout_samples = hosted_layout_sample::Availability::default();
            let pending = PreviewerWindowingPlatform::begin_update(revision);
            let animations = versioned.and_then(hosted_animation::prepare);
            // `catch (Exception e)`: an error of the document, and whatever
            // else fails while the window is built and shown.
            // The load and the show run in an error scope of the XAML runtime (#567): a
            // deferred resource, include, template or markup extension of the document that
            // fails (also one the layout of the show builds) reports its error, which is the
            // `Err` of the load, without unwinding. The window of a failed load is not kept, as
            // when the throw unwound out of it.
            // The errors the previewed application's code raises on the dispatcher while the
            // window is built and shown (a handler or callback that returns its error, a markup
            // delegate, an animation an animator rejects) are captured and answered the same
            // way, as an `Exception`.
            // Boundary (#567): what is caught is a panic of the previewed application's code
            // (its constructors, handlers and layout overrides), a bug, which only a build that
            // unwinds (`dev`, `fast-release`, `release-unwind` or `dist-unwind` profile)
            // survives.
            let dispatcher = ferroui_base::threading::Dispatcher::current_dispatcher();
            let loaded = catch_unwind(AssertUnwindSafe(|| {
                dispatcher.capture_unhandled_exceptions(|| {
                    with_xaml_errors(|| {
                        let snapshot = snapshot.map(hosted_sources::prepare).transpose()?;
                        let create_source_info = snapshot.is_some()
                            && (hosted_templates::enabled() || hosted_layout_sample::xaml_enabled());
                        let load = |base_uri| DesignWindowLoader::load(DesignLoad {
                            xaml: xaml.xaml.as_deref().unwrap_or(""),
                            assembly_path: xaml.assembly_path.as_deref(),
                            project_path: xaml.xaml_file_project_path.as_deref(),
                            render_scaling: LAST_RENDER_SCALING.get(),
                            fixture: versioned.and_then(|update| update.fixture.as_deref()),
                            animation_document: animations.as_ref().map(|source| source.identity.as_str()),
                            create_source_info,
                            freeze_animation_clock: animations.as_ref().is_some_and(hosted_animation::AnimationSource::freeze_clock),
                            base_uri,
                        });
                        match snapshot {
                            Some((base, sources)) => {
                                let design = sources.run(|| load(Some(base)))?;
                                Ok((design, Some(sources)))
                            }
                            None => load(None).map(|design| (design, None)),
                        }
                    })
                })
            }));
            let result = match loaded {
                Ok(Err(message)) => UpdateXamlResultMessage {
                    error: Some(message.clone()),
                    exception: Some(ExceptionDetails {
                        exception_type: Some("Exception".to_string()),
                        message: Some(message),
                        line_number: None,
                        line_position: None,
                    }),
                    ..UpdateXamlResultMessage::default()
                },
                Ok(Ok(Ok((design, sources)))) => {
                    let catalog = hosted_animation::accept(revision, animations, &design);
                    let palette = snapshot.and_then(|snapshot| hosted_palette::capture(snapshot.update.revision));
                    let templates = snapshot.and_then(|snapshot| hosted_templates::capture(snapshot.update.revision, &design));
                    layout_samples = hosted_layout_sample::accept(revision, &design, sources.as_ref());
                    let window = design.window;
                    if let Some(previous) = current_window {
                        // Boundary (#567): closing the previous preview runs the closing and
                        // closed handlers of the previewed application; a panic of one must
                        // not lose the new preview. Their errors returned as values go to the
                        // dispatcher; isolating a panic needs a build that unwinds (`dev`,
                        // `fast-release`, `release-unwind` or `dist-unwind` profile).
                        let _ = catch_unwind(AssertUnwindSafe(|| previous.close()));
                    }
                    let handle = window.platform_impl().and_then(|platform_impl| platform_impl.handle());
                    CURRENT_WINDOW.with(|slot| *slot.borrow_mut() = Some(window));
                    pending.accept();
                    hosted_keyboard::accept(revision, sources);
                    if let Some(catalog) = catalog {
                        transport.send(Arc::new(catalog));
                    }
                    if let Some(palette) = palette {
                        transport.send(Arc::new(palette));
                    }
                    if let Some(templates) = templates {
                        transport.send(Arc::new(templates));
                    }
                    UpdateXamlResultMessage {
                        handle: handle.map(|handle| handle.handle().to_string()),
                        ..UpdateXamlResultMessage::default()
                    }
                }
                Ok(Ok(Err(e))) => UpdateXamlResultMessage {
                    error: Some(e.to_string()),
                    exception: Some(exception_details(&e)),
                    ..UpdateXamlResultMessage::default()
                },
                Err(payload) => {
                    let message = if let Some(text) = payload.downcast_ref::<&str>() {
                        (*text).to_string()
                    } else if let Some(text) = payload.downcast_ref::<String>() {
                        text.clone()
                    } else {
                        "The document could not be previewed.".to_string()
                    };
                    UpdateXamlResultMessage {
                        error: Some(message.clone()),
                        exception: Some(ExceptionDetails {
                            exception_type: Some("Panic".to_string()),
                            message: Some(message),
                            line_number: None,
                            line_position: None,
                        }),
                        ..UpdateXamlResultMessage::default()
                    }
                }
            };
            let answer: Message = if let Some(revision) = revision {
                Arc::new(UpdateDesignResultMessage {
                    revision,
                    result,
                    fixtures: crate::preview_fixtures::names(xaml.xaml_file_project_path.as_deref()),
                    layout_sample: layout_samples.xaml,
                    rust_layout_sample: layout_samples.rust,
                })
            } else { Arc::new(result) };
            transport.send(answer);
        }
    }

    /// Forgets the session. For tests, which run one after another on
    /// threads that are reused.
    #[cfg(test)]
    pub(crate) fn reset_for_unit_tests() {
        SUPPORTED_PIXEL_FORMATS.with(|slot| *slot.borrow_mut() = None);
        VIEWPORT_ALLOCATED_MESSAGE.with(|slot| *slot.borrow_mut() = None);
        RENDER_INFO_MESSAGE.with(|slot| *slot.borrow_mut() = None);
        LAST_RENDER_SCALING.set(1.0);
        TRANSPORT.with(|slot| *slot.borrow_mut() = None);
        hosted_animation::configure(None, false);
        hosted_palette::configure(None, false);
        hosted_layout_sample::configure(None, false);
        CURRENT_WINDOW.with(|slot| *slot.borrow_mut() = None);
    }
}

/// `new ExceptionDetails(e)`: the name of the class of the error, its
/// message and, for an error of the document (an `XmlException` or a class
/// that derives from it), its line and position.
fn exception_details(e: &XamlLoadError) -> ExceptionDetails {
    if let Some(inner) = e.inner_exception().and_then(|inner| inner.downcast_ref::<XamlError>()) {
        let line_info = inner.is_xml_exception();
        return ExceptionDetails {
            exception_type: Some(inner.type_name().to_string()),
            message: Some(inner.message()),
            line_number: inner.line_number().filter(|_| line_info),
            line_position: inner.line_position().filter(|_| line_info),
        };
    }
    ExceptionDetails {
        exception_type: Some("XamlLoadException".to_string()),
        message: Some(e.message().to_string()),
        line_number: None,
        line_position: None,
    }
}

#[cfg(test)]
mod tests {
    // Not from upstream: the upstream project tests the entry point by
    // starting the previewer process. The argument parser and the message
    // handling are tested here in the process of the test.
    use super::*;
    use crate::remote::test_connection::TestConnection;
    use ferroui_controls::testing::{TestServices, UnitTestApplication, UnitTestApplicationScope};
    use ferroui_markup_xaml_loader::FerroRuntimeXamlLoader;
    use ferroui_remote_protocol::viewport::{PixelFormat, RequestViewportResizeMessage};
    use std::rc::Rc;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn the_arguments_of_the_ide_are_parsed() {
        let parsed = RemoteDesignerEntryPoint::parse_command_line_args(&args(&[
            "--transport",
            "tcp-bson://127.0.0.1:30243/",
            "--session-id",
            "123",
            "--method",
            "win32",
            "--html-url",
            "http://127.0.0.1:8081",
            "MyApp.exe",
        ]))
        .unwrap();
        assert_eq!(Some("MyApp.exe".to_string()), parsed.app_path);
        assert_eq!("tcp-bson", parsed.transport.as_ref().unwrap().scheme());
        assert_eq!(Some(("127.0.0.1".to_string(), 30243)), host_and_port(parsed.transport.as_ref().unwrap()));
        assert_eq!("123", parsed.session_id);
        assert_eq!("win32", parsed.method);
        assert_eq!(
            Some(("127.0.0.1".to_string(), 8081)),
            host_and_port(parsed.html_method_listen_uri.as_ref().unwrap())
        );
    }

    #[test]
    fn the_method_and_the_session_have_defaults() {
        let parsed =
            RemoteDesignerEntryPoint::parse_command_line_args(&args(&["app", "--transport", "file:///tmp/a.xaml"])).unwrap();
        assert_eq!(methods::FERRO_REMOTE, parsed.method);
        assert!(parsed.html_method_listen_uri.is_none());
        // The session is a new identifier, different every time.
        let session = uuid::Uuid::parse_str(&parsed.session_id).expect("an identifier");
        let other =
            RemoteDesignerEntryPoint::parse_command_line_args(&args(&["app", "--transport", "file:///tmp/a.xaml"])).unwrap();
        assert_ne!(session.to_string(), other.session_id);
        assert_eq!("file", parsed.transport.unwrap().scheme());
    }

    #[test]
    fn arguments_that_are_not_those_of_the_previewer_are_a_usage_error() {
        let parse = |values: &[&str]| RemoteDesignerEntryPoint::parse_command_line_args(&args(values));
        // No application, no transport.
        assert_eq!(Err(UsageError), parse(&[]));
        assert_eq!(Err(UsageError), parse(&["--transport", "tcp-bson://127.0.0.1:1/"]));
        assert_eq!(Err(UsageError), parse(&["app"]));
        // A second application.
        assert_eq!(Err(UsageError), parse(&["app", "other", "--transport", "tcp-bson://127.0.0.1:1/"]));
        // A transport that is not an absolute URI.
        assert_eq!(Err(UsageError), parse(&["app", "--transport", "not a uri"]));
        assert_eq!(Err(UsageError), parse(&["app", "--transport", "tcp-bson://127.0.0.1:1/", "--html-url", "x"]));
        // An option without its value.
        assert_eq!(Err(UsageError), parse(&["app", "--transport", "tcp-bson://127.0.0.1:1/", "--method"]));
        // The value of an option is taken as it is, whatever it looks like.
        let parsed = parse(&["app", "--transport", "tcp-bson://127.0.0.1:1/", "--session-id", "--method"]).unwrap();
        assert_eq!("--method", parsed.session_id);
    }

    #[test]
    fn the_host_and_the_port_of_a_transport_are_read_from_its_uri() {
        let uri = |text: &str| Url::parse(text).unwrap();
        assert_eq!(Some(("localhost".to_string(), 5000)), host_and_port(&uri("http://localhost:5000")));
        assert_eq!(Some(("::1".to_string(), 30243)), host_and_port(&uri("tcp-bson://[::1]:30243/")));
        assert_eq!(None, host_and_port(&uri("tcp-bson://127.0.0.1/")));
        // The port of the scheme for a URI that names none.
        assert_eq!(Some(("127.0.0.1".to_string(), 80)), host_and_port_or(&uri("http://127.0.0.1"), Some(80)));
        assert_eq!(Some(("::1".to_string(), 80)), host_and_port_or(&uri("http://[::1]/"), Some(80)));
        assert_eq!(Some(("127.0.0.1".to_string(), 8081)), host_and_port_or(&uri("http://127.0.0.1:8081"), Some(80)));
    }

    #[test]
    fn the_html_method_wraps_the_connection_in_the_html_transport() {
        use ferroui_remote_protocol::viewport::FrameMessage;
        use ferroui_remote_protocol::HtmlTransportStartedMessage;

        let uri = |text: &str| Url::parse(text).unwrap();
        let connection = TestConnection::new();
        let transport = RemoteDesignerEntryPoint::html_transport(connection.clone(), Some(&uri("http://127.0.0.1:0")))
            .expect("the loopback interface can be listened on");
        // The IDE is told where the page is, and the frames of a window no
        // longer go to it.
        assert_eq!(1, connection.sent_of::<HtmlTransportStartedMessage>().len());
        transport.send(Arc::new(FrameMessage::default()));
        assert!(connection.sent_of::<FrameMessage>().is_empty());
        transport.dispose();

        // The default of the original names a host, which is no address,
        // and a URI of another scheme is not one of the method.
        let connection = TestConnection::new();
        assert_eq!(
            Some("An invalid IP address was specified.".to_string()),
            RemoteDesignerEntryPoint::html_transport(connection.clone(), None).err()
        );
        assert!(RemoteDesignerEntryPoint::html_transport(connection.clone(), Some(&uri("https://127.0.0.1:1"))).is_err());
        assert!(connection.sent().is_empty());
    }

    #[test]
    fn the_usage_names_the_options() {
        let usage = usage();
        for option in ["--transport", "--session-id", "--method", "--html-url", "tcp-bson", "ferroui-remote"] {
            assert!(usage.contains(option), "{option} is not in the usage");
        }
    }

    #[test]
    fn a_new_identifier_is_of_version_four() {
        let text = new_guid().to_string();
        assert_eq!(36, text.len());
        assert_eq!(Some('4'), text.chars().nth(14));
    }

    /// A session of the previewer in the test: a unit test application with
    /// the run-time loader, the windowing platform of the previewer over a
    /// connection the test holds the other end of, and the handler of the
    /// entry point on that connection.
    struct Session {
        connection: Arc<TestConnection>,
        app: UnitTestApplicationScope,
    }

    impl Session {
        fn start() -> Session {
            ferroui_markup_xaml::register_types();
            let app = UnitTestApplication::start(TestServices::styled_window());
            FerroRuntimeXamlLoader::register();
            RemoteDesignerEntryPoint::reset_for_unit_tests();
            PreviewerWindowingPlatform::reset_for_unit_tests();
            let connection = TestConnection::new();
            PreviewerWindowingPlatform::initialize(connection.clone());
            RemoteDesignerEntryPoint::attach_transport(connection.clone());
            Session { connection, app }
        }

        /// A message of the IDE, with the jobs it posts to the UI thread.
        fn receive(&self, message: Message) {
            self.connection.raise_message(message);
            Dispatcher::ui_thread().run_jobs(None);
        }

        fn update_xaml(&self, xaml: &str) -> UpdateXamlResultMessage {
            let before = self.connection.sent_of::<UpdateXamlResultMessage>().len();
            self.receive(Arc::new(UpdateXamlMessage { xaml: Some(xaml.to_string()), ..UpdateXamlMessage::default() }));
            let results = self.connection.sent_of::<UpdateXamlResultMessage>();
            assert_eq!(before + 1, results.len(), "an update is answered with one result");
            results.last().unwrap().clone()
        }

        fn end(self) {
            let window = CURRENT_WINDOW.with(|slot| slot.borrow_mut().take());
            if let Some(window) = window {
                window.close();
            }
            RemoteDesignerEntryPoint::reset_for_unit_tests();
            PreviewerWindowingPlatform::reset_for_unit_tests();
            self.app.dispose();
        }
    }

    const XMLNS: &str = "xmlns='https://github.com/ferroui' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'";

    #[test]
    fn an_update_of_the_xaml_is_answered_with_a_result_and_the_window_of_the_document() {
        let session = Session::start();
        let result = session.update_xaml(&format!("<Window {XMLNS} Width='120' Height='80'><Border/></Window>"));
        assert_eq!(None, result.error);
        assert_eq!(None, result.exception);
        // The window of the previewer has no handle of the platform.
        assert_eq!(None, result.handle);

        // The window is the embeddable window of the previewer, which asks
        // the client to resize its viewport to the size of the window.
        let window = CURRENT_WINDOW.with(|slot| slot.borrow().clone()).expect("the window of the document");
        let platform_impl = PreviewerWindowingPlatform::last_window().expect("the window of the previewer");
        assert!(window.platform_impl().is_some_and(|window_impl| {
            std::ptr::addr_eq(Rc::as_ptr(&window_impl), Rc::as_ptr(&platform_impl))
        }));
        let resizes = session.connection.sent_of::<RequestViewportResizeMessage>();
        assert_eq!(Some(&RequestViewportResizeMessage { width: 120.0, height: 80.0 }), resizes.last());

        // The next update closes the window and shows another one. Closing
        // disposes the implementation of the window; an offscreen
        // implementation does not report that it closed, so the window is
        // not told (and stays visible), as in the original.
        assert!(!platform_impl.base().is_disposed());
        let result = session.update_xaml(&format!("<UserControl {XMLNS}><Border Width='30' Height='20'/></UserControl>"));
        assert_eq!(None, result.error);
        assert!(platform_impl.base().is_disposed());
        let next = CURRENT_WINDOW.with(|slot| slot.borrow().clone()).unwrap();
        assert!(next != window);
        let next_impl = PreviewerWindowingPlatform::last_window().unwrap();
        assert!(!Rc::ptr_eq(&next_impl, &platform_impl));
        assert!(!next_impl.base().is_disposed());
        session.end();
    }

    #[test]
    fn an_update_with_invalid_xaml_is_answered_with_the_details_of_the_error() {
        let session = Session::start();
        let result = session.update_xaml(&format!("<Window {XMLNS}>\n  <NoSuchControl/>\n</Window>"));
        let error = result.error.expect("the error of the document");
        assert!(!error.is_empty());
        assert_eq!(None, result.handle);
        let details = result.exception.expect("the details of the error");
        assert!(details.exception_type.is_some_and(|name| !name.is_empty()));
        assert!(details.message.is_some_and(|message| !message.is_empty()));
        // The unknown element is on the second line of the document.
        assert_eq!(Some(2), details.line_number);
        assert!(details.line_position.is_some());
        assert!(CURRENT_WINDOW.with(|slot| slot.borrow().is_none()));

        // Text that is not XML.
        let result = session.update_xaml("<Window");
        assert!(result.error.is_some());
        assert!(result.exception.is_some());

        // A valid document after an invalid one is previewed.
        let result = session.update_xaml(&format!("<Border {XMLNS}/>"));
        assert_eq!(None, result.error);
        session.end();
    }

    /// Not from upstream (#567): an error the XAML runtime reports while the document is loaded
    /// (here a deferred resource whose build fails) is the error of the load, with the details of
    /// a load error instead of a caught panic, and the window of the failed load is not kept.
    #[test]
    fn an_error_of_the_xaml_runtime_is_answered_as_a_load_error_without_unwinding() {
        let session = Session::start();
        let result = session.update_xaml(&format!(
            "<Window {XMLNS}><Window.Resources><ControlTheme x:Key='Example' TargetType='Button' \
             BasedOn='{{StaticResource MissingTheme}}'/></Window.Resources>\
             <Button Theme='{{StaticResource Example}}'/></Window>"
        ));
        let error = result.error.expect("the error of the document");
        assert!(error.contains("MissingTheme"), "{error}");
        let details = result.exception.expect("the details of the error");
        assert!(details.exception_type.is_some_and(|name| name != "Panic"));
        assert!(CURRENT_WINDOW.with(|slot| slot.borrow().is_none()));

        let result = session.update_xaml(&format!("<Border {XMLNS}/>"));
        assert_eq!(None, result.error);
        session.end();
    }

    #[test]
    fn an_error_the_previewed_code_raises_on_the_dispatcher_is_answered_without_unwinding() {
        let session = Session::start();
        // The style animation of the document has a timing the animators reject: applying it
        // raises the error on the dispatcher (#567) while the window is shown.
        let result = session.update_xaml(&format!(
            "<Window {XMLNS}><Window.Styles><Style Selector='Border'><Style.Animations>\
             <Animation Duration='0:0:1' SpeedRatio='-1'><KeyFrame Cue='100%'>\
             <Setter Property='Opacity' Value='0'/></KeyFrame></Animation>\
             </Style.Animations></Style></Window.Styles><Border/></Window>"
        ));
        let error = result.error.expect("the error of the previewed code");
        assert!(error.contains("SpeedRatio value cannot be negative."), "{error}");
        let details = result.exception.expect("the details of the error");
        assert_eq!(details.exception_type.as_deref(), Some("Exception"));
        assert!(CURRENT_WINDOW.with(|slot| slot.borrow().is_none()));
        session.end();
    }

    #[test]
    fn the_messages_of_the_client_are_kept_for_the_windows_that_follow() {
        let session = Session::start();
        assert!(PreviewerWindowingPlatform::pre_flight_messages().is_empty());
        session.receive(Arc::new(ClientSupportedPixelFormatsMessage { formats: Some(vec![PixelFormat::Rgba8888]) }));
        session.receive(Arc::new(ClientViewportAllocatedMessage { width: 1024.0, height: 768.0, dpi_x: 192.0, dpi_y: 192.0 }));
        let messages = PreviewerWindowingPlatform::pre_flight_messages();
        assert_eq!(2, messages.len());
        assert!(messages[0].is::<ClientSupportedPixelFormatsMessage>());
        assert!(messages[1].is::<ClientViewportAllocatedMessage>());
        session.receive(Arc::new(ClientRenderInfoMessage { dpi_x: 192.0, dpi_y: 192.0 }));
        assert_eq!(3, PreviewerWindowingPlatform::pre_flight_messages().len());

        // A window created now is given them: it takes the scaling of the
        // client and not the size of its viewport, and asks for a viewport
        // of its own size in pixels.
        let result = session.update_xaml(&format!("<Window {XMLNS} Width='100' Height='50'><Border/></Window>"));
        assert_eq!(None, result.error);
        Dispatcher::ui_thread().run_jobs(None);
        let platform_impl = PreviewerWindowingPlatform::last_window().unwrap();
        assert_eq!(2.0, platform_impl.base().render_scaling());
        assert_eq!(ferroui_base::Size::new(100.0, 50.0), platform_impl.base().client_size());
        let resizes = session.connection.sent_of::<RequestViewportResizeMessage>();
        assert!(resizes.contains(&RequestViewportResizeMessage { width: 200.0, height: 100.0 })
            || resizes.contains(&RequestViewportResizeMessage { width: 100.0, height: 50.0 }));
        session.end();
    }
}
