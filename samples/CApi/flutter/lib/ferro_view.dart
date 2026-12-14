// A widget that shows content of FerroUI (#1490). Each platform hosts the native view of FerroUI
// in its own way (README.md):
//
//   macOS    a platform view: the factory of the runner (FerroPlatformView.swift) wraps the
//            NSView of a detached view of FerroUI.
//   Android  a platform view in hybrid composition: the factory of the runner
//            (FerroViewFactory.kt) creates the FerroView of ferroui-android, and its native handle
//            comes back over a channel.
//   Windows  Flutter has no platform views: the view of FerroUI is a child window of the window
//   Linux    of the Flutter view (an HWND, an X11 window, given by the runner over a channel),
//            placed over this widget from its layout.

import 'dart:io' show Platform;

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import 'ferroui/ferroui.dart' as ferro;

/// The channel the runners answer on: `parentWindow` (Windows, Linux) and `nativeHandle` (Android).
const MethodChannel _channel = MethodChannel('ferroui/host');

/// The view type the platform view factories are registered under (macOS, Android).
const String _viewType = 'ferroui/view';

/// Shows [content], an object of FerroUI, in a view of FerroUI the size of this widget.
class FerroView extends StatefulWidget {
  const FerroView({super.key, required this.content});

  final ferro.FerroObject content;

  @override
  State<FerroView> createState() => _FerroViewState();
}

class _FerroViewState extends State<FerroView> with WidgetsBindingObserver {
  ferro.HostView? _view;
  final GlobalKey _placeholder = GlobalKey();
  Rect? _placed;

  bool get _childWindow => Platform.isWindows || Platform.isLinux;

  @override
  void initState() {
    super.initState();
    if (Platform.isMacOS) {
      // The platform view factory places the native view.
      _show(ferro.HostView.create());
    } else if (_childWindow) {
      WidgetsBinding.instance.addObserver(this);
      _createChildWindow();
    }
  }

  Future<void> _createChildWindow() async {
    final parent = await _channel.invokeMethod<int>('parentWindow');
    if (!mounted || parent == null) {
      return;
    }
    final kind = Platform.isWindows ? ferro.HostViewKind.hwnd : ferro.HostViewKind.x11;
    setState(() => _show(ferro.HostView.create(parent: parent, kind: kind)));
    WidgetsBinding.instance.addPostFrameCallback((_) => _place());
  }

  Future<void> _onAndroidViewCreated(int id) async {
    final handle = await _channel.invokeMethod<int>('nativeHandle', id);
    if (!mounted || handle == null) {
      return;
    }
    setState(() => _show(ferro.HostView.create(parent: handle, kind: ferro.HostViewKind.android)));
  }

  void _show(ferro.HostView view) {
    view.setContent(widget.content);
    _view = view;
  }

  @override
  void didChangeMetrics() {
    WidgetsBinding.instance.addPostFrameCallback((_) => _place());
  }

  /// Places the child window over the placeholder, in the pixels of the Flutter view.
  void _place() {
    final view = _view;
    final box = _placeholder.currentContext?.findRenderObject() as RenderBox?;
    if (view == null || box == null || !box.hasSize || !mounted) {
      return;
    }
    final ratio = MediaQuery.devicePixelRatioOf(context);
    final origin = box.localToGlobal(Offset.zero);
    final rect = Rect.fromLTWH(
      (origin.dx * ratio).roundToDouble(),
      (origin.dy * ratio).roundToDouble(),
      (box.size.width * ratio).roundToDouble(),
      (box.size.height * ratio).roundToDouble(),
    );
    if (rect != _placed) {
      _placed = rect;
      view.setBounds(rect.left, rect.top, rect.width, rect.height);
    }
  }

  @override
  void dispose() {
    if (_childWindow) {
      WidgetsBinding.instance.removeObserver(this);
    }
    final view = _view;
    if (view != null) {
      view.closeView();
      view.release();
    }
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    if (Platform.isMacOS) {
      final view = _view;
      if (view == null) {
        return const SizedBox.expand();
      }
      return AppKitView(
        viewType: _viewType,
        creationParams: <String, Object>{'view': view.nativeHandle},
        creationParamsCodec: const StandardMessageCodec(),
      );
    }
    if (Platform.isAndroid) {
      // Hybrid composition: the FerroView draws into a SurfaceView of its own.
      return PlatformViewLink(
        viewType: _viewType,
        surfaceFactory: (context, controller) => AndroidViewSurface(
          controller: controller as AndroidViewController,
          gestureRecognizers: const <Factory<OneSequenceGestureRecognizer>>{},
          hitTestBehavior: PlatformViewHitTestBehavior.opaque,
        ),
        onCreatePlatformView: (params) => PlatformViewsService.initExpensiveAndroidView(
          id: params.id,
          viewType: _viewType,
          layoutDirection: TextDirection.ltr,
          creationParamsCodec: const StandardMessageCodec(),
          onFocus: () => params.onFocusChanged(true),
        )
          ..addOnPlatformViewCreatedListener(params.onPlatformViewCreated)
          ..addOnPlatformViewCreatedListener(_onAndroidViewCreated)
          ..create(),
      );
    }
    // Windows and Linux: a placeholder the child window covers, placed again after every layout.
    return LayoutBuilder(
      builder: (context, constraints) {
        WidgetsBinding.instance.addPostFrameCallback((_) => _place());
        return SizedBox.expand(key: _placeholder);
      },
    );
  }
}
