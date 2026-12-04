#include "ferro_host_channel.h"

#include <gdk/gdkx.h>
#include <gtk/gtk.h>

#include <cstring>

static void ferro_host_method_call(FlMethodChannel* channel, FlMethodCall* call,
                                   gpointer user_data) {
  GtkWidget* widget = GTK_WIDGET(user_data);
  g_autoptr(FlMethodResponse) response = nullptr;
  if (strcmp(fl_method_call_get_name(call), "parentWindow") == 0) {
    if (!gtk_widget_get_realized(widget)) {
      gtk_widget_realize(widget);
    }
    GdkWindow* window = gtk_widget_get_window(widget);
    if (window != nullptr && GDK_IS_X11_WINDOW(window) && gdk_window_ensure_native(window)) {
      g_autoptr(FlValue) result =
          fl_value_new_int(static_cast<int64_t>(gdk_x11_window_get_xid(window)));
      response = FL_METHOD_RESPONSE(fl_method_success_response_new(result));
    } else {
      response = FL_METHOD_RESPONSE(fl_method_error_response_new(
          "no-x11-window", "the Flutter view has no X11 window: run with GDK_BACKEND=x11",
          nullptr));
    }
  } else {
    response = FL_METHOD_RESPONSE(fl_method_not_implemented_response_new());
  }
  fl_method_call_respond(call, response, nullptr);
}

void ferro_host_channel_register(FlView* view) {
  FlEngine* engine = fl_view_get_engine(view);
  g_autoptr(FlStandardMethodCodec) codec = fl_standard_method_codec_new();
  FlMethodChannel* channel = fl_method_channel_new(
      fl_engine_get_binary_messenger(engine), "ferroui/host", FL_METHOD_CODEC(codec));
  fl_method_channel_set_method_call_handler(channel, ferro_host_method_call, g_object_ref(view),
                                            g_object_unref);
  // The channel lives as long as the view.
  g_object_set_data_full(G_OBJECT(view), "ferroui-host-channel", channel, g_object_unref);
}
