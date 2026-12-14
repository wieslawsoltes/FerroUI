// The platform view of FerroUI on macOS (#1490): the Dart side creates a detached view of FerroUI
// (`ferro_view_create` with `FERRO_VIEW_DETACHED`) and passes the address of its NSView as the
// creation parameter `view`; this factory puts that NSView in the container Flutter places.
//
// Register it in MainFlutterWindow.swift, after RegisterGeneratedPlugins:
//
//     FerroHost.register(with: flutterViewController)

import Cocoa
import FlutterMacOS

/// The factory of the view type `ferroui/view`.
class FerroPlatformViewFactory: NSObject, FlutterPlatformViewFactory {
  func create(withViewIdentifier viewId: Int64, arguments args: Any?) -> NSView {
    let container = NSView(frame: .zero)
    guard
      let params = args as? [String: Any],
      let address = (params["view"] as? NSNumber)?.intValue,
      let pointer = UnsafeMutableRawPointer(bitPattern: address)
    else {
      return container
    }
    // The library owns the view; the container keeps it while Flutter shows it.
    let view = Unmanaged<NSView>.fromOpaque(pointer).takeUnretainedValue()
    view.frame = container.bounds
    view.autoresizingMask = [.width, .height]
    container.addSubview(view)
    return container
  }

  func createArgsCodec() -> (NSObjectProtocol & FlutterMessageCodec)? {
    return FlutterStandardMessageCodec.sharedInstance()
  }
}

/// Registers what the Dart side of the sample uses.
enum FerroHost {
  static func register(with registry: FlutterPluginRegistry) {
    let registrar = registry.registrar(forPlugin: "FerroUI")
    registrar.register(FerroPlatformViewFactory(), withId: "ferroui/view")
  }
}
