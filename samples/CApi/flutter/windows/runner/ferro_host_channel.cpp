#include "ferro_host_channel.h"

#include <flutter/standard_method_codec.h>
#include <windows.h>

#include <cstdint>

std::unique_ptr<flutter::MethodChannel<flutter::EncodableValue>> RegisterFerroHostChannel(
    flutter::FlutterViewController* controller) {
  auto channel = std::make_unique<flutter::MethodChannel<flutter::EncodableValue>>(
      controller->engine()->messenger(), "ferroui/host",
      &flutter::StandardMethodCodec::GetInstance());
  HWND window = controller->view()->GetNativeWindow();
  channel->SetMethodCallHandler(
      [window](const flutter::MethodCall<flutter::EncodableValue>& call,
               std::unique_ptr<flutter::MethodResult<flutter::EncodableValue>> result) {
        if (call.method_name() == "parentWindow") {
          result->Success(flutter::EncodableValue(
              static_cast<int64_t>(reinterpret_cast<intptr_t>(window))));
        } else {
          result->NotImplemented();
        }
      });
  return channel;
}
