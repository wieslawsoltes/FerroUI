// Microbenchmarks of FerroUI C ABI bindings overhead from Dart (Issue #2556, Epic #2549).
import '../../../../bindings/dart/full/ferroui.dart';

const int samples = 9;
double sink = 0.0;

double measure(void Function(int) fn, int iters) {
  for (var i = 0; i < iters; i++) {
    fn(i);
  }
  final res = List<double>.filled(samples, 0.0);
  final sw = Stopwatch();
  for (var s = 0; s < samples; s++) {
    sw.reset();
    sw.start();
    for (var i = 0; i < iters; i++) {
      fn(i);
    }
    sw.stop();
    res[s] = (sw.elapsedMicroseconds * 1000.0) / iters;
  }
  res.sort();
  return res[samples ~/ 2];
}

void run(String name, void Function(int) fn, int iters) {
  final ns = measure(fn, iters);
  print('${name.padRight(48)} ${ns.toStringAsFixed(1).padLeft(9)} ns/op');
}

void main() {
  init();
  final textProp = propertyId('Text');
  final fontSizeProp = propertyId('FontSize');
  final tb = TextBlock()..text = 'Hello, World!';
  final root = Border();

  final labels = List<String>.generate(100, (i) => 'Item $i');
  const texts = ['Hello, World!', 'Clicked 1 time'];
  final enc = FerroFrameEncoder();

  final tbl = FerroSignalTable(1024);
  final sizeSig = tbl.createF64(12.0);
  sizeSig.bind(tb, fontSizeProp);
  tbl.apply();

  final blocks = List<TextBlock>.generate(100, (_) => TextBlock());
  final sigs = List<FerroSignal>.generate(100, (i) {
    final s = tbl.createF64(12.0);
    s.bind(blocks[i], fontSizeProp);
    return s;
  });
  tbl.apply();

  print('call_overhead (Dart): the median of $samples samples');
  run('write FontSize (double)', (i) => tb.fontSize = (i & 1) != 0 ? 13.0 : 12.0, 200000);
  run('read FontSize with a fallback', (_) => sink = tb.fontSize, 200000);
  run('write Text (ASCII)', (i) => tb.text = texts[i & 1], 200000);
  run('PropertyId("FontSize")', (_) => sink = propertyId('FontSize').toDouble(), 200000);
  run('FerroAbiLifetimes.handleCount()', (_) => sink = FerroAbiLifetimes.handleCount().toDouble(), 200000);
  run('FrameEncoder: 100 text blocks (encode only)', (i) {
    enc.reset();
    enc.open(FerroTypes.StackPanel, 0);
    for (var n = 0; n < 100; n++) {
      enc.open(FerroTypes.TextBlock, n + 1);
      enc.str(textProp, n == 0 ? texts[i & 1] : labels[n]);
      enc.close();
    }
    enc.close();
    sink = enc.length.toDouble();
  }, 20000);
  run('frame: 100 text blocks, one changes (bytes)', (i) {
    enc.reset();
    enc.open(FerroTypes.StackPanel, 0);
    for (var n = 0; n < 100; n++) {
      enc.open(FerroTypes.TextBlock, n + 1);
      enc.str(textProp, n == 0 ? texts[i & 1] : labels[n]);
      enc.close();
    }
    enc.close();
    enc.commit(root);
  }, 5000);
  FerroFrameEncoder.clear(root);
  run('signal: a store and an apply (FontSize)', (i) {
    sizeSig.setF64((i & 1) != 0 ? 13.0 : 12.0);
    tbl.apply();
  }, 200000);
  run('100 setter calls', (i) {
    final v = (i & 1) != 0 ? 13.0 : 12.0;
    for (var n = 0; n < 100; n++) {
      blocks[n].fontSize = v;
    }
  }, 5000);
  run('signal: 100 stores and one apply', (i) {
    final v = (i & 1) != 0 ? 13.0 : 12.0;
    for (var n = 0; n < 100; n++) {
      sigs[n].setF64(v);
    }
    tbl.apply();
  }, 5000);
  run('signal: a load of a watched value', (_) => sink = sizeSig.getF64(), 500000);

  if (sink.isNaN) print('NaN');
  for (final b in blocks) b.release();
  root.release();
  tb.release();
}
