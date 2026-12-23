// The tests of the Dart bindings over the library (no window, no display):
//
//   make -C samples/CApi test-dart CARGO_FLAGS="--no-default-features --features type-tables"

import 'dart:ffi' as ffi;
import 'dart:io' show Platform, exit, stderr;

import '../../../../bindings/dart/full/ferroui.dart';

var checks = 0;

void check(bool condition, String what) {
  checks += 1;
  if (!condition) {
    stderr.writeln('failed: $what');
    exit(1);
  }
}

void testValues() {
  final text = TextBlock()
    ..text = 'Hello'
    ..fontSize = 20
    ..opacity = 0.5
    ..isVisible = false;
  check(text.text == 'Hello', 'text');
  check(text.fontSize == 20, 'font size');
  check(text.opacity == 0.5, 'a property of a base');
  check(!text.isVisible, 'a boolean');

  final longer = 'x' * 500;
  text.text = longer;
  check(text.text == longer, 'a text longer than the first buffer');
  text.text = 'Zażółć';
  check(text.text == 'Zażółć', 'UTF-8');
  text.text = '';
  check(text.text == '', 'an empty text');
  text.release();

  final button = Button()..horizontalAlignment = HorizontalAlignment.center;
  check(button.horizontalAlignment == HorizontalAlignment.center, 'an enumeration');
  button.release();
}

void testContentAndChildren() {
  final button = Button()..content = 'Click me';
  check(button.content == 'Click me', 'content as text');

  final inner = TextBlock();
  button.contentObject = inner;
  final held = button.contentObject;
  check(held.handle == inner.handle, 'content as an object');
  held.release();

  final panel = StackPanel()..spacing = 4;
  final child = Border();
  panel.addChild(child);
  panel.removeChild(child);
  for (final FerroObject object in [button, inner, panel, child]) {
    object.release();
  }
}

void testAttachedProperties() {
  final grid = Grid();
  final child = Border();
  grid.addChild(child);
  Grid.setRow(child, 2);
  Grid.setColumn(child, 1);
  check(Grid.getRow(child) == 2, 'attached row');
  check(Grid.getColumn(child) == 1, 'attached column');
  child.release();
  grid.release();
}

void testWrappers() {
  final border = Border()..width = 10;
  final control = Control.of(border);
  check(control.handle == border.handle, 'the same handle');
  check(control.width == 10, 'through another wrapper');
  border.release();
}

void testEvents() {
  final button = Button();
  final click = eventId('Click');
  var clicks = 0;
  button.onClick((sender) {
    clicks += 1;
    sender.content = 'Clicked';
  });
  raiseEvent(button, click);
  check(clicks == 1, 'the handler ran');
  check(button.content == 'Clicked', 'with its sender');

  var counted = 0;
  final subscription = button.onClick((_) => counted += 1);
  raiseEvent(button, click);
  check(counted == 1, 'a second handler');
  subscription.cancel();
  raiseEvent(button, click);
  check(counted == 1, 'cancelled');
  check(clicks == 3, 'the first one still runs');

  // What a handler throws stops at the boundary of the C ABI.
  button.onClick((_) => throw StateError('from the handler'));
  raiseEvent(button, click);
  check(clicks == 4, 'after a throw');
  button.release();
}

void testErrors() {
  final border = Border();
  var thrown = false;
  try {
    // `Text` is not a property of a border.
    TextBlock.of(border).text = 'no';
  } on FerroError catch (error) {
    thrown = true;
    check(error.message.contains('Text'), 'with the message of the library');
  }
  check(thrown, 'a typed error');
  border.release();
}

// Bitmaps belong to the renderer of an application: without one (these tests) they throw with their
// status, never crash; with one, the whole shared-buffer pattern (docs/c-abi.md, section 32).
void testImages() {
  const notSupported = -12;
  try {
    final bitmap = Bitmap.create(8, 8);
    final lock = bitmap.lock();
    check(lock.width == 8 && lock.stride >= 32, 'the memory of a lock');
    lock.memory[0] = 7;
    lock.release();
    check(bitmap.generation == 2, 'a release after a write raises the generation');
    check(bitmap.readPixels(0, 0, 1, 1, 4)[0] == 7, 'read back');
    bitmap.release();
  } on FerroError catch (error) {
    check(error.status == notSupported, 'a bitmap needs a renderer');
  }
  final button = Button();
  var thrown = false;
  try {
    BufferLock(button);
  } on FerroError catch (error) {
    thrown = error.status == notSupported;
  }
  check(thrown, 'a button has no memory to lock');
  button.release();
}

// The data of the event being handled, from a handler (docs/c-abi.md, section 34).
void testEventData() {
  final button = Button();
  var handled = -1.0;
  var fromSource = false;
  button.onClick((sender) {
    handled = Event.value(Event.handled);
    final source = Event.source();
    fromSource = source.handle == sender.handle;
    source.release();
    Event.setHandled();
  });
  raiseEvent(button, eventId('Click'));
  check(handled == 0 && fromSource, 'the data of the event from a handler');
  check(Event.value(Event.key).isNaN, 'no event outside a handler');
  button.release();
}

// An animation on the manual clock (docs/c-abi.md, section 36).
void testAnimations() {
  animationClockManual(true);
  final text = TextBlock();
  final opacity = propertyId('Opacity');
  final fade = KeyFrameAnimation(1.0)
    ..keyFrame(0, opacity, 0)
    ..keyFrame(1, opacity, 1)
    ..setEasing('LinearEasing');
  final run = fade.start(text);
  animationClockAdvance(0);
  animationClockAdvance(0.5);
  check((text.opacity - 0.5).abs() < 1e-6, 'an animation on the manual clock');
  run.stop();
  check(text.opacity == 1.0, 'a stopped run gives the value back');
  animationClockManual(false);
  fade.release();
  text.release();
}

void testModelV2AndTrimmed({required bool trimmed}) {
  check(FERRO_CONTROLS_CLICK_MODE_RELEASE == 0 && FERRO_CONTROLS_CLICK_MODE_PRESS == 1, 'model v2 constants');
  check(hasSymbol('ferro_init'), 'core symbol present');
  check(!hasSymbol('ferro_nonexistent_symbol_for_trimmed_test'), 'unknown symbol absent');

  if (trimmed) {
    check(!hasSymbol('ferro_operation_new'), 'trimmed library omits operations');
    check(!hasSymbol('ferro_bitmap_create'), 'trimmed library omits images');
    var bitmapFailed = false;
    try {
      Bitmap.create(8, 8);
    } on FerroError catch (error) {
      bitmapFailed = error.status == ferroNotSupported && error.message.contains('ferroui.json');
    }
    check(bitmapFailed, 'trimmed library Bitmap.create reports FERRO_NOT_SUPPORTED naming ferroui.json');
  }

  if (hasSymbol('ferro_operation_new')) {
    final op = FerroOperation.create();
    check(op.status == ferroPending, 'operation starts pending');
    op.progress = 0.5;
    check((op.progress - 0.5).abs() < 1e-6, 'operation progress round-trip');
    op.value = 42;
    op.complete(ferroOk);
    check(op.status == ferroOk, 'operation completed');
    check(op.value == 42, 'operation value round-trip');
    op.release();
  } else {
    var thrown = false;
    try {
      FerroOperation.create();
    } on FerroError catch (error) {
      thrown = error.status == ferroNotSupported && error.message.contains('ferroui.json');
    }
    check(thrown, 'trimmed library FerroOperation.create reports FERRO_NOT_SUPPORTED naming ferroui.json');
  }

  final emptySlice = SliceView(ffi.nullptr, 0, 4, 0);
  check(emptySlice.asFloat32List().isEmpty, 'SliceView Float32List');
  emptySlice.release();

  if (!hasSymbol('ferro_button_click_mode')) {
    var thrown = false;
    try {
      ferro_button_click_mode(0, ffi.nullptr);
    } on FerroError catch (error) {
      thrown = error.status == ferroNotSupported && error.message.contains('ferroui.json');
    }
    check(thrown, 'absent generated symbol reports FERRO_NOT_SUPPORTED naming ferroui.json');
  }
}

void testSignalsFramesAndFullAbi() {
  check(FerroAbiCore.abiVersion() == FerroConstants.FERRO_ABI_VERSION, 'FerroAbiCore.abiVersion');

  final signals = FerroSignalTable(128);
  final fontSig = signals.createF64(14.0);
  final countSig = signals.createI64(7);
  final visSig = signals.createBool(true);
  check(fontSig.getF64() == 14.0 && countSig.getI64() == 7 && visSig.getBool(), 'signal initial values');
  check(!fontSig.setF64IfChanged(14.0), 'setF64IfChanged short-circuits identical value');
  check(fontSig.setF64IfChanged(18.5) && fontSig.getF64() == 18.5, 'setF64IfChanged writes new value');

  final tb = TextBlock();
  final binding = fontSig.bind(tb, FerroProps.fontSize);
  withFerroBatch(() {
    fontSig.setF64(22.0);
    check(signals.apply() == 0, 'apply deferred inside withFerroBatch');
  });
  check(tb.fontSize == 22.0, 'withFerroBatch flushes on outermost exit');
  FerroSignal.unbind(binding);

  final root = Border();
  final frame = FerroFrameEncoder()
    ..open(FerroTypes.StackPanel, 10)
    ..f64(FerroProps.spacing, 6.0)
    ..open(FerroTypes.TextBlock, 1)
    ..str(FerroProps.text, 'FrameText')
    ..bind(FerroProps.fontSize, fontSig.slot)
    ..close()
    ..close();
  check(frame.length > 0 && frame.length % 8 == 0, 'FerroFrameEncoder 8-byte alignment');
  frame.commit(root);
  final childObj = FerroFrameEncoder.find(root, 1);
  check(childObj != null, 'FerroFrameEncoder.find locates child');
  if (childObj != null) {
    final childTb = TextBlock.of(childObj);
    check(childTb.text == 'FrameText', 'FerroFrameEncoder text committed');
    fontSig.setF64(30.0);
    check(signals.apply() >= 1 && childTb.fontSize == 30.0, 'bound frame signal applied');
    childObj.release();
  }
  FerroFrameEncoder.clear(root);
  root.release();
  tb.release();
  fontSig.free();
  countSig.free();
  visSig.free();

  if (hasSymbol('ferro_operation_new')) {
    final opId = FerroAbiOperations.operationNew();
    check(opId > 0 && FerroAbiOperations.operationStatus(opId) == ferroPending, 'FerroAbiOperations works');
    check(FerroAbiOperations.operationRelease(opId) == ferroOk, 'FerroAbiOperations release');
  } else {
    var thrown = false;
    try {
      FerroAbiOperations.operationNew();
    } on FerroError catch (err) {
      thrown = err.status == ferroNotSupported && err.message.contains('ferroui.json');
    }
    check(thrown, 'trimmed FerroAbiOperations reports FERRO_NOT_SUPPORTED naming ferroui.json');
  }
}

void main() {
  final trimmed = Platform.environment['FERROUI_TRIMMED'] == '1';
  init();
  checkLibrary();
  testValues();
  testContentAndChildren();
  testAttachedProperties();
  testWrappers();
  testEvents();
  testErrors();
  testSignalsFramesAndFullAbi();
  if (!trimmed) {
    testImages();
    testEventData();
    testAnimations();
  }
  testModelV2AndTrimmed(trimmed: trimmed);
  print('ok: $checks checks');
}
