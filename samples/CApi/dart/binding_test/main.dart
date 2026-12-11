// The tests of the Dart bindings over the library (no window, no display):
//
//   make -C samples/CApi test-dart CARGO_FLAGS="--no-default-features --features type-tables"

import 'dart:io' show exit, stderr;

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
// status, never crash; with one, the whole shared-buffer pattern (docs/c-abi.md, section 20).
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

// The data of the event being handled, from a handler (docs/c-abi.md, section 22).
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

// An animation on the manual clock (docs/c-abi.md, section 24).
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

void main() {
  init();
  checkLibrary();
  testValues();
  testContentAndChildren();
  testAttachedProperties();
  testWrappers();
  testEvents();
  testErrors();
  testImages();
  testEventData();
  testAnimations();
  print('ok: $checks checks');
}
