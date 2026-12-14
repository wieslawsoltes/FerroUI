// A Flutter application with a view of FerroUI (#1490, docs/c-abi.md, section 19): the Flutter
// side counts the clicks of a button of FerroUI, and a Flutter button changes a text of FerroUI.
//
// The library runs host-driven: Flutter owns the loop of the platform thread, and FerroHost pumps
// the framework from the event loop of the isolate. Dart must run on the platform thread (the
// merged platform and UI threads of Flutter); see README.md for the steps of each platform.

import 'dart:io' show Platform;

import 'package:flutter/material.dart';

import 'ferro_view.dart';
import 'ferroui/ferroui.dart' as ferro;

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  // On Linux the platform joins the main context of GLib, which the GTK runner runs.
  ferro.FerroHost.init(flags: Platform.isLinux ? ferro.FerroHost.glib : 0);
  runApp(const SampleApp());
}

class SampleApp extends StatelessWidget {
  const SampleApp({super.key});

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'FerroUI in Flutter',
      theme: ThemeData(colorSchemeSeed: Colors.indigo, useMaterial3: true),
      home: const SamplePage(),
    );
  }
}

class SamplePage extends StatefulWidget {
  const SamplePage({super.key});

  @override
  State<SamplePage> createState() => _SamplePageState();
}

class _SamplePageState extends State<SamplePage> {
  late final ferro.StackPanel _panel;
  late final ferro.TextBlock _text;
  late final ferro.Button _button;
  late final ferro.Subscription _clicks;
  int _clicked = 0;
  int _sent = 0;

  @override
  void initState() {
    super.initState();
    _text = ferro.TextBlock()
      ..text = 'Hello from FerroUI'
      ..fontSize = 24;
    _button = ferro.Button()
      ..horizontalAlignment = ferro.HorizontalAlignment.center
      ..content = 'Click me';
    // A handler of FerroUI that changes the state of Flutter.
    _clicks = _button.onClick((sender) => setState(() => _clicked += 1));
    _panel = ferro.StackPanel()
      ..horizontalAlignment = ferro.HorizontalAlignment.center
      ..verticalAlignment = ferro.VerticalAlignment.center
      ..spacing = 12
      ..addChild(_text)
      ..addChild(_button);
  }

  @override
  void dispose() {
    _clicks.cancel();
    for (final object in [_button, _text, _panel]) {
      object.release();
    }
    super.dispose();
  }

  void _send() {
    _sent += 1;
    _text.text = 'Flutter says hello ($_sent)';
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('FerroUI in Flutter')),
      body: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.all(16),
            child: Row(
              children: [
                Expanded(child: Text('The button of FerroUI was clicked $_clicked times.')),
                FilledButton(onPressed: _send, child: const Text('Change the text of FerroUI')),
              ],
            ),
          ),
          Expanded(
            child: Padding(
              padding: const EdgeInsets.all(16),
              child: DecoratedBox(
                decoration: BoxDecoration(border: Border.all(color: Theme.of(context).dividerColor)),
                child: FerroView(content: _panel),
              ),
            ),
          ),
        ],
      ),
    );
  }
}
