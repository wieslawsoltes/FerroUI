// The channel `ferroui/host` of the Linux runner (#1490): answers `parentWindow` with the X11 window
// of the Flutter view, the parent the Dart side embeds the view of FerroUI in (`ferro_view_create`
// with `FERRO_VIEW_X11`). The view of FerroUI is an X11 window: under a Wayland session, run the
// application with GDK_BACKEND=x11 (XWayland).
//
// In my_application.cc, after the FlView is created and added to the window:
//
//     #include "ferro_host_channel.h"
//     ferro_host_channel_register(view);
//
// Add ferro_host_channel.cc to the sources of the runner in runner/CMakeLists.txt.

#ifndef RUNNER_FERRO_HOST_CHANNEL_H_
#define RUNNER_FERRO_HOST_CHANNEL_H_

#include <flutter_linux/flutter_linux.h>

void ferro_host_channel_register(FlView* view);

#endif  // RUNNER_FERRO_HOST_CHANNEL_H_
