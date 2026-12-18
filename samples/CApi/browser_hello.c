/* Browser C ABI sample (#2371): links against libferroui.a for wasm32-unknown-emscripten
 * with em++ and paints a FerroUI view into a DOM element of the page. */

#include <emscripten.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include "ferroui.h"

static FerroHandle g_view = 0;

EMSCRIPTEN_KEEPALIVE
int32_t ferro_browser_sample_start(const char *element_id) {
    FerroStatus st = ferro_app_init_hosted(
        FERRO_HOSTED_ACCESSIBILITY_ENABLED | FERRO_HOSTED_ALLOW_SOFTWARE_WEBGL);
    if (st != FERRO_OK) {
        fprintf(stderr, "ferro_app_init_hosted failed: %s\n", ferro_last_error());
        return (int32_t)st;
    }

    int64_t border_ty = ferro_type_id("Border", -1);
    int64_t panel_ty = ferro_type_id("StackPanel", -1);
    int64_t text_ty = ferro_type_id("TextBlock", -1);
    if (border_ty <= 0 || panel_ty <= 0 || text_ty <= 0) {
        fprintf(stderr, "ferro_type_id failed: %s\n", ferro_last_error());
        return (int32_t)FERRO_NOT_FOUND;
    }

    FerroHandle root = ferro_create(border_ty);
    ferro_set_str(root, ferro_property_id("Background", -1), "#1E3A8A", -1);
    ferro_set_str(root, ferro_property_id("Padding", -1), "24", -1);

    FerroHandle panel = ferro_create(panel_ty);
    ferro_set_f64(panel, ferro_property_id("Spacing", -1), 12.0);

    FerroHandle title = ferro_create(text_ty);
    ferro_set_str(title, ferro_property_id("Text", -1), "Hello from FerroUI C ABI", -1);
    ferro_set_f64(title, ferro_property_id("FontSize", -1), 24.0);
    ferro_set_str(title, ferro_property_id("Foreground", -1), "#FFFFFF", -1);
    ferro_add_child(panel, title);

    FerroHandle badge = ferro_create(border_ty);
    ferro_set_f64(badge, ferro_property_id("Width", -1), 160.0);
    ferro_set_f64(badge, ferro_property_id("Height", -1), 40.0);
    ferro_set_str(badge, ferro_property_id("CornerRadius", -1), "8", -1);
    ferro_set_str(badge, ferro_property_id("Background", -1), "#F59E0B", -1);
    ferro_add_child(panel, badge);

    ferro_set_handle(root, ferro_property_id("Child", -1), panel);

    g_view = ferro_view_create((void *)element_id, FERRO_VIEW_BROWSER);
    if (g_view == 0) {
        fprintf(stderr, "ferro_view_create failed: %s\n", ferro_last_error());
        return (int32_t)FERRO_ERROR;
    }
    st = ferro_set_handle(g_view, ferro_property_id("Content", -1), root);
    if (st != FERRO_OK) {
        fprintf(stderr, "ferro_set_handle(Content) failed: %s\n", ferro_last_error());
        return (int32_t)st;
    }

    ferro_release(badge);
    ferro_release(title);
    ferro_release(panel);
    ferro_release(root);
    return 0;
}

EMSCRIPTEN_KEEPALIVE
void ferro_browser_sample_free(void *ptr) {
    free(ptr);
}
