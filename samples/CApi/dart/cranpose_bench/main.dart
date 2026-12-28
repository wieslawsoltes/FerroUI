// Dart Cranpose benchmark suite over FerroUI Dart FFI bindings (Issue #2556, Epic #2549).
// Full 1:1 parity with samples/CApi/cranpose_bench/main.c: Still Wall, Gauntlet
// (100% viewport fill, CharacterEllipsis, StackedLayers in content > area), and
// Patchwork + Chat (O(1) panelMoveChild, batched FerroFrameEncoder ScrollPatch,
// 6x4 TableBlock, 512-pt StreamGeometry Charts) in direct and shared-memory signal modes.

import 'dart:convert' show utf8;
import 'dart:ffi' as ffi;
import 'dart:io' show Platform, exit, stderr;
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:ffi/ffi.dart' as pkg;

import '../../../../bindings/dart/full/ferroui.dart';

const double winWidth = 1280.0;
const double winHeight = 820.0;
const int rollingWindow = 16;
const int postCount = 5000;
const int barCount = 24;
const int cardRowsPerCluster = 5;
const int avatarCount = 8;
const int avatarSize = 64;
const int sparkPoints = 48;
const int layerColumns = 8;

const double wallGap = 1.0;
const double wallClockHeight = 24.0;
const double wallClockText = 14.0;
const double wallCorner = 2.0;
const double wallCursorWidth = 2.0;
const int wallBackgroundArgb = 0xFF0F1220;
const double wallWidth = 1280.0;
const double wallHeight = 740.0;

const double pwGap = 1.0;
const int pwPatchColumns = 3;
const int pwPatchRows = 3;
const int pwJump = 37;
const int pwChartPoints = 512;
const double pwChartStroke = 1.0;
const int pwCardFrames = 32;
const int pwDepth = 12;
const int pwPileAlpha = 0x99;
const int pwPileOpaqueArgb = 0xFF000000;

const double chatWidth = 320.0;
const int chatTokensPerFrame = 4;
const int chatTokenChars = 6;
const int chatGifHold = 2;
const double chatSpinnerSize = 16.0;
const double chatSpinDegrees = 12.0;
const double chatGifSize = 64.0;
const double chatText = 12.0;
const double chatHeadingText = 14.0;
const double chatCodeText = 11.0;
const int chatBgArgb = 0xFF14182B;
const int chatUserArgb = 0xFF2B3A67;
const int chatPanelArgb = 0xFF0B0E1A;
const int chatTurnLen = 15;
const double gauntletScrollPerFrame = 3.0;

// Canonical FerroUI enum values (bindings/model/ferroui-api.json)
const int orientHorizontal = 0;
const int wrapWrap = 1;
const int hAlignLeft = 1;
const int hAlignCenter = 2;
const int hAlignRight = 3;
const int vAlignTop = 1;
const int vAlignCenter = 2;
const int scrollDisabled = 0;
const int scrollHidden = 2;
const int stretchUniformToFill = 3;

const int ferroBaseControl = 1;
const int ferroSignalI64 = 1;
const int ferroPropAffectsRender = 4;
const int ferroFillNonZero = 1;
const int ferroPixelRgba8888 = 2;
const int ferroAlphaOpaque = 2;

const int chatKindUser = 0;
const int chatKindHeading = 1;
const int chatKindParagraph = 2;
const int chatKindCode = 3;
const int chatKindTable = 4;
const int chatKindGif = 5;
const int chatKindButtons = 6;

const List<int> paletteArgb = [
  0xFFEF4444, 0xFFF97316, 0xFFEAB308, 0xFF22C55E,
  0xFF14B8A6, 0xFF3B82F6, 0xFF8B5CF6, 0xFFEC4899,
];
const List<String> paletteHex = [
  '#FFEF4444', '#FFF97316', '#FFEAB308', '#FF22C55E',
  '#FF14B8A6', '#FF3B82F6', '#FF8B5CF6', '#FFEC4899',
];
const List<int> chipBgArgb = [
  0xFFFEE2E2, 0xFFFFEDD5, 0xFFFEF9C3, 0xFFDCFCE7,
  0xFFCCFBF1, 0xFFDBEAFE, 0xFFEDE9FE, 0xFFFCE7F3,
];
const List<String> chipBgHex = [
  '#FFFEE2E2', '#FFFFEDD5', '#FFFEF9C3', '#FFDCFCE7',
  '#FFCCFBF1', '#FFDBEAFE', '#FFEDE9FE', '#FFFCE7F3',
];
const List<int> gradientEndArgb = [
  0xFF7F1D1D, 0xFF7C2D12, 0xFF713F12, 0xFF14532D,
  0xFF134E4A, 0xFF1E3A8A, 0xFF4C1D95, 0xFF831843,
];
const List<int> levelBgArgb = [0xFFF1F5F9, 0xFFE2E8F0];

const List<String> words = [
  'lorem', 'ipsum', 'dolor', 'sit', 'amet', 'consectetur', 'adipiscing', 'elit',
  'sed', 'do', 'eiusmod', 'tempor', 'incididunt', 'ut', 'labore', 'et', 'dolore',
  'magna', 'aliqua', 'enim', 'ad', 'minim', 'veniam', 'quis', 'nostrud',
  'exercitation', 'ullamco', 'laboris', 'nisi', 'aliquip', 'ex', 'ea', 'commodo',
  'consequat', 'duis', 'aute', 'irure', 'in', 'reprehenderit', 'voluptate',
  'velit', 'esse', 'cillum', 'fugiat', 'nulla', 'pariatur',
];
const List<String> firstNames = [
  'Ada', 'Linus', 'Grace', 'Alan', 'Barbara', 'Dennis', 'Ken', 'Margaret',
  'Edsger', 'Donald', 'Frances', 'John', 'Radia', 'Tim', 'Guido', 'Bjarne',
];
const List<String> lastNames = [
  'Lovelace', 'Torvalds', 'Hopper', 'Turing', 'Liskov', 'Ritchie', 'Thompson', 'Hamilton',
  'Dijkstra', 'Knuth', 'Allen', 'McCarthy', 'Perlman', 'Berners', 'Rossum', 'Stroustrup',
];
const List<String> tags = [
  '#rust', '#kotlin', '#compose', '#android', '#gpu', '#layout',
  '#text', '#perf', '#wgpu', '#skia', '#ui', '#mobile',
];
const List<String> chatTexts = [
  'Why does the list stutter when one row changes?',
  'What happens in a frame',
  'The list stutters because a small change starts a large amount of work. The row that changed shows a counter, and the counter gets a new value on every frame. The row measures its text again, which is right, because the text is new. The row then tells its parent that its size may have changed. The parent does not check whether the size really changed. It measures and places every one of its children again, the ones on the screen and the ones kept ready beyond its edges. Each child measures its own text again, although none of that text changed. A frame that should cost one row costs the whole list, and the cost grows with the number of rows, not with the size of the change.',
  'The profile shows the same thing from the other side. Most of the frame goes to text shaping, and nearly all of the shaped strings are equal to the strings of the frame before. The cache of shaped text does not help, because the list asks for each string at a width that differs by a fraction of a point from the width of the last frame, so every lookup misses. Drawing takes a small part of the frame and does not change, because the picture is almost the same.',
  'Three things to change',
  '- Give the row a fixed height. A row whose size cannot change needs no new layout of its parent, so the work stops at the row.',
  '- Round the width that the list passes to its rows to whole points. Equal strings then meet equal widths, and the cache of shaped text answers.',
  '- Read the counter in the draw phase where the toolkit allows it. A value that changes only what is drawn should not start composition or layout.',
  '// Measure only the row that changed.\nfn relayout(rows: &mut [Row], dirty: usize) -> f32 {\n    let row = &mut rows[dirty];\n    if row.width == 320.0 {\n        return row.height;\n    }\n    row.label = "measured";\n    row.height = row.measure(320.0);\n    row.height\n}\n\n// A row of fixed height ends the pass.\nfn place(rows: &mut [Row], first: usize) {\n    let mut top = 0.0;\n    for row in &mut rows[first..] {\n        row.top = top;\n        top = top + row.height;\n    }\n}\n',
  'With the boundary in place the frame lays out one row and leaves the others alone. I ran the list of two thousand rows before and after the change, on the same device and at the same scroll position. These are the passes of one frame, as the median of three hundred frames:',
  '',
  '',
  'Drawing is now the largest pass, and it did not move. The next step is to keep the drawing of the rows that did not change and to draw only the row with the counter. That needs a look at how the list records its rows, which I have not read yet. The picture above turns while the benchmark runs; it stops when the run ends. Tell me whether to apply the three changes, or to show the diff first.',
  '',
  'Waiting for your answer.',
];
const List<List<String>> tableCells = [
  ['Pass', 'Before', 'After', 'Change'],
  ['Compose', '1.92 ms', '0.31 ms', '-84%'],
  ['Measure', '4.70 ms', '0.22 ms', '-95%'],
  ['Place', '1.18 ms', '0.09 ms', '-92%'],
  ['Draw', '2.46 ms', '2.41 ms', '-2%'],
  ['Frame', '10.26 ms', '3.03 ms', '-70%'],
];

class CpRng {
  int state;
  CpRng(int seed) : state = ((((seed & 0xFFFFFFFF) * 0x9E3779B9) & 0xFFFFFFFF) ^ 0xA5A5A5A5) {
    if (state == 0) state = 1;
  }
  int next() {
    var x = state;
    x = (x ^ ((x << 13) & 0xFFFFFFFF)) & 0xFFFFFFFF;
    x = (x ^ (x >> 17)) & 0xFFFFFFFF;
    x = (x ^ ((x << 5) & 0xFFFFFFFF)) & 0xFFFFFFFF;
    state = x;
    return x;
  }
  int below(int bound) => next() % bound;
  double unit() => (next() >> 8) / 16777216.0;
}

class CpPost {
  final int color;
  final String title, body, subtitle;
  final String tag0, tag1, tag2;
  final int tag0Color, tag1Color, tag2Color;
  final String stat0, stat1, stat2;
  CpPost(this.color, this.title, this.body, this.subtitle, this.tag0, this.tag0Color,
      this.tag1, this.tag1Color, this.tag2, this.tag2Color, this.stat0, this.stat1, this.stat2);
}

String compactCount(int v) => v >= 1000 ? '${v ~/ 1000}.${(v % 1000) ~/ 100}k' : '$v';

String buildSentence(CpRng rng, int minW, int maxW, bool dot) {
  final count = minW + rng.below(maxW - minW + 1);
  final sb = StringBuffer();
  for (var i = 0; i < count; i++) {
    if (i > 0) sb.write(' ');
    final w = words[rng.below(46)];
    if (i == 0 && w.isNotEmpty) {
      sb.write(w[0].toUpperCase());
      sb.write(w.substring(1));
    } else {
      sb.write(w);
    }
  }
  if (dot) sb.write('.');
  return sb.toString();
}

List<CpPost> makePosts() {
  return List<CpPost>.generate(postCount, (i) {
    final rng = CpRng(i + 1);
    final fn = firstNames[rng.below(16)];
    final ln = lastNames[rng.below(16)];
    rng.below(59);
    rng.below(1000);
    final color = rng.below(8);
    final author = '$fn $ln';
    final title = buildSentence(rng, 4, 8, false);
    final body = buildSentence(rng, 22, 38, true);
    for (var b = 0; b < barCount; b++) rng.unit();
    final w0 = rng.below(12), w1 = rng.below(12), w2 = rng.below(12);
    final s0 = compactCount(rng.below(20000));
    final s1 = compactCount(rng.below(20000));
    final s2 = compactCount(rng.below(20000));
    rng.below(20000);
    return CpPost(color, title, body, 'by $author . ${tags[w0]}', tags[w0], w0 % 8, tags[w1], w1 % 8, tags[w2], w2 % 8, s0, s1, s2);
  });
}

class GauntletTier {
  final int columns, tickers, depth, layers, layerRows;
  final double scale;
  const GauntletTier(this.columns, this.scale, this.tickers, this.depth, this.layers, this.layerRows);
}

const List<GauntletTier> gauntletTiers = [
  GauntletTier(1, 1.00, 8, 6, 1, 2), GauntletTier(2, 0.85, 12, 8, 1, 2),
  GauntletTier(2, 0.70, 16, 10, 2, 3), GauntletTier(3, 0.60, 20, 12, 2, 3),
  GauntletTier(3, 0.50, 28, 14, 2, 4), GauntletTier(4, 0.45, 36, 16, 3, 4),
  GauntletTier(4, 0.40, 44, 20, 3, 5), GauntletTier(5, 0.35, 56, 24, 3, 5),
  GauntletTier(6, 0.30, 72, 28, 4, 6), GauntletTier(7, 0.27, 96, 32, 4, 6),
  GauntletTier(8, 0.25, 120, 40, 4, 7), GauntletTier(10, 0.20, 160, 48, 5, 7),
  GauntletTier(12, 0.18, 200, 56, 5, 8), GauntletTier(14, 0.16, 240, 64, 5, 8),
  GauntletTier(16, 0.14, 300, 72, 6, 9), GauntletTier(20, 0.12, 400, 80, 6, 10),
];
GauntletTier getGauntletTier(int t) => gauntletTiers[t.clamp(1, 16) - 1];

class CpTicker {
  final String symbol;
  final int baseCents, swingCents, step, phase;
  CpTicker(this.symbol, this.baseCents, this.swingCents, this.step, this.phase);
}

List<CpTicker> makeTickers(int count) {
  final rng = CpRng(31337);
  return List<CpTicker>.generate(count, (_) {
    final len = 3 + rng.below(2);
    final codes = List<int>.generate(len, (_) => 65 + rng.below(26));
    return CpTicker(String.fromCharCodes(codes), 1000 + rng.below(99000), 50 + rng.below(950), 1 + rng.below(9), rng.below(2000));
  });
}

int triangle(int v, int period) {
  final pos = ((v % period) + period) % period;
  return period ~/ 2 - (pos - period ~/ 2).abs();
}
int tickerCents(CpTicker q, int frame) => q.baseCents + (q.swingCents * (triangle(frame * q.step + q.phase, 2000) - 500)) ~/ 500;
double tickerShare(int baseC, int swingC, int step, int phase, int frame) {
  final wave = triangle(frame * step + phase, 2000);
  final cents = baseC + (swingC * (wave - 500)) ~/ 500;
  final raw = (cents - baseC + swingC) / (2.0 * swingC);
  return raw < 0.0 ? 0.0 : (raw > 1.0 ? 1.0 : raw);
}
int progressPermille(int card, int frame) => (frame * 3 + card * 37) % 1000;
double badgeDegrees(int card, int frame) => triangle(frame * 2 + card * 30, 40) * 0.5 - 5.0;
double layerX(int layer, int frame) => (48 + 28 * layer + triangle(frame * 2 + layer * 37, 160) - 40).toDouble();
double layerY(int layer, int frame) => (48 + 72 * layer + triangle(frame + layer * 53, 120) - 30).toDouble();
double layerDegrees(int layer, int frame) => triangle(frame + layer * 29, 48) * 0.5 - 6.0;
int layerCellColor(int layer, int cell) => (layer * 3 + cell) % 8;
double widthFraction(int frame) => 0.92 + 0.08 * triangle(frame * 3, 200) / 100.0;
double sparkValue(int card, int point, int frame) {
  final phase = (frame + card * 7.0) * 0.11;
  return 0.5 + 0.38 * math.sin(point * 0.32 + phase) + 0.08 * math.sin(point * 1.7 + card);
}

const List<double> wallW = [64, 54, 46, 40, 34, 30, 26, 22, 19, 16, 14, 12, 10, 8, 7, 6, 5, 5, 4, 3];
const List<double> wallH = [40, 34, 29, 25, 21, 18, 16, 14, 12, 10, 9, 8, 7, 6, 5, 4, 4, 3, 3, 3];
int wallFit(double space, double tile) => math.max(1, ((space - wallGap) / (tile + wallGap)).floor());
int wallCursor(int frame, int tiles) => (frame * 37) % math.max(1, tiles);
void writeWallLabel(int idx, Uint8List dst) {
  final v = idx < 0 ? 0 : idx;
  dst[0] = 48 + (v ~/ 10000) % 10;
  dst[1] = 48 + (v ~/ 1000) % 10;
  dst[2] = 48 + (v ~/ 100) % 10;
  dst[3] = 48 + (v ~/ 10) % 10;
  dst[4] = 48 + v % 10;
}
void writeWallValue(int idx, Uint8List dst) {
  final h = (((idx & 0xFFFFFFFF) * 2654435761) & 0xFFFFFFFF) >> 22;
  final v = h % 1000;
  dst[0] = 48 + (v ~/ 100) % 10;
  dst[1] = 48 + (v ~/ 10) % 10;
  dst[2] = 48 + v % 10;
}

class PatchTiles {
  final int columns, rows;
  final double width, height;
  PatchTiles(this.columns, this.rows, this.width, this.height);
}
class InTurn {
  final int columns, rows;
  InTurn(this.columns, this.rows);
  int step(int idx, int frame) => (idx ~/ math.max(1, columns) + frame) ~/ math.max(1, rows);
  int changedRow(int frame) => (rows - (frame % rows)) % rows;
}
PatchTiles pwTiles(double tw, double th, double pw, double ph) => PatchTiles(
  math.max(1, ((pw - pwGap) / (tw + pwGap)).floor()),
  math.max(1, ((ph - pwGap) / (th + pwGap)).floor()),
  tw, th,
);
class CardsSpec {
  final int columns, rows, slots;
  final double height;
  CardsSpec(this.columns, this.rows, this.slots, this.height);
}
CardsSpec makeCardsSpec(int cols, int rows, double th, double ph) {
  final cr = math.max(1, rows ~/ 4);
  final h = th + cr * (th + pwGap);
  final sl = math.max(1, ((ph - pwGap) / (h + pwGap)).truncate());
  return CardsSpec(cols, cr, sl, h);
}
(int, double, bool) cardsPlace(CardsSpec c, int place, int frame) {
  final moves = frame ~/ pwCardFrames;
  final along = (frame % pwCardFrames) / pwCardFrames;
  final pitch = c.height + pwGap;
  final came = (moves + 1) ~/ 2 + (moves + 1) % 2;
  if (moves % 2 == 0) {
    final id = came + c.slots - 1 - place;
    if (id < 0) return (-1, 0.0, false);
    return (id, pwGap + (place - 1.0 + along) * pitch, true);
  }
  if (place >= c.slots) return (-1, 0.0, false);
  final other = math.min(2, c.slots - 1);
  final t = 2.0 * along - 1.0;
  final reach = other * pitch * (1.0 - t.abs());
  final moved = place == 0 ? reach : (place == other ? -reach : 0.0);
  return (came + c.slots - 1 - place, pwGap + place * pitch + moved, true);
}
double chartValue(int idx, int pt) {
  final at = pt * 0.125;
  return 0.5 + 0.38 * math.sin(at * 0.32 + idx * 0.77) + 0.08 * math.sin(at * 1.7 + idx);
}
int reorderCount(int tiles) => math.max(1, (tiles * 2) ~/ 5);
int reorderSwap(int frame, int count) => (frame * pwJump) % math.max(1, count - 1);
int reorderUnits(int item) => ((((item & 0xFFFFFFFF) * 2654435761) & 0xFFFFFFFF) >> 22) % 3 + 1;
double reorderWidth(int units, double tw) => units * tw + (units - 1) * pwGap;
int scrollRows(int cols) => 100000 ~/ math.max(1, cols);
int scrollFirst(int frame, int total, int vis) => frame % (math.max(0, total - vis) + 1);
int paraChanged(int frame, int wordsCount) => (frame * pwJump) % math.max(1, wordsCount);
void paraPatch(Uint8List buf, int word, int num) {
  if (num < 0 || num >= 100000) return;
  final o = word * 6;
  var n = num;
  buf[o + 4] = 48 + n % 10; n ~/= 10;
  buf[o + 3] = 48 + n % 10; n ~/= 10;
  buf[o + 2] = 48 + n % 10; n ~/= 10;
  buf[o + 1] = 48 + n % 10; n ~/= 10;
  buf[o + 0] = 48 + n % 10;
}

int chatBlockKind(int slot) {
  final s = slot % chatTurnLen;
  if (s == 0) return chatKindUser;
  if (s == 1 || s == 4) return chatKindHeading;
  if (s == 8) return chatKindCode;
  if (s == 10) return chatKindTable;
  if (s == 11) return chatKindGif;
  if (s == 13) return chatKindButtons;
  return chatKindParagraph;
}
int chatBlockTokens(int slot) {
  final k = chatBlockKind(slot);
  if (k == chatKindHeading || k == chatKindParagraph || k == chatKindCode) {
    return (chatTexts[slot % chatTurnLen].length + chatTokenChars - 1) ~/ chatTokenChars;
  }
  return k == chatKindTable ? 6 : 1;
}
String chatDoing(int slot) => switch (chatBlockKind(slot)) {
  chatKindUser => 'Reading',
  chatKindHeading || chatKindParagraph => 'Writing',
  chatKindCode => 'Writing code',
  chatKindTable => 'Filling the table',
  chatKindGif => 'Drawing',
  _ => 'Waiting',
};
(int, int, int) chatTokenAfter(int countIn) {
  final count = math.max(1, countIn);
  final starts = List<int>.filled(chatTurnLen, 0);
  var total = 0;
  for (var i = 0; i < chatTurnLen; i++) { starts[i] = total; total += chatBlockTokens(i); }
  final idx = count - 1;
  final turn = idx ~/ total;
  final within = idx % total;
  var b = chatTurnLen - 1;
  while (starts[b] > within) b--;
  return (count, turn * chatTurnLen + b, within - starts[b] + 1);
}

void fillAvatarRgba(int idx, Uint8List dst) {
  const p = [
    [0xEF, 0x44, 0x44, 0x7F, 0x1D, 0x1D], [0xF9, 0x73, 0x16, 0x7C, 0x2D, 0x12],
    [0xEA, 0xB3, 0x08, 0x71, 0x3F, 0x12], [0x22, 0xC5, 0x5E, 0x14, 0x53, 0x2D],
    [0x14, 0xB8, 0xA6, 0x13, 0x4E, 0x4A], [0x3B, 0x82, 0xF6, 0x1E, 0x3A, 0x8A],
    [0x8B, 0x5C, 0xF6, 0x4C, 0x1D, 0x95], [0xEC, 0x48, 0x99, 0x83, 0x18, 0x43],
  ];
  final c = p[idx % 8];
  for (var y = 0; y < avatarSize; y++) {
    for (var x = 0; x < avatarSize; x++) {
      final t = ((x + y) * 255) ~/ (avatarSize * 2 - 2);
      final inv = 255 - t;
      final o = (y * avatarSize + x) * 4;
      dst[o] = (c[0] * inv + c[3] * t) ~/ 255;
      dst[o + 1] = (c[1] * inv + c[4] * t) ~/ 255;
      dst[o + 2] = (c[2] * inv + c[5] * t) ~/ 255;
      dst[o + 3] = 255;
    }
  }
}

void fillGifFrameRgba(int f, Uint8List dst) {
  const size = 32;
  final angle = f * 6.283185307179586 / 8.0;
  final dx = math.cos(angle) * 9.0, dy = math.sin(angle) * 9.0;
  for (var y = 0; y < size; y++) {
    for (var x = 0; x < size; x++) {
      final px = x + 0.5 - 16.0, py = y + 0.5 - 16.0;
      final dist = math.sqrt(px * px + py * py);
      final dot = math.sqrt((px - dx) * (px - dx) + (py - dy) * (py - dy));
      final o = (y * size + x) * 4;
      if (dot <= 4.0) { dst[o] = 96; dst[o + 1] = 165; dst[o + 2] = 250; dst[o + 3] = 255; }
      else if ((dist - 9.0).abs() <= 2.0) { dst[o] = 51; dst[o + 1] = 65; dst[o + 2] = 85; dst[o + 3] = 255; }
      else { dst[o] = 15; dst[o + 1] = 23; dst[o + 2] = 42; dst[o + 3] = 255; }
    }
  }
}

// Persistent native scratch buffers (zero malloc in hot loops)
int _strCap = 65536;
ffi.Pointer<ffi.Uint8> _strNative = pkg.malloc<ffi.Uint8>(_strCap);
Uint8List _strView = _strNative.asTypedList(_strCap);
final ffi.Pointer<ffi.Uint8> _valNative = pkg.malloc<ffi.Uint8>(40);
final ByteData _valBd = ByteData.sublistView(_valNative.asTypedList(40));
final ffi.Pointer<ffi.Uint8> _stopsNative = pkg.malloc<ffi.Uint8>(32);
final ByteData _stopsBd = ByteData.sublistView(_stopsNative.asTypedList(32));
final ffi.Pointer<ffi.Uint8> _emptyC = pkg.calloc<ffi.Uint8>(1);

void _ensureStr(int n) {
  if (n + 1 <= _strCap) return;
  while (_strCap < n + 1) _strCap *= 2;
  pkg.malloc.free(_strNative);
  _strNative = pkg.malloc<ffi.Uint8>(_strCap);
  _strView = _strNative.asTypedList(_strCap);
}

void checkRc(int rc, String ctx) {
  if (rc != 0) {
    stderr.writeln('cranpose_dart error ($rc) in $ctx');
    exit(1);
  }
}
int mustCreate(int tid) {
  final h = FerroAbiCore.create(tid);
  if (h == 0) { stderr.writeln('cranpose_dart create failed ($tid)'); exit(1); }
  return h;
}
void setStr(int h, int p, String s) {
  final n = s.length;
  var ascii = true;
  for (var i = 0; i < n; i++) {
    if (s.codeUnitAt(i) >= 0x80) { ascii = false; break; }
  }
  if (ascii) {
    _ensureStr(n);
    for (var i = 0; i < n; i++) _strView[i] = s.codeUnitAt(i);
    _strView[n] = 0;
    checkRc(FerroAbiCore.setStr(h, p, _strNative.cast<pkg.Utf8>(), n), 'setStr');
    return;
  }
  final b = utf8.encode(s);
  _ensureStr(b.length);
  _strView.setRange(0, b.length, b);
  _strView[b.length] = 0;
  checkRc(FerroAbiCore.setStr(h, p, _strNative.cast<pkg.Utf8>(), b.length), 'setStr');
}
void setNativeBytes(int h, int p, ffi.Pointer<ffi.Uint8> ptr, int len) {
  checkRc(FerroAbiCore.setStr(h, p, ptr.cast<pkg.Utf8>(), len), 'setBytes');
}
void setF64(int h, int p, double v) => checkRc(FerroAbiCore.setF64(h, p, v), 'setF64');
void setI64(int h, int p, int v) => checkRc(FerroAbiCore.setI64(h, p, v), 'setI64');
void setBool(int h, int p, bool v) => checkRc(FerroAbiCore.setBool(h, p, v), 'setBool');
void setHandle(int h, int p, int v) => checkRc(FerroAbiCore.setHandle(h, p, v), 'setHandle');
void addChild(int parent, int child) => FerroObject(parent).addChild(FerroObject(child));
void removeChild(int parent, int child) => FerroObject(parent).removeChild(FerroObject(child));
void release(int h) { if (h != 0) FerroObject(h).release(); }

void setThickness(int h, int p, double l, double t, double r, double b) {
  _valBd.setInt32(0, 10, Endian.little);
  _valBd.setInt32(4, 0, Endian.little);
  _valBd.setFloat64(8, l, Endian.little);
  _valBd.setFloat64(16, t, Endian.little);
  _valBd.setFloat64(24, r, Endian.little);
  _valBd.setFloat64(32, b, Endian.little);
  checkRc(FerroAbiValues.setValue(h, p, _valNative.cast<ffi.Void>()), 'setThickness');
}
String fmt4(double v) {
  if (v == v.roundToDouble() && v.abs() < 1e9) return v.toInt().toString();
  var s = v.toStringAsPrecision(4);
  if (s.contains('.') && !s.contains('e')) {
    s = s.replaceAll(RegExp(r'0+$'), '').replaceAll(RegExp(r'\.$'), '');
  }
  return s;
}
void setCorner(int h, double r) => setStr(h, pCorner, fmt4(r));
int makeBrush(int argb) {
  final b = mustCreate(tBrush);
  _valBd.setInt32(0, 6, Endian.little);
  _valBd.setInt32(4, 0, Endian.little);
  _valBd.setInt64(8, argb, Endian.little);
  _valBd.setInt64(16, 0, Endian.little);
  _valBd.setInt64(24, 0, Endian.little);
  _valBd.setInt64(32, 0, Endian.little);
  checkRc(FerroAbiValues.setValue(b, pColor, _valNative.cast<ffi.Void>()), 'makeBrush');
  return b;
}

// Cached type & property IDs
late int tWindow, tGrid, tStack, tBorder, tCanvas, tPanel, tWrap;
late int tText, tImage, tButton, tScroller, tBrush, tTranslate, tRotate;
late int pContent, pBg, pFg, pText, pFontSize, pFontWeight, pLineHeight;
late int pMaxLines, pWrapping, pTrimming, pWidth, pHeight, pMargin, pPadding;
late int pCorner, pBorderBrush, pBorderThick, pBoxShadow, pClip, pOpacity;
late int pVisible, pOrient, pSpacing, pItemSp, pLineSp, pHAlign, pVAlign;
late int pGridRow, pGridCol, pRowDefs, pColDefs, pCLeft, pCTop, pZIndex;
late int pRTransform, pX, pY, pAngle, pColor, pSource, pStretch;
late int pVScroll, pHScroll, pOffset;

void initIds() {
  tWindow = typeId('Window'); tGrid = typeId('Grid'); tStack = typeId('StackPanel');
  tBorder = typeId('Border'); tCanvas = typeId('Canvas'); tPanel = typeId('Panel');
  tWrap = typeId('WrapPanel'); tText = typeId('TextBlock'); tImage = typeId('Image');
  tButton = typeId('Button'); tScroller = typeId('ScrollViewer'); tBrush = typeId('SolidColorBrush');
  tTranslate = typeId('TranslateTransform'); tRotate = typeId('RotateTransform');

  pContent = propertyId('Content'); pBg = propertyId('Background'); pFg = propertyId('Foreground');
  pText = propertyId('Text'); pFontSize = propertyId('FontSize'); pFontWeight = propertyId('FontWeight');
  pLineHeight = propertyId('LineHeight'); pMaxLines = propertyId('MaxLines'); pWrapping = propertyId('TextWrapping');
  pTrimming = propertyId('TextTrimming'); pWidth = propertyId('Width'); pHeight = propertyId('Height');
  pMargin = propertyId('Margin'); pPadding = propertyId('Padding'); pCorner = propertyId('CornerRadius');
  pBorderBrush = propertyId('BorderBrush'); pBorderThick = propertyId('BorderThickness');
  pBoxShadow = propertyId('BoxShadow'); pClip = propertyId('ClipToBounds'); pOpacity = propertyId('Opacity');
  pVisible = propertyId('IsVisible'); pOrient = propertyId('Orientation'); pSpacing = propertyId('Spacing');
  pItemSp = propertyId('ItemSpacing'); pLineSp = propertyId('LineSpacing'); pHAlign = propertyId('HorizontalAlignment');
  pVAlign = propertyId('VerticalAlignment'); pGridRow = propertyId('Grid.Row'); pGridCol = propertyId('Grid.Column');
  pRowDefs = propertyId('RowDefinitions'); pColDefs = propertyId('ColumnDefinitions'); pCLeft = propertyId('Canvas.Left');
  pCTop = propertyId('Canvas.Top'); pZIndex = propertyId('ZIndex'); pRTransform = propertyId('RenderTransform');
  pX = propertyId('X'); pY = propertyId('Y'); pAngle = propertyId('Angle'); pColor = propertyId('Color');
  pSource = propertyId('Source'); pStretch = propertyId('Stretch'); pVScroll = propertyId('VerticalScrollBarVisibility');
  pHScroll = propertyId('HorizontalScrollBarVisibility'); pOffset = propertyId('Offset');
}

class Swatches {
  late int white, black, ink, body, muted, hairline, up, down, surface, topBar, subtitle;
  late int wallBg, layerBg, nestedBg, pileOpaque, chatBg, chatUser, chatPanel;
  final List<int> palette = List<int>.filled(8, 0);
  final List<int> chipBg = List<int>.filled(8, 0);
  final List<int> gradientEnd = List<int>.filled(8, 0);
  final List<int> levelBg = List<int>.filled(2, 0);
  final List<int> pileTrans = List<int>.filled(8, 0);
  late int drawHairline;
  final List<int> drawPalette = List<int>.filled(8, 0);
  final List<int> drawChartPens = List<int>.filled(8, 0);
}

Swatches makeSwatches() {
  final s = Swatches();
  s.white = makeBrush(0xFFFFFFFF); s.black = makeBrush(0xFF000000);
  s.ink = makeBrush(0xFF0F172A); s.body = makeBrush(0xFF334155); s.muted = makeBrush(0xFF64748B);
  s.hairline = makeBrush(0xFFE2E8F0); s.up = makeBrush(0xFF15803D); s.down = makeBrush(0xFFB91C1C);
  s.surface = makeBrush(0xFFF1F5F9); s.topBar = makeBrush(0xFF0F172A); s.subtitle = makeBrush(0xFF94A3B8);
  s.wallBg = makeBrush(wallBackgroundArgb); s.layerBg = makeBrush(0xC01E293B); s.nestedBg = makeBrush(0xE6FFFFFF);
  s.pileOpaque = makeBrush(pwPileOpaqueArgb); s.chatBg = makeBrush(chatBgArgb);
  s.chatUser = makeBrush(chatUserArgb); s.chatPanel = makeBrush(chatPanelArgb);
  s.drawHairline = FerroAbiControls.drawBrush(0xFFE2E8F0);
  for (var i = 0; i < 8; i++) {
    s.palette[i] = makeBrush(paletteArgb[i]);
    s.chipBg[i] = makeBrush(chipBgArgb[i]);
    s.gradientEnd[i] = makeBrush(gradientEndArgb[i]);
    s.pileTrans[i] = makeBrush((paletteArgb[i] & 0x00FFFFFF) | (pwPileAlpha << 24));
    s.drawPalette[i] = FerroAbiControls.drawBrush(paletteArgb[i]);
    s.drawChartPens[i] = FerroAbiControls.drawPen(paletteArgb[i], pwChartStroke);
  }
  s.levelBg[0] = makeBrush(levelBgArgb[0]); s.levelBg[1] = makeBrush(levelBgArgb[1]);
  return s;
}

int makeText(double sz, int fg, bool bold) {
  final tb = mustCreate(tText);
  setF64(tb, pFontSize, sz); setHandle(tb, pFg, fg);
  if (bold) setStr(tb, pFontWeight, 'Bold');
  return tb;
}
int makeParagraph(double sz, int fg, int maxLines, bool bold) {
  final tb = makeText(sz, fg, bold);
  setF64(tb, pLineHeight, sz * 1.4); setI64(tb, pMaxLines, maxLines);
  setI64(tb, pWrapping, wrapWrap); setStr(tb, pTrimming, 'CharacterEllipsis');
  return tb;
}
int makeTopBar(Swatches sw, String titleTxt) {
  final t = makeText(16.0, sw.white, true); setStr(t, pText, titleTxt);
  final sub = makeText(11.0, sw.subtitle, false); setStr(sub, pText, 'FerroUI Dart Bindings');
  final col = mustCreate(tStack); setI64(col, pVAlign, vAlignCenter);
  addChild(col, t); addChild(col, sub);
  final bar = mustCreate(tBorder); setF64(bar, pHeight, 56.0); setHandle(bar, pBg, sw.topBar);
  setThickness(bar, pPadding, 16, 0, 16, 0); addChild(bar, col);
  release(t); release(sub); release(col);
  return bar;
}

// Custom control pools + synchronous isolateLocal render callbacks
class BarInst {
  int kind;
  double radius;
  int trackBrush, fillBrush, baseCents, swingCents, step, phase, card, frame;
  BarInst({this.kind = 0, this.radius = 0, this.trackBrush = 0, this.fillBrush = 0,
    this.baseCents = 0, this.swingCents = 0, this.step = 0, this.phase = 0, this.card = 0, this.frame = 0});
}
class SparkInst {
  int card, frame, fillBrush, linePen;
  SparkInst({this.card = 0, this.frame = 0, this.fillBrush = 0, this.linePen = 0});
}
class ChartsInst {
  final List<int> geoms, pens;
  ChartsInst(this.geoms, this.pens);
}

final List<BarInst> barPool = [];
final List<SparkInst> sparkPool = [];
final List<ChartsInst> chartsPool = [];

typedef _RenderNative = ffi.Int32 Function(ffi.Pointer<ffi.Void>, ffi.Uint64, ffi.Int64);

int _barRender(ffi.Pointer<ffi.Void> data, int obj, int ctx) {
  final idx = data.address - 1;
  if (idx < 0 || idx >= barPool.length) return 0;
  final st = barPool[idx];
  final bw = FerroAbiControls.layoutBoundsWidth(obj);
  final bh = FerroAbiControls.layoutBoundsHeight(obj);
  if (bw <= 0.0 || bh <= 0.0) return 0;
  final share = st.kind == 0
      ? tickerShare(st.baseCents, st.swingCents, st.step, st.phase, st.frame)
      : progressPermille(st.card, st.frame) / 1000.0;
  final rc = FerroAbiControls.drawRect(ctx, 0, 0, bw, bh, st.radius, st.radius, st.trackBrush, 0);
  if (rc != 0) return rc;
  final fw = bw * share;
  if (fw > 0.0) return FerroAbiControls.drawRect(ctx, 0, 0, fw, bh, st.radius, st.radius, st.fillBrush, 0);
  return 0;
}

int _sparkRender(ffi.Pointer<ffi.Void> data, int obj, int ctx) {
  final idx = data.address - 1;
  if (idx < 0 || idx >= sparkPool.length) return 0;
  final st = sparkPool[idx];
  final w = FerroAbiControls.layoutBoundsWidth(obj);
  final h = FerroAbiControls.layoutBoundsHeight(obj);
  if (w <= 0.0 || h <= 0.0) return 0;
  final step = w / (sparkPoints - 1);
  final ab = FerroAbiDrawing.pathBegin(ferroFillNonZero);
  final sb = FerroAbiDrawing.pathBegin(ferroFillNonZero);
  if (ab <= 0 || sb <= 0) return 0;
  FerroAbiDrawing.pathFigure(ab, 0.0, h, true);
  for (var i = 0; i < sparkPoints; i++) {
    final px = i * step;
    final py = h * (1.0 - sparkValue(st.card, i, st.frame));
    FerroAbiDrawing.pathLineTo(ab, px, py);
    if (i == 0) FerroAbiDrawing.pathFigure(sb, px, py, false);
    else FerroAbiDrawing.pathLineTo(sb, px, py);
  }
  FerroAbiDrawing.pathLineTo(ab, w, h);
  FerroAbiDrawing.pathEndFigure(ab, true);
  FerroAbiDrawing.pathEndFigure(sb, false);
  final ag = FerroAbiDrawing.pathFinish(ab);
  final sg = FerroAbiDrawing.pathFinish(sb);
  if (ag != 0) { FerroAbiDrawing.drawGeometry(ctx, ag, st.fillBrush, 0); release(ag); }
  if (sg != 0) { FerroAbiDrawing.drawGeometry(ctx, sg, 0, st.linePen); release(sg); }
  return 0;
}

int _chartsRender(ffi.Pointer<ffi.Void> data, int obj, int ctx) {
  final idx = data.address - 1;
  if (idx < 0 || idx >= chartsPool.length) return 0;
  final st = chartsPool[idx];
  for (var i = 0; i < st.geoms.length; i++) {
    if (st.geoms[i] != 0) FerroAbiDrawing.drawGeometry(ctx, st.geoms[i], 0, st.pens[i]);
  }
  return 0;
}

late final ffi.NativeCallable<_RenderNative> _barCallable = ffi.NativeCallable<_RenderNative>.isolateLocal(_barRender, exceptionalReturn: 0)..keepIsolateAlive = false;
late final ffi.NativeCallable<_RenderNative> _sparkCallable = ffi.NativeCallable<_RenderNative>.isolateLocal(_sparkRender, exceptionalReturn: 0)..keepIsolateAlive = false;
late final ffi.NativeCallable<_RenderNative> _chartsCallable = ffi.NativeCallable<_RenderNative>.isolateLocal(_chartsRender, exceptionalReturn: 0)..keepIsolateAlive = false;

class CustomClasses {
  final int barCls, barFrameProp, sparkCls, sparkFrameProp, chartsCls;
  CustomClasses(this.barCls, this.barFrameProp, this.sparkCls, this.sparkFrameProp, this.chartsCls);
}

int _classReg(String name) {
  final p = name.toNativeUtf8();
  try { return FerroAbiControls.classRegister(p, name.length, ferroBaseControl); }
  finally { pkg.malloc.free(p); }
}
int _propReg(int owner, String name) {
  final p = name.toNativeUtf8();
  try { return FerroAbiControls.propertyRegister(owner, p, name.length, ferroSignalI64, 0.0, _emptyC.cast<pkg.Utf8>(), ferroPropAffectsRender); }
  finally { pkg.malloc.free(p); }
}

CustomClasses registerClasses() {
  final barCls = _classReg('DartCranposeBar');
  final barFrameProp = _propReg(barCls, 'Frame');
  checkRc(FerroAbiControls.classOnRender(barCls, _barCallable.nativeFunction.cast<ffi.Void>()), 'bar_render');
  final sparkCls = _classReg('DartCranposeSparkline');
  final sparkFrameProp = _propReg(sparkCls, 'Frame');
  checkRc(FerroAbiControls.classOnRender(sparkCls, _sparkCallable.nativeFunction.cast<ffi.Void>()), 'spark_render');
  final chartsCls = _classReg('DartCranposeCharts');
  checkRc(FerroAbiControls.classOnRender(chartsCls, _chartsCallable.nativeFunction.cast<ffi.Void>()), 'charts_render');
  return CustomClasses(barCls, barFrameProp, sparkCls, sparkFrameProp, chartsCls);
}

class TileHandles {
  final int border, label, value, spot;
  TileHandles(this.border, this.label, this.value, this.spot);
}

final Uint8List _tileLb = Uint8List(5);
final Uint8List _tileVb = Uint8List(3);

TileHandles makeTile(Swatches sw, double w, double h, double textH, double pad, int bg, int idx, bool keep) {
  final lbl = makeText(textH * 0.30, sw.white, true);
  final val = makeText(textH * 0.26, sw.white, false);
  final dot = textH * 0.22;
  final spot = mustCreate(tBorder);
  setF64(spot, pWidth, dot); setF64(spot, pHeight, dot); setCorner(spot, dot * 0.5); setI64(spot, pVAlign, vAlignCenter);
  final line = mustCreate(tStack); setI64(line, pOrient, orientHorizontal); setF64(line, pSpacing, dot * 0.5);
  addChild(line, spot); addChild(line, val);
  final content = mustCreate(tStack); addChild(content, lbl); addChild(content, line);
  final b = mustCreate(tBorder);
  setF64(b, pWidth, w); setF64(b, pHeight, h); setCorner(b, wallCorner); setThickness(b, pPadding, pad, pad, pad, pad);
  setBool(b, pClip, true);
  if (bg != 0) setHandle(b, pBg, bg);
  addChild(b, content);
  if (idx >= 0) {
    writeWallLabel(idx, _strView); setNativeBytes(lbl, pText, _strNative, 5);
    writeWallValue(idx, _strView); setNativeBytes(val, pText, _strNative, 3);
    setHandle(spot, pBg, sw.chipBg[(idx ~/ 8) % 8]);
  }
  release(line); release(content);
  if (keep) return TileHandles(b, lbl, val, spot);
  release(lbl); release(val); release(spot);
  return TileHandles(b, 0, 0, 0);
}

void bindTile(Swatches sw, TileHandles th, int idx, int bg) {
  writeWallLabel(idx, _strView); setNativeBytes(th.label, pText, _strNative, 5);
  writeWallValue(idx, _strView); setNativeBytes(th.value, pText, _strNative, 3);
  setHandle(th.spot, pBg, sw.chipBg[(idx ~/ 8) % 8]);
  if (bg != 0) setHandle(th.border, pBg, bg);
}

void writeFrameClock(int frame, Uint8List dst) {
  dst[0] = 102; dst[1] = 114; dst[2] = 97; dst[3] = 109; dst[4] = 101; dst[5] = 32; // "frame "
  var v = frame;
  dst[11] = 48 + v % 10; v ~/= 10;
  dst[10] = 48 + v % 10; v ~/= 10;
  dst[9] = 48 + v % 10; v ~/= 10;
  dst[8] = 48 + v % 10; v ~/= 10;
  dst[7] = 48 + v % 10; v ~/= 10;
  dst[6] = 48 + v % 10;
}

// ==================== SCREEN 1: STILL WALL ====================
class WallScreen {
  late int root, clock, cursorShift, columns, tiles;
  late double tw, th;
  late bool useSignals;
  FerroSignalTable? sigTbl;
  FerroSignal? sigClock, sigX, sigY;
}

void wallOnFrame(WallScreen s, int frame) {
  final ci = wallCursor(frame, s.tiles);
  final cx = wallGap + (ci % s.columns) * (s.tw + wallGap);
  final cy = wallGap + (ci ~/ s.columns) * (s.th + wallGap);
  if (s.useSignals) {
    s.sigClock!.setStr('frame ${frame.toString().padLeft(6, '0')}');
    s.sigX!.setF64(cx);
    s.sigY!.setF64(cy);
    s.sigTbl!.apply();
  } else {
    writeFrameClock(frame, _strView);
    setNativeBytes(s.clock, pText, _strNative, 12);
    setF64(s.cursorShift, pX, cx);
    setF64(s.cursorShift, pY, cy);
  }
}

WallScreen buildWall(Swatches sw, int tier, bool useSignals) {
  final idx = tier.clamp(1, 20) - 1;
  final tw = wallW[idx], th = wallH[idx];
  final cols = wallFit(wallWidth, tw), rows = wallFit(wallHeight, th);
  final s = WallScreen()..tw = tw..th = th..columns = cols..tiles = cols * rows..useSignals = useSignals;

  s.clock = makeText(wallClockText, sw.white, false);
  setThickness(s.clock, pMargin, 8, 0, 8, 0); setI64(s.clock, pVAlign, vAlignCenter); setI64(s.clock, pGridRow, 1);

  final wall = mustCreate(tCanvas); setBool(wall, pClip, true); setI64(wall, pGridRow, 2);
  final pad = th * 0.06;
  for (var i = 0; i < s.tiles; i++) {
    final t = makeTile(sw, tw, th, th, pad, sw.palette[i % 8], i, false);
    setF64(t.border, pCLeft, wallGap + (i % cols) * (tw + wallGap));
    setF64(t.border, pCTop, wallGap + (i ~/ cols) * (th + wallGap));
    addChild(wall, t.border); release(t.border);
  }

  s.cursorShift = mustCreate(tTranslate);
  final cur = mustCreate(tBorder);
  setF64(cur, pWidth, tw); setF64(cur, pHeight, th); setCorner(cur, wallCorner);
  setHandle(cur, pBorderBrush, sw.white);
  setThickness(cur, pBorderThick, wallCursorWidth, wallCursorWidth, wallCursorWidth, wallCursorWidth);
  setHandle(cur, pRTransform, s.cursorShift);
  addChild(wall, cur); release(cur);

  s.root = mustCreate(tGrid); setHandle(s.root, pBg, sw.wallBg); setStr(s.root, pRowDefs, '56,24,*');
  final top = makeTopBar(sw, 'Still wall');
  addChild(s.root, top); addChild(s.root, s.clock); addChild(s.root, wall);
  release(top); release(wall);

  if (useSignals) {
    s.sigTbl = FerroSignalTable(64);
    s.sigClock = s.sigTbl!.createText()..bind(FerroObject(s.clock), pText);
    s.sigX = s.sigTbl!.createF64()..bind(FerroObject(s.cursorShift), pX);
    s.sigY = s.sigTbl!.createF64()..bind(FerroObject(s.cursorShift), pY);
  }
  wallOnFrame(s, 0);
  return s;
}

// ==================== SCREEN 2: GAUNTLET ====================
class TickerH {
  final CpTicker q;
  late int price, change, barObj, barIdx;
  bool wasUp = true;
  TickerH(this.q);
}
class CardH {
  late int avatar, title, subtitle, body, progObj, percent, sparkObj, badge, badgeTilt, progIdx, sparkIdx;
  final List<int> chipB = List<int>.filled(3, 0);
  final List<int> chipT = List<int>.filled(3, 0);
  final List<int> stat = List<int>.filled(3, 0);
  bool badgeVisible = true;
  int card = 0;
}
class CardRowH { final int root; final List<CardH> cards; CardRowH(this.root, this.cards); }
class ClusterChipH { final int border, text, remaining, chipIdx; ClusterChipH(this.border, this.text, this.remaining, this.chipIdx); }
class ClusterRowH { late int root; final List<ClusterChipH> chips; ClusterRowH(this.chips); }
class LayerH {
  final int layer;
  late int tilt, shift, nestedTilt;
  FerroSignal? sigTilt, sigX, sigY, sigNested;
  LayerH(this.layer);
}
class GauntletScreen {
  late int root, content, listShift;
  late double scale;
  late GauntletTier tier;
  late CustomClasses cls;
  late List<TickerH> tickers;
  late List<CardRowH> cardRows;
  late List<ClusterRowH> clusterRows;
  late List<LayerH> layers;
  late List<CpPost> posts;
  final List<int> avatars = List<int>.filled(avatarCount, 0);
  final List<int> sparkFills = List<int>.filled(8, 0);
  final List<int> sparkPens = List<int>.filled(8, 0);
  late bool useSignals;
  FerroSignalTable? sigTbl;
  FerroSignal? sigW, sigSy;
  int lastFirstRow = -1;
}

String makeColsDef(int count, double gap) {
  final sb = StringBuffer();
  final g = fmt4(gap);
  for (var i = 0; i < count; i++) {
    if (i > 0) { sb.write(','); sb.write(g); sb.write(','); }
    sb.write('*');
  }
  return sb.toString();
}

void bindCard(Swatches sw, CardH cv, CpPost p, int av, int card, List<int> fills, List<int> pens) {
  cv.card = card;
  setHandle(cv.avatar, pSource, av);
  setStr(cv.title, pText, p.title);
  setStr(cv.subtitle, pText, p.subtitle);
  setStr(cv.body, pText, p.body);
  barPool[cv.progIdx]..card = card..fillBrush = sw.drawPalette[card % 8];
  sparkPool[cv.sparkIdx]..card = card..fillBrush = fills[p.color % 8]..linePen = pens[p.color % 8];
  setHandle(cv.chipB[0], pBg, sw.chipBg[p.tag0Color]); setStr(cv.chipT[0], pText, p.tag0); setHandle(cv.chipT[0], pFg, sw.gradientEnd[p.tag0Color]);
  setHandle(cv.chipB[1], pBg, sw.chipBg[p.tag1Color]); setStr(cv.chipT[1], pText, p.tag1); setHandle(cv.chipT[1], pFg, sw.gradientEnd[p.tag1Color]);
  setHandle(cv.chipB[2], pBg, sw.chipBg[p.tag2Color]); setStr(cv.chipT[2], pText, p.tag2); setHandle(cv.chipT[2], pFg, sw.gradientEnd[p.tag2Color]);
  setStr(cv.stat[0], pText, p.stat0); setStr(cv.stat[1], pText, p.stat1); setStr(cv.stat[2], pText, p.stat2);
  final vis = (card % 5) == 0;
  cv.badgeVisible = vis;
  setBool(cv.badge, pVisible, vis);
}

int writeIntAscii(int v, Uint8List dst, int pos) {
  if (v < 10) { dst[pos] = 48 + v; return pos + 1; }
  final start = pos;
  var n = v;
  var p = pos;
  while (n > 0) { dst[p++] = 48 + n % 10; n ~/= 10; }
  for (var l = start, r = p - 1; l < r; l++, r--) { final t = dst[l]; dst[l] = dst[r]; dst[r] = t; }
  return p;
}
int writeCentsAscii(int cents, Uint8List dst) {
  var pos = 0;
  if (cents < 0) dst[pos++] = 45;
  final a = cents.abs();
  pos = writeIntAscii(a ~/ 100, dst, pos);
  dst[pos++] = 46;
  dst[pos++] = 48 + (a % 100) ~/ 10;
  dst[pos++] = 48 + a % 10;
  return pos;
}
int writeChangeAscii(int baseC, int cents, Uint8List dst) {
  final bp = ((cents - baseC) * 10000) ~/ baseC;
  var pos = 0;
  dst[pos++] = bp < 0 ? 45 : 43;
  final a = bp.abs();
  pos = writeIntAscii(a ~/ 100, dst, pos);
  dst[pos++] = 46;
  dst[pos++] = 48 + (a % 100) ~/ 10;
  dst[pos++] = 48 + a % 10;
  dst[pos++] = 37;
  return pos;
}

void gauntletOnFrame(GauntletScreen g, Swatches sw, int frame) {
  final rawW = winWidth * g.scale * widthFraction(frame);
  final w = (rawW + 0.5).floorToDouble() / g.scale;
  final rowPitch = 180.0 * g.tier.scale;
  final scrollY = frame * gauntletScrollPerFrame;
  final firstRow = (scrollY / rowPitch).truncate();
  final subY = -(scrollY - firstRow * rowPitch);

  if (g.useSignals) {
    g.sigW!.setF64(w); g.sigSy!.setF64(subY);
  } else {
    setF64(g.content, pWidth, w); setF64(g.listShift, pY, subY);
  }

  if (firstRow != g.lastFirstRow) {
    g.lastFirstRow = firstRow;
    for (var r = 0; r < g.cardRows.length; r++) {
      final firstCard = (firstRow + r) * g.tier.columns;
      final cards = g.cardRows[r].cards;
      for (var c = 0; c < cards.length; c++) {
        final card = firstCard + c;
        bindCard(sw, cards[c], g.posts[card % postCount], g.avatars[card % avatarCount], card, g.sparkFills, g.sparkPens);
      }
    }
    for (var ci = 0; ci < g.clusterRows.length; ci++) {
      final cl = firstRow ~/ cardRowsPerCluster + ci;
      for (final ch in g.clusterRows[ci].chips) {
        setStr(ch.text, pText, 'C$cl.L${ch.remaining}.${ch.chipIdx}');
        setHandle(ch.border, pBg, sw.palette[(ch.remaining + ch.chipIdx + cl) % 8]);
      }
    }
  }

  for (var i = 0; i < g.tickers.length; i++) {
    final t = g.tickers[i];
    final cents = tickerCents(t.q, frame);
    final np = writeCentsAscii(cents, _strView);
    setNativeBytes(t.price, pText, _strNative, np);
    final nc = writeChangeAscii(t.q.baseCents, cents, _strView);
    setNativeBytes(t.change, pText, _strNative, nc);
    final isUp = cents >= t.q.baseCents;
    if (isUp != t.wasUp) {
      t.wasUp = isUp;
      setHandle(t.change, pFg, isUp ? sw.up : sw.down);
    }
    barPool[t.barIdx].frame = frame;
    setI64(t.barObj, g.cls.barFrameProp, frame);
  }

  for (var r = 0; r < g.cardRows.length; r++) {
    final cards = g.cardRows[r].cards;
    for (var c = 0; c < cards.length; c++) {
      final cv = cards[c];
      final pct = progressPermille(cv.card, frame) ~/ 10;
      var pos = writeIntAscii(pct, _strView, 0);
      _strView[pos++] = 37;
      setNativeBytes(cv.percent, pText, _strNative, pos);
      barPool[cv.progIdx].frame = frame;
      setI64(cv.progObj, g.cls.barFrameProp, frame);
      sparkPool[cv.sparkIdx].frame = frame;
      setI64(cv.sparkObj, g.cls.sparkFrameProp, frame);
      if (cv.badgeVisible) setF64(cv.badgeTilt, pAngle, badgeDegrees(cv.card, frame));
    }
  }

  for (final l in g.layers) {
    final deg = layerDegrees(l.layer, frame);
    final lx = layerX(l.layer, frame);
    final ly = layerY(l.layer, frame);
    if (g.useSignals) {
      l.sigTilt!.setF64(deg); l.sigX!.setF64(lx); l.sigY!.setF64(ly); l.sigNested!.setF64(-deg);
    } else {
      setF64(l.tilt, pAngle, deg); setF64(l.shift, pX, lx); setF64(l.shift, pY, ly); setF64(l.nestedTilt, pAngle, -deg);
    }
  }
  if (g.useSignals) g.sigTbl!.apply();
}

GauntletScreen buildGauntlet(Swatches sw, CustomClasses cls, int tierIdx, double dpi, bool useSignals) {
  final g = GauntletScreen()..tier = getGauntletTier(tierIdx)..scale = dpi..cls = cls..useSignals = useSignals;
  final s = g.tier.scale;
  if (useSignals) g.sigTbl = FerroSignalTable(256);
  g.posts = makePosts();

  final avatarBuf = pkg.malloc<ffi.Uint8>(avatarSize * avatarSize * 4);
  final avView = avatarBuf.asTypedList(avatarSize * avatarSize * 4);
  for (var i = 0; i < avatarCount; i++) {
    fillAvatarRgba(i, avView);
    g.avatars[i] = FerroAbiImages.bitmapFromPixels(avatarSize, avatarSize, ferroPixelRgba8888, ferroAlphaOpaque, avatarSize * 4, avatarBuf, avView.length);
  }
  pkg.malloc.free(avatarBuf);

  for (var i = 0; i < 8; i++) {
    final rgb = paletteArgb[i] & 0x00FFFFFF;
    _stopsBd.setFloat64(0, 0.0, Endian.little); _stopsBd.setInt64(8, rgb | (0x40 << 24), Endian.little);
    _stopsBd.setFloat64(16, 1.0, Endian.little); _stopsBd.setInt64(24, rgb, Endian.little);
    g.sparkFills[i] = FerroAbiDrawing.drawLinearGradient(0, 0, 0, 1, _stopsNative.cast<ffi.Void>(), 2, 0);
    g.sparkPens[i] = FerroAbiControls.drawPen(paletteArgb[i], 1.5 * s);
  }

  final tickerPanel = mustCreate(tWrap);
  setF64(tickerPanel, pItemSp, 4.0 * s); setF64(tickerPanel, pLineSp, 4.0 * s);
  setThickness(tickerPanel, pMargin, 8.0 * s, 8.0 * s, 8.0 * s, 8.0 * s);
  final rawT = makeTickers(g.tier.tickers);
  g.tickers = List<TickerH>.generate(g.tier.tickers, (i) {
    final th = TickerH(rawT[i]);
    final sym = makeText(10.0 * s, sw.ink, true); setStr(sym, pText, th.q.symbol); setI64(sym, pVAlign, vAlignCenter);
    th.price = makeText(10.0 * s, sw.body, false); setI64(th.price, pVAlign, vAlignCenter);
    th.change = makeText(10.0 * s, sw.up, false); setI64(th.change, pVAlign, vAlignCenter);
    th.barObj = mustCreate(cls.barCls);
    setF64(th.barObj, pWidth, 20.0 * s); setF64(th.barObj, pHeight, 4.0 * s); setI64(th.barObj, pVAlign, vAlignCenter);
    th.barIdx = barPool.length;
    barPool.add(BarInst(kind: 0, radius: 2.0 * s, trackBrush: sw.drawHairline, fillBrush: sw.drawPalette[i % 8],
        baseCents: th.q.baseCents, swingCents: th.q.swingCents, step: th.q.step, phase: th.q.phase));
    checkRc(FerroAbiControls.objectSetData(th.barObj, ffi.Pointer<ffi.Void>.fromAddress(th.barIdx + 1), ffi.nullptr), 'data');
    final row = mustCreate(tStack); setI64(row, pOrient, orientHorizontal); setF64(row, pSpacing, 4.0 * s);
    addChild(row, sym); addChild(row, th.price); addChild(row, th.change); addChild(row, th.barObj);
    final b = mustCreate(tBorder); setHandle(b, pBg, sw.white); setCorner(b, 6.0 * s);
    setThickness(b, pPadding, 6.0 * s, 3.0 * s, 6.0 * s, 3.0 * s);
    addChild(b, row); addChild(tickerPanel, b);
    release(sym); release(row); release(b);
    return th;
  });

  final sets = s <= 0.16 ? 3 : (s <= 0.45 ? 2 : 1);
  final listStack = mustCreate(tStack);
  g.listShift = mustCreate(tTranslate); setHandle(listStack, pRTransform, g.listShift);
  g.cardRows = []; g.clusterRows = [];
  final colsDef = makeColsDef(g.tier.columns, 8.0 * s);
  final clCols = makeColsDef(3, 2.0 * s);
  final shadow = '0 ${fmt4(s)} ${fmt4(3.0 * s)} 0 #3D000000';
  const flbl = ['likes', 'replies', 'shares'];

  for (var st = 0; st < sets; st++) {
    for (var r = 0; r < 5; r++) {
      final crRoot = mustCreate(tGrid);
      setThickness(crRoot, pMargin, 8.0 * s, 0, 8.0 * s, 8.0 * s); setStr(crRoot, pColDefs, colsDef);
      final cards = List<CardH>.generate(g.tier.columns, (c) {
        final cv = CardH();
        cv.avatar = mustCreate(tImage); setF64(cv.avatar, pWidth, 32.0 * s); setF64(cv.avatar, pHeight, 32.0 * s); setI64(cv.avatar, pStretch, stretchUniformToFill);
        final avc = mustCreate(tBorder); setCorner(avc, 16.0 * s); setBool(avc, pClip, true); setI64(avc, pVAlign, vAlignCenter);
        setThickness(avc, pMargin, 0, 0, 8.0 * s, 0); addChild(avc, cv.avatar);
        cv.title = makeParagraph(13.0 * s, sw.ink, 2, true);
        cv.subtitle = makeText(11.0 * s, sw.muted, false); setI64(cv.subtitle, pMaxLines, 1); setStr(cv.subtitle, pTrimming, 'CharacterEllipsis');
        final ht = mustCreate(tStack); setI64(ht, pVAlign, vAlignCenter); addChild(ht, cv.title); addChild(ht, cv.subtitle); setI64(ht, pGridCol, 1);
        final hdr = mustCreate(tGrid); setStr(hdr, pColDefs, 'Auto,*'); addChild(hdr, avc); addChild(hdr, ht);
        release(avc); release(ht);
        cv.body = makeParagraph(12.0 * s, sw.body, 4, false);
        cv.progObj = mustCreate(cls.barCls); setF64(cv.progObj, pHeight, 6.0 * s); setI64(cv.progObj, pVAlign, vAlignCenter);
        cv.progIdx = barPool.length;
        barPool.add(BarInst(kind: 1, radius: 3.0 * s, trackBrush: sw.drawHairline, fillBrush: sw.drawPalette[0]));
        checkRc(FerroAbiControls.objectSetData(cv.progObj, ffi.Pointer<ffi.Void>.fromAddress(cv.progIdx + 1), ffi.nullptr), 'pd');
        cv.percent = makeText(10.0 * s, sw.muted, false); setI64(cv.percent, pVAlign, vAlignCenter);
        setThickness(cv.percent, pMargin, 6.0 * s, 0, 0, 0); setI64(cv.percent, pGridCol, 1);
        final prow = mustCreate(tGrid); setStr(prow, pColDefs, '*,Auto'); addChild(prow, cv.progObj); addChild(prow, cv.percent);
        cv.sparkObj = mustCreate(cls.sparkCls); setF64(cv.sparkObj, pHeight, 36.0 * s);
        cv.sparkIdx = sparkPool.length;
        sparkPool.add(SparkInst(fillBrush: g.sparkFills[0], linePen: g.sparkPens[0]));
        checkRc(FerroAbiControls.objectSetData(cv.sparkObj, ffi.Pointer<ffi.Void>.fromAddress(cv.sparkIdx + 1), ffi.nullptr), 'sd');
        final cflow = mustCreate(tWrap); setF64(cflow, pItemSp, 4.0 * s); setF64(cflow, pLineSp, 4.0 * s);
        for (var k = 0; k < 3; k++) {
          cv.chipT[k] = makeText(10.0 * s, sw.ink, false);
          cv.chipB[k] = mustCreate(tBorder); setCorner(cv.chipB[k], 10.0 * s);
          setThickness(cv.chipB[k], pPadding, 8.0 * s, 3.0 * s, 8.0 * s, 3.0 * s);
          addChild(cv.chipB[k], cv.chipT[k]); addChild(cflow, cv.chipB[k]);
        }
        final footer = mustCreate(tGrid); setStr(footer, pColDefs, '*,1,*,1,*');
        for (var k = 0; k < 3; k++) {
          if (k > 0) {
            final div = mustCreate(tBorder); setHandle(div, pBg, sw.hairline); setI64(div, pGridCol, k * 2 - 1);
            addChild(footer, div); release(div);
          }
          cv.stat[k] = makeText(12.0 * s, sw.ink, true); setI64(cv.stat[k], pHAlign, hAlignCenter);
          final fl = makeText(9.0 * s, sw.muted, false); setStr(fl, pText, flbl[k]); setI64(fl, pHAlign, hAlignCenter);
          final ctr = mustCreate(tStack); addChild(ctr, cv.stat[k]); addChild(ctr, fl); setI64(ctr, pGridCol, k * 2);
          addChild(footer, ctr); release(fl); release(ctr);
        }
        final col = mustCreate(tStack); setF64(col, pSpacing, 6.0 * s);
        addChild(col, hdr); addChild(col, cv.body); addChild(col, prow); addChild(col, cv.sparkObj); addChild(col, cflow); addChild(col, footer);
        release(hdr); release(prow); release(cflow); release(footer);
        final fbox = mustCreate(tBorder); setHandle(fbox, pBg, sw.white); setHandle(fbox, pBorderBrush, sw.hairline);
        setThickness(fbox, pBorderThick, 1, 1, 1, 1); setCorner(fbox, 12.0 * s);
        final pi = math.max(0.0, 10.0 * s - 1.0);
        setThickness(fbox, pPadding, pi, pi, pi, pi); setStr(fbox, pBoxShadow, shadow);
        addChild(fbox, col); release(col);
        final hot = makeText(9.0 * s, sw.white, true); setStr(hot, pText, 'HOT');
        cv.badge = mustCreate(tBorder); setHandle(cv.badge, pBg, sw.palette[0]); setCorner(cv.badge, 8.0 * s);
        setThickness(cv.badge, pPadding, 6.0 * s, 2.0 * s, 6.0 * s, 2.0 * s);
        setI64(cv.badge, pHAlign, hAlignRight); setI64(cv.badge, pVAlign, vAlignTop);
        setThickness(cv.badge, pMargin, 6.0 * s, 6.0 * s, 6.0 * s, 6.0 * s); setF64(cv.badge, pOpacity, 0.9);
        cv.badgeTilt = mustCreate(tRotate); setHandle(cv.badge, pRTransform, cv.badgeTilt);
        addChild(cv.badge, hot); release(hot);
        final cp = mustCreate(tPanel); setI64(cp, pVAlign, vAlignTop); addChild(cp, fbox); addChild(cp, cv.badge); release(fbox);
        setI64(cp, pGridCol, c * 2); addChild(crRoot, cp); release(cp);
        return cv;
      });
      g.cardRows.add(CardRowH(crRoot, cards));
      addChild(listStack, crRoot);
    }
    final chips = <ClusterChipH>[];
    var inner = 0;
    for (var rem = 0; rem <= g.tier.depth; rem++) {
      final row = mustCreate(tGrid); setStr(row, pColDefs, clCols);
      for (var c = 0; c < 3; c++) {
        final txt = makeText(9.0 * s, sw.white, false); setI64(txt, pWrapping, wrapWrap);
        final b = mustCreate(tBorder); setCorner(b, 2.0 * s); setI64(b, pVAlign, vAlignTop); setI64(b, pGridCol, c * 2);
        addChild(b, txt); addChild(row, b);
        chips.add(ClusterChipH(b, txt, rem, c));
      }
      final stack = mustCreate(tStack); setF64(stack, pSpacing, s); addChild(stack, row); release(row);
      if (inner != 0) { addChild(stack, inner); release(inner); }
      final view = mustCreate(tBorder); setHandle(view, pBg, sw.levelBg[rem % 2]); setCorner(view, 4.0 * s);
      setThickness(view, pPadding, 3.0 * s, s, s, s); addChild(view, stack); release(stack);
      inner = view;
    }
    setThickness(inner, pMargin, 8.0 * s, 0, 8.0 * s, 8.0 * s);
    g.clusterRows.add(ClusterRowH(chips)..root = inner);
    addChild(listStack, inner);
  }

  final viewport = mustCreate(tBorder); setBool(viewport, pClip, true); addChild(viewport, listStack); release(listStack);
  final area = mustCreate(tGrid); setBool(area, pClip, true); setI64(area, pGridRow, 1); addChild(area, viewport); release(viewport);

  g.layers = List<LayerH>.generate(g.tier.layers, (l) {
    final lh = LayerH(l);
    final title = makeText(13.0, sw.white, true); setStr(title, pText, 'Stacked layer ${l + 1}');
    final cells = mustCreate(tStack); setF64(cells, pSpacing, 3.0);
    for (var r = 0; r < g.tier.layerRows; r++) {
      final line = mustCreate(tStack); setI64(line, pOrient, orientHorizontal); setF64(line, pSpacing, 3.0);
      for (var c = 0; c < layerColumns; c++) {
        final cell = r * layerColumns + c;
        final lbl = makeText(9.0, sw.white, false); setStr(lbl, pText, '${cell + 1}');
        setI64(lbl, pHAlign, hAlignCenter); setI64(lbl, pVAlign, vAlignCenter);
        final bc = mustCreate(tBorder); setHandle(bc, pBg, sw.palette[layerCellColor(l, cell)]);
        setCorner(bc, 4.0); setF64(bc, pWidth, 22.0); setF64(bc, pHeight, 22.0);
        addChild(bc, lbl); addChild(line, bc); release(lbl); release(bc);
      }
      addChild(cells, line); release(line);
    }
    final hd = makeText(11.0, sw.ink, true); setStr(hd, pText, 'Nested in layer ${l + 1}');
    final nb = makeText(11.0, sw.body, false); setStr(nb, pText, 'Tilts against its panel');
    final nl = mustCreate(tStack); setF64(nl, pSpacing, 2.0); addChild(nl, hd); addChild(nl, nb);
    final nested = mustCreate(tBorder); setHandle(nested, pBg, sw.nestedBg); setCorner(nested, 8.0); setThickness(nested, pPadding, 8, 8, 8, 8);
    lh.nestedTilt = mustCreate(tRotate); setHandle(nested, pRTransform, lh.nestedTilt); addChild(nested, nl);
    release(hd); release(nb); release(nl);
    final col = mustCreate(tStack); setF64(col, pSpacing, 8.0); addChild(col, title); addChild(col, cells); addChild(col, nested);
    release(title); release(cells); release(nested);
    lh.tilt = mustCreate(tRotate);
    final innerB = mustCreate(tBorder); setF64(innerB, pWidth, 220.0); setHandle(innerB, pBg, sw.layerBg);
    setCorner(innerB, 12.0); setThickness(innerB, pPadding, 10, 10, 10, 10); setHandle(innerB, pRTransform, lh.tilt);
    addChild(innerB, col); release(col);
    lh.shift = mustCreate(tTranslate);
    final outer = mustCreate(tBorder); setI64(outer, pHAlign, hAlignLeft); setI64(outer, pVAlign, vAlignTop);
    setHandle(outer, pRTransform, lh.shift); addChild(outer, innerB); release(innerB);
    addChild(area, outer); release(outer);
    if (useSignals) {
      lh.sigTilt = g.sigTbl!.createF64()..bind(FerroObject(lh.tilt), pAngle);
      lh.sigX = g.sigTbl!.createF64()..bind(FerroObject(lh.shift), pX);
      lh.sigY = g.sigTbl!.createF64()..bind(FerroObject(lh.shift), pY);
      lh.sigNested = g.sigTbl!.createF64()..bind(FerroObject(lh.nestedTilt), pAngle);
    }
    return lh;
  });

  g.content = mustCreate(tGrid); setStr(g.content, pRowDefs, 'Auto,*');
  setI64(g.content, pHAlign, hAlignLeft); setI64(g.content, pGridRow, 1);
  addChild(g.content, tickerPanel); addChild(g.content, area); release(tickerPanel); release(area);

  g.root = mustCreate(tGrid); setHandle(g.root, pBg, sw.surface); setStr(g.root, pRowDefs, '56,*');
  final top = makeTopBar(sw, 'Gauntlet'); addChild(g.root, top); addChild(g.root, g.content); release(top);

  if (useSignals) {
    g.sigW = g.sigTbl!.createF64()..bind(FerroObject(g.content), pWidth);
    g.sigSy = g.sigTbl!.createF64()..bind(FerroObject(g.listShift), pY);
  }
  gauntletOnFrame(g, sw, 0);
  return g;
}

// ==================== SCREEN 3: PATCHWORK + CHAT ====================
class PatchCardH {
  int id = -1;
  late int root, header, title, shift;
  late List<TileHandles> tiles;
  bool attached = false;
}
class ChatSlotH {
  late int root;
  int textObj = 0, gifObj = 0;
  final int kind;
  int lastTurn = -1, lastChars = 999999, tableShown = 0;
  final List<int> tableRows = List<int>.filled(6, 0);
  ChatSlotH(this.kind);
}
class PatchworkScreen {
  late int root, clock;
  late PatchTiles pt;
  late double pw, ph;
  late List<int> recolorTiles; late InTurn recolorTurn;
  late CardsSpec cardsSpec; late int cardsPatch;
  late List<PatchCardH> cardPool; late List<int> cardPlaced; int cardPlaces = 0, cardMoves = -1;
  late int reorderWrap; int reorderCount = 0, reorderSwapped = -1;
  late List<int> deepNumbers; late InTurn deepTurn;
  late int scrollStack; late List<int> scrollRows; final FerroFrameEncoder scrollEnc = FerroFrameEncoder(16384);
  int scrollTotal = 0, scrollVisible = 0, scrollLastFirst = 0;
  late int paraText; late ffi.Pointer<ffi.Uint8> paraNative; late Uint8List paraBuf; int paraWords = 0, paraChanged = 0;
  late List<int> pileTiles; int pileCount = 0, pileOpaque = 0;
  late int chatStatusTb, chatSpinnerTilt, chatListStack, chatScroller;
  final List<ChatSlotH> chatSlots = [];
  final List<int> chatGifBmps = List<int>.filled(8, 0);
  int chatTokenCount = 0, chatLastBlock = -1;
  late bool useSignals;
  FerroSignalTable? sigTbl;
  FerroSignal? sigClock, sigSpin;
}

int makePatchBox(double pw, double ph) {
  final c = mustCreate(tCanvas); setF64(c, pWidth, pw); setF64(c, pHeight, ph); setBool(c, pClip, true);
  return c;
}

int makeScrollRowBatched(FerroFrameEncoder enc, PatchTiles pt, int row) {
  enc.reset();
  final pad = pt.height * 0.06, dot = pt.height * 0.22;
  final padS = fmt4(pad), corS = fmt4(wallCorner);
  final marS = '${fmt4(pwGap)},0,0,${fmt4(pwGap)}';
  final drS = fmt4(dot * 0.5);

  enc.open(tStack, 0).i64(pOrient, orientHorizontal).f64(pSpacing, pwGap).str(pMargin, marS);
  for (var c = 0; c < pt.columns; c++) {
    final idx = row * pt.columns + c;
    writeWallLabel(idx, _tileLb);
    writeWallValue(idx, _tileVb);
    enc.open(tBorder, 0).f64(pWidth, pt.width).f64(pHeight, pt.height)
       .str(pCorner, corS).str(pPadding, padS).boolVal(pClip, true).str(pBg, paletteHex[idx % 8])
       .open(tStack, 0)
       .open(tText, 0).f64(pFontSize, pt.height * 0.30).str(pFg, '#FFFFFFFF').str(pFontWeight, 'Bold').strBytes(pText, _tileLb, 5).close()
       .open(tStack, 0).i64(pOrient, orientHorizontal).f64(pSpacing, dot * 0.5)
       .open(tBorder, 0).f64(pWidth, dot).f64(pHeight, dot).str(pCorner, drS).i64(pVAlign, vAlignCenter).str(pBg, chipBgHex[(idx ~/ 8) % 8]).close()
       .open(tText, 0).f64(pFontSize, pt.height * 0.26).str(pFg, '#FFFFFFFF').strBytes(pText, _tileVb, 3).close()
       .close().close().close();
  }
  enc.close();
  final host = mustCreate(tBorder);
  enc.commit(FerroObject(host));
  return host;
}

void bindChatSlot(ChatSlotH slot, int blockIdx, int shown) {
  if (slot.kind == chatKindHeading || slot.kind == chatKindParagraph || slot.kind == chatKindCode) {
    final full = chatTexts[blockIdx % chatTurnLen];
    final flen = full.length;
    final now = shown >= flen ? flen : math.min(flen, shown * chatTokenChars);
    final turn = blockIdx ~/ chatTurnLen;
    if (slot.lastTurn == turn && slot.lastChars == now) return;
    slot.lastTurn = turn; slot.lastChars = now;
    final tStr = (turn % 100000).toString().padLeft(5, '0');
    final txt = slot.kind == chatKindCode ? '// #$tStr\n${full.substring(0, now)}' : '#$tStr ${full.substring(0, now)}';
    setStr(slot.textObj, pText, txt);
  } else if (slot.kind == chatKindTable) {
    final count = shown.clamp(0, 6);
    while (slot.tableShown > count) removeChild(slot.root, slot.tableRows[--slot.tableShown]);
    while (slot.tableShown < count) addChild(slot.root, slot.tableRows[slot.tableShown++]);
  }
}

void patchworkOnFrame(PatchworkScreen s, Swatches sw, int frame) {
  final spin = frame * chatSpinDegrees;
  if (s.useSignals) {
    s.sigClock!.setStr('frame ${frame.toString().padLeft(6, '0')}');
    s.sigSpin!.setF64(spin);
  } else {
    writeFrameClock(frame, _strView);
    setNativeBytes(s.clock, pText, _strNative, 12);
    setF64(s.chatSpinnerTilt, pAngle, spin);
  }

  // 2. Recolor
  final rf = s.recolorTurn.changedRow(frame) * s.pt.columns;
  for (var idx = rf; idx < rf + s.pt.columns; idx++) {
    final c = (idx + s.recolorTurn.step(idx, frame)) % 8;
    setHandle(s.recolorTiles[idx], pBg, sw.palette[c]);
  }

  // 3. Cards
  final moves = frame ~/ pwCardFrames;
  if (moves != s.cardMoves) {
    s.cardMoves = moves;
    final begun = moves * pwCardFrames;
    final wanted = List<int>.filled(s.cardPlaces, -1);
    for (var p = 0; p < s.cardPlaces; p++) {
      final (wid, _, ok) = cardsPlace(s.cardsSpec, p, begun);
      if (ok) wanted[p] = wid;
    }
    for (var pi = 0; pi < s.cardPlaces; pi++) {
      if (!s.cardPool[pi].attached) continue;
      if (!wanted.contains(s.cardPool[pi].id)) {
        removeChild(s.cardsPatch, s.cardPool[pi].root);
        s.cardPool[pi]..attached = false..id = -1;
      }
    }
    final totalT = s.cardsSpec.columns * s.cardsSpec.rows;
    for (var p = 0; p < s.cardPlaces; p++) {
      final wid = wanted[p];
      if (wid < 0) { s.cardPlaced[p] = -1; continue; }
      var found = -1;
      for (var pi = 0; pi < s.cardPlaces; pi++) {
        if (s.cardPool[pi].attached && s.cardPool[pi].id == wid) { found = pi; break; }
      }
      if (found < 0) {
        for (var pi = 0; pi < s.cardPlaces; pi++) {
          if (!s.cardPool[pi].attached) { found = pi; break; }
        }
        if (found >= 0) {
          final pc = s.cardPool[found];
          pc.id = wid;
          setHandle(pc.header, pBg, sw.gradientEnd[wid % 8]);
          setStr(pc.title, pText, 'Group ${(wid % 100000).toString().padLeft(5, '0')}');
          for (var i = 0; i < pc.tiles.length; i++) {
            final tidx = (wid * totalT + i) % 100000;
            bindTile(sw, pc.tiles[i], tidx, sw.palette[tidx % 8]);
          }
          addChild(s.cardsPatch, pc.root);
          pc.attached = true;
        }
      }
      if (found >= 0) setI64(s.cardPool[found].root, pZIndex, p);
      s.cardPlaced[p] = found;
    }
  }
  for (var p = 0; p < s.cardPlaces; p++) {
    final pi = s.cardPlaced[p];
    if (pi >= 0) {
      final (_, top, ok) = cardsPlace(s.cardsSpec, p, frame);
      setF64(s.cardPool[pi].shift, pY, ok ? top : -s.cardsSpec.height);
    }
  }

  // 4. Reorder (O(1) panelMoveChild)
  if (s.reorderCount >= 2) {
    final swap = reorderSwap(frame, s.reorderCount);
    final prev = s.reorderSwapped;
    if (swap != prev) {
      if (prev >= 0) checkRc(FerroAbiControls.panelMoveChild(s.reorderWrap, prev, prev + 1), 'mv1');
      checkRc(FerroAbiControls.panelMoveChild(s.reorderWrap, swap, swap + 1), 'mv2');
      s.reorderSwapped = swap;
    }
  }

  // 5. Deep
  final df = s.deepTurn.changedRow(frame) * s.deepTurn.columns;
  for (var idx = df; idx < df + s.deepTurn.columns; idx++) {
    final num = (idx * 7 + s.deepTurn.step(idx, frame)) % 1000;
    _strView[0] = 48 + (num ~/ 100) % 10;
    _strView[1] = 48 + (num ~/ 10) % 10;
    _strView[2] = 48 + num % 10;
    setNativeBytes(s.deepNumbers[idx], pText, _strNative, 3);
  }

  // 6. Scroll (batched persistent native FerroFrameEncoder)
  final first = scrollFirst(frame, s.scrollTotal, s.scrollVisible);
  if (first != s.scrollLastFirst) {
    if (first == s.scrollLastFirst + 1 && s.scrollVisible > 0) {
      final old = s.scrollRows[0];
      FerroFrameEncoder.clear(FerroObject(old));
      removeChild(s.scrollStack, old);
      release(old);
      for (var r = 0; r < s.scrollVisible - 1; r++) s.scrollRows[r] = s.scrollRows[r + 1];
      final nr = makeScrollRowBatched(s.scrollEnc, s.pt, first + s.scrollVisible - 1);
      addChild(s.scrollStack, nr);
      s.scrollRows[s.scrollVisible - 1] = nr;
    } else {
      for (var r = 0; r < s.scrollVisible; r++) {
        FerroFrameEncoder.clear(FerroObject(s.scrollRows[r]));
        removeChild(s.scrollStack, s.scrollRows[r]);
        release(s.scrollRows[r]);
      }
      for (var r = 0; r < s.scrollVisible; r++) {
        s.scrollRows[r] = makeScrollRowBatched(s.scrollEnc, s.pt, first + r);
        addChild(s.scrollStack, s.scrollRows[r]);
      }
    }
    s.scrollLastFirst = first;
  }

  // 7. Paragraph (direct native buffer, zero copy!)
  paraPatch(s.paraBuf, s.paraChanged, s.paraChanged);
  s.paraChanged = paraChanged(frame, s.paraWords);
  paraPatch(s.paraBuf, s.paraChanged, frame % 100000);
  setNativeBytes(s.paraText, pText, s.paraNative, s.paraBuf.length);

  // 8. Pile
  setHandle(s.pileTiles[s.pileOpaque], pBg, sw.pileTrans[s.pileOpaque % 8]);
  s.pileOpaque = (frame * pwJump) % s.pileCount;
  setHandle(s.pileTiles[s.pileOpaque], pBg, sw.pileOpaque);

  // 9. Chat
  final gidx = (frame ~/ chatGifHold) % 8;
  setHandle(s.chatSlots[11].gifObj, pSource, s.chatGifBmps[gidx]);
  s.chatTokenCount += chatTokensPerFrame;
  final (cnt, blk, shw) = chatTokenAfter(s.chatTokenCount);
  setStr(s.chatStatusTb, pText, '${chatDoing(blk % chatTurnLen)}... (${(cnt % 1000000).toString().padLeft(6, '0')} tokens)');
  final before = s.chatLastBlock;
  s.chatLastBlock = blk;
  if (before >= 0 && before != blk) bindChatSlot(s.chatSlots[before % chatTurnLen], before, 999999);
  if (blk < chatTurnLen && blk > before) {
    for (var b = before + 1; b <= blk && b < chatTurnLen; b++) addChild(s.chatListStack, s.chatSlots[b].root);
  }
  bindChatSlot(s.chatSlots[blk % chatTurnLen], blk, shw);
  setStr(s.chatScroller, pOffset, '0,100000');

  if (s.useSignals) s.sigTbl!.apply();
}

PatchworkScreen buildPatchwork(Swatches sw, CustomClasses cls, int tier, bool useSignals) {
  final s = PatchworkScreen()..useSignals = useSignals;
  if (useSignals) s.sigTbl = FerroSignalTable(64);
  final tidx = tier.clamp(1, 20) - 1;
  final tw = wallW[tidx], th = wallH[tidx];
  final areaH = winHeight - 56.0 - wallClockHeight;
  s.pw = ((winWidth - chatWidth) / pwPatchColumns).floorToDouble();
  s.ph = (areaH / pwPatchRows).floorToDouble();
  s.pt = pwTiles(tw, th, s.pw, s.ph);
  final pad = s.pt.height * 0.06;
  final ptCount = s.pt.columns * s.pt.rows;

  s.clock = makeText(wallClockText, sw.white, false);
  setThickness(s.clock, pMargin, 8, 0, 8, 0); setI64(s.clock, pVAlign, vAlignCenter); setI64(s.clock, pGridRow, 1);
  final patches = mustCreate(tCanvas);

  // 0. Still
  final p0 = makePatchBox(s.pw, s.ph);
  for (var i = 0; i < ptCount; i++) {
    final t = makeTile(sw, s.pt.width, s.pt.height, s.pt.height, pad, sw.palette[i % 8], i, false);
    setF64(t.border, pCLeft, pwGap + (i % s.pt.columns) * (s.pt.width + pwGap));
    setF64(t.border, pCTop, pwGap + (i ~/ s.pt.columns) * (s.pt.height + pwGap));
    addChild(p0, t.border); release(t.border);
  }
  setF64(p0, pCLeft, 0); setF64(p0, pCTop, 0); addChild(patches, p0); release(p0);

  // 1. Charts
  final p1 = makePatchBox(s.pw, s.ph);
  final chc = math.max(1, s.pt.columns ~/ 2), chr = math.max(1, s.pt.rows ~/ 2);
  final chw = 2.0 * s.pt.width + pwGap, chh = 2.0 * s.pt.height + pwGap;
  final step = chw / (pwChartPoints - 1);
  final geoms = List<int>.filled(chc * chr, 0);
  final pens = List<int>.filled(chc * chr, 0);
  for (var i = 0; i < chc * chr; i++) {
    final ox = pwGap + (i % chc) * (chw + pwGap);
    final oy = pwGap + (i ~/ chc) * (chh + pwGap);
    final pb = FerroAbiDrawing.pathBegin(ferroFillNonZero);
    for (var pt = 0; pt < pwChartPoints; pt++) {
      final px = ox + pt * step, py = oy + chh * (1.0 - chartValue(i, pt));
      if (pt == 0) FerroAbiDrawing.pathFigure(pb, px, py, false);
      else FerroAbiDrawing.pathLineTo(pb, px, py);
    }
    FerroAbiDrawing.pathEndFigure(pb, false);
    geoms[i] = FerroAbiDrawing.pathFinish(pb);
    pens[i] = sw.drawChartPens[i % 8];
  }
  final chIdx = chartsPool.length;
  chartsPool.add(ChartsInst(geoms, pens));
  final chObj = mustCreate(cls.chartsCls);
  setF64(chObj, pWidth, s.pw); setF64(chObj, pHeight, s.ph);
  checkRc(FerroAbiControls.objectSetData(chObj, ffi.Pointer<ffi.Void>.fromAddress(chIdx + 1), ffi.nullptr), 'chd');
  addChild(p1, chObj); release(chObj); setF64(p1, pCLeft, s.pw); setF64(p1, pCTop, 0); addChild(patches, p1); release(p1);

  // 2. Recolor
  final p2 = makePatchBox(s.pw, s.ph);
  s.recolorTurn = InTurn(s.pt.columns, s.pt.rows);
  s.recolorTiles = List<int>.generate(ptCount, (i) {
    final c = (i + s.recolorTurn.step(i, 0)) % 8;
    final t = makeTile(sw, s.pt.width, s.pt.height, s.pt.height, pad, sw.palette[c], i, false);
    setF64(t.border, pCLeft, pwGap + (i % s.pt.columns) * (s.pt.width + pwGap));
    setF64(t.border, pCTop, pwGap + (i ~/ s.pt.columns) * (s.pt.height + pwGap));
    addChild(p2, t.border);
    return t.border;
  });
  setF64(p2, pCLeft, s.pw * 2.0); setF64(p2, pCTop, 0); addChild(patches, p2); release(p2);

  // 3. Cards
  s.cardsPatch = makePatchBox(s.pw, s.ph);
  s.cardsSpec = makeCardsSpec(s.pt.columns, s.pt.rows, s.pt.height, s.ph);
  s.cardPlaces = s.cardsSpec.slots + 1;
  s.cardPlaced = List<int>.filled(s.cardPlaces, -1);
  s.cardPool = List<PatchCardH>.generate(s.cardPlaces, (_) {
    final pc = PatchCardH();
    pc.title = makeText(s.pt.height * 0.30, sw.white, true);
    pc.header = mustCreate(tBorder);
    setF64(pc.header, pWidth, reorderWidth(s.cardsSpec.columns, s.pt.width)); setF64(pc.header, pHeight, s.pt.height);
    setCorner(pc.header, wallCorner); setThickness(pc.header, pPadding, pad, pad, pad, pad);
    setBool(pc.header, pClip, true); addChild(pc.header, pc.title);
    pc.root = mustCreate(tStack); setF64(pc.root, pSpacing, pwGap); setThickness(pc.root, pMargin, pwGap, 0, pwGap, 0);
    pc.shift = mustCreate(tTranslate); setHandle(pc.root, pRTransform, pc.shift); addChild(pc.root, pc.header);
    pc.tiles = [];
    for (var r = 0; r < s.cardsSpec.rows; r++) {
      final line = mustCreate(tStack); setI64(line, pOrient, orientHorizontal); setF64(line, pSpacing, pwGap);
      for (var c = 0; c < s.cardsSpec.columns; c++) {
        final tile = makeTile(sw, s.pt.width, s.pt.height, s.pt.height, pad, 0, -1, true);
        addChild(line, tile.border); pc.tiles.add(tile);
      }
      addChild(pc.root, line); release(line);
    }
    return pc;
  });
  setF64(s.cardsPatch, pCLeft, 0); setF64(s.cardsPatch, pCTop, s.ph); addChild(patches, s.cardsPatch);

  // 4. Reorder
  final p4 = makePatchBox(s.pw, s.ph);
  s.reorderCount = reorderCount(ptCount);
  s.reorderWrap = mustCreate(tWrap); setF64(s.reorderWrap, pItemSp, pwGap); setF64(s.reorderWrap, pLineSp, pwGap);
  for (var i = 0; i < s.reorderCount; i++) {
    final t = makeTile(sw, reorderWidth(reorderUnits(i), s.pt.width), s.pt.height, s.pt.height, pad, sw.palette[i % 8], i, false);
    addChild(s.reorderWrap, t.border); release(t.border);
  }
  final rf = mustCreate(tBorder); setF64(rf, pWidth, s.pw); setF64(rf, pHeight, s.ph);
  setThickness(rf, pPadding, pwGap, pwGap, pwGap, pwGap); addChild(rf, s.reorderWrap); addChild(p4, rf); release(rf);
  setF64(p4, pCLeft, s.pw); setF64(p4, pCTop, s.ph); addChild(patches, p4); release(p4);

  // 5. Deep
  final p5 = makePatchBox(s.pw, s.ph);
  s.deepTurn = InTurn(chc, chr);
  s.deepNumbers = List<int>.generate(chc * chr, (i) {
    final num = makeText(s.pt.height * 0.30, sw.white, true);
    setStr(num, pText, ((i * 7 + s.deepTurn.step(i, 0)) % 1000).toString().padLeft(3, '0'));
    var inner = num;
    for (var lv = pwDepth - 1; lv >= 0; lv--) {
      final nest = mustCreate(tBorder); setHandle(nest, pBg, sw.palette[(i + lv) % 8]);
      setThickness(nest, pPadding, pad, pad, pad, pad); addChild(nest, inner);
      if (inner != num) release(inner);
      inner = nest;
    }
    setF64(inner, pWidth, chw); setF64(inner, pHeight, chh);
    setF64(inner, pCLeft, pwGap + (i % chc) * (chw + pwGap)); setF64(inner, pCTop, pwGap + (i ~/ chc) * (chh + pwGap));
    addChild(p5, inner); release(inner);
    return num;
  });
  setF64(p5, pCLeft, s.pw * 2.0); setF64(p5, pCTop, s.ph); addChild(patches, p5); release(p5);

  // 6. Scroll
  final p6 = makePatchBox(s.pw, s.ph);
  s.scrollTotal = scrollRows(s.pt.columns); s.scrollVisible = s.pt.rows;
  s.scrollStack = mustCreate(tStack); setThickness(s.scrollStack, pMargin, 0, pwGap, 0, 0);
  s.scrollRows = List<int>.generate(s.scrollVisible, (r) {
    final h = makeScrollRowBatched(s.scrollEnc, s.pt, r);
    addChild(s.scrollStack, h);
    return h;
  });
  addChild(p6, s.scrollStack); setF64(p6, pCLeft, 0); setF64(p6, pCTop, s.ph * 2.0); addChild(patches, p6); release(p6);

  // 7. Paragraph
  final p7 = makePatchBox(s.pw, s.ph);
  s.paraWords = ptCount * 3; s.paraChanged = paraChanged(0, s.paraWords);
  final paraLen = s.paraWords > 0 ? s.paraWords * 6 - 1 : 0;
  s.paraNative = pkg.malloc<ffi.Uint8>(paraLen + 1);
  s.paraBuf = s.paraNative.asTypedList(paraLen);
  for (var w = 0; w < s.paraWords; w++) {
    if (w > 0) s.paraBuf[w * 6 - 1] = 32;
    paraPatch(s.paraBuf, w, w == s.paraChanged ? 0 : w);
  }
  s.paraText = makeText(s.pt.height * 0.30, sw.white, false);
  setF64(s.paraText, pLineHeight, s.pt.height * 0.30 * 1.4); setF64(s.paraText, pWidth, s.pw - 2.0 * pwGap);
  setI64(s.paraText, pWrapping, wrapWrap); setF64(s.paraText, pCLeft, pwGap); setF64(s.paraText, pCTop, pwGap);
  setNativeBytes(s.paraText, pText, s.paraNative, paraLen);
  addChild(p7, s.paraText); setF64(p7, pCLeft, s.pw); setF64(p7, pCTop, s.ph * 2.0); addChild(patches, p7); release(p7);

  // 8. Pile
  final p8 = makePatchBox(s.pw, s.ph);
  final pic = math.max(1, s.pt.columns - 1), pir = math.max(1, s.pt.rows - 1);
  s.pileCount = pic * pir;
  s.pileTiles = List<int>.generate(s.pileCount, (i) {
    final t = makeTile(sw, chw, chh, s.pt.height, 0, sw.pileTrans[i % 8], i, false);
    setF64(t.border, pCLeft, pwGap + (i % pic) * (s.pt.width + pwGap));
    setF64(t.border, pCTop, pwGap + (i ~/ pic) * (s.pt.height + pwGap));
    addChild(p8, t.border);
    return t.border;
  });
  s.pileOpaque = 0; setHandle(s.pileTiles[0], pBg, sw.pileOpaque);
  setF64(p8, pCLeft, s.pw * 2.0); setF64(p8, pCTop, s.ph * 2.0); addChild(patches, p8); release(p8);

  // 9. Chat pane
  final gNative = pkg.malloc<ffi.Uint8>(32 * 32 * 4);
  final gView = gNative.asTypedList(32 * 32 * 4);
  for (var f = 0; f < 8; f++) {
    fillGifFrameRgba(f, gView);
    s.chatGifBmps[f] = FerroAbiImages.bitmapFromPixels(32, 32, ferroPixelRgba8888, ferroAlphaOpaque, 128, gNative, gView.length);
  }
  pkg.malloc.free(gNative);
  s.chatListStack = mustCreate(tStack); setThickness(s.chatListStack, pMargin, 8, 8, 8, 0);
  const btnLbl = ['Apply', 'Show diff', 'Dismiss'];
  for (var i = 0; i < chatTurnLen; i++) {
    final cs = ChatSlotH(chatBlockKind(i));
    s.chatSlots.add(cs);
    if (cs.kind == chatKindUser) {
      final tb = makeText(chatText, sw.white, false); setStr(tb, pText, chatTexts[i]);
      setF64(tb, pLineHeight, chatText * 1.4); setI64(tb, pWrapping, wrapWrap);
      final b = mustCreate(tBorder); setHandle(b, pBg, sw.chatUser); setCorner(b, 10.0);
      setThickness(b, pPadding, 10, 6, 10, 6); setI64(b, pHAlign, hAlignRight); setThickness(b, pMargin, 0, 0, 0, 8);
      addChild(b, tb); cs.root = b; cs.textObj = tb;
    } else if (cs.kind == chatKindHeading || cs.kind == chatKindParagraph) {
      final sz = cs.kind == chatKindHeading ? chatHeadingText : chatText;
      final tb = makeText(sz, sw.white, cs.kind == chatKindHeading);
      setF64(tb, pLineHeight, sz * 1.4); setI64(tb, pWrapping, wrapWrap); setThickness(tb, pMargin, 0, 0, 0, 8);
      cs.root = tb; cs.textObj = tb;
    } else if (cs.kind == chatKindCode) {
      final tb = makeText(chatCodeText, sw.white, false); setF64(tb, pLineHeight, chatCodeText * 1.4); setI64(tb, pWrapping, wrapWrap);
      final b = mustCreate(tBorder); setHandle(b, pBg, sw.chatPanel); setCorner(b, 6.0);
      setThickness(b, pPadding, 8, 8, 8, 8); setThickness(b, pMargin, 0, 0, 0, 8);
      addChild(b, tb); cs.root = b; cs.textObj = tb;
    } else if (cs.kind == chatKindGif) {
      final img = mustCreate(tImage); setF64(img, pWidth, chatGifSize); setF64(img, pHeight, chatGifSize);
      setHandle(img, pSource, s.chatGifBmps[0]); setThickness(img, pMargin, 0, 0, 0, 8);
      cs.root = img; cs.gifObj = img;
    } else if (cs.kind == chatKindButtons) {
      final row = mustCreate(tStack); setI64(row, pOrient, orientHorizontal); setF64(row, pSpacing, 6.0); setThickness(row, pMargin, 0, 0, 0, 8);
      for (var k = 0; k < 3; k++) { final btn = mustCreate(tButton); setStr(btn, pContent, btnLbl[k]); addChild(row, btn); release(btn); }
      cs.root = row;
    } else {
      final st = mustCreate(tStack); setThickness(st, pMargin, 0, 0, 0, 8);
      for (var r = 0; r < 6; r++) {
        final line = mustCreate(tGrid); setStr(line, pColDefs, '*,*,*,*');
        for (var c = 0; c < 4; c++) {
          final cell = makeText(chatCodeText, sw.white, r == 0); setStr(cell, pText, tableCells[r][c]);
          setF64(cell, pLineHeight, chatCodeText * 1.4); setI64(cell, pGridCol, c); addChild(line, cell); release(cell);
        }
        final b = mustCreate(tBorder);
        if (r == 0 || (r % 2) == 1) setHandle(b, pBg, sw.chatPanel);
        setThickness(b, pPadding, 6, 3, 6, 3); addChild(b, line); release(line);
        cs.tableRows[r] = b;
      }
      cs.root = st;
    }
  }
  s.chatScroller = mustCreate(tScroller); setI64(s.chatScroller, pVScroll, scrollHidden); setI64(s.chatScroller, pHScroll, scrollDisabled);
  addChild(s.chatScroller, s.chatListStack);
  s.chatSpinnerTilt = mustCreate(tRotate);
  final sp = mustCreate(tBorder); setF64(sp, pWidth, chatSpinnerSize); setF64(sp, pHeight, chatSpinnerSize);
  setCorner(sp, chatSpinnerSize * 0.5); setHandle(sp, pBorderBrush, sw.palette[5]); setThickness(sp, pBorderThick, 2.5, 2.5, 2.5, 2.5);
  setHandle(sp, pRTransform, s.chatSpinnerTilt);
  s.chatStatusTb = makeText(chatText, sw.white, false); setF64(s.chatStatusTb, pLineHeight, chatText * 1.4);
  final sline = mustCreate(tStack); setI64(sline, pOrient, orientHorizontal); setF64(sline, pSpacing, 6.0);
  setThickness(sline, pMargin, 8, 0, 8, 0); setI64(sline, pVAlign, vAlignCenter);
  addChild(sline, sp); addChild(sline, s.chatStatusTb); release(sp);
  final sbar = mustCreate(tBorder); setHandle(sbar, pBg, sw.chatPanel); setI64(sbar, pGridRow, 1); addChild(sbar, sline); release(sline);
  final croot = mustCreate(tGrid); setF64(croot, pWidth, chatWidth); setHandle(croot, pBg, sw.chatBg);
  setStr(croot, pRowDefs, '*,28'); setI64(croot, pGridCol, 1); addChild(croot, s.chatScroller); addChild(croot, sbar); release(sbar);

  final body = mustCreate(tGrid); setStr(body, pColDefs, '*,320'); setI64(body, pGridRow, 2);
  addChild(body, patches); addChild(body, croot); release(patches); release(croot);

  s.root = mustCreate(tGrid); setHandle(s.root, pBg, sw.wallBg); setStr(s.root, pRowDefs, '56,24,*');
  final top = makeTopBar(sw, 'Patchwork'); addChild(s.root, top); addChild(s.root, s.clock); addChild(s.root, body);
  release(top); release(body);

  if (useSignals) {
    s.sigClock = s.sigTbl!.createText()..bind(FerroObject(s.clock), pText);
    s.sigSpin = s.sigTbl!.createF64()..bind(FerroObject(s.chatSpinnerTilt), pAngle);
  }
  patchworkOnFrame(s, sw, 0);
  return s;
}

class OverTimeStats {
  final double meanMs, p50Ms, p95Ms, p99Ms, maxMs, worstWindowMs, driftRatio, spikePct;
  final int spikeCount;
  OverTimeStats(this.meanMs, this.p50Ms, this.p95Ms, this.p99Ms, this.maxMs, this.worstWindowMs, this.driftRatio, this.spikePct, this.spikeCount);
}

OverTimeStats computeOvertime(List<double> samples) {
  final n = samples.length;
  if (n <= 0) return OverTimeStats(0, 0, 0, 0, 0, 0, 1.0, 0, 0);
  final sorted = List<double>.of(samples)..sort();
  var total = 0.0;
  for (final x in samples) total += x;
  final i95 = math.min(n - 1, ((n - 1) * 0.95).ceil());
  final i99 = math.min(n - 1, ((n - 1) * 0.99).ceil());
  final meanMs = total / n, p50Ms = sorted[n ~/ 2], p95Ms = sorted[i95], p99Ms = sorted[i99], maxMs = sorted[n - 1];
  final win = math.min(rollingWindow, n);
  var wsum = 0.0;
  for (var i = 0; i < win; i++) wsum += samples[i];
  var worst = wsum / win;
  for (var i = win; i < n; i++) { wsum += samples[i] - samples[i - win]; worst = math.max(worst, wsum / win); }
  final q = math.max(1, n ~/ 4);
  var esum = 0.0, lsum = 0.0;
  for (var i = 0; i < q; i++) { esum += samples[i]; lsum += samples[n - q + i]; }
  final early = esum / q, late = lsum / q;
  final drift = early > 1e-6 ? late / early : 1.0;
  final thresh = math.max(p50Ms * 2.0, p50Ms + 4.0);
  var spikes = 0;
  for (final x in samples) if (x > thresh) spikes++;
  return OverTimeStats(meanMs, p50Ms, p95Ms, p99Ms, maxMs, worst, drift, spikes * 100.0 / n, spikes);
}

int envInt(String k, int def) => int.tryParse(Platform.environment[k] ?? '') ?? def;
double envF64(String k, double def) => double.tryParse(Platform.environment[k] ?? '') ?? def;

void main() {
  final scenario = (Platform.environment['PERF_SCENARIO']?.isNotEmpty ?? false) ? Platform.environment['PERF_SCENARIO']! : 'gauntlet';
  final defTier = scenario == 'wall' ? 20 : (scenario == 'patchwork' ? 17 : 16);
  final tier = envInt('PERF_TIER', defTier);
  final mode = (Platform.environment['PERF_MODE']?.isNotEmpty ?? false) ? Platform.environment['PERF_MODE']! : 'direct';
  final useSignals = mode == 'signals';
  final warmup = envInt('GATE_WARMUP', 60);
  final frames = envInt('GATE_FRAMES', 240);
  final scale = envF64('GATE_SCALE', 2.0);
  final capturePath = Platform.environment['PERF_CAPTURE_PATH'] ?? '';

  checkRc(FerroAbiHeadless.headlessInit(0, 0), 'headless_init');
  initIds();
  final sw = makeSwatches();
  final cls = registerClasses();

  final window = mustCreate(tWindow);
  final timer = Stopwatch()..start();
  final tickMs = 1000.0 / timer.frequency;
  final tSetup0 = timer.elapsedTicks;
  final mutS = List<double>.filled(frames, 0.0);
  final engS = List<double>.filled(frames, 0.0);
  final wallS = List<double>.filled(frames, 0.0);
  var renderedBefore = 0, renderedAfter = 0;
  double setupMs;

  if (scenario == 'wall') {
    final scr = buildWall(sw, tier, useSignals);
    setHandle(window, pContent, scr.root); FerroObject(window).show();
    checkRc(FerroAbiHeadless.headlessResize(window, winWidth, winHeight, scale), 'resize');
    FerroAbiHeadless.headlessRender(window);
    setupMs = (timer.elapsedTicks - tSetup0) * tickMs;
    for (var k = 1; k <= warmup; k++) { wallOnFrame(scr, k); FerroAbiHeadless.headlessRender(window); }
    renderedBefore = FerroAbiHeadless.headlessRender(window);
    for (var i = 0; i < frames; i++) {
      final t0 = timer.elapsedTicks;
      wallOnFrame(scr, warmup + 1 + i);
      final t1 = timer.elapsedTicks;
      renderedAfter = FerroAbiHeadless.headlessRender(window);
      final t2 = timer.elapsedTicks;
      mutS[i] = (t1 - t0) * tickMs; engS[i] = (t2 - t1) * tickMs; wallS[i] = (t2 - t0) * tickMs;
    }
  } else if (scenario == 'patchwork') {
    final scr = buildPatchwork(sw, cls, tier, useSignals);
    setHandle(window, pContent, scr.root); FerroObject(window).show();
    checkRc(FerroAbiHeadless.headlessResize(window, winWidth, winHeight, scale), 'resize');
    FerroAbiHeadless.headlessRender(window);
    setupMs = (timer.elapsedTicks - tSetup0) * tickMs;
    for (var k = 1; k <= warmup; k++) { patchworkOnFrame(scr, sw, k); FerroAbiHeadless.headlessRender(window); }
    renderedBefore = FerroAbiHeadless.headlessRender(window);
    for (var i = 0; i < frames; i++) {
      final t0 = timer.elapsedTicks;
      patchworkOnFrame(scr, sw, warmup + 1 + i);
      final t1 = timer.elapsedTicks;
      renderedAfter = FerroAbiHeadless.headlessRender(window);
      final t2 = timer.elapsedTicks;
      mutS[i] = (t1 - t0) * tickMs; engS[i] = (t2 - t1) * tickMs; wallS[i] = (t2 - t0) * tickMs;
    }
  } else {
    final scr = buildGauntlet(sw, cls, tier, scale, useSignals);
    setHandle(window, pContent, scr.root); FerroObject(window).show();
    checkRc(FerroAbiHeadless.headlessResize(window, winWidth, winHeight, scale), 'resize');
    FerroAbiHeadless.headlessRender(window);
    setupMs = (timer.elapsedTicks - tSetup0) * tickMs;
    for (var k = 1; k <= warmup; k++) { gauntletOnFrame(scr, sw, k); FerroAbiHeadless.headlessRender(window); }
    renderedBefore = FerroAbiHeadless.headlessRender(window);
    for (var i = 0; i < frames; i++) {
      final t0 = timer.elapsedTicks;
      gauntletOnFrame(scr, sw, warmup + 1 + i);
      final t1 = timer.elapsedTicks;
      renderedAfter = FerroAbiHeadless.headlessRender(window);
      final t2 = timer.elapsedTicks;
      mutS[i] = (t1 - t0) * tickMs; engS[i] = (t2 - t1) * tickMs; wallS[i] = (t2 - t0) * tickMs;
    }
  }

  if (capturePath.isNotEmpty) {
    final p = capturePath.toNativeUtf8();
    try { checkRc(FerroAbiHeadless.headlessPngWrite(window, p, capturePath.length), 'png'); }
    finally { pkg.malloc.free(p); }
  }

  final liveHandles = FerroAbiLifetimes.handleCount();
  final ms = computeOvertime(mutS), es = computeOvertime(engS), ws = computeOvertime(wallS);
  final fps = ws.meanMs > 1e-6 ? 1000.0 / ws.meanMs : 0.0;
  final bench = '$scenario/$tier';
  print('DART_GATE {"bench":"$bench","mode":"$mode","frames":$frames,"warmup":$warmup,"scale":${scale.toStringAsFixed(1)},'
      '"setup_ms":${setupMs.toStringAsFixed(2)},"mutate_ms_per_frame":${ms.meanMs.toStringAsFixed(4)},'
      '"engine_ms_per_frame":${es.meanMs.toStringAsFixed(4)},"wall_ms_per_frame":${ws.meanMs.toStringAsFixed(4)},'
      '"fps":${fps.toStringAsFixed(1)},"rendered":${renderedAfter - renderedBefore},"live_handles":$liveHandles,'
      '"wall_p50_ms":${ws.p50Ms.toStringAsFixed(4)},"wall_p95_ms":${ws.p95Ms.toStringAsFixed(4)},'
      '"wall_p99_ms":${ws.p99Ms.toStringAsFixed(4)},"wall_max_ms":${ws.maxMs.toStringAsFixed(4)},'
      '"mutate_p95_ms":${ms.p95Ms.toStringAsFixed(4)},"engine_p95_ms":${es.p95Ms.toStringAsFixed(4)},'
      '"worst_window_ms":${ws.worstWindowMs.toStringAsFixed(4)},"drift_ratio":${ws.driftRatio.toStringAsFixed(4)},'
      '"spike_count":${ws.spikeCount},"spike_pct":${ws.spikePct.toStringAsFixed(2)}}');
  print('$bench ($mode, ${(winWidth * scale).toInt()}x${(winHeight * scale).toInt()}): '
      'setup=${setupMs.toStringAsFixed(2)}ms | mutate=${ms.meanMs.toStringAsFixed(4)}ms + engine=${es.meanMs.toStringAsFixed(4)}ms '
      '= wall=${ws.meanMs.toStringAsFixed(4)}ms (${fps.toStringAsFixed(1)} fps) | '
      'p50=${ws.p50Ms.toStringAsFixed(4)}ms p95=${ws.p95Ms.toStringAsFixed(4)}ms p99=${ws.p99Ms.toStringAsFixed(4)}ms '
      'max=${ws.maxMs.toStringAsFixed(4)}ms worst16=${ws.worstWindowMs.toStringAsFixed(4)}ms '
      'drift=${ws.driftRatio.toStringAsFixed(4)}x spikes=${ws.spikePct.toStringAsFixed(2)}% | handles=$liveHandles');
  release(window);
}
