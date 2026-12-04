// The platform view of FerroUI on Android (#1490): a FerroView of ferroui-android per platform view
// of the type `ferroui/view`, and the channel `ferroui/host`, which answers `nativeHandle` with the
// native handle of the FerroView of a platform view (`ferro_view_create` with `FERRO_VIEW_ANDROID`).
//
// Register it in MainActivity.kt:
//
//     override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
//         super.configureFlutterEngine(flutterEngine)
//         FerroViewFactory.register(flutterEngine)
//     }

package org.ferroui.samples.flutter

import android.content.Context
import android.view.View
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel
import io.flutter.plugin.common.StandardMessageCodec
import io.flutter.plugin.platform.PlatformView
import io.flutter.plugin.platform.PlatformViewFactory
import org.ferroui.android.FerroView

class FerroViewFactory : PlatformViewFactory(StandardMessageCodec.INSTANCE) {
    private val views = HashMap<Int, FerroView>()

    override fun create(context: Context, viewId: Int, args: Any?): PlatformView {
        val view = FerroView(context)
        views[viewId] = view
        return object : PlatformView {
            override fun getView(): View = view

            override fun dispose() {
                views.remove(viewId)
                view.dispose()
            }
        }
    }

    /** The native handle of the FerroView of the platform view `viewId`, or null. */
    fun nativeHandle(viewId: Int): Long? = views[viewId]?.nativeHandle

    companion object {
        fun register(engine: FlutterEngine) {
            val factory = FerroViewFactory()
            engine.platformViewsController.registry.registerViewFactory("ferroui/view", factory)
            MethodChannel(engine.dartExecutor.binaryMessenger, "ferroui/host").setMethodCallHandler { call, result ->
                when (call.method) {
                    "nativeHandle" -> {
                        val handle = (call.arguments as? Int)?.let { factory.nativeHandle(it) }
                        if (handle != null) {
                            result.success(handle)
                        } else {
                            result.error("unknown-view", "no FerroView for this platform view", null)
                        }
                    }
                    else -> result.notImplemented()
                }
            }
        }
    }
}
