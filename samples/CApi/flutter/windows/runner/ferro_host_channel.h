// The channel `ferroui/host` of the Windows runner (#1490): answers `parentWindow` with the HWND of
// the Flutter view, the parent the Dart side creates the child window of FerroUI in
// (`ferro_view_create` with `FERRO_VIEW_HWND`).
//
// In flutter_window.h, keep the channel in the window:
//
//     #include "ferro_host_channel.h"
//     std::unique_ptr<flutter::MethodChannel<flutter::EncodableValue>> ferro_host_channel_;
//
// and in FlutterWindow::OnCreate, after RegisterPlugins:
//
//     ferro_host_channel_ = RegisterFerroHostChannel(flutter_controller_.get());
//
// Add ferro_host_channel.cpp to the sources of the runner in runner/CMakeLists.txt.

#ifndef RUNNER_FERRO_HOST_CHANNEL_H_
#define RUNNER_FERRO_HOST_CHANNEL_H_

#include <flutter/encodable_value.h>
#include <flutter/flutter_view_controller.h>
#include <flutter/method_channel.h>

#include <memory>

std::unique_ptr<flutter::MethodChannel<flutter::EncodableValue>> RegisterFerroHostChannel(
    flutter::FlutterViewController* controller);

#endif  // RUNNER_FERRO_HOST_CHANNEL_H_
