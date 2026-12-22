//! What a designer starts the previewer with, and the connection that names: for the previewer of this crate, and for a host that has the
//! rest of a previewer itself (the .NET binding).

use crate::remote::file_watcher_transport::FileWatcherTransport;
use crate::remote::html_transport::HtmlWebSocketTransport;
use crate::remote::{host_and_port_or, new_guid};
use ferroui_base::utilities::UriRef;
use ferroui_remote_protocol::{BsonTcpTransport, IFerroRemoteTransportConnection, TcpTransportBase};
use std::net::IpAddr;
use std::sync::Arc;
use url::Url;

/// The arguments of the previewer.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandLineArgs {
    pub app_path: Option<String>,
    pub transport: Option<Url>,
    pub html_method_listen_uri: Option<Url>,
    pub method: String,
    pub session_id: String,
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

/// Why there is no connection to the designer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransportError {
    /// The arguments name no transport the previewer has, which the [`usage`] answers.
    Usage,
    /// The connection cannot be made: the text of the error.
    Failed(String),
}

/// `Uri.Host` and `Uri.Port` of a URL with an authority that names its
/// port.
fn host_and_port(uri: &Url) -> Option<(String, u16)> {
    host_and_port_or(uri, None)
}

/// The text `PrintUsage` prints.
pub fn usage() -> String {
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

    /// `ParseCommandLineArgs`. Where the original prints the usage and
    /// exits, this returns the error.
    pub fn parse(args: &[String]) -> Result<CommandLineArgs, UsageError> {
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
    /// names. A transport that enforces the method of the previewer
    /// (`ITransportWithEnforcedMethod`, which only the file watcher is)
    /// gives it to the arguments.
    pub fn connect(&mut self) -> Result<Arc<dyn IFerroRemoteTransportConnection>, TransportError> {
        let transport = self.transport.as_ref().ok_or(TransportError::Usage)?;
        match transport.scheme() {
            "tcp-bson" => {
                let (host, port) = host_and_port(transport)
                    .ok_or_else(|| TransportError::Failed(format!("Invalid URI: no host and port in '{transport}'")))?;
                let address: IpAddr = host
                    .parse()
                    .map_err(|_| TransportError::Failed("An invalid IP address was specified.".to_string()))?;
                let connection = BsonTcpTransport::empty()
                    .connect(address, port)
                    .map_err(|e| TransportError::Failed(e.to_string()))?;
                Ok(connection)
            }
            "file" => {
                let connection = FileWatcherTransport::new(transport, self.app_path.clone());
                self.method = connection.previewer_method().to_string();
                Ok(connection)
            }
            _ => Err(TransportError::Usage),
        }
    }

    /// `new HtmlWebSocketTransport(transport, args.HtmlMethodListenUri ??
    /// new Uri("http://localhost:5000"))`: the connection of the `html`
    /// method around the connection to the IDE. What the constructor throws
    /// in the original is the error, which ends the previewer: so does the
    /// default, whose host is a name and not an IP address, in the original
    /// too (`IPAddress.Parse`), so that the method needs `--html-url`.
    pub fn html_transport(
        &self,
        transport: Arc<dyn IFerroRemoteTransportConnection>,
    ) -> Result<Arc<dyn IFerroRemoteTransportConnection>, String> {
        let listen_uri = match &self.html_method_listen_uri {
            Some(listen_uri) => listen_uri.clone(),
            None => Url::parse("http://localhost:5000").map_err(|_| "Invalid URI".to_string())?,
        };
        let transport = HtmlWebSocketTransport::new(transport, &listen_uri).map_err(|e| e.to_string())?;
        Ok(transport)
    }
}

#[cfg(all(test, feature = "previewer"))]
mod tests {
    // Not from upstream: the upstream project tests the entry point by
    // starting the previewer process.
    use super::*;
    use crate::remote::test_connection::TestConnection;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn the_arguments_of_the_ide_are_parsed() {
        let parsed = CommandLineArgs::parse(&args(&[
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
            CommandLineArgs::parse(&args(&["app", "--transport", "file:///tmp/a.xaml"])).unwrap();
        assert_eq!(methods::FERRO_REMOTE, parsed.method);
        assert!(parsed.html_method_listen_uri.is_none());
        // The session is a new identifier, different every time.
        let session = uuid::Uuid::parse_str(&parsed.session_id).expect("an identifier");
        let other =
            CommandLineArgs::parse(&args(&["app", "--transport", "file:///tmp/a.xaml"])).unwrap();
        assert_ne!(session.to_string(), other.session_id);
        assert_eq!("file", parsed.transport.unwrap().scheme());
    }

    #[test]
    fn arguments_that_are_not_those_of_the_previewer_are_a_usage_error() {
        let parse = |values: &[&str]| CommandLineArgs::parse(&args(values));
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

        let connection = TestConnection::new();
        let args = |html_url: &str| {
            CommandLineArgs::parse(&args(&["app", "--transport", "tcp-bson://127.0.0.1:1/", "--html-url", html_url])).unwrap()
        };
        let transport = args("http://127.0.0.1:0")
            .html_transport(connection.clone())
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
            CommandLineArgs::new().html_transport(connection.clone()).err()
        );
        assert!(args("https://127.0.0.1:1").html_transport(connection.clone()).is_err());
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

    #[test]
    fn a_transport_the_previewer_does_not_have_is_a_usage_error() {
        let connect = |uri: &str| CommandLineArgs::parse(&args(&["app", "--transport", uri])).unwrap().connect().err();
        assert_eq!(Some(TransportError::Usage), connect("http://127.0.0.1:1/"));
        // A host that is a name, and an address without a port.
        assert_eq!(Some(TransportError::Failed("An invalid IP address was specified.".to_string())), connect("tcp-bson://localhost:1/"));
        assert!(matches!(connect("tcp-bson://127.0.0.1/"), Some(TransportError::Failed(_))));
    }

    #[test]
    fn a_file_is_shown_as_a_page() {
        let mut args = CommandLineArgs::parse(&args(&["app", "--transport", "file:///tmp/a.xaml"])).unwrap();
        assert!(args.connect().is_ok());
        assert_eq!(methods::HTML, args.method);
    }
}
