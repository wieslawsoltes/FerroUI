// C# (.NET) Cranpose benchmark suite over FerroUI.Bindings (Issue #2554, Epic #2549).
// Full 1:1 parity with samples/CApi/cranpose_bench/main.c: Still Wall, Gauntlet
// (100% viewport fill, CharacterEllipsis, StackedLayers in content > area), and
// Patchwork + Chat (O(1) PanelMoveChild, batched FerroFrameBuffer ScrollPatch,
// 6x4 TableBlock, 512-pt StreamGeometry Charts) in direct and shared-memory signal modes.

using System;
using System.Diagnostics;
using System.Globalization;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using FerroUI.Bindings;

internal static unsafe class Program
{
    private const double WinWidth = 1280.0;
    private const double WinHeight = 820.0;
    private const int RollingWindow = 16;
    private const int PostCount = 5000;
    private const int BarCount = 24;
    private const int CardRowsPerCluster = 5;
    private const int AvatarCount = 8;
    private const int AvatarSize = 64;
    private const int SparkPoints = 48;
    private const int LayerColumns = 8;

    private const double WallGap = 1.0;
    private const double WallClockHeight = 24.0;
    private const double WallClockText = 14.0;
    private const double WallCorner = 2.0;
    private const double WallCursorWidth = 2.0;
    private const long WallBackgroundArgb = 0xFF0F1220L;
    private const double WallWidth = 1280.0;
    private const double WallHeight = 740.0;

    private const double PwGap = 1.0;
    private const int PwPatchColumns = 3;
    private const int PwPatchRows = 3;
    private const long PwJump = 37L;
    private const int PwChartPoints = 512;
    private const double PwChartStroke = 1.0;
    private const int PwCardFrames = 32;
    private const int PwDepth = 12;
    private const long PwPileAlpha = 0x99L;
    private const long PwPileOpaqueArgb = 0xFF000000L;

    private const double ChatWidth = 320.0;
    private const int ChatTokensPerFrame = 4;
    private const int ChatTokenChars = 6;
    private const int ChatGifHold = 2;
    private const double ChatSpinnerSize = 16.0;
    private const double ChatSpinDegrees = 12.0;
    private const double ChatGifSize = 64.0;
    private const double ChatText = 12.0;
    private const double ChatHeadingText = 14.0;
    private const double ChatCodeText = 11.0;
    private const long ChatBgArgb = 0xFF14182BL;
    private const long ChatUserArgb = 0xFF2B3A67L;
    private const long ChatPanelArgb = 0xFF0B0E1AL;
    private const int ChatTurnLen = 15;
    private const double GauntletScrollPerFrame = 3.0;

    // Canonical FerroUI enum values (bindings/model/ferroui-api.json)
    private const long OrientHorizontal = 0;
    private const long WrapWrap = 1;
    private const long HAlignLeft = 1;
    private const long HAlignCenter = 2;
    private const long HAlignRight = 3;
    private const long VAlignTop = 1;
    private const long VAlignCenter = 2;
    private const long ScrollDisabled = 0;
    private const long ScrollHidden = 2;
    private const long StretchUniformToFill = 3;

    private const int FerroBaseControl = 1;
    private const int FerroSignalI64 = 1;
    private const long FerroPropAffectsRender = 4;
    private const int FerroFillNonZero = 1;

    private const int ChatKindUser = 0;
    private const int ChatKindHeading = 1;
    private const int ChatKindParagraph = 2;
    private const int ChatKindCode = 3;
    private const int ChatKindTable = 4;
    private const int ChatKindGif = 5;
    private const int ChatKindButtons = 6;

    private static readonly long[] PaletteArgb =
    {
        0xFFEF4444L, 0xFFF97316L, 0xFFEAB308L, 0xFF22C55EL,
        0xFF14B8A6L, 0xFF3B82F6L, 0xFF8B5CF6L, 0xFFEC4899L
    };
    private static readonly string[] PaletteHex =
    {
        "#FFEF4444", "#FFF97316", "#FFEAB308", "#FF22C55E",
        "#FF14B8A6", "#FF3B82F6", "#FF8B5CF6", "#FFEC4899"
    };
    private static readonly long[] ChipBgArgb =
    {
        0xFFFEE2E2L, 0xFFFFEDD5L, 0xFFFEF9C3L, 0xFFDCFCE7L,
        0xFFCCFBF1L, 0xFFDBEAFEL, 0xFFEDE9FEL, 0xFFFCE7F3L
    };
    private static readonly string[] ChipBgHex =
    {
        "#FFFEE2E2", "#FFFFEDD5", "#FFFEF9C3", "#FFDCFCE7",
        "#FFCCFBF1", "#FFDBEAFE", "#FFEDE9FE", "#FFFCE7F3"
    };
    private static readonly long[] GradientEndArgb =
    {
        0xFF7F1D1DL, 0xFF7C2D12L, 0xFF713F12L, 0xFF14532DL,
        0xFF134E4AL, 0xFF1E3A8AL, 0xFF4C1D95L, 0xFF831843L
    };
    private static readonly long[] LevelBgArgb = { 0xFFF1F5F9L, 0xFFE2E8F0L };

    private static readonly string[] Words =
    {
        "lorem", "ipsum", "dolor", "sit", "amet", "consectetur", "adipiscing", "elit",
        "sed", "do", "eiusmod", "tempor", "incididunt", "ut", "labore", "et", "dolore",
        "magna", "aliqua", "enim", "ad", "minim", "veniam", "quis", "nostrud",
        "exercitation", "ullamco", "laboris", "nisi", "aliquip", "ex", "ea", "commodo",
        "consequat", "duis", "aute", "irure", "in", "reprehenderit", "voluptate",
        "velit", "esse", "cillum", "fugiat", "nulla", "pariatur"
    };
    private static readonly string[] FirstNames =
    {
        "Ada", "Linus", "Grace", "Alan", "Barbara", "Dennis", "Ken", "Margaret",
        "Edsger", "Donald", "Frances", "John", "Radia", "Tim", "Guido", "Bjarne"
    };
    private static readonly string[] LastNames =
    {
        "Lovelace", "Torvalds", "Hopper", "Turing", "Liskov", "Ritchie", "Thompson", "Hamilton",
        "Dijkstra", "Knuth", "Allen", "McCarthy", "Perlman", "Berners", "Rossum", "Stroustrup"
    };
    private static readonly string[] Tags =
    {
        "#rust", "#kotlin", "#compose", "#android", "#gpu", "#layout",
        "#text", "#perf", "#wgpu", "#skia", "#ui", "#mobile"
    };
    private static readonly string[] ChatTexts =
    {
        "Why does the list stutter when one row changes?",
        "What happens in a frame",
        "The list stutters because a small change starts a large amount of work. The row that changed shows a counter, and the counter gets a new value on every frame. The row measures its text again, which is right, because the text is new. The row then tells its parent that its size may have changed. The parent does not check whether the size really changed. It measures and places every one of its children again, the ones on the screen and the ones kept ready beyond its edges. Each child measures its own text again, although none of that text changed. A frame that should cost one row costs the whole list, and the cost grows with the number of rows, not with the size of the change.",
        "The profile shows the same thing from the other side. Most of the frame goes to text shaping, and nearly all of the shaped strings are equal to the strings of the frame before. The cache of shaped text does not help, because the list asks for each string at a width that differs by a fraction of a point from the width of the last frame, so every lookup misses. Drawing takes a small part of the frame and does not change, because the picture is almost the same.",
        "Three things to change",
        "- Give the row a fixed height. A row whose size cannot change needs no new layout of its parent, so the work stops at the row.",
        "- Round the width that the list passes to its rows to whole points. Equal strings then meet equal widths, and the cache of shaped text answers.",
        "- Read the counter in the draw phase where the toolkit allows it. A value that changes only what is drawn should not start composition or layout.",
        "// Measure only the row that changed.\nfn relayout(rows: &mut [Row], dirty: usize) -> f32 {\n    let row = &mut rows[dirty];\n    if row.width == 320.0 {\n        return row.height;\n    }\n    row.label = \"measured\";\n    row.height = row.measure(320.0);\n    row.height\n}\n\n// A row of fixed height ends the pass.\nfn place(rows: &mut [Row], first: usize) {\n    let mut top = 0.0;\n    for row in &mut rows[first..] {\n        row.top = top;\n        top = top + row.height;\n    }\n}\n",
        "With the boundary in place the frame lays out one row and leaves the others alone. I ran the list of two thousand rows before and after the change, on the same device and at the same scroll position. These are the passes of one frame, as the median of three hundred frames:",
        "",
        "",
        "Drawing is now the largest pass, and it did not move. The next step is to keep the drawing of the rows that did not change and to draw only the row with the counter. That needs a look at how the list records its rows, which I have not read yet. The picture above turns while the benchmark runs; it stops when the run ends. Tell me whether to apply the three changes, or to show the diff first.",
        "",
        "Waiting for your answer."
    };
    private static readonly string[][] TableCells =
    {
        new[] { "Pass", "Before", "After", "Change" },
        new[] { "Compose", "1.92 ms", "0.31 ms", "-84%" },
        new[] { "Measure", "4.70 ms", "0.22 ms", "-95%" },
        new[] { "Place", "1.18 ms", "0.09 ms", "-92%" },
        new[] { "Draw", "2.46 ms", "2.41 ms", "-2%" },
        new[] { "Frame", "10.26 ms", "3.03 ms", "-70%" }
    };

    private struct CpRng
    {
        public uint State;
        public static CpRng New(int seed)
        {
            uint st = (unchecked((uint)seed) * 0x9E3779B9u) ^ 0xA5A5A5A5u;
            return new CpRng { State = st == 0u ? 1u : st };
        }
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public uint Next()
        {
            uint x = State;
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            State = x;
            return x;
        }
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public int Below(int bound) => (int)(Next() % (uint)bound);
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public double Unit() => (Next() >> 8) / 16777216.0;
    }

    private sealed class CpPost
    {
        public int Color;
        public string Title, Body, Subtitle;
        public string Tag0, Tag1, Tag2;
        public int Tag0Color, Tag1Color, Tag2Color;
        public string Stat0, Stat1, Stat2;
    }

    private static string CompactCount(int v) =>
        v >= 1000 ? string.Format(CultureInfo.InvariantCulture, "{0}.{1}k", v / 1000, (v % 1000) / 100)
                  : v.ToString(CultureInfo.InvariantCulture);

    private static string BuildSentence(ref CpRng rng, int minW, int maxW, bool dot)
    {
        int count = minW + rng.Below(maxW - minW + 1);
        var sb = new StringBuilder(count * 8);
        for (int i = 0; i < count; i++)
        {
            if (i > 0) sb.Append(' ');
            string w = Words[rng.Below(46)];
            if (i == 0 && w.Length > 0)
            {
                sb.Append(char.ToUpperInvariant(w[0]));
                sb.Append(w, 1, w.Length - 1);
            }
            else sb.Append(w);
        }
        if (dot) sb.Append('.');
        return sb.ToString();
    }

    private static CpPost[] MakePosts()
    {
        var posts = new CpPost[PostCount];
        for (int i = 0; i < PostCount; i++)
        {
            var rng = CpRng.New(i + 1);
            string fn = FirstNames[rng.Below(16)];
            string ln = LastNames[rng.Below(16)];
            rng.Below(59);
            rng.Below(1000);
            int color = rng.Below(8);
            string author = fn + " " + ln;
            string title = BuildSentence(ref rng, 4, 8, false);
            string body = BuildSentence(ref rng, 22, 38, true);
            for (int b = 0; b < BarCount; b++) rng.Unit();
            int w0 = rng.Below(12), w1 = rng.Below(12), w2 = rng.Below(12);
            posts[i] = new CpPost
            {
                Color = color,
                Title = title,
                Body = body,
                Tag0 = Tags[w0], Tag0Color = w0 % 8,
                Tag1 = Tags[w1], Tag1Color = w1 % 8,
                Tag2 = Tags[w2], Tag2Color = w2 % 8,
                Subtitle = "by " + author + " . " + Tags[w0],
                Stat0 = CompactCount(rng.Below(20000)),
                Stat1 = CompactCount(rng.Below(20000)),
                Stat2 = CompactCount(rng.Below(20000)),
            };
            rng.Below(20000);
        }
        return posts;
    }

    private readonly struct GauntletTier
    {
        public readonly int Columns, Tickers, Depth, Layers, LayerRows;
        public readonly double Scale;
        public GauntletTier(int c, double s, int t, int d, int l, int lr)
        { Columns = c; Scale = s; Tickers = t; Depth = d; Layers = l; LayerRows = lr; }
    }

    private static readonly GauntletTier[] Tiers =
    {
        new(1, 1.00, 8, 6, 1, 2), new(2, 0.85, 12, 8, 1, 2),
        new(2, 0.70, 16, 10, 2, 3), new(3, 0.60, 20, 12, 2, 3),
        new(3, 0.50, 28, 14, 2, 4), new(4, 0.45, 36, 16, 3, 4),
        new(4, 0.40, 44, 20, 3, 5), new(5, 0.35, 56, 24, 3, 5),
        new(6, 0.30, 72, 28, 4, 6), new(7, 0.27, 96, 32, 4, 6),
        new(8, 0.25, 120, 40, 4, 7), new(10, 0.20, 160, 48, 5, 7),
        new(12, 0.18, 200, 56, 5, 8), new(14, 0.16, 240, 64, 5, 8),
        new(16, 0.14, 300, 72, 6, 9), new(20, 0.12, 400, 80, 6, 10)
    };
    private static GauntletTier GetGauntletTier(int t) => Tiers[Math.Clamp(t, 1, 16) - 1];

    private struct CpTicker
    {
        public string Symbol;
        public int BaseCents, SwingCents, Step, Phase;
    }

    private static CpTicker[] MakeTickers(int count)
    {
        var rng = CpRng.New(31337);
        var outArr = new CpTicker[count];
        var chars = new char[4];
        for (int i = 0; i < count; i++)
        {
            int len = 3 + rng.Below(2);
            for (int k = 0; k < len; k++) chars[k] = (char)('A' + rng.Below(26));
            outArr[i] = new CpTicker
            {
                Symbol = new string(chars, 0, len),
                BaseCents = 1000 + rng.Below(99000),
                SwingCents = 50 + rng.Below(950),
                Step = 1 + rng.Below(9),
                Phase = rng.Below(2000),
            };
        }
        return outArr;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static int Triangle(int value, int period)
    {
        int pos = ((value % period) + period) % period;
        return period / 2 - Math.Abs(pos - period / 2);
    }
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static int TickerCents(in CpTicker q, int frame) =>
        q.BaseCents + q.SwingCents * (Triangle(frame * q.Step + q.Phase, 2000) - 500) / 500;
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static double TickerShare(int baseC, int swingC, int step, int phase, int frame)
    {
        int wave = Triangle(frame * step + phase, 2000);
        int cents = baseC + swingC * (wave - 500) / 500;
        double raw = (cents - baseC + swingC) / (2.0 * swingC);
        return raw < 0.0 ? 0.0 : (raw > 1.0 ? 1.0 : raw);
    }
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static int ProgressPermille(int card, int frame) => (frame * 3 + card * 37) % 1000;
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static double BadgeDegrees(int card, int frame) => Triangle(frame * 2 + card * 30, 40) * 0.5 - 5.0;
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static double LayerX(int layer, int frame) => 48 + 28 * layer + Triangle(frame * 2 + layer * 37, 160) - 40;
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static double LayerY(int layer, int frame) => 48 + 72 * layer + Triangle(frame + layer * 53, 120) - 30;
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static double LayerDegrees(int layer, int frame) => Triangle(frame + layer * 29, 48) * 0.5 - 6.0;
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static int LayerCellColor(int layer, int cell) => (layer * 3 + cell) % 8;
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static double WidthFraction(int frame) => 0.92 + 0.08 * Triangle(frame * 3, 200) / 100.0;
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static double SparkValue(int card, int point, int frame)
    {
        double phase = (frame + card * 7.0) * 0.11;
        return 0.5 + 0.38 * Math.Sin(point * 0.32 + phase) + 0.08 * Math.Sin(point * 1.7 + card);
    }

    private static readonly double[] WallW = { 64, 54, 46, 40, 34, 30, 26, 22, 19, 16, 14, 12, 10, 8, 7, 6, 5, 5, 4, 3 };
    private static readonly double[] WallH = { 40, 34, 29, 25, 21, 18, 16, 14, 12, 10, 9, 8, 7, 6, 5, 4, 4, 3, 3, 3 };
    private static void WallTier(int t, out double tw, out double th)
    {
        int idx = Math.Clamp(t, 1, 20) - 1;
        tw = WallW[idx]; th = WallH[idx];
    }
    private static int WallFit(double space, double tile) => Math.Max(1, (int)Math.Floor((space - WallGap) / (tile + WallGap)));
    private static int WallCursor(int frame, int tiles) => (int)(((long)frame * 37L) % Math.Max(1, tiles));

    private static void WriteWallLabel(int idx, Span<byte> out5)
    {
        int v = idx < 0 ? 0 : idx;
        out5[0] = (byte)('0' + (v / 10000) % 10);
        out5[1] = (byte)('0' + (v / 1000) % 10);
        out5[2] = (byte)('0' + (v / 100) % 10);
        out5[3] = (byte)('0' + (v / 10) % 10);
        out5[4] = (byte)('0' + v % 10);
    }
    private static void WriteWallValue(int idx, Span<byte> out3)
    {
        uint h = (unchecked((uint)idx) * 2654435761u) >> 22;
        int v = (int)(h % 1000u);
        out3[0] = (byte)('0' + (v / 100) % 10);
        out3[1] = (byte)('0' + (v / 10) % 10);
        out3[2] = (byte)('0' + v % 10);
    }

    private struct PatchTiles { public int Columns, Rows; public double Width, Height; }
    private struct InTurn { public int Columns, Rows; }
    private static int InTurnStep(InTurn t, int idx, int frame) => (idx / Math.Max(1, t.Columns) + frame) / Math.Max(1, t.Rows);
    private static int InTurnChangedRow(InTurn t, int frame) => (t.Rows - (frame % t.Rows)) % t.Rows;
    private static PatchTiles PwTiles(double tw, double th, double pw, double ph) => new PatchTiles
    {
        Columns = Math.Max(1, (int)Math.Floor((pw - PwGap) / (tw + PwGap))),
        Rows = Math.Max(1, (int)Math.Floor((ph - PwGap) / (th + PwGap))),
        Width = tw,
        Height = th
    };
    private struct CardsSpec { public int Columns, Rows, Slots; public double Height; }
    private static CardsSpec MakeCardsSpec(int cols, int rows, double th, double ph)
    {
        int cr = Math.Max(1, rows / 4);
        double h = th + cr * (th + PwGap);
        int sl = Math.Max(1, (int)((ph - PwGap) / (h + PwGap)));
        return new CardsSpec { Columns = cols, Rows = cr, Slots = sl, Height = h };
    }
    private static bool CardsPlace(CardsSpec c, int place, int frame, out int outId, out double outTop)
    {
        int moves = frame / PwCardFrames;
        double along = (double)(frame % PwCardFrames) / PwCardFrames;
        double pitch = c.Height + PwGap;
        int came = (moves + 1) / 2 + (moves + 1) % 2;
        if (moves % 2 == 0)
        {
            int id = came + c.Slots - 1 - place;
            if (id < 0) { outId = -1; outTop = 0; return false; }
            outId = id;
            outTop = PwGap + (place - 1.0 + along) * pitch;
            return true;
        }
        if (place >= c.Slots) { outId = -1; outTop = 0; return false; }
        int other = Math.Min(2, c.Slots - 1);
        double t = 2.0 * along - 1.0;
        double reach = other * pitch * (1.0 - Math.Abs(t));
        double moved = place == 0 ? reach : (place == other ? -reach : 0.0);
        outId = came + c.Slots - 1 - place;
        outTop = PwGap + place * pitch + moved;
        return true;
    }
    private static double ChartValue(int idx, int pt)
    {
        double at = pt * 0.125;
        return 0.5 + 0.38 * Math.Sin(at * 0.32 + idx * 0.77) + 0.08 * Math.Sin(at * 1.7 + idx);
    }
    private static int ReorderCount(int tiles) => Math.Max(1, tiles * 2 / 5);
    private static int ReorderSwap(int frame, int count) => (int)(((long)frame * PwJump) % Math.Max(1, count - 1));
    private static int ReorderUnits(int item) => (int)(((unchecked((uint)item) * 2654435761u) >> 22) % 3u) + 1;
    private static double ReorderWidth(int units, double tw) => units * tw + (units - 1) * PwGap;
    private static int ScrollRows(int cols) => 100000 / Math.Max(1, cols);
    private static int ScrollFirst(int frame, int total, int vis) => frame % (Math.Max(0, total - vis) + 1);
    private static int ParaChanged(int frame, int words) => (int)(((long)frame * PwJump) % Math.Max(1, words));
    private static void ParaPatch(byte[] buf, int word, int num)
    {
        if (num < 0 || num >= 100000) return;
        int o = word * 6;
        buf[o + 4] = (byte)('0' + num % 10); num /= 10;
        buf[o + 3] = (byte)('0' + num % 10); num /= 10;
        buf[o + 2] = (byte)('0' + num % 10); num /= 10;
        buf[o + 1] = (byte)('0' + num % 10); num /= 10;
        buf[o + 0] = (byte)('0' + num % 10);
    }

    private static int ChatBlockKind(int slot)
    {
        int s = slot % ChatTurnLen;
        if (s == 0) return ChatKindUser;
        if (s == 1 || s == 4) return ChatKindHeading;
        if (s == 8) return ChatKindCode;
        if (s == 10) return ChatKindTable;
        if (s == 11) return ChatKindGif;
        if (s == 13) return ChatKindButtons;
        return ChatKindParagraph;
    }
    private static int ChatBlockTokens(int slot)
    {
        int k = ChatBlockKind(slot);
        if (k == ChatKindHeading || k == ChatKindParagraph || k == ChatKindCode)
            return (ChatTexts[slot % ChatTurnLen].Length + ChatTokenChars - 1) / ChatTokenChars;
        return k == ChatKindTable ? 6 : 1;
    }
    private static string ChatDoing(int slot) => ChatBlockKind(slot) switch
    {
        ChatKindUser => "Reading",
        ChatKindHeading or ChatKindParagraph => "Writing",
        ChatKindCode => "Writing code",
        ChatKindTable => "Filling the table",
        ChatKindGif => "Drawing",
        _ => "Waiting"
    };
    private static (int count, int block, int shown) ChatTokenAfter(int countIn)
    {
        int count = Math.Max(1, countIn);
        Span<int> starts = stackalloc int[ChatTurnLen];
        int total = 0;
        for (int i = 0; i < ChatTurnLen; i++) { starts[i] = total; total += ChatBlockTokens(i); }
        int idx = count - 1;
        int turn = idx / total;
        int within = idx % total;
        int b = ChatTurnLen - 1;
        while (starts[b] > within) b--;
        return (count, turn * ChatTurnLen + b, within - starts[b] + 1);
    }

    private static void FillAvatarRgba(int idx, byte[] dest)
    {
        int[,] p = {
            {0xEF,0x44,0x44, 0x7F,0x1D,0x1D}, {0xF9,0x73,0x16, 0x7C,0x2D,0x12},
            {0xEA,0xB3,0x08, 0x71,0x3F,0x12}, {0x22,0xC5,0x5E, 0x14,0x53,0x2D},
            {0x14,0xB8,0xA6, 0x13,0x4E,0x4A}, {0x3B,0x82,0xF6, 0x1E,0x3A,0x8A},
            {0x8B,0x5C,0xF6, 0x4C,0x1D,0x95}, {0xEC,0x48,0x99, 0x83,0x18,0x43}
        };
        int c = idx % 8;
        for (int y = 0; y < AvatarSize; y++)
            for (int x = 0; x < AvatarSize; x++)
            {
                int t = (x + y) * 255 / (AvatarSize * 2 - 2);
                int inv = 255 - t;
                int o = (y * AvatarSize + x) * 4;
                dest[o] = (byte)((p[c, 0] * inv + p[c, 3] * t) / 255);
                dest[o + 1] = (byte)((p[c, 1] * inv + p[c, 4] * t) / 255);
                dest[o + 2] = (byte)((p[c, 2] * inv + p[c, 5] * t) / 255);
                dest[o + 3] = 255;
            }
    }

    private static void FillGifFrameRgba(int f, byte[] dest)
    {
        const int size = 32;
        double angle = f * 6.283185307179586 / 8.0;
        double dx = Math.Cos(angle) * 9.0, dy = Math.Sin(angle) * 9.0;
        for (int y = 0; y < size; y++)
            for (int x = 0; x < size; x++)
            {
                double px = x + 0.5 - 16.0, py = y + 0.5 - 16.0;
                double dist = Math.Sqrt(px * px + py * py);
                double dot = Math.Sqrt((px - dx) * (px - dx) + (py - dy) * (py - dy));
                int o = (y * size + x) * 4;
                if (dot <= 4.0) { dest[o] = 96; dest[o + 1] = 165; dest[o + 2] = 250; dest[o + 3] = 255; }
                else if (Math.Abs(dist - 9.0) <= 2.0) { dest[o] = 51; dest[o + 1] = 65; dest[o + 2] = 85; dest[o + 3] = 255; }
                else { dest[o] = 15; dest[o + 1] = 23; dest[o + 2] = 42; dest[o + 3] = 255; }
            }
    }

    // Cached FerroUI type & property IDs
    private static long tWindow, tGrid, tStack, tBorder, tCanvas, tPanel, tWrap;
    private static long tText, tImage, tButton, tScroller, tBrush, tTranslate, tRotate;
    private static long pContent, pBg, pFg, pText, pFontSize, pFontWeight, pLineHeight;
    private static long pMaxLines, pWrapping, pTrimming, pWidth, pHeight, pMargin, pPadding;
    private static long pCorner, pBorderBrush, pBorderThick, pBoxShadow, pClip, pOpacity;
    private static long pVisible, pOrient, pSpacing, pItemSp, pLineSp, pHAlign, pVAlign;
    private static long pGridRow, pGridCol, pRowDefs, pColDefs, pCLeft, pCTop, pZIndex;
    private static long pRTransform, pX, pY, pAngle, pColor, pSource, pStretch;
    private static long pVScroll, pHScroll, pOffset;

    private static void InitIds()
    {
        tWindow = FerroExtendedAbi.TypeId("Window"); tGrid = FerroExtendedAbi.TypeId("Grid");
        tStack = FerroExtendedAbi.TypeId("StackPanel"); tBorder = FerroExtendedAbi.TypeId("Border");
        tCanvas = FerroExtendedAbi.TypeId("Canvas"); tPanel = FerroExtendedAbi.TypeId("Panel");
        tWrap = FerroExtendedAbi.TypeId("WrapPanel"); tText = FerroExtendedAbi.TypeId("TextBlock");
        tImage = FerroExtendedAbi.TypeId("Image"); tButton = FerroExtendedAbi.TypeId("Button");
        tScroller = FerroExtendedAbi.TypeId("ScrollViewer"); tBrush = FerroExtendedAbi.TypeId("SolidColorBrush");
        tTranslate = FerroExtendedAbi.TypeId("TranslateTransform"); tRotate = FerroExtendedAbi.TypeId("RotateTransform");

        pContent = Ferro.PropertyId("Content"); pBg = Ferro.PropertyId("Background");
        pFg = Ferro.PropertyId("Foreground"); pText = Ferro.PropertyId("Text");
        pFontSize = Ferro.PropertyId("FontSize"); pFontWeight = Ferro.PropertyId("FontWeight");
        pLineHeight = Ferro.PropertyId("LineHeight"); pMaxLines = Ferro.PropertyId("MaxLines");
        pWrapping = Ferro.PropertyId("TextWrapping"); pTrimming = Ferro.PropertyId("TextTrimming");
        pWidth = Ferro.PropertyId("Width"); pHeight = Ferro.PropertyId("Height");
        pMargin = Ferro.PropertyId("Margin"); pPadding = Ferro.PropertyId("Padding");
        pCorner = Ferro.PropertyId("CornerRadius"); pBorderBrush = Ferro.PropertyId("BorderBrush");
        pBorderThick = Ferro.PropertyId("BorderThickness"); pBoxShadow = Ferro.PropertyId("BoxShadow");
        pClip = Ferro.PropertyId("ClipToBounds"); pOpacity = Ferro.PropertyId("Opacity");
        pVisible = Ferro.PropertyId("IsVisible"); pOrient = Ferro.PropertyId("Orientation");
        pSpacing = Ferro.PropertyId("Spacing"); pItemSp = Ferro.PropertyId("ItemSpacing");
        pLineSp = Ferro.PropertyId("LineSpacing"); pHAlign = Ferro.PropertyId("HorizontalAlignment");
        pVAlign = Ferro.PropertyId("VerticalAlignment"); pGridRow = Ferro.PropertyId("Grid.Row");
        pGridCol = Ferro.PropertyId("Grid.Column"); pRowDefs = Ferro.PropertyId("RowDefinitions");
        pColDefs = Ferro.PropertyId("ColumnDefinitions"); pCLeft = Ferro.PropertyId("Canvas.Left");
        pCTop = Ferro.PropertyId("Canvas.Top"); pZIndex = Ferro.PropertyId("ZIndex");
        pRTransform = Ferro.PropertyId("RenderTransform"); pX = Ferro.PropertyId("X");
        pY = Ferro.PropertyId("Y"); pAngle = Ferro.PropertyId("Angle");
        pColor = Ferro.PropertyId("Color"); pSource = Ferro.PropertyId("Source");
        pStretch = Ferro.PropertyId("Stretch"); pVScroll = Ferro.PropertyId("VerticalScrollBarVisibility");
        pHScroll = Ferro.PropertyId("HorizontalScrollBarVisibility"); pOffset = Ferro.PropertyId("Offset");
    }

    private static string Fmt4(double v) => v.ToString("G4", CultureInfo.InvariantCulture);

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static void SetThickness(ulong h, long p, double l, double t, double r, double b)
    {
        var val = FerroValue.Thickness(l, t, r, b);
        FerroExtendedAbi.SetValue(h, p, in val);
    }
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static void SetCorner(ulong h, double r) => FerroExtendedAbi.SetString(h, pCorner, Fmt4(r));
    private static ulong MakeBrush(long argb)
    {
        ulong b = FerroExtendedAbi.Create(tBrush);
        var val = FerroValue.Color(argb);
        FerroExtendedAbi.SetValue(b, pColor, in val);
        return b;
    }

    private sealed class Swatches
    {
        public ulong White, Black, Ink, Body, Muted, Hairline, Up, Down, Surface, TopBar, Subtitle;
        public ulong WallBg, LayerBg, NestedBg, PileOpaque, ChatBg, ChatUser, ChatPanel;
        public readonly ulong[] Palette = new ulong[8];
        public readonly ulong[] ChipBg = new ulong[8];
        public readonly ulong[] GradientEnd = new ulong[8];
        public readonly ulong[] LevelBg = new ulong[2];
        public readonly ulong[] PileTrans = new ulong[8];
        public long DrawHairline;
        public readonly long[] DrawPalette = new long[8];
        public readonly long[] DrawChartPens = new long[8];
    }

    private static Swatches MakeSwatches()
    {
        var s = new Swatches
        {
            White = MakeBrush(0xFFFFFFFFL), Black = MakeBrush(0xFF000000L),
            Ink = MakeBrush(0xFF0F172AL), Body = MakeBrush(0xFF334155L),
            Muted = MakeBrush(0xFF64748BL), Hairline = MakeBrush(0xFFE2E8F0L),
            Up = MakeBrush(0xFF15803DL), Down = MakeBrush(0xFFB91C1CL),
            Surface = MakeBrush(0xFFF1F5F9L), TopBar = MakeBrush(0xFF0F172AL),
            Subtitle = MakeBrush(0xFF94A3B8L), WallBg = MakeBrush(WallBackgroundArgb),
            LayerBg = MakeBrush(0xC01E293BL), NestedBg = MakeBrush(0xE6FFFFFFL),
            PileOpaque = MakeBrush(PwPileOpaqueArgb), ChatBg = MakeBrush(ChatBgArgb),
            ChatUser = MakeBrush(ChatUserArgb), ChatPanel = MakeBrush(ChatPanelArgb),
            DrawHairline = FerroExtendedAbi.DrawBrush(0xFFE2E8F0L)
        };
        for (int i = 0; i < 8; i++)
        {
            s.Palette[i] = MakeBrush(PaletteArgb[i]);
            s.ChipBg[i] = MakeBrush(ChipBgArgb[i]);
            s.GradientEnd[i] = MakeBrush(GradientEndArgb[i]);
            s.PileTrans[i] = MakeBrush((PaletteArgb[i] & 0x00FFFFFFL) | (PwPileAlpha << 24));
            s.DrawPalette[i] = FerroExtendedAbi.DrawBrush(PaletteArgb[i]);
            s.DrawChartPens[i] = FerroExtendedAbi.DrawPen(PaletteArgb[i], PwChartStroke);
        }
        s.LevelBg[0] = MakeBrush(LevelBgArgb[0]);
        s.LevelBg[1] = MakeBrush(LevelBgArgb[1]);
        return s;
    }

    private static ulong MakeText(double sz, ulong fg, bool bold)
    {
        ulong tb = FerroExtendedAbi.Create(tText);
        FerroExtendedAbi.SetF64(tb, pFontSize, sz);
        FerroExtendedAbi.SetHandle(tb, pFg, fg);
        if (bold) FerroExtendedAbi.SetString(tb, pFontWeight, "Bold");
        return tb;
    }

    private static ulong MakeParagraph(double sz, ulong fg, long maxLines, bool bold)
    {
        ulong tb = MakeText(sz, fg, bold);
        FerroExtendedAbi.SetF64(tb, pLineHeight, sz * 1.4);
        FerroExtendedAbi.SetI64(tb, pMaxLines, maxLines);
        FerroExtendedAbi.SetI64(tb, pWrapping, WrapWrap);
        FerroExtendedAbi.SetString(tb, pTrimming, "CharacterEllipsis");
        return tb;
    }

    private static ulong MakeTopBar(Swatches sw, string titleTxt)
    {
        ulong t = MakeText(16.0, sw.White, true); FerroExtendedAbi.SetString(t, pText, titleTxt);
        ulong sub = MakeText(11.0, sw.Subtitle, false); FerroExtendedAbi.SetString(sub, pText, "FerroUI C# Bindings");
        ulong col = FerroExtendedAbi.Create(tStack);
        FerroExtendedAbi.SetI64(col, pVAlign, VAlignCenter);
        FerroExtendedAbi.AddChild(col, t); FerroExtendedAbi.AddChild(col, sub);
        ulong bar = FerroExtendedAbi.Create(tBorder);
        FerroExtendedAbi.SetF64(bar, pHeight, 56.0);
        FerroExtendedAbi.SetHandle(bar, pBg, sw.TopBar);
        SetThickness(bar, pPadding, 16.0, 0.0, 16.0, 0.0);
        FerroExtendedAbi.AddChild(bar, col);
        FerroExtendedAbi.Release(t); FerroExtendedAbi.Release(sub); FerroExtendedAbi.Release(col);
        return bar;
    }

    // Unmanaged custom-control state structs (zero GC pinning inside [UnmanagedCallersOnly] render callbacks)
    private struct BarInst
    {
        public int Kind;
        public double Radius;
        public long TrackBrush, FillBrush;
        public int BaseCents, SwingCents, Step, Phase, Card, Frame;
    }
    private struct SparkInst
    {
        public int Card, Frame;
        public long FillBrush, LinePen;
    }
    private struct ChartsInst
    {
        public ulong* Geoms;
        public long* Pens;
        public int Count;
    }

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    private static int BarRender(void* data, ulong obj, long ctx)
    {
        if (data == null) return 0;
        BarInst* st = (BarInst*)data;
        double bw = FerroExtendedAbi.LayoutBoundsWidth(obj), bh = FerroExtendedAbi.LayoutBoundsHeight(obj);
        if (bw <= 0.0 || bh <= 0.0) return 0;
        double share = st->Kind == 0
            ? TickerShare(st->BaseCents, st->SwingCents, st->Step, st->Phase, st->Frame)
            : ProgressPermille(st->Card, st->Frame) / 1000.0;
        int rc = FerroExtendedAbi.DrawRect(ctx, 0, 0, bw, bh, st->Radius, st->Radius, st->TrackBrush, 0);
        if (rc != 0) return rc;
        double fw = bw * share;
        if (fw > 0.0) return FerroExtendedAbi.DrawRect(ctx, 0, 0, fw, bh, st->Radius, st->Radius, st->FillBrush, 0);
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    private static int SparkRender(void* data, ulong obj, long ctx)
    {
        if (data == null) return 0;
        SparkInst* st = (SparkInst*)data;
        double w = FerroExtendedAbi.LayoutBoundsWidth(obj), h = FerroExtendedAbi.LayoutBoundsHeight(obj);
        if (w <= 0.0 || h <= 0.0) return 0;
        double step = w / (SparkPoints - 1);
        long ab = FerroExtendedAbi.PathBegin(FerroFillNonZero);
        long sb = FerroExtendedAbi.PathBegin(FerroFillNonZero);
        if (ab <= 0 || sb <= 0) return 0;
        FerroExtendedAbi.PathFigure(ab, 0.0, h, true);
        for (int i = 0; i < SparkPoints; i++)
        {
            double px = i * step;
            double py = h * (1.0 - SparkValue(st->Card, i, st->Frame));
            FerroExtendedAbi.PathLineTo(ab, px, py);
            if (i == 0) FerroExtendedAbi.PathFigure(sb, px, py, false);
            else FerroExtendedAbi.PathLineTo(sb, px, py);
        }
        FerroExtendedAbi.PathLineTo(ab, w, h);
        FerroExtendedAbi.PathEndFigure(ab, true);
        FerroExtendedAbi.PathEndFigure(sb, false);
        ulong ag = FerroExtendedAbi.PathFinish(ab), sg = FerroExtendedAbi.PathFinish(sb);
        if (ag != 0) { FerroExtendedAbi.DrawGeometry(ctx, ag, st->FillBrush, 0); FerroExtendedAbi.Release(ag); }
        if (sg != 0) { FerroExtendedAbi.DrawGeometry(ctx, sg, 0, st->LinePen); FerroExtendedAbi.Release(sg); }
        return 0;
    }

    [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
    private static int ChartsRender(void* data, ulong obj, long ctx)
    {
        if (data == null) return 0;
        ChartsInst* st = (ChartsInst*)data;
        for (int i = 0; i < st->Count; i++)
        {
            if (st->Geoms[i] != 0) FerroExtendedAbi.DrawGeometry(ctx, st->Geoms[i], 0, st->Pens[i]);
        }
        return 0;
    }

    private struct CustomClasses
    {
        public long BarCls, BarFrameProp, SparkCls, SparkFrameProp, ChartsCls;
    }

    private static CustomClasses RegisterClasses()
    {
        CustomClasses c;
        c.BarCls = FerroExtendedAbi.ClassRegister("CSharpCranposeBar", FerroBaseControl);
        c.BarFrameProp = FerroExtendedAbi.PropertyRegister(c.BarCls, "Frame", FerroSignalI64, 0.0, "", FerroPropAffectsRender);
        FerroExtendedAbi.ClassOnRender(c.BarCls, &BarRender);
        c.SparkCls = FerroExtendedAbi.ClassRegister("CSharpCranposeSparkline", FerroBaseControl);
        c.SparkFrameProp = FerroExtendedAbi.PropertyRegister(c.SparkCls, "Frame", FerroSignalI64, 0.0, "", FerroPropAffectsRender);
        FerroExtendedAbi.ClassOnRender(c.SparkCls, &SparkRender);
        c.ChartsCls = FerroExtendedAbi.ClassRegister("CSharpCranposeCharts", FerroBaseControl);
        FerroExtendedAbi.ClassOnRender(c.ChartsCls, &ChartsRender);
        return c;
    }

    private struct TileHandles { public ulong Border, Label, Value, Spot; }

    private static TileHandles MakeTile(Swatches sw, double w, double h, double textH, double pad, ulong bg, int idx, bool keep)
    {
        ulong lbl = MakeText(textH * 0.30, sw.White, true);
        ulong val = MakeText(textH * 0.26, sw.White, false);
        double dot = textH * 0.22;
        ulong spot = FerroExtendedAbi.Create(tBorder);
        FerroExtendedAbi.SetF64(spot, pWidth, dot); FerroExtendedAbi.SetF64(spot, pHeight, dot);
        SetCorner(spot, dot * 0.5); FerroExtendedAbi.SetI64(spot, pVAlign, VAlignCenter);
        ulong line = FerroExtendedAbi.Create(tStack);
        FerroExtendedAbi.SetI64(line, pOrient, OrientHorizontal); FerroExtendedAbi.SetF64(line, pSpacing, dot * 0.5);
        FerroExtendedAbi.AddChild(line, spot); FerroExtendedAbi.AddChild(line, val);
        ulong content = FerroExtendedAbi.Create(tStack);
        FerroExtendedAbi.AddChild(content, lbl); FerroExtendedAbi.AddChild(content, line);
        ulong b = FerroExtendedAbi.Create(tBorder);
        FerroExtendedAbi.SetF64(b, pWidth, w); FerroExtendedAbi.SetF64(b, pHeight, h);
        SetCorner(b, WallCorner); SetThickness(b, pPadding, pad, pad, pad, pad);
        FerroExtendedAbi.SetBool(b, pClip, true);
        if (bg != 0) FerroExtendedAbi.SetHandle(b, pBg, bg);
        FerroExtendedAbi.AddChild(b, content);
        if (idx >= 0)
        {
            Span<byte> lb = stackalloc byte[5]; Span<byte> vb = stackalloc byte[3];
            WriteWallLabel(idx, lb); WriteWallValue(idx, vb);
            FerroExtendedAbi.SetUtf8(lbl, pText, lb); FerroExtendedAbi.SetUtf8(val, pText, vb);
            FerroExtendedAbi.SetHandle(spot, pBg, sw.ChipBg[(idx / 8) % 8]);
        }
        FerroExtendedAbi.Release(line); FerroExtendedAbi.Release(content);
        var th = new TileHandles { Border = b, Label = keep ? lbl : 0, Value = keep ? val : 0, Spot = keep ? spot : 0 };
        if (!keep) { FerroExtendedAbi.Release(lbl); FerroExtendedAbi.Release(val); FerroExtendedAbi.Release(spot); }
        return th;
    }

    private static void BindTile(Swatches sw, TileHandles th, int idx, ulong bg)
    {
        Span<byte> lb = stackalloc byte[5]; Span<byte> vb = stackalloc byte[3];
        WriteWallLabel(idx, lb); WriteWallValue(idx, vb);
        FerroExtendedAbi.SetUtf8(th.Label, pText, lb); FerroExtendedAbi.SetUtf8(th.Value, pText, vb);
        FerroExtendedAbi.SetHandle(th.Spot, pBg, sw.ChipBg[(idx / 8) % 8]);
        if (bg != 0) FerroExtendedAbi.SetHandle(th.Border, pBg, bg);
    }

    private static void WriteFrameClock(int frame, Span<byte> dst12)
    {
        // "frame 000000" (12 bytes)
        dst12[0] = (byte)'f'; dst12[1] = (byte)'r'; dst12[2] = (byte)'a';
        dst12[3] = (byte)'m'; dst12[4] = (byte)'e'; dst12[5] = (byte)' ';
        int v = frame;
        dst12[11] = (byte)('0' + v % 10); v /= 10;
        dst12[10] = (byte)('0' + v % 10); v /= 10;
        dst12[9] = (byte)('0' + v % 10); v /= 10;
        dst12[8] = (byte)('0' + v % 10); v /= 10;
        dst12[7] = (byte)('0' + v % 10); v /= 10;
        dst12[6] = (byte)('0' + v % 10);
    }

    // ==================== SCREEN 1: STILL WALL ====================
    private sealed class WallScreen
    {
        public ulong Root, Clock, CursorShift;
        public int Columns, Tiles;
        public double Tw, Th;
        public bool UseSignals;
        public FerroSignalTable Signals;
        public long SlotClock, SlotX, SlotY;
    }

    private static void WallOnFrame(WallScreen s, int frame)
    {
        int ci = WallCursor(frame, s.Tiles);
        double cx = WallGap + (ci % s.Columns) * (s.Tw + WallGap);
        double cy = WallGap + (ci / s.Columns) * (s.Th + WallGap);
        if (s.UseSignals)
        {
            s.Signals.SetString(s.SlotClock, string.Format(CultureInfo.InvariantCulture, "frame {0:D6}", frame));
            s.Signals.SetDouble(s.SlotX, cx);
            s.Signals.SetDouble(s.SlotY, cy);
            s.Signals.Apply();
        }
        else
        {
            Span<byte> clk = stackalloc byte[12];
            WriteFrameClock(frame, clk);
            FerroExtendedAbi.SetUtf8(s.Clock, pText, clk);
            FerroExtendedAbi.SetF64(s.CursorShift, pX, cx);
            FerroExtendedAbi.SetF64(s.CursorShift, pY, cy);
        }
    }

    private static WallScreen BuildWall(Swatches sw, int tier, bool useSignals)
    {
        WallTier(tier, out double tw, out double th);
        int cols = WallFit(WallWidth, tw), rows = WallFit(WallHeight, th);
        var s = new WallScreen { Tw = tw, Th = th, Columns = cols, Tiles = cols * rows, UseSignals = useSignals };

        s.Clock = MakeText(WallClockText, sw.White, false);
        SetThickness(s.Clock, pMargin, 8.0, 0.0, 8.0, 0.0);
        FerroExtendedAbi.SetI64(s.Clock, pVAlign, VAlignCenter);
        FerroExtendedAbi.SetI64(s.Clock, pGridRow, 1);

        ulong wall = FerroExtendedAbi.Create(tCanvas);
        FerroExtendedAbi.SetBool(wall, pClip, true);
        FerroExtendedAbi.SetI64(wall, pGridRow, 2);
        double pad = th * 0.06;
        for (int i = 0; i < s.Tiles; i++)
        {
            var t = MakeTile(sw, tw, th, th, pad, sw.Palette[i % 8], i, false);
            FerroExtendedAbi.SetF64(t.Border, pCLeft, WallGap + (i % cols) * (tw + WallGap));
            FerroExtendedAbi.SetF64(t.Border, pCTop, WallGap + (i / cols) * (th + WallGap));
            FerroExtendedAbi.AddChild(wall, t.Border);
            FerroExtendedAbi.Release(t.Border);
        }

        s.CursorShift = FerroExtendedAbi.Create(tTranslate);
        ulong cur = FerroExtendedAbi.Create(tBorder);
        FerroExtendedAbi.SetF64(cur, pWidth, tw); FerroExtendedAbi.SetF64(cur, pHeight, th);
        SetCorner(cur, WallCorner);
        FerroExtendedAbi.SetHandle(cur, pBorderBrush, sw.White);
        SetThickness(cur, pBorderThick, WallCursorWidth, WallCursorWidth, WallCursorWidth, WallCursorWidth);
        FerroExtendedAbi.SetHandle(cur, pRTransform, s.CursorShift);
        FerroExtendedAbi.AddChild(wall, cur);
        FerroExtendedAbi.Release(cur);

        s.Root = FerroExtendedAbi.Create(tGrid);
        FerroExtendedAbi.SetHandle(s.Root, pBg, sw.WallBg);
        FerroExtendedAbi.SetString(s.Root, pRowDefs, "56,24,*");
        ulong top = MakeTopBar(sw, "Still wall");
        FerroExtendedAbi.AddChild(s.Root, top);
        FerroExtendedAbi.AddChild(s.Root, s.Clock);
        FerroExtendedAbi.AddChild(s.Root, wall);
        FerroExtendedAbi.Release(top); FerroExtendedAbi.Release(wall);

        if (useSignals)
        {
            s.Signals = FerroSignalTable.Open(64);
            s.SlotClock = s.Signals.New(FerroSignalKind.Text);
            s.SlotX = s.Signals.New(FerroSignalKind.Double);
            s.SlotY = s.Signals.New(FerroSignalKind.Double);
            s.Signals.Bind(s.SlotClock, new FerroObject(s.Clock), pText);
            s.Signals.Bind(s.SlotX, new FerroObject(s.CursorShift), pX);
            s.Signals.Bind(s.SlotY, new FerroObject(s.CursorShift), pY);
        }
        WallOnFrame(s, 0);
        return s;
    }

    // ==================== SCREEN 2: GAUNTLET ====================
    private struct TickerH
    {
        public CpTicker Q;
        public ulong Price, Change, BarObj;
        public BarInst* Bar;
        public bool WasUp;
    }
    private sealed class CardH
    {
        public ulong Avatar, Title, Subtitle, Body, ProgObj, Percent, SparkObj, Badge, BadgeTilt;
        public readonly ulong[] ChipB = new ulong[3];
        public readonly ulong[] ChipT = new ulong[3];
        public readonly ulong[] Stat = new ulong[3];
        public BarInst* Prog;
        public SparkInst* Spark;
        public bool BadgeVisible;
        public int Card;
    }
    private sealed class CardRowH { public ulong Root; public CardH[] Cards; }
    private struct ClusterChipH { public ulong Border, Text; public int Remaining, ChipIdx; }
    private sealed class ClusterRowH { public ulong Root; public ClusterChipH[] Chips; }
    private struct LayerH
    {
        public int Layer;
        public ulong Tilt, Shift, NestedTilt;
        public long SlotTilt, SlotX, SlotY, SlotNested;
    }
    private sealed class GauntletScreen
    {
        public ulong Root, Content, ListShift;
        public double Scale;
        public GauntletTier Tier;
        public CustomClasses Cls;
        public TickerH[] Tickers;
        public CardRowH[] CardRows;
        public ClusterRowH[] ClusterRows;
        public LayerH[] Layers;
        public CpPost[] Posts;
        public readonly ulong[] Avatars = new ulong[AvatarCount];
        public readonly long[] SparkFills = new long[8];
        public readonly long[] SparkPens = new long[8];
        public bool UseSignals;
        public FerroSignalTable Signals;
        public long SlotW, SlotSy;
        public int LastFirstRow = -1;
    }

    private static string MakeColsDef(int count, double gap)
    {
        var sb = new StringBuilder();
        string g = Fmt4(gap);
        for (int i = 0; i < count; i++)
        {
            if (i > 0) sb.Append(',').Append(g).Append(',');
            sb.Append('*');
        }
        return sb.ToString();
    }

    private static void BindCard(Swatches sw, CardH cv, CpPost p, ulong av, int card, long[] fills, long[] pens)
    {
        cv.Card = card;
        FerroExtendedAbi.SetHandle(cv.Avatar, pSource, av);
        FerroExtendedAbi.SetString(cv.Title, pText, p.Title);
        FerroExtendedAbi.SetString(cv.Subtitle, pText, p.Subtitle);
        FerroExtendedAbi.SetString(cv.Body, pText, p.Body);
        cv.Prog->Card = card; cv.Prog->FillBrush = sw.DrawPalette[card % 8];
        cv.Spark->Card = card; cv.Spark->FillBrush = fills[p.Color % 8]; cv.Spark->LinePen = pens[p.Color % 8];
        FerroExtendedAbi.SetHandle(cv.ChipB[0], pBg, sw.ChipBg[p.Tag0Color]);
        FerroExtendedAbi.SetString(cv.ChipT[0], pText, p.Tag0);
        FerroExtendedAbi.SetHandle(cv.ChipT[0], pFg, sw.GradientEnd[p.Tag0Color]);
        FerroExtendedAbi.SetHandle(cv.ChipB[1], pBg, sw.ChipBg[p.Tag1Color]);
        FerroExtendedAbi.SetString(cv.ChipT[1], pText, p.Tag1);
        FerroExtendedAbi.SetHandle(cv.ChipT[1], pFg, sw.GradientEnd[p.Tag1Color]);
        FerroExtendedAbi.SetHandle(cv.ChipB[2], pBg, sw.ChipBg[p.Tag2Color]);
        FerroExtendedAbi.SetString(cv.ChipT[2], pText, p.Tag2);
        FerroExtendedAbi.SetHandle(cv.ChipT[2], pFg, sw.GradientEnd[p.Tag2Color]);
        FerroExtendedAbi.SetString(cv.Stat[0], pText, p.Stat0);
        FerroExtendedAbi.SetString(cv.Stat[1], pText, p.Stat1);
        FerroExtendedAbi.SetString(cv.Stat[2], pText, p.Stat2);
        bool vis = (card % 5) == 0;
        cv.BadgeVisible = vis;
        FerroExtendedAbi.SetBool(cv.Badge, pVisible, vis);
    }

    private static int FormatCents(int cents, Span<byte> dst)
    {
        int pos = 0;
        if (cents < 0) dst[pos++] = (byte)'-';
        int a = Math.Abs(cents);
        int whole = a / 100, frac = a % 100;
        Utf8FormatterWriteInt(whole, dst, ref pos);
        dst[pos++] = (byte)'.';
        dst[pos++] = (byte)('0' + frac / 10);
        dst[pos++] = (byte)('0' + frac % 10);
        return pos;
    }

    private static int FormatChange(int baseC, int cents, Span<byte> dst)
    {
        int bp = (cents - baseC) * 10000 / baseC;
        int pos = 0;
        dst[pos++] = bp < 0 ? (byte)'-' : (byte)'+';
        int a = Math.Abs(bp);
        int whole = a / 100, frac = a % 100;
        Utf8FormatterWriteInt(whole, dst, ref pos);
        dst[pos++] = (byte)'.';
        dst[pos++] = (byte)('0' + frac / 10);
        dst[pos++] = (byte)('0' + frac % 10);
        dst[pos++] = (byte)'%';
        return pos;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static void Utf8FormatterWriteInt(int v, Span<byte> dst, ref int pos)
    {
        if (v < 10) { dst[pos++] = (byte)('0' + v); return; }
        Span<byte> tmp = stackalloc byte[12];
        int n = 0;
        while (v > 0) { tmp[n++] = (byte)('0' + v % 10); v /= 10; }
        while (n > 0) dst[pos++] = tmp[--n];
    }

    private static void GauntletOnFrame(GauntletScreen g, Swatches sw, int frame)
    {
        double rawW = WinWidth * g.Scale * WidthFraction(frame);
        double w = Math.Floor(rawW + 0.5) / g.Scale;
        double rowPitch = 180.0 * g.Tier.Scale;
        double scrollY = frame * GauntletScrollPerFrame;
        int firstRow = (int)(scrollY / rowPitch);
        double subY = -(scrollY - firstRow * rowPitch);

        if (g.UseSignals)
        {
            g.Signals.SetDouble(g.SlotW, w);
            g.Signals.SetDouble(g.SlotSy, subY);
        }
        else
        {
            FerroExtendedAbi.SetF64(g.Content, pWidth, w);
            FerroExtendedAbi.SetF64(g.ListShift, pY, subY);
        }

        if (firstRow != g.LastFirstRow)
        {
            g.LastFirstRow = firstRow;
            for (int r = 0; r < g.CardRows.Length; r++)
            {
                int firstCard = (firstRow + r) * g.Tier.Columns;
                var cards = g.CardRows[r].Cards;
                for (int c = 0; c < cards.Length; c++)
                {
                    int card = firstCard + c;
                    BindCard(sw, cards[c], g.Posts[card % PostCount], g.Avatars[card % AvatarCount], card, g.SparkFills, g.SparkPens);
                }
            }
            for (int ci = 0; ci < g.ClusterRows.Length; ci++)
            {
                int cl = firstRow / CardRowsPerCluster + ci;
                var chips = g.ClusterRows[ci].Chips;
                for (int k = 0; k < chips.Length; k++)
                {
                    FerroExtendedAbi.SetString(chips[k].Text, pText, string.Format(CultureInfo.InvariantCulture, "C{0}.L{1}.{2}", cl, chips[k].Remaining, chips[k].ChipIdx));
                    int cidx = (chips[k].Remaining + chips[k].ChipIdx + cl) % 8;
                    FerroExtendedAbi.SetHandle(chips[k].Border, pBg, sw.Palette[cidx]);
                }
            }
        }

        Span<byte> buf = stackalloc byte[32];
        for (int i = 0; i < g.Tickers.Length; i++)
        {
            ref var t = ref g.Tickers[i];
            int cents = TickerCents(in t.Q, frame);
            int np = FormatCents(cents, buf);
            FerroExtendedAbi.SetUtf8(t.Price, pText, buf.Slice(0, np));
            int nc = FormatChange(t.Q.BaseCents, cents, buf);
            FerroExtendedAbi.SetUtf8(t.Change, pText, buf.Slice(0, nc));
            bool isUp = cents >= t.Q.BaseCents;
            if (isUp != t.WasUp)
            {
                t.WasUp = isUp;
                FerroExtendedAbi.SetHandle(t.Change, pFg, isUp ? sw.Up : sw.Down);
            }
            t.Bar->Frame = frame;
            FerroExtendedAbi.SetI64(t.BarObj, g.Cls.BarFrameProp, frame);
        }

        for (int r = 0; r < g.CardRows.Length; r++)
        {
            var cards = g.CardRows[r].Cards;
            for (int c = 0; c < cards.Length; c++)
            {
                var cv = cards[c];
                int pct = ProgressPermille(cv.Card, frame) / 10;
                int pos = 0;
                Utf8FormatterWriteInt(pct, buf, ref pos);
                buf[pos++] = (byte)'%';
                FerroExtendedAbi.SetUtf8(cv.Percent, pText, buf.Slice(0, pos));
                cv.Prog->Frame = frame;
                FerroExtendedAbi.SetI64(cv.ProgObj, g.Cls.BarFrameProp, frame);
                cv.Spark->Frame = frame;
                FerroExtendedAbi.SetI64(cv.SparkObj, g.Cls.SparkFrameProp, frame);
                if (cv.BadgeVisible) FerroExtendedAbi.SetF64(cv.BadgeTilt, pAngle, BadgeDegrees(cv.Card, frame));
            }
        }

        for (int i = 0; i < g.Layers.Length; i++)
        {
            ref var l = ref g.Layers[i];
            double deg = LayerDegrees(l.Layer, frame);
            double lx = LayerX(l.Layer, frame);
            double ly = LayerY(l.Layer, frame);
            if (g.UseSignals)
            {
                g.Signals.SetDouble(l.SlotTilt, deg);
                g.Signals.SetDouble(l.SlotX, lx);
                g.Signals.SetDouble(l.SlotY, ly);
                g.Signals.SetDouble(l.SlotNested, -deg);
            }
            else
            {
                FerroExtendedAbi.SetF64(l.Tilt, pAngle, deg);
                FerroExtendedAbi.SetF64(l.Shift, pX, lx);
                FerroExtendedAbi.SetF64(l.Shift, pY, ly);
                FerroExtendedAbi.SetF64(l.NestedTilt, pAngle, -deg);
            }
        }
        if (g.UseSignals) g.Signals.Apply();
    }

    private static GauntletScreen BuildGauntlet(Swatches sw, CustomClasses cls, int tierIdx, double dpi, bool useSignals)
    {
        var g = new GauntletScreen { Tier = GetGauntletTier(tierIdx), Scale = dpi, Cls = cls, UseSignals = useSignals };
        double s = g.Tier.Scale;
        if (useSignals) g.Signals = FerroSignalTable.Open(256);

        g.Posts = MakePosts();
        var avPx = new byte[AvatarSize * AvatarSize * 4];
        for (int i = 0; i < AvatarCount; i++)
        {
            FillAvatarRgba(i, avPx);
            g.Avatars[i] = Bitmap.FromPixels(AvatarSize, AvatarSize, avPx, AvatarSize * 4, Bitmap.Rgba8888, Bitmap.Opaque).Handle;
        }
        Span<FerroGradientStop> stops = stackalloc FerroGradientStop[2];
        for (int i = 0; i < 8; i++)
        {
            long rgb = PaletteArgb[i] & 0x00FFFFFFL;
            stops[0] = new FerroGradientStop { Offset = 0.0, Argb = rgb | (0x40L << 24) };
            stops[1] = new FerroGradientStop { Offset = 1.0, Argb = rgb };
            g.SparkFills[i] = FerroExtendedAbi.DrawLinearGradient(0, 0, 0, 1, stops, 0);
            g.SparkPens[i] = FerroExtendedAbi.DrawPen(PaletteArgb[i], 1.5 * s);
        }

        // Row 0: Ticker WrapPanel
        ulong tickerPanel = FerroExtendedAbi.Create(tWrap);
        FerroExtendedAbi.SetF64(tickerPanel, pItemSp, 4.0 * s);
        FerroExtendedAbi.SetF64(tickerPanel, pLineSp, 4.0 * s);
        SetThickness(tickerPanel, pMargin, 8.0 * s, 8.0 * s, 8.0 * s, 8.0 * s);
        var rawT = MakeTickers(g.Tier.Tickers);
        g.Tickers = new TickerH[g.Tier.Tickers];
        for (int i = 0; i < g.Tickers.Length; i++)
        {
            ref var th = ref g.Tickers[i];
            th.Q = rawT[i]; th.WasUp = true;
            ulong sym = MakeText(10.0 * s, sw.Ink, true);
            FerroExtendedAbi.SetString(sym, pText, th.Q.Symbol); FerroExtendedAbi.SetI64(sym, pVAlign, VAlignCenter);
            th.Price = MakeText(10.0 * s, sw.Body, false); FerroExtendedAbi.SetI64(th.Price, pVAlign, VAlignCenter);
            th.Change = MakeText(10.0 * s, sw.Up, false); FerroExtendedAbi.SetI64(th.Change, pVAlign, VAlignCenter);
            th.BarObj = FerroExtendedAbi.Create(cls.BarCls);
            FerroExtendedAbi.SetF64(th.BarObj, pWidth, 20.0 * s); FerroExtendedAbi.SetF64(th.BarObj, pHeight, 4.0 * s);
            FerroExtendedAbi.SetI64(th.BarObj, pVAlign, VAlignCenter);
            th.Bar = (BarInst*)NativeMemory.AllocZeroed((nuint)sizeof(BarInst));
            th.Bar->Kind = 0; th.Bar->Radius = 2.0 * s;
            th.Bar->TrackBrush = sw.DrawHairline; th.Bar->FillBrush = sw.DrawPalette[i % 8];
            th.Bar->BaseCents = th.Q.BaseCents; th.Bar->SwingCents = th.Q.SwingCents;
            th.Bar->Step = th.Q.Step; th.Bar->Phase = th.Q.Phase;
            FerroExtendedAbi.ObjectSetData(th.BarObj, th.Bar);
            ulong row = FerroExtendedAbi.Create(tStack);
            FerroExtendedAbi.SetI64(row, pOrient, OrientHorizontal); FerroExtendedAbi.SetF64(row, pSpacing, 4.0 * s);
            FerroExtendedAbi.AddChild(row, sym); FerroExtendedAbi.AddChild(row, th.Price);
            FerroExtendedAbi.AddChild(row, th.Change); FerroExtendedAbi.AddChild(row, th.BarObj);
            ulong b = FerroExtendedAbi.Create(tBorder);
            FerroExtendedAbi.SetHandle(b, pBg, sw.White); SetCorner(b, 6.0 * s);
            SetThickness(b, pPadding, 6.0 * s, 3.0 * s, 6.0 * s, 3.0 * s);
            FerroExtendedAbi.AddChild(b, row); FerroExtendedAbi.AddChild(tickerPanel, b);
            FerroExtendedAbi.Release(sym); FerroExtendedAbi.Release(row); FerroExtendedAbi.Release(b);
        }

        // Row 1: Viewport with 100% fill sets
        int sets = s <= 0.16 ? 3 : (s <= 0.45 ? 2 : 1);
        ulong listStack = FerroExtendedAbi.Create(tStack);
        g.ListShift = FerroExtendedAbi.Create(tTranslate);
        FerroExtendedAbi.SetHandle(listStack, pRTransform, g.ListShift);
        g.CardRows = new CardRowH[sets * 5];
        g.ClusterRows = new ClusterRowH[sets];
        string colsDef = MakeColsDef(g.Tier.Columns, 8.0 * s);
        string clCols = MakeColsDef(3, 2.0 * s);
        string shadow = string.Format(CultureInfo.InvariantCulture, "0 {0} {1} 0 #3D000000", Fmt4(s), Fmt4(3.0 * s));
        string[] flbl = { "likes", "replies", "shares" };

        int crIdx = 0;
        for (int st = 0; st < sets; st++)
        {
            for (int r = 0; r < 5; r++)
            {
                var cr = new CardRowH { Root = FerroExtendedAbi.Create(tGrid), Cards = new CardH[g.Tier.Columns] };
                g.CardRows[crIdx++] = cr;
                SetThickness(cr.Root, pMargin, 8.0 * s, 0.0, 8.0 * s, 8.0 * s);
                FerroExtendedAbi.SetString(cr.Root, pColDefs, colsDef);
                for (int c = 0; c < g.Tier.Columns; c++)
                {
                    var cv = new CardH { BadgeVisible = true };
                    cr.Cards[c] = cv;
                    cv.Avatar = FerroExtendedAbi.Create(tImage);
                    FerroExtendedAbi.SetF64(cv.Avatar, pWidth, 32.0 * s); FerroExtendedAbi.SetF64(cv.Avatar, pHeight, 32.0 * s);
                    FerroExtendedAbi.SetI64(cv.Avatar, pStretch, StretchUniformToFill);
                    ulong avc = FerroExtendedAbi.Create(tBorder); SetCorner(avc, 16.0 * s);
                    FerroExtendedAbi.SetBool(avc, pClip, true); FerroExtendedAbi.SetI64(avc, pVAlign, VAlignCenter);
                    SetThickness(avc, pMargin, 0, 0, 8.0 * s, 0); FerroExtendedAbi.AddChild(avc, cv.Avatar);
                    cv.Title = MakeParagraph(13.0 * s, sw.Ink, 2, true);
                    cv.Subtitle = MakeText(11.0 * s, sw.Muted, false);
                    FerroExtendedAbi.SetI64(cv.Subtitle, pMaxLines, 1); FerroExtendedAbi.SetString(cv.Subtitle, pTrimming, "CharacterEllipsis");
                    ulong ht = FerroExtendedAbi.Create(tStack); FerroExtendedAbi.SetI64(ht, pVAlign, VAlignCenter);
                    FerroExtendedAbi.AddChild(ht, cv.Title); FerroExtendedAbi.AddChild(ht, cv.Subtitle);
                    FerroExtendedAbi.SetI64(ht, pGridCol, 1);
                    ulong hdr = FerroExtendedAbi.Create(tGrid); FerroExtendedAbi.SetString(hdr, pColDefs, "Auto,*");
                    FerroExtendedAbi.AddChild(hdr, avc); FerroExtendedAbi.AddChild(hdr, ht);
                    FerroExtendedAbi.Release(avc); FerroExtendedAbi.Release(ht);
                    cv.Body = MakeParagraph(12.0 * s, sw.Body, 4, false);
                    cv.ProgObj = FerroExtendedAbi.Create(cls.BarCls);
                    FerroExtendedAbi.SetF64(cv.ProgObj, pHeight, 6.0 * s); FerroExtendedAbi.SetI64(cv.ProgObj, pVAlign, VAlignCenter);
                    cv.Prog = (BarInst*)NativeMemory.AllocZeroed((nuint)sizeof(BarInst));
                    cv.Prog->Kind = 1; cv.Prog->Radius = 3.0 * s;
                    cv.Prog->TrackBrush = sw.DrawHairline; cv.Prog->FillBrush = sw.DrawPalette[0];
                    FerroExtendedAbi.ObjectSetData(cv.ProgObj, cv.Prog);
                    cv.Percent = MakeText(10.0 * s, sw.Muted, false);
                    FerroExtendedAbi.SetI64(cv.Percent, pVAlign, VAlignCenter);
                    SetThickness(cv.Percent, pMargin, 6.0 * s, 0, 0, 0); FerroExtendedAbi.SetI64(cv.Percent, pGridCol, 1);
                    ulong prow = FerroExtendedAbi.Create(tGrid); FerroExtendedAbi.SetString(prow, pColDefs, "*,Auto");
                    FerroExtendedAbi.AddChild(prow, cv.ProgObj); FerroExtendedAbi.AddChild(prow, cv.Percent);
                    cv.SparkObj = FerroExtendedAbi.Create(cls.SparkCls);
                    FerroExtendedAbi.SetF64(cv.SparkObj, pHeight, 36.0 * s);
                    cv.Spark = (SparkInst*)NativeMemory.AllocZeroed((nuint)sizeof(SparkInst));
                    cv.Spark->FillBrush = g.SparkFills[0]; cv.Spark->LinePen = g.SparkPens[0];
                    FerroExtendedAbi.ObjectSetData(cv.SparkObj, cv.Spark);
                    ulong cflow = FerroExtendedAbi.Create(tWrap);
                    FerroExtendedAbi.SetF64(cflow, pItemSp, 4.0 * s); FerroExtendedAbi.SetF64(cflow, pLineSp, 4.0 * s);
                    for (int k = 0; k < 3; k++)
                    {
                        cv.ChipT[k] = MakeText(10.0 * s, sw.Ink, false);
                        cv.ChipB[k] = FerroExtendedAbi.Create(tBorder); SetCorner(cv.ChipB[k], 10.0 * s);
                        SetThickness(cv.ChipB[k], pPadding, 8.0 * s, 3.0 * s, 8.0 * s, 3.0 * s);
                        FerroExtendedAbi.AddChild(cv.ChipB[k], cv.ChipT[k]); FerroExtendedAbi.AddChild(cflow, cv.ChipB[k]);
                    }
                    ulong footer = FerroExtendedAbi.Create(tGrid); FerroExtendedAbi.SetString(footer, pColDefs, "*,1,*,1,*");
                    for (int k = 0; k < 3; k++)
                    {
                        if (k > 0)
                        {
                            ulong div = FerroExtendedAbi.Create(tBorder);
                            FerroExtendedAbi.SetHandle(div, pBg, sw.Hairline); FerroExtendedAbi.SetI64(div, pGridCol, k * 2 - 1);
                            FerroExtendedAbi.AddChild(footer, div); FerroExtendedAbi.Release(div);
                        }
                        cv.Stat[k] = MakeText(12.0 * s, sw.Ink, true); FerroExtendedAbi.SetI64(cv.Stat[k], pHAlign, HAlignCenter);
                        ulong fl = MakeText(9.0 * s, sw.Muted, false); FerroExtendedAbi.SetString(fl, pText, flbl[k]);
                        FerroExtendedAbi.SetI64(fl, pHAlign, HAlignCenter);
                        ulong ctr = FerroExtendedAbi.Create(tStack);
                        FerroExtendedAbi.AddChild(ctr, cv.Stat[k]); FerroExtendedAbi.AddChild(ctr, fl);
                        FerroExtendedAbi.SetI64(ctr, pGridCol, k * 2); FerroExtendedAbi.AddChild(footer, ctr);
                        FerroExtendedAbi.Release(fl); FerroExtendedAbi.Release(ctr);
                    }
                    ulong col = FerroExtendedAbi.Create(tStack); FerroExtendedAbi.SetF64(col, pSpacing, 6.0 * s);
                    FerroExtendedAbi.AddChild(col, hdr); FerroExtendedAbi.AddChild(col, cv.Body);
                    FerroExtendedAbi.AddChild(col, prow); FerroExtendedAbi.AddChild(col, cv.SparkObj);
                    FerroExtendedAbi.AddChild(col, cflow); FerroExtendedAbi.AddChild(col, footer);
                    FerroExtendedAbi.Release(hdr); FerroExtendedAbi.Release(prow); FerroExtendedAbi.Release(cflow); FerroExtendedAbi.Release(footer);
                    ulong fbox = FerroExtendedAbi.Create(tBorder);
                    FerroExtendedAbi.SetHandle(fbox, pBg, sw.White); FerroExtendedAbi.SetHandle(fbox, pBorderBrush, sw.Hairline);
                    SetThickness(fbox, pBorderThick, 1.0, 1.0, 1.0, 1.0); SetCorner(fbox, 12.0 * s);
                    double pi = Math.Max(0.0, 10.0 * s - 1.0);
                    SetThickness(fbox, pPadding, pi, pi, pi, pi); FerroExtendedAbi.SetString(fbox, pBoxShadow, shadow);
                    FerroExtendedAbi.AddChild(fbox, col); FerroExtendedAbi.Release(col);
                    ulong hot = MakeText(9.0 * s, sw.White, true); FerroExtendedAbi.SetString(hot, pText, "HOT");
                    cv.Badge = FerroExtendedAbi.Create(tBorder); FerroExtendedAbi.SetHandle(cv.Badge, pBg, sw.Palette[0]);
                    SetCorner(cv.Badge, 8.0 * s); SetThickness(cv.Badge, pPadding, 6.0 * s, 2.0 * s, 6.0 * s, 2.0 * s);
                    FerroExtendedAbi.SetI64(cv.Badge, pHAlign, HAlignRight); FerroExtendedAbi.SetI64(cv.Badge, pVAlign, VAlignTop);
                    SetThickness(cv.Badge, pMargin, 6.0 * s, 6.0 * s, 6.0 * s, 6.0 * s);
                    FerroExtendedAbi.SetF64(cv.Badge, pOpacity, 0.9);
                    cv.BadgeTilt = FerroExtendedAbi.Create(tRotate);
                    FerroExtendedAbi.SetHandle(cv.Badge, pRTransform, cv.BadgeTilt);
                    FerroExtendedAbi.AddChild(cv.Badge, hot); FerroExtendedAbi.Release(hot);
                    ulong cp = FerroExtendedAbi.Create(tPanel); FerroExtendedAbi.SetI64(cp, pVAlign, VAlignTop);
                    FerroExtendedAbi.AddChild(cp, fbox); FerroExtendedAbi.AddChild(cp, cv.Badge); FerroExtendedAbi.Release(fbox);
                    FerroExtendedAbi.SetI64(cp, pGridCol, c * 2);
                    FerroExtendedAbi.AddChild(cr.Root, cp); FerroExtendedAbi.Release(cp);
                }
                FerroExtendedAbi.AddChild(listStack, cr.Root);
            }
            var cl = new ClusterRowH { Chips = new ClusterChipH[(g.Tier.Depth + 1) * 3] };
            g.ClusterRows[st] = cl;
            int ci = 0; ulong inner = 0;
            for (int rem = 0; rem <= g.Tier.Depth; rem++)
            {
                ulong row = FerroExtendedAbi.Create(tGrid); FerroExtendedAbi.SetString(row, pColDefs, clCols);
                for (int c = 0; c < 3; c++)
                {
                    ulong txt = MakeText(9.0 * s, sw.White, false); FerroExtendedAbi.SetI64(txt, pWrapping, WrapWrap);
                    ulong b = FerroExtendedAbi.Create(tBorder); SetCorner(b, 2.0 * s);
                    FerroExtendedAbi.SetI64(b, pVAlign, VAlignTop); FerroExtendedAbi.SetI64(b, pGridCol, c * 2);
                    FerroExtendedAbi.AddChild(b, txt); FerroExtendedAbi.AddChild(row, b);
                    cl.Chips[ci++] = new ClusterChipH { Border = b, Text = txt, Remaining = rem, ChipIdx = c };
                }
                ulong stack = FerroExtendedAbi.Create(tStack); FerroExtendedAbi.SetF64(stack, pSpacing, s);
                FerroExtendedAbi.AddChild(stack, row); FerroExtendedAbi.Release(row);
                if (inner != 0) { FerroExtendedAbi.AddChild(stack, inner); FerroExtendedAbi.Release(inner); }
                ulong view = FerroExtendedAbi.Create(tBorder);
                FerroExtendedAbi.SetHandle(view, pBg, sw.LevelBg[rem % 2]); SetCorner(view, 4.0 * s);
                SetThickness(view, pPadding, 3.0 * s, s, s, s);
                FerroExtendedAbi.AddChild(view, stack); FerroExtendedAbi.Release(stack);
                inner = view;
            }
            SetThickness(inner, pMargin, 8.0 * s, 0.0, 8.0 * s, 8.0 * s);
            cl.Root = inner;
            FerroExtendedAbi.AddChild(listStack, cl.Root);
        }

        ulong viewport = FerroExtendedAbi.Create(tBorder);
        FerroExtendedAbi.SetBool(viewport, pClip, true);
        FerroExtendedAbi.AddChild(viewport, listStack); FerroExtendedAbi.Release(listStack);

        ulong area = FerroExtendedAbi.Create(tGrid);
        FerroExtendedAbi.SetBool(area, pClip, true); FerroExtendedAbi.SetI64(area, pGridRow, 1);
        FerroExtendedAbi.AddChild(area, viewport); FerroExtendedAbi.Release(viewport);

        g.Layers = new LayerH[g.Tier.Layers];
        for (int l = 0; l < g.Layers.Length; l++)
        {
            ref var lh = ref g.Layers[l]; lh.Layer = l;
            ulong title = MakeText(13.0, sw.White, true); FerroExtendedAbi.SetString(title, pText, "Stacked layer " + (l + 1));
            ulong cells = FerroExtendedAbi.Create(tStack); FerroExtendedAbi.SetF64(cells, pSpacing, 3.0);
            for (int r = 0; r < g.Tier.LayerRows; r++)
            {
                ulong line = FerroExtendedAbi.Create(tStack);
                FerroExtendedAbi.SetI64(line, pOrient, OrientHorizontal); FerroExtendedAbi.SetF64(line, pSpacing, 3.0);
                for (int c = 0; c < LayerColumns; c++)
                {
                    int cell = r * LayerColumns + c;
                    ulong lbl = MakeText(9.0, sw.White, false); FerroExtendedAbi.SetString(lbl, pText, (cell + 1).ToString(CultureInfo.InvariantCulture));
                    FerroExtendedAbi.SetI64(lbl, pHAlign, HAlignCenter); FerroExtendedAbi.SetI64(lbl, pVAlign, VAlignCenter);
                    ulong bc = FerroExtendedAbi.Create(tBorder);
                    FerroExtendedAbi.SetHandle(bc, pBg, sw.Palette[LayerCellColor(l, cell)]);
                    SetCorner(bc, 4.0); FerroExtendedAbi.SetF64(bc, pWidth, 22.0); FerroExtendedAbi.SetF64(bc, pHeight, 22.0);
                    FerroExtendedAbi.AddChild(bc, lbl); FerroExtendedAbi.AddChild(line, bc);
                    FerroExtendedAbi.Release(lbl); FerroExtendedAbi.Release(bc);
                }
                FerroExtendedAbi.AddChild(cells, line); FerroExtendedAbi.Release(line);
            }
            ulong hd = MakeText(11.0, sw.Ink, true); FerroExtendedAbi.SetString(hd, pText, "Nested in layer " + (l + 1));
            ulong nb = MakeText(11.0, sw.Body, false); FerroExtendedAbi.SetString(nb, pText, "Tilts against its panel");
            ulong nl = FerroExtendedAbi.Create(tStack); FerroExtendedAbi.SetF64(nl, pSpacing, 2.0);
            FerroExtendedAbi.AddChild(nl, hd); FerroExtendedAbi.AddChild(nl, nb);
            ulong nested = FerroExtendedAbi.Create(tBorder);
            FerroExtendedAbi.SetHandle(nested, pBg, sw.NestedBg); SetCorner(nested, 8.0); SetThickness(nested, pPadding, 8, 8, 8, 8);
            lh.NestedTilt = FerroExtendedAbi.Create(tRotate);
            FerroExtendedAbi.SetHandle(nested, pRTransform, lh.NestedTilt); FerroExtendedAbi.AddChild(nested, nl);
            FerroExtendedAbi.Release(hd); FerroExtendedAbi.Release(nb); FerroExtendedAbi.Release(nl);
            ulong col = FerroExtendedAbi.Create(tStack); FerroExtendedAbi.SetF64(col, pSpacing, 8.0);
            FerroExtendedAbi.AddChild(col, title); FerroExtendedAbi.AddChild(col, cells); FerroExtendedAbi.AddChild(col, nested);
            FerroExtendedAbi.Release(title); FerroExtendedAbi.Release(cells); FerroExtendedAbi.Release(nested);
            lh.Tilt = FerroExtendedAbi.Create(tRotate);
            ulong innerB = FerroExtendedAbi.Create(tBorder);
            FerroExtendedAbi.SetF64(innerB, pWidth, 220.0); FerroExtendedAbi.SetHandle(innerB, pBg, sw.LayerBg);
            SetCorner(innerB, 12.0); SetThickness(innerB, pPadding, 10, 10, 10, 10);
            FerroExtendedAbi.SetHandle(innerB, pRTransform, lh.Tilt); FerroExtendedAbi.AddChild(innerB, col); FerroExtendedAbi.Release(col);
            lh.Shift = FerroExtendedAbi.Create(tTranslate);
            ulong outer = FerroExtendedAbi.Create(tBorder);
            FerroExtendedAbi.SetI64(outer, pHAlign, HAlignLeft); FerroExtendedAbi.SetI64(outer, pVAlign, VAlignTop);
            FerroExtendedAbi.SetHandle(outer, pRTransform, lh.Shift); FerroExtendedAbi.AddChild(outer, innerB); FerroExtendedAbi.Release(innerB);
            FerroExtendedAbi.AddChild(area, outer); FerroExtendedAbi.Release(outer);
            if (useSignals)
            {
                lh.SlotTilt = g.Signals.New(FerroSignalKind.Double);
                lh.SlotX = g.Signals.New(FerroSignalKind.Double);
                lh.SlotY = g.Signals.New(FerroSignalKind.Double);
                lh.SlotNested = g.Signals.New(FerroSignalKind.Double);
                g.Signals.Bind(lh.SlotTilt, new FerroObject(lh.Tilt), pAngle);
                g.Signals.Bind(lh.SlotX, new FerroObject(lh.Shift), pX);
                g.Signals.Bind(lh.SlotY, new FerroObject(lh.Shift), pY);
                g.Signals.Bind(lh.SlotNested, new FerroObject(lh.NestedTilt), pAngle);
            }
        }

        g.Content = FerroExtendedAbi.Create(tGrid);
        FerroExtendedAbi.SetString(g.Content, pRowDefs, "Auto,*");
        FerroExtendedAbi.SetI64(g.Content, pHAlign, HAlignLeft); FerroExtendedAbi.SetI64(g.Content, pGridRow, 1);
        FerroExtendedAbi.AddChild(g.Content, tickerPanel); FerroExtendedAbi.AddChild(g.Content, area);
        FerroExtendedAbi.Release(tickerPanel); FerroExtendedAbi.Release(area);

        g.Root = FerroExtendedAbi.Create(tGrid);
        FerroExtendedAbi.SetHandle(g.Root, pBg, sw.Surface);
        FerroExtendedAbi.SetString(g.Root, pRowDefs, "56,*");
        ulong top = MakeTopBar(sw, "Gauntlet");
        FerroExtendedAbi.AddChild(g.Root, top); FerroExtendedAbi.AddChild(g.Root, g.Content);
        FerroExtendedAbi.Release(top);

        if (useSignals)
        {
            g.SlotW = g.Signals.New(FerroSignalKind.Double);
            g.SlotSy = g.Signals.New(FerroSignalKind.Double);
            g.Signals.Bind(g.SlotW, new FerroObject(g.Content), pWidth);
            g.Signals.Bind(g.SlotSy, new FerroObject(g.ListShift), pY);
        }
        GauntletOnFrame(g, sw, 0);
        return g;
    }

    // ==================== SCREEN 3: PATCHWORK + CHAT ====================
    private sealed class PatchCardH
    {
        public int Id = -1;
        public ulong Root, Header, Title, Shift;
        public TileHandles[] Tiles;
        public bool Attached;
    }
    private sealed class ChatSlotH
    {
        public ulong Root, TextObj, GifObj;
        public int Kind, LastTurn = -1, TableShown;
        public int LastChars = 999999;
        public readonly ulong[] TableRows = new ulong[6];
    }
    private sealed class PatchworkScreen
    {
        public ulong Root, Clock;
        public PatchTiles Pt;
        public double Pw, Ph;
        public ulong[] RecolorTiles; public InTurn RecolorTurn;
        public CardsSpec CardsSpec; public ulong CardsPatch;
        public PatchCardH[] CardPool; public int[] CardPlaced; public int CardPlaces, CardMoves = -1;
        public ulong ReorderWrap; public int ReorderCount, ReorderSwapped = -1;
        public ulong[] DeepNumbers; public InTurn DeepTurn;
        public ulong ScrollStack; public ulong[] ScrollRows; public readonly FerroFrameBuffer ScrollEnc = new(16384);
        public int ScrollTotal, ScrollVisible, ScrollLastFirst;
        public ulong ParaText; public byte[] ParaBuf; public int ParaWords, ParaChanged;
        public ulong[] PileTiles; public int PileCount, PileOpaque;
        public ulong ChatStatusTb, ChatSpinnerTilt, ChatListStack, ChatScroller;
        public readonly ChatSlotH[] ChatSlots = new ChatSlotH[ChatTurnLen];
        public readonly ulong[] ChatGifBmps = new ulong[8];
        public int ChatTokenCount, ChatLastBlock = -1;
        public bool UseSignals;
        public FerroSignalTable Signals;
        public long SlotClock, SlotSpin;
    }

    private static ulong MakePatchBox(double pw, double ph)
    {
        ulong c = FerroExtendedAbi.Create(tCanvas);
        FerroExtendedAbi.SetF64(c, pWidth, pw); FerroExtendedAbi.SetF64(c, pHeight, ph);
        FerroExtendedAbi.SetBool(c, pClip, true);
        return c;
    }

    private static ulong MakeScrollRowBatched(FerroFrameBuffer enc, PatchTiles pt, int row)
    {
        enc.Reset();
        double pad = pt.Height * 0.06, dot = pt.Height * 0.22;
        string padS = Fmt4(pad), corS = Fmt4(WallCorner);
        string marS = Fmt4(PwGap) + ",0,0," + Fmt4(PwGap);
        string drS = Fmt4(dot * 0.5);
        Span<byte> lb = stackalloc byte[5]; Span<byte> vb = stackalloc byte[3];

        enc.Open(tStack, 0);
        enc.SetInt64(pOrient, OrientHorizontal); enc.SetDouble(pSpacing, PwGap); enc.SetString(pMargin, marS);
        for (int c = 0; c < pt.Columns; c++)
        {
            int idx = row * pt.Columns + c;
            WriteWallLabel(idx, lb); WriteWallValue(idx, vb);
            enc.Open(tBorder, 0);
            enc.SetDouble(pWidth, pt.Width); enc.SetDouble(pHeight, pt.Height);
            enc.SetString(pCorner, corS); enc.SetString(pPadding, padS);
            enc.SetBool(pClip, true); enc.SetString(pBg, PaletteHex[idx % 8]);
            enc.Open(tStack, 0);
            enc.Open(tText, 0);
            enc.SetDouble(pFontSize, pt.Height * 0.30); enc.SetString(pFg, "#FFFFFFFF");
            enc.SetString(pFontWeight, "Bold"); enc.SetUtf8(pText, lb);
            enc.Close();
            enc.Open(tStack, 0);
            enc.SetInt64(pOrient, OrientHorizontal); enc.SetDouble(pSpacing, dot * 0.5);
            enc.Open(tBorder, 0);
            enc.SetDouble(pWidth, dot); enc.SetDouble(pHeight, dot);
            enc.SetString(pCorner, drS); enc.SetInt64(pVAlign, VAlignCenter);
            enc.SetString(pBg, ChipBgHex[(idx / 8) % 8]);
            enc.Close();
            enc.Open(tText, 0);
            enc.SetDouble(pFontSize, pt.Height * 0.26); enc.SetString(pFg, "#FFFFFFFF");
            enc.SetUtf8(pText, vb);
            enc.Close();
            enc.Close(); enc.Close(); enc.Close();
        }
        enc.Close();
        ulong host = FerroExtendedAbi.Create(tBorder);
        enc.Commit(new FerroObject(host));
        return host;
    }

    private static void BindChatSlot(ChatSlotH slot, int blockIdx, int shown)
    {
        if (slot.Kind == ChatKindHeading || slot.Kind == ChatKindParagraph || slot.Kind == ChatKindCode)
        {
            string full = ChatTexts[blockIdx % ChatTurnLen];
            int flen = full.Length;
            int now = shown >= flen ? flen : Math.Min(flen, shown * ChatTokenChars);
            int turn = blockIdx / ChatTurnLen;
            if (slot.LastTurn == turn && slot.LastChars == now) return;
            slot.LastTurn = turn; slot.LastChars = now;
            string prefix = slot.Kind == ChatKindCode
                ? string.Format(CultureInfo.InvariantCulture, "// #{0:D5}\n", turn % 100000)
                : string.Format(CultureInfo.InvariantCulture, "#{0:D5} ", turn % 100000);
            FerroExtendedAbi.SetString(slot.TextObj, pText, prefix + full.Substring(0, now));
        }
        else if (slot.Kind == ChatKindTable)
        {
            int count = Math.Clamp(shown, 0, 6);
            while (slot.TableShown > count) FerroExtendedAbi.RemoveChild(slot.Root, slot.TableRows[--slot.TableShown]);
            while (slot.TableShown < count) FerroExtendedAbi.AddChild(slot.Root, slot.TableRows[slot.TableShown++]);
        }
    }

    private static void PatchworkOnFrame(PatchworkScreen s, Swatches sw, int frame)
    {
        double spin = frame * ChatSpinDegrees;
        if (s.UseSignals)
        {
            s.Signals.SetString(s.SlotClock, string.Format(CultureInfo.InvariantCulture, "frame {0:D6}", frame));
            s.Signals.SetDouble(s.SlotSpin, spin);
        }
        else
        {
            Span<byte> clk = stackalloc byte[12];
            WriteFrameClock(frame, clk);
            FerroExtendedAbi.SetUtf8(s.Clock, pText, clk);
            FerroExtendedAbi.SetF64(s.ChatSpinnerTilt, pAngle, spin);
        }

        // 2. Recolor
        int rf = InTurnChangedRow(s.RecolorTurn, frame) * s.Pt.Columns;
        for (int idx = rf; idx < rf + s.Pt.Columns; idx++)
        {
            int c = (idx + InTurnStep(s.RecolorTurn, idx, frame)) % 8;
            FerroExtendedAbi.SetHandle(s.RecolorTiles[idx], pBg, sw.Palette[c]);
        }

        // 3. Cards
        int moves = frame / PwCardFrames;
        if (moves != s.CardMoves)
        {
            s.CardMoves = moves;
            int begun = moves * PwCardFrames;
            Span<int> wanted = stackalloc int[64];
            for (int p = 0; p < s.CardPlaces; p++)
                wanted[p] = CardsPlace(s.CardsSpec, p, begun, out int wid, out _) ? wid : -1;
            for (int pi = 0; pi < s.CardPlaces; pi++)
            {
                if (!s.CardPool[pi].Attached) continue;
                bool keep = false;
                for (int p = 0; p < s.CardPlaces; p++) if (wanted[p] == s.CardPool[pi].Id) keep = true;
                if (!keep)
                {
                    FerroExtendedAbi.RemoveChild(s.CardsPatch, s.CardPool[pi].Root);
                    s.CardPool[pi].Attached = false; s.CardPool[pi].Id = -1;
                }
            }
            int totalT = s.CardsSpec.Columns * s.CardsSpec.Rows;
            for (int p = 0; p < s.CardPlaces; p++)
            {
                int wid = wanted[p];
                if (wid < 0) { s.CardPlaced[p] = -1; continue; }
                int found = -1;
                for (int pi = 0; pi < s.CardPlaces; pi++)
                    if (s.CardPool[pi].Attached && s.CardPool[pi].Id == wid) { found = pi; break; }
                if (found < 0)
                {
                    for (int pi = 0; pi < s.CardPlaces; pi++)
                        if (!s.CardPool[pi].Attached) { found = pi; break; }
                    if (found >= 0)
                    {
                        var pc = s.CardPool[found];
                        pc.Id = wid;
                        FerroExtendedAbi.SetHandle(pc.Header, pBg, sw.GradientEnd[wid % 8]);
                        FerroExtendedAbi.SetString(pc.Title, pText, string.Format(CultureInfo.InvariantCulture, "Group {0:D5}", wid % 100000));
                        for (int i = 0; i < pc.Tiles.Length; i++)
                        {
                            int tidx = (int)(((long)wid * totalT + i) % 100000L);
                            BindTile(sw, pc.Tiles[i], tidx, sw.Palette[tidx % 8]);
                        }
                        FerroExtendedAbi.AddChild(s.CardsPatch, pc.Root);
                        pc.Attached = true;
                    }
                }
                if (found >= 0) FerroExtendedAbi.SetI64(s.CardPool[found].Root, pZIndex, p);
                s.CardPlaced[p] = found;
            }
        }
        for (int p = 0; p < s.CardPlaces; p++)
        {
            int pi = s.CardPlaced[p];
            if (pi >= 0)
            {
                double top = CardsPlace(s.CardsSpec, p, frame, out _, out double tVal) ? tVal : -s.CardsSpec.Height;
                FerroExtendedAbi.SetF64(s.CardPool[pi].Shift, pY, top);
            }
        }

        // 4. Reorder (O(1) PanelMoveChild)
        if (s.ReorderCount >= 2)
        {
            int swap = ReorderSwap(frame, s.ReorderCount);
            int prev = s.ReorderSwapped;
            if (swap != prev)
            {
                if (prev >= 0) FerroExtendedAbi.PanelMoveChild(s.ReorderWrap, prev, prev + 1);
                FerroExtendedAbi.PanelMoveChild(s.ReorderWrap, swap, swap + 1);
                s.ReorderSwapped = swap;
            }
        }

        // 5. Deep
        int df = InTurnChangedRow(s.DeepTurn, frame) * s.DeepTurn.Columns;
        Span<byte> db3 = stackalloc byte[3];
        for (int idx = df; idx < df + s.DeepTurn.Columns; idx++)
        {
            int num = (idx * 7 + InTurnStep(s.DeepTurn, idx, frame)) % 1000;
            db3[0] = (byte)('0' + (num / 100) % 10);
            db3[1] = (byte)('0' + (num / 10) % 10);
            db3[2] = (byte)('0' + num % 10);
            FerroExtendedAbi.SetUtf8(s.DeepNumbers[idx], pText, db3);
        }

        // 6. Scroll (batched FerroFrameBuffer)
        int first = ScrollFirst(frame, s.ScrollTotal, s.ScrollVisible);
        if (first != s.ScrollLastFirst)
        {
            if (first == s.ScrollLastFirst + 1 && s.ScrollVisible > 0)
            {
                ulong old = s.ScrollRows[0];
                FerroFrameWriter.Clear(new FerroObject(old));
                FerroExtendedAbi.RemoveChild(s.ScrollStack, old);
                FerroExtendedAbi.Release(old);
                Array.Copy(s.ScrollRows, 1, s.ScrollRows, 0, s.ScrollVisible - 1);
                ulong nr = MakeScrollRowBatched(s.ScrollEnc, s.Pt, first + s.ScrollVisible - 1);
                FerroExtendedAbi.AddChild(s.ScrollStack, nr);
                s.ScrollRows[s.ScrollVisible - 1] = nr;
            }
            else
            {
                for (int r = 0; r < s.ScrollVisible; r++)
                {
                    FerroFrameWriter.Clear(new FerroObject(s.ScrollRows[r]));
                    FerroExtendedAbi.RemoveChild(s.ScrollStack, s.ScrollRows[r]);
                    FerroExtendedAbi.Release(s.ScrollRows[r]);
                }
                for (int r = 0; r < s.ScrollVisible; r++)
                {
                    s.ScrollRows[r] = MakeScrollRowBatched(s.ScrollEnc, s.Pt, first + r);
                    FerroExtendedAbi.AddChild(s.ScrollStack, s.ScrollRows[r]);
                }
            }
            s.ScrollLastFirst = first;
        }

        // 7. Paragraph
        ParaPatch(s.ParaBuf, s.ParaChanged, s.ParaChanged);
        s.ParaChanged = ParaChanged(frame, s.ParaWords);
        ParaPatch(s.ParaBuf, s.ParaChanged, frame % 100000);
        FerroExtendedAbi.SetUtf8(s.ParaText, pText, s.ParaBuf);

        // 8. Pile
        FerroExtendedAbi.SetHandle(s.PileTiles[s.PileOpaque], pBg, sw.PileTrans[s.PileOpaque % 8]);
        s.PileOpaque = (int)(((long)frame * PwJump) % s.PileCount);
        FerroExtendedAbi.SetHandle(s.PileTiles[s.PileOpaque], pBg, sw.PileOpaque);

        // 9. Chat
        int gidx = (frame / ChatGifHold) % 8;
        FerroExtendedAbi.SetHandle(s.ChatSlots[11].GifObj, pSource, s.ChatGifBmps[gidx]);
        s.ChatTokenCount += ChatTokensPerFrame;
        var arr = ChatTokenAfter(s.ChatTokenCount);
        FerroExtendedAbi.SetString(s.ChatStatusTb, pText, string.Format(CultureInfo.InvariantCulture, "{0}... ({1:D6} tokens)", ChatDoing(arr.block % ChatTurnLen), arr.count % 1000000));
        int before = s.ChatLastBlock;
        s.ChatLastBlock = arr.block;
        if (before >= 0 && before != arr.block) BindChatSlot(s.ChatSlots[before % ChatTurnLen], before, 999999);
        if (arr.block < ChatTurnLen && arr.block > before)
        {
            for (int b = before + 1; b <= arr.block && b < ChatTurnLen; b++)
                FerroExtendedAbi.AddChild(s.ChatListStack, s.ChatSlots[b].Root);
        }
        BindChatSlot(s.ChatSlots[arr.block % ChatTurnLen], arr.block, arr.shown);
        FerroExtendedAbi.SetString(s.ChatScroller, pOffset, "0,100000");

        if (s.UseSignals) s.Signals.Apply();
    }

    private static PatchworkScreen BuildPatchwork(Swatches sw, CustomClasses cls, int tier, bool useSignals)
    {
        var s = new PatchworkScreen { UseSignals = useSignals };
        if (useSignals) s.Signals = FerroSignalTable.Open(64);
        WallTier(tier, out double tw, out double th);
        double areaH = WinHeight - 56.0 - WallClockHeight;
        s.Pw = Math.Floor((WinWidth - ChatWidth) / PwPatchColumns);
        s.Ph = Math.Floor(areaH / PwPatchRows);
        s.Pt = PwTiles(tw, th, s.Pw, s.Ph);
        double pad = s.Pt.Height * 0.06;
        int ptCount = s.Pt.Columns * s.Pt.Rows;

        s.Clock = MakeText(WallClockText, sw.White, false);
        SetThickness(s.Clock, pMargin, 8, 0, 8, 0);
        FerroExtendedAbi.SetI64(s.Clock, pVAlign, VAlignCenter); FerroExtendedAbi.SetI64(s.Clock, pGridRow, 1);
        ulong patches = FerroExtendedAbi.Create(tCanvas);

        // 0. Still
        ulong p0 = MakePatchBox(s.Pw, s.Ph);
        for (int i = 0; i < ptCount; i++)
        {
            var t = MakeTile(sw, s.Pt.Width, s.Pt.Height, s.Pt.Height, pad, sw.Palette[i % 8], i, false);
            FerroExtendedAbi.SetF64(t.Border, pCLeft, PwGap + (i % s.Pt.Columns) * (s.Pt.Width + PwGap));
            FerroExtendedAbi.SetF64(t.Border, pCTop, PwGap + (i / s.Pt.Columns) * (s.Pt.Height + PwGap));
            FerroExtendedAbi.AddChild(p0, t.Border); FerroExtendedAbi.Release(t.Border);
        }
        FerroExtendedAbi.SetF64(p0, pCLeft, 0); FerroExtendedAbi.SetF64(p0, pCTop, 0);
        FerroExtendedAbi.AddChild(patches, p0); FerroExtendedAbi.Release(p0);

        // 1. Charts
        ulong p1 = MakePatchBox(s.Pw, s.Ph);
        int chc = Math.Max(1, s.Pt.Columns / 2), chr = Math.Max(1, s.Pt.Rows / 2);
        double chw = 2.0 * s.Pt.Width + PwGap, chh = 2.0 * s.Pt.Height + PwGap;
        double step = chw / (PwChartPoints - 1);
        ChartsInst* ci = (ChartsInst*)NativeMemory.AllocZeroed((nuint)sizeof(ChartsInst));
        ci->Count = chc * chr;
        ci->Geoms = (ulong*)NativeMemory.AllocZeroed((nuint)(ci->Count * sizeof(ulong)));
        ci->Pens = (long*)NativeMemory.AllocZeroed((nuint)(ci->Count * sizeof(long)));
        for (int i = 0; i < ci->Count; i++)
        {
            double ox = PwGap + (i % chc) * (chw + PwGap);
            double oy = PwGap + (i / chc) * (chh + PwGap);
            long pb = FerroExtendedAbi.PathBegin(FerroFillNonZero);
            for (int pt = 0; pt < PwChartPoints; pt++)
            {
                double px = ox + pt * step, py = oy + chh * (1.0 - ChartValue(i, pt));
                if (pt == 0) FerroExtendedAbi.PathFigure(pb, px, py, false);
                else FerroExtendedAbi.PathLineTo(pb, px, py);
            }
            FerroExtendedAbi.PathEndFigure(pb, false);
            ci->Geoms[i] = FerroExtendedAbi.PathFinish(pb);
            ci->Pens[i] = sw.DrawChartPens[i % 8];
        }
        ulong chObj = FerroExtendedAbi.Create(cls.ChartsCls);
        FerroExtendedAbi.SetF64(chObj, pWidth, s.Pw); FerroExtendedAbi.SetF64(chObj, pHeight, s.Ph);
        FerroExtendedAbi.ObjectSetData(chObj, ci);
        FerroExtendedAbi.AddChild(p1, chObj); FerroExtendedAbi.Release(chObj);
        FerroExtendedAbi.SetF64(p1, pCLeft, s.Pw); FerroExtendedAbi.SetF64(p1, pCTop, 0);
        FerroExtendedAbi.AddChild(patches, p1); FerroExtendedAbi.Release(p1);

        // 2. Recolor
        ulong p2 = MakePatchBox(s.Pw, s.Ph);
        s.RecolorTurn = new InTurn { Columns = s.Pt.Columns, Rows = s.Pt.Rows };
        s.RecolorTiles = new ulong[ptCount];
        for (int i = 0; i < ptCount; i++)
        {
            int c = (i + InTurnStep(s.RecolorTurn, i, 0)) % 8;
            var t = MakeTile(sw, s.Pt.Width, s.Pt.Height, s.Pt.Height, pad, sw.Palette[c], i, false);
            FerroExtendedAbi.SetF64(t.Border, pCLeft, PwGap + (i % s.Pt.Columns) * (s.Pt.Width + PwGap));
            FerroExtendedAbi.SetF64(t.Border, pCTop, PwGap + (i / s.Pt.Columns) * (s.Pt.Height + PwGap));
            FerroExtendedAbi.AddChild(p2, t.Border); s.RecolorTiles[i] = t.Border;
        }
        FerroExtendedAbi.SetF64(p2, pCLeft, s.Pw * 2.0); FerroExtendedAbi.SetF64(p2, pCTop, 0);
        FerroExtendedAbi.AddChild(patches, p2); FerroExtendedAbi.Release(p2);

        // 3. Cards
        s.CardsPatch = MakePatchBox(s.Pw, s.Ph);
        s.CardsSpec = MakeCardsSpec(s.Pt.Columns, s.Pt.Rows, s.Pt.Height, s.Ph);
        s.CardPlaces = s.CardsSpec.Slots + 1;
        s.CardPool = new PatchCardH[s.CardPlaces];
        s.CardPlaced = new int[s.CardPlaces];
        for (int i = 0; i < s.CardPlaces; i++)
        {
            s.CardPlaced[i] = -1;
            var pc = new PatchCardH();
            s.CardPool[i] = pc;
            pc.Title = MakeText(s.Pt.Height * 0.30, sw.White, true);
            pc.Header = FerroExtendedAbi.Create(tBorder);
            FerroExtendedAbi.SetF64(pc.Header, pWidth, ReorderWidth(s.CardsSpec.Columns, s.Pt.Width));
            FerroExtendedAbi.SetF64(pc.Header, pHeight, s.Pt.Height);
            SetCorner(pc.Header, WallCorner); SetThickness(pc.Header, pPadding, pad, pad, pad, pad);
            FerroExtendedAbi.SetBool(pc.Header, pClip, true); FerroExtendedAbi.AddChild(pc.Header, pc.Title);
            pc.Root = FerroExtendedAbi.Create(tStack); FerroExtendedAbi.SetF64(pc.Root, pSpacing, PwGap);
            SetThickness(pc.Root, pMargin, PwGap, 0, PwGap, 0);
            pc.Shift = FerroExtendedAbi.Create(tTranslate);
            FerroExtendedAbi.SetHandle(pc.Root, pRTransform, pc.Shift);
            FerroExtendedAbi.AddChild(pc.Root, pc.Header);
            pc.Tiles = new TileHandles[s.CardsSpec.Columns * s.CardsSpec.Rows];
            int ti = 0;
            for (int r = 0; r < s.CardsSpec.Rows; r++)
            {
                ulong line = FerroExtendedAbi.Create(tStack);
                FerroExtendedAbi.SetI64(line, pOrient, OrientHorizontal); FerroExtendedAbi.SetF64(line, pSpacing, PwGap);
                for (int c = 0; c < s.CardsSpec.Columns; c++)
                {
                    var tile = MakeTile(sw, s.Pt.Width, s.Pt.Height, s.Pt.Height, pad, 0, -1, true);
                    FerroExtendedAbi.AddChild(line, tile.Border); pc.Tiles[ti++] = tile;
                }
                FerroExtendedAbi.AddChild(pc.Root, line); FerroExtendedAbi.Release(line);
            }
        }
        FerroExtendedAbi.SetF64(s.CardsPatch, pCLeft, 0); FerroExtendedAbi.SetF64(s.CardsPatch, pCTop, s.Ph);
        FerroExtendedAbi.AddChild(patches, s.CardsPatch);

        // 4. Reorder
        ulong p4 = MakePatchBox(s.Pw, s.Ph);
        s.ReorderCount = ReorderCount(ptCount);
        s.ReorderWrap = FerroExtendedAbi.Create(tWrap);
        FerroExtendedAbi.SetF64(s.ReorderWrap, pItemSp, PwGap); FerroExtendedAbi.SetF64(s.ReorderWrap, pLineSp, PwGap);
        for (int i = 0; i < s.ReorderCount; i++)
        {
            var t = MakeTile(sw, ReorderWidth(ReorderUnits(i), s.Pt.Width), s.Pt.Height, s.Pt.Height, pad, sw.Palette[i % 8], i, false);
            FerroExtendedAbi.AddChild(s.ReorderWrap, t.Border); FerroExtendedAbi.Release(t.Border);
        }
        ulong rf = FerroExtendedAbi.Create(tBorder);
        FerroExtendedAbi.SetF64(rf, pWidth, s.Pw); FerroExtendedAbi.SetF64(rf, pHeight, s.Ph);
        SetThickness(rf, pPadding, PwGap, PwGap, PwGap, PwGap);
        FerroExtendedAbi.AddChild(rf, s.ReorderWrap); FerroExtendedAbi.AddChild(p4, rf); FerroExtendedAbi.Release(rf);
        FerroExtendedAbi.SetF64(p4, pCLeft, s.Pw); FerroExtendedAbi.SetF64(p4, pCTop, s.Ph);
        FerroExtendedAbi.AddChild(patches, p4); FerroExtendedAbi.Release(p4);

        // 5. Deep
        ulong p5 = MakePatchBox(s.Pw, s.Ph);
        s.DeepTurn = new InTurn { Columns = chc, Rows = chr };
        s.DeepNumbers = new ulong[chc * chr];
        for (int i = 0; i < chc * chr; i++)
        {
            ulong num = MakeText(s.Pt.Height * 0.30, sw.White, true);
            FerroExtendedAbi.SetString(num, pText, string.Format(CultureInfo.InvariantCulture, "{0:D3}", (i * 7 + InTurnStep(s.DeepTurn, i, 0)) % 1000));
            ulong inner = num;
            for (int lv = PwDepth - 1; lv >= 0; lv--)
            {
                ulong nest = FerroExtendedAbi.Create(tBorder);
                FerroExtendedAbi.SetHandle(nest, pBg, sw.Palette[(i + lv) % 8]);
                SetThickness(nest, pPadding, pad, pad, pad, pad);
                FerroExtendedAbi.AddChild(nest, inner);
                if (inner != num) FerroExtendedAbi.Release(inner);
                inner = nest;
            }
            FerroExtendedAbi.SetF64(inner, pWidth, chw); FerroExtendedAbi.SetF64(inner, pHeight, chh);
            FerroExtendedAbi.SetF64(inner, pCLeft, PwGap + (i % chc) * (chw + PwGap));
            FerroExtendedAbi.SetF64(inner, pCTop, PwGap + (i / chc) * (chh + PwGap));
            FerroExtendedAbi.AddChild(p5, inner); FerroExtendedAbi.Release(inner);
            s.DeepNumbers[i] = num;
        }
        FerroExtendedAbi.SetF64(p5, pCLeft, s.Pw * 2.0); FerroExtendedAbi.SetF64(p5, pCTop, s.Ph);
        FerroExtendedAbi.AddChild(patches, p5); FerroExtendedAbi.Release(p5);

        // 6. Scroll
        ulong p6 = MakePatchBox(s.Pw, s.Ph);
        s.ScrollTotal = ScrollRows(s.Pt.Columns); s.ScrollVisible = s.Pt.Rows;
        s.ScrollStack = FerroExtendedAbi.Create(tStack); SetThickness(s.ScrollStack, pMargin, 0, PwGap, 0, 0);
        s.ScrollRows = new ulong[s.ScrollVisible];
        for (int r = 0; r < s.ScrollVisible; r++)
        {
            s.ScrollRows[r] = MakeScrollRowBatched(s.ScrollEnc, s.Pt, r);
            FerroExtendedAbi.AddChild(s.ScrollStack, s.ScrollRows[r]);
        }
        FerroExtendedAbi.AddChild(p6, s.ScrollStack);
        FerroExtendedAbi.SetF64(p6, pCLeft, 0); FerroExtendedAbi.SetF64(p6, pCTop, s.Ph * 2.0);
        FerroExtendedAbi.AddChild(patches, p6); FerroExtendedAbi.Release(p6);

        // 7. Paragraph
        ulong p7 = MakePatchBox(s.Pw, s.Ph);
        s.ParaWords = ptCount * 3; s.ParaChanged = ParaChanged(0, s.ParaWords);
        s.ParaBuf = new byte[s.ParaWords > 0 ? s.ParaWords * 6 - 1 : 0];
        for (int w = 0; w < s.ParaWords; w++)
        {
            if (w > 0) s.ParaBuf[w * 6 - 1] = (byte)' ';
            ParaPatch(s.ParaBuf, w, w == s.ParaChanged ? 0 : w);
        }
        s.ParaText = MakeText(s.Pt.Height * 0.30, sw.White, false);
        FerroExtendedAbi.SetF64(s.ParaText, pLineHeight, s.Pt.Height * 0.30 * 1.4);
        FerroExtendedAbi.SetF64(s.ParaText, pWidth, s.Pw - 2.0 * PwGap);
        FerroExtendedAbi.SetI64(s.ParaText, pWrapping, WrapWrap);
        FerroExtendedAbi.SetF64(s.ParaText, pCLeft, PwGap); FerroExtendedAbi.SetF64(s.ParaText, pCTop, PwGap);
        FerroExtendedAbi.SetUtf8(s.ParaText, pText, s.ParaBuf);
        FerroExtendedAbi.AddChild(p7, s.ParaText);
        FerroExtendedAbi.SetF64(p7, pCLeft, s.Pw); FerroExtendedAbi.SetF64(p7, pCTop, s.Ph * 2.0);
        FerroExtendedAbi.AddChild(patches, p7); FerroExtendedAbi.Release(p7);

        // 8. Pile
        ulong p8 = MakePatchBox(s.Pw, s.Ph);
        int pic = Math.Max(1, s.Pt.Columns - 1), pir = Math.Max(1, s.Pt.Rows - 1);
        s.PileCount = pic * pir;
        s.PileTiles = new ulong[s.PileCount];
        for (int i = 0; i < s.PileCount; i++)
        {
            var t = MakeTile(sw, chw, chh, s.Pt.Height, 0.0, sw.PileTrans[i % 8], i, false);
            FerroExtendedAbi.SetF64(t.Border, pCLeft, PwGap + (i % pic) * (s.Pt.Width + PwGap));
            FerroExtendedAbi.SetF64(t.Border, pCTop, PwGap + (i / pic) * (s.Pt.Height + PwGap));
            FerroExtendedAbi.AddChild(p8, t.Border); s.PileTiles[i] = t.Border;
        }
        s.PileOpaque = 0;
        FerroExtendedAbi.SetHandle(s.PileTiles[0], pBg, sw.PileOpaque);
        FerroExtendedAbi.SetF64(p8, pCLeft, s.Pw * 2.0); FerroExtendedAbi.SetF64(p8, pCTop, s.Ph * 2.0);
        FerroExtendedAbi.AddChild(patches, p8); FerroExtendedAbi.Release(p8);

        // 9. Chat pane
        var gpx = new byte[32 * 32 * 4];
        for (int f = 0; f < 8; f++)
        {
            FillGifFrameRgba(f, gpx);
            s.ChatGifBmps[f] = Bitmap.FromPixels(32, 32, gpx, 128, Bitmap.Rgba8888, Bitmap.Opaque).Handle;
        }
        s.ChatListStack = FerroExtendedAbi.Create(tStack); SetThickness(s.ChatListStack, pMargin, 8, 8, 8, 0);
        string[] btnLbl = { "Apply", "Show diff", "Dismiss" };
        for (int i = 0; i < ChatTurnLen; i++)
        {
            var cs = new ChatSlotH { Kind = ChatBlockKind(i) };
            s.ChatSlots[i] = cs;
            if (cs.Kind == ChatKindUser)
            {
                ulong tb = MakeText(ChatText, sw.White, false); FerroExtendedAbi.SetString(tb, pText, ChatTexts[i]);
                FerroExtendedAbi.SetF64(tb, pLineHeight, ChatText * 1.4); FerroExtendedAbi.SetI64(tb, pWrapping, WrapWrap);
                ulong b = FerroExtendedAbi.Create(tBorder); FerroExtendedAbi.SetHandle(b, pBg, sw.ChatUser);
                SetCorner(b, 10.0); SetThickness(b, pPadding, 10, 6, 10, 6);
                FerroExtendedAbi.SetI64(b, pHAlign, HAlignRight); SetThickness(b, pMargin, 0, 0, 0, 8);
                FerroExtendedAbi.AddChild(b, tb); cs.Root = b; cs.TextObj = tb;
            }
            else if (cs.Kind == ChatKindHeading || cs.Kind == ChatKindParagraph)
            {
                double sz = cs.Kind == ChatKindHeading ? ChatHeadingText : ChatText;
                ulong tb = MakeText(sz, sw.White, cs.Kind == ChatKindHeading);
                FerroExtendedAbi.SetF64(tb, pLineHeight, sz * 1.4); FerroExtendedAbi.SetI64(tb, pWrapping, WrapWrap);
                SetThickness(tb, pMargin, 0, 0, 0, 8); cs.Root = tb; cs.TextObj = tb;
            }
            else if (cs.Kind == ChatKindCode)
            {
                ulong tb = MakeText(ChatCodeText, sw.White, false);
                FerroExtendedAbi.SetF64(tb, pLineHeight, ChatCodeText * 1.4); FerroExtendedAbi.SetI64(tb, pWrapping, WrapWrap);
                ulong b = FerroExtendedAbi.Create(tBorder); FerroExtendedAbi.SetHandle(b, pBg, sw.ChatPanel);
                SetCorner(b, 6.0); SetThickness(b, pPadding, 8, 8, 8, 8); SetThickness(b, pMargin, 0, 0, 0, 8);
                FerroExtendedAbi.AddChild(b, tb); cs.Root = b; cs.TextObj = tb;
            }
            else if (cs.Kind == ChatKindGif)
            {
                ulong img = FerroExtendedAbi.Create(tImage);
                FerroExtendedAbi.SetF64(img, pWidth, ChatGifSize); FerroExtendedAbi.SetF64(img, pHeight, ChatGifSize);
                FerroExtendedAbi.SetHandle(img, pSource, s.ChatGifBmps[0]); SetThickness(img, pMargin, 0, 0, 0, 8);
                cs.Root = img; cs.GifObj = img;
            }
            else if (cs.Kind == ChatKindButtons)
            {
                ulong row = FerroExtendedAbi.Create(tStack);
                FerroExtendedAbi.SetI64(row, pOrient, OrientHorizontal); FerroExtendedAbi.SetF64(row, pSpacing, 6.0);
                SetThickness(row, pMargin, 0, 0, 0, 8);
                for (int k = 0; k < 3; k++)
                {
                    ulong btn = FerroExtendedAbi.Create(tButton); FerroExtendedAbi.SetString(btn, pContent, btnLbl[k]);
                    FerroExtendedAbi.AddChild(row, btn); FerroExtendedAbi.Release(btn);
                }
                cs.Root = row;
            }
            else
            {
                ulong st = FerroExtendedAbi.Create(tStack); SetThickness(st, pMargin, 0, 0, 0, 8);
                for (int r = 0; r < 6; r++)
                {
                    ulong line = FerroExtendedAbi.Create(tGrid); FerroExtendedAbi.SetString(line, pColDefs, "*,*,*,*");
                    for (int c = 0; c < 4; c++)
                    {
                        ulong cell = MakeText(ChatCodeText, sw.White, r == 0);
                        FerroExtendedAbi.SetString(cell, pText, TableCells[r][c]);
                        FerroExtendedAbi.SetF64(cell, pLineHeight, ChatCodeText * 1.4);
                        FerroExtendedAbi.SetI64(cell, pGridCol, c);
                        FerroExtendedAbi.AddChild(line, cell); FerroExtendedAbi.Release(cell);
                    }
                    ulong b = FerroExtendedAbi.Create(tBorder);
                    if (r == 0 || (r % 2) == 1) FerroExtendedAbi.SetHandle(b, pBg, sw.ChatPanel);
                    SetThickness(b, pPadding, 6, 3, 6, 3);
                    FerroExtendedAbi.AddChild(b, line); FerroExtendedAbi.Release(line);
                    cs.TableRows[r] = b;
                }
                cs.Root = st;
            }
        }
        s.ChatScroller = FerroExtendedAbi.Create(tScroller);
        FerroExtendedAbi.SetI64(s.ChatScroller, pVScroll, ScrollHidden);
        FerroExtendedAbi.SetI64(s.ChatScroller, pHScroll, ScrollDisabled);
        FerroExtendedAbi.AddChild(s.ChatScroller, s.ChatListStack);

        s.ChatSpinnerTilt = FerroExtendedAbi.Create(tRotate);
        ulong sp = FerroExtendedAbi.Create(tBorder);
        FerroExtendedAbi.SetF64(sp, pWidth, ChatSpinnerSize); FerroExtendedAbi.SetF64(sp, pHeight, ChatSpinnerSize);
        SetCorner(sp, ChatSpinnerSize * 0.5); FerroExtendedAbi.SetHandle(sp, pBorderBrush, sw.Palette[5]);
        SetThickness(sp, pBorderThick, 2.5, 2.5, 2.5, 2.5);
        FerroExtendedAbi.SetHandle(sp, pRTransform, s.ChatSpinnerTilt);
        s.ChatStatusTb = MakeText(ChatText, sw.White, false);
        FerroExtendedAbi.SetF64(s.ChatStatusTb, pLineHeight, ChatText * 1.4);
        ulong sline = FerroExtendedAbi.Create(tStack);
        FerroExtendedAbi.SetI64(sline, pOrient, OrientHorizontal); FerroExtendedAbi.SetF64(sline, pSpacing, 6.0);
        SetThickness(sline, pMargin, 8, 0, 8, 0); FerroExtendedAbi.SetI64(sline, pVAlign, VAlignCenter);
        FerroExtendedAbi.AddChild(sline, sp); FerroExtendedAbi.AddChild(sline, s.ChatStatusTb); FerroExtendedAbi.Release(sp);
        ulong sbar = FerroExtendedAbi.Create(tBorder);
        FerroExtendedAbi.SetHandle(sbar, pBg, sw.ChatPanel); FerroExtendedAbi.SetI64(sbar, pGridRow, 1);
        FerroExtendedAbi.AddChild(sbar, sline); FerroExtendedAbi.Release(sline);
        ulong croot = FerroExtendedAbi.Create(tGrid);
        FerroExtendedAbi.SetF64(croot, pWidth, ChatWidth); FerroExtendedAbi.SetHandle(croot, pBg, sw.ChatBg);
        FerroExtendedAbi.SetString(croot, pRowDefs, "*,28"); FerroExtendedAbi.SetI64(croot, pGridCol, 1);
        FerroExtendedAbi.AddChild(croot, s.ChatScroller); FerroExtendedAbi.AddChild(croot, sbar); FerroExtendedAbi.Release(sbar);

        ulong body = FerroExtendedAbi.Create(tGrid); FerroExtendedAbi.SetString(body, pColDefs, "*,320");
        FerroExtendedAbi.SetI64(body, pGridRow, 2);
        FerroExtendedAbi.AddChild(body, patches); FerroExtendedAbi.AddChild(body, croot);
        FerroExtendedAbi.Release(patches); FerroExtendedAbi.Release(croot);

        s.Root = FerroExtendedAbi.Create(tGrid); FerroExtendedAbi.SetHandle(s.Root, pBg, sw.WallBg);
        FerroExtendedAbi.SetString(s.Root, pRowDefs, "56,24,*");
        ulong top = MakeTopBar(sw, "Patchwork");
        FerroExtendedAbi.AddChild(s.Root, top); FerroExtendedAbi.AddChild(s.Root, s.Clock); FerroExtendedAbi.AddChild(s.Root, body);
        FerroExtendedAbi.Release(top); FerroExtendedAbi.Release(body);

        if (useSignals)
        {
            s.SlotClock = s.Signals.New(FerroSignalKind.Text);
            s.SlotSpin = s.Signals.New(FerroSignalKind.Double);
            s.Signals.Bind(s.SlotClock, new FerroObject(s.Clock), pText);
            s.Signals.Bind(s.SlotSpin, new FerroObject(s.ChatSpinnerTilt), pAngle);
        }
        PatchworkOnFrame(s, sw, 0);
        return s;
    }

    private struct OverTimeStats
    {
        public double MeanMs, P50Ms, P95Ms, P99Ms, MaxMs, WorstWindowMs, DriftRatio, SpikePct;
        public ulong SpikeCount;
    }

    private static OverTimeStats ComputeOvertime(double[] samples)
    {
        int n = samples.Length;
        if (n <= 0) return new OverTimeStats { DriftRatio = 1.0 };
        var sorted = (double[])samples.Clone();
        Array.Sort(sorted);
        double total = 0.0;
        for (int i = 0; i < n; i++) total += samples[i];
        int i95 = Math.Min(n - 1, (int)Math.Ceiling((n - 1) * 0.95));
        int i99 = Math.Min(n - 1, (int)Math.Ceiling((n - 1) * 0.99));
        var st = new OverTimeStats
        {
            MeanMs = total / n, P50Ms = sorted[n / 2], P95Ms = sorted[i95], P99Ms = sorted[i99], MaxMs = sorted[n - 1]
        };
        int win = Math.Min(RollingWindow, n);
        double wsum = 0.0;
        for (int i = 0; i < win; i++) wsum += samples[i];
        double worst = wsum / win;
        for (int i = win; i < n; i++) { wsum += samples[i] - samples[i - win]; worst = Math.Max(worst, wsum / win); }
        st.WorstWindowMs = worst;
        int q = Math.Max(1, n / 4);
        double esum = 0.0, lsum = 0.0;
        for (int i = 0; i < q; i++) { esum += samples[i]; lsum += samples[n - q + i]; }
        double early = esum / q, late = lsum / q;
        st.DriftRatio = early > 1e-6 ? late / early : 1.0;
        double thresh = Math.Max(st.P50Ms * 2.0, st.P50Ms + 4.0);
        ulong spikes = 0;
        for (int i = 0; i < n; i++) if (samples[i] > thresh) spikes++;
        st.SpikeCount = spikes;
        st.SpikePct = spikes * 100.0 / n;
        return st;
    }

    private static int EnvInt(string k, int def) =>
        int.TryParse(Environment.GetEnvironmentVariable(k), NumberStyles.Integer, CultureInfo.InvariantCulture, out int v) ? v : def;
    private static double EnvF64(string k, double def) =>
        double.TryParse(Environment.GetEnvironmentVariable(k), NumberStyles.Float, CultureInfo.InvariantCulture, out double v) ? v : def;

    private static int Main()
    {
        string scenario = Environment.GetEnvironmentVariable("PERF_SCENARIO");
        if (string.IsNullOrEmpty(scenario)) scenario = "gauntlet";
        int defTier = scenario == "wall" ? 20 : (scenario == "patchwork" ? 17 : 16);
        int tier = EnvInt("PERF_TIER", defTier);
        string mode = Environment.GetEnvironmentVariable("PERF_MODE");
        if (string.IsNullOrEmpty(mode)) mode = "direct";
        bool useSignals = mode == "signals";
        int warmup = EnvInt("GATE_WARMUP", 60);
        int frames = EnvInt("GATE_FRAMES", 240);
        double scale = EnvF64("GATE_SCALE", 2.0);
        string capturePath = Environment.GetEnvironmentVariable("PERF_CAPTURE_PATH");

        FerroExtendedAbi.HeadlessInit(0, 0);
        InitIds();
        var sw = MakeSwatches();
        var cls = RegisterClasses();

        ulong window = FerroExtendedAbi.Create(tWindow);
        double tickMs = 1000.0 / Stopwatch.Frequency;
        long tSetup0 = Stopwatch.GetTimestamp();
        var mutS = new double[frames];
        var engS = new double[frames];
        var wallS = new double[frames];
        long renderedBefore = 0, renderedAfter = 0;
        double setupMs;
        object keepAlive;

        if (scenario == "wall")
        {
            var scr = BuildWall(sw, tier, useSignals);
            keepAlive = scr;
            FerroExtendedAbi.SetHandle(window, pContent, scr.Root);
            FerroExtendedAbi.Show(window);
            FerroExtendedAbi.HeadlessResize(window, WinWidth, WinHeight, scale);
            FerroExtendedAbi.HeadlessRender(window);
            setupMs = (Stopwatch.GetTimestamp() - tSetup0) * tickMs;
            for (int k = 1; k <= warmup; k++) { WallOnFrame(scr, k); FerroExtendedAbi.HeadlessRender(window); }
            renderedBefore = FerroExtendedAbi.HeadlessRender(window);
            for (int i = 0; i < frames; i++)
            {
                long t0 = Stopwatch.GetTimestamp();
                WallOnFrame(scr, warmup + 1 + i);
                long t1 = Stopwatch.GetTimestamp();
                renderedAfter = FerroExtendedAbi.HeadlessRender(window);
                long t2 = Stopwatch.GetTimestamp();
                mutS[i] = (t1 - t0) * tickMs; engS[i] = (t2 - t1) * tickMs; wallS[i] = (t2 - t0) * tickMs;
            }
        }
        else if (scenario == "patchwork")
        {
            var scr = BuildPatchwork(sw, cls, tier, useSignals);
            keepAlive = scr;
            FerroExtendedAbi.SetHandle(window, pContent, scr.Root);
            FerroExtendedAbi.Show(window);
            FerroExtendedAbi.HeadlessResize(window, WinWidth, WinHeight, scale);
            FerroExtendedAbi.HeadlessRender(window);
            setupMs = (Stopwatch.GetTimestamp() - tSetup0) * tickMs;
            for (int k = 1; k <= warmup; k++) { PatchworkOnFrame(scr, sw, k); FerroExtendedAbi.HeadlessRender(window); }
            renderedBefore = FerroExtendedAbi.HeadlessRender(window);
            for (int i = 0; i < frames; i++)
            {
                long t0 = Stopwatch.GetTimestamp();
                PatchworkOnFrame(scr, sw, warmup + 1 + i);
                long t1 = Stopwatch.GetTimestamp();
                renderedAfter = FerroExtendedAbi.HeadlessRender(window);
                long t2 = Stopwatch.GetTimestamp();
                mutS[i] = (t1 - t0) * tickMs; engS[i] = (t2 - t1) * tickMs; wallS[i] = (t2 - t0) * tickMs;
            }
        }
        else
        {
            var scr = BuildGauntlet(sw, cls, tier, scale, useSignals);
            keepAlive = scr;
            FerroExtendedAbi.SetHandle(window, pContent, scr.Root);
            FerroExtendedAbi.Show(window);
            FerroExtendedAbi.HeadlessResize(window, WinWidth, WinHeight, scale);
            FerroExtendedAbi.HeadlessRender(window);
            setupMs = (Stopwatch.GetTimestamp() - tSetup0) * tickMs;
            for (int k = 1; k <= warmup; k++) { GauntletOnFrame(scr, sw, k); FerroExtendedAbi.HeadlessRender(window); }
            renderedBefore = FerroExtendedAbi.HeadlessRender(window);
            for (int i = 0; i < frames; i++)
            {
                long t0 = Stopwatch.GetTimestamp();
                GauntletOnFrame(scr, sw, warmup + 1 + i);
                long t1 = Stopwatch.GetTimestamp();
                renderedAfter = FerroExtendedAbi.HeadlessRender(window);
                long t2 = Stopwatch.GetTimestamp();
                mutS[i] = (t1 - t0) * tickMs; engS[i] = (t2 - t1) * tickMs; wallS[i] = (t2 - t0) * tickMs;
            }
        }

        if (!string.IsNullOrEmpty(capturePath))
            FerroExtendedAbi.HeadlessPngWrite(window, capturePath);

        long liveHandles = FerroExtendedAbi.HandleCount();
        GC.KeepAlive(keepAlive);
        var ms = ComputeOvertime(mutS);
        var es = ComputeOvertime(engS);
        var ws = ComputeOvertime(wallS);
        double fps = ws.MeanMs > 1e-6 ? 1000.0 / ws.MeanMs : 0.0;
        string bench = $"{scenario}/{tier}";
        Console.WriteLine(string.Format(CultureInfo.InvariantCulture,
            "CSHARP_GATE {{\"bench\":\"{0}\",\"mode\":\"{1}\",\"frames\":{2},\"warmup\":{3},\"scale\":{4:F1}," +
            "\"setup_ms\":{5:F2},\"mutate_ms_per_frame\":{6:F4},\"engine_ms_per_frame\":{7:F4}," +
            "\"wall_ms_per_frame\":{8:F4},\"fps\":{9:F1},\"rendered\":{10},\"live_handles\":{11}," +
            "\"wall_p50_ms\":{12:F4},\"wall_p95_ms\":{13:F4},\"wall_p99_ms\":{14:F4},\"wall_max_ms\":{15:F4}," +
            "\"mutate_p95_ms\":{16:F4},\"engine_p95_ms\":{17:F4},\"worst_window_ms\":{18:F4}," +
            "\"drift_ratio\":{19:F4},\"spike_count\":{20},\"spike_pct\":{21:F2}}}",
            bench, mode, frames, warmup, scale, setupMs, ms.MeanMs, es.MeanMs, ws.MeanMs, fps,
            renderedAfter - renderedBefore, liveHandles, ws.P50Ms, ws.P95Ms, ws.P99Ms, ws.MaxMs,
            ms.P95Ms, es.P95Ms, ws.WorstWindowMs, ws.DriftRatio, ws.SpikeCount, ws.SpikePct));
        Console.WriteLine(string.Format(CultureInfo.InvariantCulture,
            "{0} ({1}, {2}x{3}): setup={4:F2}ms | mutate={5:F4}ms + engine={6:F4}ms = wall={7:F4}ms ({8:F1} fps) | " +
            "p50={9:F4}ms p95={10:F4}ms p99={11:F4}ms max={12:F4}ms worst16={13:F4}ms drift={14:F4}x spikes={15:F2}% | handles={16}",
            bench, mode, (int)(WinWidth * scale), (int)(WinHeight * scale), setupMs, ms.MeanMs, es.MeanMs, ws.MeanMs, fps,
            ws.P50Ms, ws.P95Ms, ws.P99Ms, ws.MaxMs, ws.WorstWindowMs, ws.DriftRatio, ws.SpikePct, liveHandles));
        FerroExtendedAbi.Release(window);
        return 0;
    }
}
