/* Compiled markup through the C ABI (docs/c-abi.md, section 30): the window of the hello world
 * with its content written in compiled/Main.xaml, compiled at build time into the library of this
 * program (compiled.ferroui.json), and the helpers of ferroui_helpers.h.
 *
 *   make -C samples/CApi run-compiled      (macOS: builds the library of the manifest)
 */

#include <stdio.h>

#include "ferroui_app.h"
#include "ferroui_helpers.h"

static int64_t clicks;
static FerroHandle title;

static int64_t on_click(int64_t token, FerroHandle sender, int64_t arg) {
    (void)token;
    (void)sender;
    (void)arg;
    char text[64];
    clicks += 1;
    snprintf(text, sizeof text, "Clicked %lld times", (long long)clicks);
    return ferro_set_str(title, FERRO_PROP("Text"), text, -1);
}

static int64_t on_start(int64_t token) {
    (void)token;
    FerroHandle elements[FERRO_APP_COMPILED_MAIN_COUNT];
    FerroHandle root = ferro_app_load_compiled_main(elements);
    if (root == 0) {
        fprintf(stderr, "compiled: %s\n", ferro_last_error());
        return 1;
    }
    title = elements[FERRO_APP_COMPILED_MAIN_TITLE];
    FERRO_AUTO FerroHandle counter = elements[FERRO_APP_COMPILED_MAIN_COUNTER];
    FERRO_TRY(ferro_subscribe(counter, FERRO_EVENT("Click"), on_click, 0));
    FERRO_AUTO FerroHandle window = ferro_new_window("Compiled markup", root);
    FERRO_CHECK_HANDLE(window, failed);
    FERRO_TRY(ferro_show(window));
    return 0;
failed:
    fprintf(stderr, "compiled: %s\n", ferro_last_error());
    return 1;
}

int main(void) {
    if (!ferro_app_check()) {
        fprintf(stderr, "compiled: the library was built for another manifest\n");
        return 1;
    }
    if (ferro_app_register_types() != 0) {
        fprintf(stderr, "compiled: %s\n", ferro_last_error());
        return 1;
    }
    return ferro_app_run(NULL, on_start, 0) == FERRO_OK ? 0 : 1;
}
