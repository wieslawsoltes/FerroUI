use super::map::matching_entries;
use super::patch::GlyphPatchJob;
use super::sparse::decode_sparse_bit_set;
use super::template::{expand_template, validate_template, EntryId};
use super::testing::*;
use super::*;
use crate::sfnt::{assemble, sanitize, ReadBe, SanitizeOptions, TRUETYPE};
use crate::woff2::testing::{font_table, font_tables, outlines};
use crate::woff2::{BrotliStatus, IBrotliDecoder};
use read_fonts::{FontRef, TableProvider};
use std::path::PathBuf;

struct PlainDecoder;

impl IBrotliDecoder for PlainDecoder {
    fn decompress(&mut self, input: &[u8], in_at: &mut usize, output: &mut [u8], out_at: &mut usize) -> BrotliStatus {
        let count = (input.len() - *in_at).min(output.len() - *out_at);
        output[*out_at..*out_at + count].copy_from_slice(&input[*in_at..*in_at + count]);
        *in_at += count;
        *out_at += count;
        if *in_at == input.len() {
            BrotliStatus::Finished
        } else {
            BrotliStatus::NeedsMoreOutput
        }
    }
}

fn plain() -> Box<dyn IBrotliDecoder> {
    Box::new(PlainDecoder)
}

fn font(path: &str) -> Vec<u8> {
    let full = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join(path);
    std::fs::read(&full).unwrap_or_else(|error| panic!("{}: {error}", full.display()))
}

const INTER: &str = "FerroUI.Rendering.Contracts/test_assets/fonts/Inter-Regular.ttf";
const VARIABLE: &str = "FerroUI.Rendering.Contracts/test_assets/fonts/InterVariable.ttf";

fn same(data: &[u8]) -> Vec<u8> {
    data.to_vec()
}

fn listed(patches: Vec<(String, Vec<u8>)>) -> Vec<(PlannedPatch, Vec<u8>)> {
    patches.into_iter().map(|(url, bytes)| (PlannedPatch { url, table: IFT_TABLE, table_keyed: false }, bytes)).collect()
}

/// The URLs a target needs, those to apply first.
fn planned(maps: &[PatchMap], target: &SubsetTarget) -> Vec<String> {
    let plan = plan_patches(maps, target, |_| false).unwrap();
    plan.apply.into_iter().map(|patch| patch.url).chain(plan.prefetch).collect()
}

fn apply(fixture: &[u8], patches: Vec<(String, Vec<u8>)>) -> Result<Vec<u8>, FontDecodeError> {
    let maps = read_patch_maps(fixture, &WebFontLimits::DEFAULT)?;
    let mut job = GlyphPatchJob::new(fixture.to_vec(), maps, listed(patches), plain, WebFontLimits::DEFAULT)?;
    loop {
        if let Some(font) = job.step(usize::MAX)? {
            return Ok(font);
        }
    }
}

fn code_points(text: &str) -> Vec<u32> {
    text.chars().map(u32::from).collect()
}

fn glyph_of(font: &[u8], character: char) -> usize {
    let reader = FontRef::new(font).unwrap();
    reader.cmap().unwrap().map_codepoint(character).unwrap().to_u32() as usize
}

#[test]
fn a_sparse_set_round_trips_and_merges() {
    let values = [3, 4, 5, 64, 65, 1000];
    let bytes = encode_sparse_bit_set(&values);
    let mut nodes = 1000;
    let (ranges, used) = decode_sparse_bit_set(&bytes, 0, &mut nodes).unwrap();
    assert_eq!(ranges, [(3, 5), (64, 65), (1000, 1000)]);
    assert_eq!(used, bytes.len());
    let (ranges, _) = decode_sparse_bit_set(&bytes, 10, &mut nodes).unwrap();
    assert_eq!(ranges[0], (13, 15), "the bias is added");
}

#[test]
fn a_sparse_node_of_zeros_is_its_whole_interval() {
    // Branch factor 4, height 2: a root of four zero bits is every value below 16.
    let (ranges, used) = decode_sparse_bit_set(&[0b01 | 2 << 2, 0], 0, &mut 10).unwrap();
    assert_eq!((ranges, used), (vec![(0, 15)], 2));
}

#[test]
fn a_sparse_set_refuses_bad_input_and_drops_what_is_past_unicode() {
    assert!(decode_sparse_bit_set(&[], 0, &mut 10).is_err());
    assert_eq!(decode_sparse_bit_set(&[0x80], 0, &mut 10).unwrap(), (Vec::new(), 1), "the reserved bit is not read");
    assert!(decode_sparse_bit_set(&[0b11 | 8 << 2], 0, &mut 10).is_err(), "too high");
    assert!(decode_sparse_bit_set(&[0b01 | 2 << 2], 0, &mut 10).is_err(), "no bits");
    assert_eq!(decode_sparse_bit_set(&[0b01], 0, &mut 10).unwrap(), (Vec::new(), 1), "height zero is empty");
    assert!(decode_sparse_bit_set(&[0b01 | 2 << 2, 0xFF, 0xFF, 0xFF], 0, &mut 2).is_err(), "over the node budget");
    let (ranges, _) = decode_sparse_bit_set(&[0b01 | 2 << 2, 0], 0x10_FFFA, &mut 10).unwrap();
    assert_eq!(ranges, [(0x10_FFFA, 0x10_FFFF)]);
}

#[test]
fn a_template_expands_as_in_the_standard() {
    let mut template = vec![16];
    template.extend_from_slice(b"https://foo.bar/");
    template.push(128);
    assert_eq!(expand_template(&template, EntryId::Number(123)).unwrap(), "https://foo.bar/FC");
    let digits = [129, 1, b'/', 130, 1, b'/', 131, 1, b'/', 132];
    assert_eq!(expand_template(&digits, EntryId::Number(123)).unwrap(), "C/F/_/_");
    assert_eq!(expand_template(&[128], EntryId::Number(0)).unwrap(), "00");
    assert_eq!(expand_template(&[133], EntryId::Bytes(b"a")).unwrap(), "YQ%3D%3D");
    assert_eq!(expand_template(&[133], EntryId::Bytes(b"abc")).unwrap(), "YWJj");
    assert_eq!(expand_template(&[128], EntryId::Bytes(b"")).unwrap(), "");
}

#[test]
fn a_bad_template_is_refused() {
    for bad in [&[0][..], &[134], &[255], &[3, b'a'], &[1, 0xFF]] {
        assert!(validate_template(bad).is_err(), "{bad:?}");
    }
    assert!(validate_template(&[1, b'a', 128, 133]).is_ok());
}

fn urls(map: &[u8], points: &[u32]) -> Vec<String> {
    let maps = [parse_patch_map(IFT_TABLE, map).unwrap()];
    let target = SubsetTarget::new(points.iter().copied(), DEFAULT_FEATURES.iter().copied(), Vec::new());
    planned(&maps, &target)
}

#[test]
fn entries_are_chosen_by_their_code_points() {
    let map = patch_map(&FIXTURE_ID, &[2, b'p', b'/', 128], &[&[97, 98], &[99]], 3, None);
    assert_eq!(urls(&map, &[97]), ["p/04"]);
    assert_eq!(urls(&map, &[99]), ["p/08"]);
    assert_eq!(urls(&map, &[98, 99]), ["p/04", "p/08"]);
    assert!(urls(&map, &[200]).is_empty());
}

/// A map whose entries are written by hand: `body` follows the header, with no id strings.
fn map_with(entry_count: u8, body: &[u8], strings: &[u8]) -> Vec<u8> {
    let template = [128];
    let entries_at = 35 + template.len();
    let mut table = vec![2, 0, 0, 0, 0];
    table.extend_from_slice(&FIXTURE_ID);
    table.push(3);
    table.extend_from_slice(&[0, 0, entry_count]);
    table.extend_from_slice(&(entries_at as u32).to_be_bytes());
    let strings_at = if strings.is_empty() { 0 } else { entries_at + body.len() };
    table.extend_from_slice(&(strings_at as u32).to_be_bytes());
    table.extend_from_slice(&(template.len() as u16).to_be_bytes());
    table.extend_from_slice(&template);
    table.extend_from_slice(body);
    table.extend_from_slice(strings);
    table
}

#[test]
fn numeric_ids_follow_their_deltas() {
    // No id: 1. Delta 10 (5): 1 + 1 + 5 = 7. Delta -4 (-2): 7 + 1 - 2 = 6.
    let body = [0, 1 << 2, 0, 0, 10, 1 << 2, 0xFF, 0xFF, 0xFC];
    let map = parse_patch_map(IFT_TABLE, &map_with(3, &body, &[])).unwrap();
    let target = SubsetTarget::new([], [], Vec::new());
    let found = planned(&[map], &target);
    let expect: Vec<String> =
        [1, 7, 6].iter().map(|id| expand_template(&[128], EntryId::Number(*id)).unwrap()).collect();
    assert_eq!(found, expect);
}

#[test]
fn one_entry_can_name_several_patches_and_string_ids() {
    // Two lengths in one entry: the first has the continuation bit.
    let body = [1 << 2, 0x80, 0, 1, 0, 0, 2];
    let map = parse_patch_map(IFT_TABLE, &map_with(1, &body, b"abc")).unwrap();
    let target = SubsetTarget::new([], [], Vec::new());
    let plan = plan_patches(&[map], &target, |_| false).unwrap();
    let id = |bytes: &[u8]| expand_template(&[128], EntryId::Bytes(bytes)).unwrap();
    assert_eq!(plan.apply, [PlannedPatch { url: id(b"a"), table: IFT_TABLE, table_keyed: false }], "only the first is applied");
    assert_eq!(plan.prefetch, [id(b"bc")], "the other is loaded ahead");
    // A second entry without ids repeats the last one, so that URL is the first of an entry.
    let body = [1 << 2, 0x80, 0, 1, 0, 0, 2, 0];
    let map = parse_patch_map(IFT_TABLE, &map_with(2, &body, b"abc")).unwrap();
    let plan = plan_patches(&[map], &target, |_| false).unwrap();
    let urls: Vec<&str> = plan.apply.iter().map(|patch| patch.url.as_str()).collect();
    assert_eq!(urls, [id(b"a"), id(b"bc")]);
    assert!(plan.prefetch.is_empty());
}

#[test]
fn an_entry_with_any_url_already_applied_is_left_out() {
    let body = [1 << 2, 0x80, 0, 1, 0, 0, 2];
    let map = parse_patch_map(IFT_TABLE, &map_with(1, &body, b"abc")).unwrap();
    let id = expand_template(&[128], EntryId::Bytes(b"bc")).unwrap();
    let target = SubsetTarget::new([], [], Vec::new());
    assert!(plan_patches(&[map], &target, |url| url == id).unwrap().apply.is_empty());
}

#[test]
fn reserved_bits_of_an_entry_are_not_read() {
    assert!(parse_patch_map(IFT_TABLE, &map_with(1, &[0x80], &[])).is_ok());
}

#[test]
fn a_bad_template_is_an_error_only_when_it_is_expanded() {
    let mut empty = map_with(0, &[], &[]);
    empty[35] = 0;
    assert!(parse_patch_map(IFT_TABLE, &empty).is_ok());
    let mut one = map_with(1, &[0], &[]);
    one[35] = 0;
    assert!(parse_patch_map(IFT_TABLE, &one).is_err());
}

/// The examples of section 5.3.3.
#[test]
fn the_sparse_sets_of_the_standard_decode() {
    let decode = |bytes: &[u8]| decode_sparse_bit_set(bytes, 0, &mut 1000).unwrap();
    let bytes = [0b00001110, 0b00100001, 0b00010001, 0b00000001, 0b00000100, 0b00000010, 0b00001000];
    assert_eq!(decode(&bytes), (vec![(2, 2), (33, 33), (323, 323)], bytes.len()));
    assert_eq!(decode(&[0]), (Vec::new(), 1));
    assert_eq!(decode(&[0b00001101, 0b00000011, 0b00110001]), (vec![(0, 17)], 3));
}

/// The examples of section 5.3.4.
#[test]
fn the_url_templates_of_the_standard_expand() {
    let foo_bar = |op: u8| {
        let mut template = vec![10];
        template.extend_from_slice(b"//foo.bar/");
        template.push(op);
        template
    };
    let digits = |prefix: &[u8], ops: &[u8]| {
        let mut template = vec![prefix.len() as u8];
        template.extend_from_slice(prefix);
        for op in ops {
            template.extend_from_slice(&[*op, 1, b'/']);
        }
        template.push(128);
        template
    };
    let number = |template: &[u8], id: u32| expand_template(template, EntryId::Number(id)).unwrap();
    let bytes = |template: &[u8], id: &[u8]| expand_template(template, EntryId::Bytes(id)).unwrap();
    let mut query = vec![8];
    query.extend_from_slice(b"foo?bar=");
    query.push(128);
    assert_eq!(number(&query, 123), "foo?bar=FC");
    assert_eq!(number(&foo_bar(128), 0), "//foo.bar/00");
    assert_eq!(number(&digits(b"/foo/", &[129, 130]), 478), "/foo/0/F/07F0");
    assert_eq!(number(&digits(b"/foo/", &[129, 130, 131]), 123), "/foo/C/F/_/FC");
    assert_eq!(bytes(&digits(b"foo/", &[129, 130, 131]), b"baz"), "foo/K/N/G/C9GNK");
    assert_eq!(bytes(&digits(b"foo/", &[129, 130, 131]), b"z"), "foo/8/F/_/F8");
    assert_eq!(number(&foo_bar(133), 14_000_000), "//foo.bar/1Z-A");
    assert_eq!(number(&foo_bar(133), 0), "//foo.bar/AA%3D%3D");
    assert_eq!(number(&foo_bar(133), 17_000_000), "//foo.bar/AQNmQA%3D%3D");
    assert_eq!(bytes(&foo_bar(133), &[0xC3, 0xA0, 0x62, 0x63]), "//foo.bar/w6BiYw%3D%3D");
    for bad in [
        &[4, b'f', b'o', b'o', b'/', 150][..],
        &[4, b'f', b'o', b'o', b'/', 0, 128],
        &[10, b'f', b'o', b'o', b'/', 128],
        &[4, b'f', b'o', b'o', 0x85, 128],
    ] {
        assert!(expand_template(bad, EntryId::Number(123)).is_err(), "{bad:?}");
    }
}

/// The table of examples of "Check entry intersection", section 4.3.
#[test]
fn entries_intersect_as_in_the_standard() {
    let set = |points: &[u32]| encode_sparse_bit_set(points);
    let mut body = Vec::new();
    for points in [&[1, 2, 3][..], &[4, 5, 6], &[1, 2, 3], &[1, 2, 3]] {
        body.push(1 << 4);
        body.extend_from_slice(&set(points));
    }
    body.extend_from_slice(&[1 << 1 | 1 << 4, 1, 0, 0, 1]);
    body.extend_from_slice(&set(&[1, 2, 3]));
    for _ in 0..2 {
        body.extend_from_slice(&[1 << 1, 0x82, 0, 0, 0, 0, 0, 1]);
    }
    let map = parse_patch_map(IFT_TABLE, &map_with(7, &body, &[])).unwrap();
    let check = |index: usize, points: &[u32], features: &[Tag]| {
        let target = SubsetTarget::new(points.iter().copied(), features.iter().copied(), Vec::new());
        matching_entries(&map, &target)[index]
    };
    assert!(check(0, &[2], &[]));
    assert!(!check(1, &[2], &[]));
    assert!(check(2, &[2], &[*b"smcp"]));
    assert!(!check(3, &[], &[*b"smcp"]));
    assert!(!check(4, &[5], &[]));
    assert!(!check(5, &[2], &[]));
    assert!(check(6, &[2, 6], &[]));
}

#[test]
fn a_patch_must_carry_the_id_of_the_table_that_lists_it() {
    let inter = font(INTER);
    let fixture = incremental_font(&inter, &[&code_points("a")], &same);
    let other = *b"another font id!";
    let second = patch_map(&other, &[128], &[&[98]], 3, None);
    let file = add_table(&fixture.font, IFTX_TABLE, second);
    let (url, bytes) = fixture.patches[0].clone();
    let maps = read_patch_maps(&file, &WebFontLimits::DEFAULT).unwrap();
    let wrong = vec![(PlannedPatch { url, table: IFTX_TABLE, table_keyed: false }, bytes)];
    assert!(GlyphPatchJob::new(file.clone(), maps, wrong, plain, WebFontLimits::DEFAULT).is_err());
}

#[test]
fn a_glyph_past_the_end_of_the_table_is_ignored() {
    let inter = font(INTER);
    let fixture = incremental_font(&inter, &[&code_points("a")], &same);
    let url = fixture.patches[0].0.clone();
    let patch = glyph_patch(&FIXTURE_ID, &[(*b"glyf", vec![(0xFFFF, vec![1, 2])])], &same);
    let patched = apply(&fixture.font, vec![(url, patch)]).unwrap();
    assert_eq!(outlines(&patched), outlines(&fixture.font));
}

#[test]
fn a_charstrings_index_that_is_not_last_is_refused() {
    let (file, start) = with_index(*b"CFF ", 2);
    let mut table = font_table(&file, b"CFF ").unwrap();
    table.extend_from_slice(b"more");
    let moved = add_table_replacing(&file, *b"CFF ", table);
    let patch = glyph_patch(&FIXTURE_ID, &[(*b"CFF ", vec![(1, vec![1])])], &same);
    let url = expand_template(&[128], EntryId::Number(1)).unwrap();
    assert!(apply(&moved, vec![(url, patch)]).is_err(), "INDEX at {start}");
}

/// `font` with a table replaced.
fn add_table_replacing(font: &[u8], tag: Tag, table: Vec<u8>) -> Vec<u8> {
    let mut tables = font_tables(font);
    tables.retain(|(name, _)| *name != tag);
    tables.push((tag, table));
    let mut references: Vec<(Tag, &[u8])> = tables.iter().map(|(tag, data)| (*tag, data.as_slice())).collect();
    assemble(TRUETYPE, &mut references, &WebFontLimits::DEFAULT).unwrap()
}

#[test]
fn an_id_outside_32_bits_is_refused() {
    let body = [1 << 2, 0xFF, 0xFF, 0xF0];
    assert!(parse_patch_map(IFT_TABLE, &map_with(1, &body, &[])).is_err());
}

#[test]
fn child_entries_combine_as_their_mode_says() {
    let a = encode_sparse_bit_set(&[97]);
    let b = encode_sparse_bit_set(&[98]);
    let mut body = vec![1 << 4];
    body.extend_from_slice(&a);
    body.push(1 << 4);
    body.extend_from_slice(&b);
    // Conjunctive and disjunctive parents of entries 0 and 1, with no code points of their own.
    body.extend_from_slice(&[1 << 1, 0x82, 0, 0, 0, 0, 0, 1]);
    body.extend_from_slice(&[1 << 1, 0x02, 0, 0, 0, 0, 0, 1]);
    let table = map_with(4, &body, &[]);
    let id = |number: u32| expand_template(&[128], EntryId::Number(number)).unwrap();
    assert_eq!(urls(&table, &[97]), [id(1), id(4)]);
    assert_eq!(urls(&table, &[97, 98]), [id(1), id(2), id(3), id(4)]);
}

#[test]
fn a_child_must_come_before_its_parent() {
    let body = [1 << 1, 0x01, 0, 0, 0];
    assert!(parse_patch_map(IFT_TABLE, &map_with(1, &body, &[])).is_err());
}

#[test]
fn features_and_design_space_narrow_an_entry() {
    let mut body = vec![1 << 0, 1];
    body.extend_from_slice(b"smcp");
    body.extend_from_slice(&[0, 1]);
    body.extend_from_slice(b"wght");
    body.extend_from_slice(&(400i32 << 16).to_be_bytes());
    body.extend_from_slice(&(700i32 << 16).to_be_bytes());
    let map = |target: &SubsetTarget| {
        let maps = [parse_patch_map(IFT_TABLE, &map_with(1, &body, &[])).unwrap()];
        planned(&maps, target).len()
    };
    let axis = |first: i32, last: i32| vec![(*b"wght", first << 16, last << 16)];
    assert_eq!(map(&SubsetTarget::new([], [*b"smcp"], axis(500, 600))), 1);
    assert_eq!(map(&SubsetTarget::new([], [*b"liga"], axis(500, 600))), 0, "not that feature");
    assert_eq!(map(&SubsetTarget::new([], [*b"smcp"], axis(800, 900))), 0, "outside the range");
    assert_eq!(map(&SubsetTarget::new([], [*b"smcp"], Vec::new())), 0, "no design space");
}

#[test]
fn an_ignored_entry_is_not_loaded_and_still_counts_for_its_id() {
    let table = map_with(2, &[1 << 6, 0], &[]);
    let id = expand_template(&[128], EntryId::Number(2)).unwrap();
    assert_eq!(urls(&table, &[97]), [id]);
}

#[test]
fn a_font_with_a_table_keyed_entry_is_read() {
    let file = add_table(&font(INTER), IFT_TABLE, patch_map(&FIXTURE_ID, &[128], &[&[97]], 2, None));
    let maps = read_patch_maps(&file, &WebFontLimits::DEFAULT).unwrap();
    assert!(maps[0].needs_table_keyed_patch());
}

#[test]
fn both_maps_must_have_different_ids() {
    let inter = font(INTER);
    let map = patch_map(&FIXTURE_ID, &[128], &[&[97]], 3, None);
    let mut tables = font_tables(&inter);
    tables.push((IFT_TABLE, map.clone()));
    tables.push((IFTX_TABLE, map));
    let mut references: Vec<(Tag, &[u8])> = tables.iter().map(|(tag, data)| (*tag, data.as_slice())).collect();
    let file = assemble(TRUETYPE, &mut references, &WebFontLimits::DEFAULT).unwrap();
    assert!(read_patch_maps(&file, &WebFontLimits::DEFAULT).is_err());
}

#[test]
fn a_font_without_a_map_is_not_incremental() {
    assert!(read_patch_maps(&font(INTER), &WebFontLimits::DEFAULT).unwrap().is_empty());
}

#[test]
fn a_patch_brings_back_its_glyphs_and_leaves_the_others() {
    let inter = font(INTER);
    let fixture = incremental_font(&inter, &[&code_points("abc"), &code_points("xyz")], &same);
    let before = outlines(&fixture.font);
    let original = outlines(&inter);
    let (a, x) = (glyph_of(&inter, 'a'), glyph_of(&inter, 'x'));
    assert_ne!(before[a], original[a], "the glyph was taken out");
    let patched = apply(&fixture.font, vec![fixture.patches[0].clone()]).unwrap();
    let after = outlines(&patched);
    assert_eq!(after[a], original[a]);
    assert_eq!(after[x], before[x], "the glyph of the other patch is still out");
    let maps = read_patch_maps(&patched, &WebFontLimits::DEFAULT).unwrap();
    let target = SubsetTarget::new(code_points("ax"), DEFAULT_FEATURES.iter().copied(), Vec::new());
    assert_eq!(planned(&maps, &target), [fixture.patches[1].0.clone()], "applied");
    let done = apply(&patched, vec![fixture.patches[1].clone()]).unwrap();
    assert_eq!(outlines(&done), original, "every glyph is back");
    let maps = read_patch_maps(&done, &WebFontLimits::DEFAULT).unwrap();
    assert!(planned(&maps, &target).is_empty());
}

#[test]
fn patches_apply_as_a_batch() {
    let inter = font(INTER);
    let fixture = incremental_font(&inter, &[&code_points("abc"), &code_points("xyz")], &same);
    let patched = apply(&fixture.font, fixture.patches.clone()).unwrap();
    assert_eq!(outlines(&patched), outlines(&inter));
}

#[test]
fn the_result_passes_the_sanitizer_with_its_map() {
    let inter = font(INTER);
    let fixture = incremental_font(&inter, &[&code_points("abc")], &same);
    let options = SanitizeOptions { keep_patch_maps: true, ..Default::default() };
    let clean = sanitize(&fixture.font, &options).unwrap();
    assert!(font_table(&clean, &IFT_TABLE).is_some(), "the map is kept when asked for");
    let patched = apply(&clean, fixture.patches.clone()).unwrap();
    let clean = sanitize(&patched, &options).unwrap();
    assert_eq!(outlines(&clean)[glyph_of(&inter, 'a')], outlines(&inter)[glyph_of(&inter, 'a')]);
    let dropped = sanitize(&fixture.font, &SanitizeOptions::default()).unwrap();
    assert!(font_table(&dropped, &IFT_TABLE).is_none(), "and dropped by default");
}

#[test]
fn working_in_small_steps_gives_the_same_font() {
    let inter = font(INTER);
    let fixture = incremental_font(&inter, &[&code_points("abcdefgh")], &same);
    let whole = apply(&fixture.font, fixture.patches.clone()).unwrap();
    let maps = read_patch_maps(&fixture.font, &WebFontLimits::DEFAULT).unwrap();
    let mut job =
        GlyphPatchJob::new(fixture.font.clone(), maps, listed(fixture.patches.clone()), plain, WebFontLimits::DEFAULT)
            .unwrap();
    let mut steps = 0;
    let stepped = loop {
        steps += 1;
        if let Some(font) = job.step(512).unwrap() {
            break font;
        }
    };
    assert!(steps > 10, "{steps}");
    assert_eq!(stepped, whole);
}

#[test]
fn variation_data_comes_back_too() {
    let variable = font(VARIABLE);
    let fixture = incremental_font(&variable, &[&code_points("ab")], &same);
    let patched = apply(&fixture.font, fixture.patches.clone()).unwrap();
    let per_glyph = |font: &[u8]| {
        let gvar = font_table(font, b"gvar").unwrap();
        let (long, data) = (gvar.u16_at(14).unwrap() & 1 != 0, gvar.u32_at(16).unwrap() as usize);
        let at = |glyph: usize| {
            data + if long {
                gvar.u32_at(20 + glyph * 4).unwrap() as usize
            } else {
                gvar.u16_at(20 + glyph * 2).unwrap() as usize * 2
            }
        };
        let glyph = glyph_of(font, 'a');
        gvar[at(glyph)..at(glyph + 1)].to_vec()
    };
    let (got, expected) = (per_glyph(&patched), per_glyph(&variable));
    assert!(!expected.is_empty());
    assert_eq!(got[..expected.len()], expected[..], "padding to two bytes may follow");
    assert!(per_glyph(&fixture.font).is_empty(), "it was taken out");
    let options = SanitizeOptions { keep_patch_maps: true, ..Default::default() };
    assert!(font_table(&sanitize(&patched, &options).unwrap(), b"gvar").is_some(), "the table still validates");
}

/// A font with a small `CFF ` or `CFF2` table whose INDEX holds three objects.
fn with_index(tag: Tag, count_size: usize) -> (Vec<u8>, usize) {
    let inter = font(INTER);
    let mut table = vec![1, 0, 4, 1];
    let start = table.len();
    table.extend_from_slice(&3u32.to_be_bytes()[4 - count_size..]);
    table.push(1);
    table.extend_from_slice(&[1, 3, 4, 7]);
    table.extend_from_slice(b"aabccc");
    let flag = if count_size == 2 { 1 } else { 2 };
    let mut tables = font_tables(&inter);
    tables.push((tag, table));
    tables.push((IFT_TABLE, patch_map(&FIXTURE_ID, &[128], &[&[97]], 3, Some((flag, start as u32)))));
    let mut references: Vec<(Tag, &[u8])> = tables.iter().map(|(tag, data)| (*tag, data.as_slice())).collect();
    (assemble(TRUETYPE, &mut references, &WebFontLimits::DEFAULT).unwrap(), start)
}

#[test]
fn a_charstrings_index_is_written_again_with_a_wider_offset_when_it_must() {
    for (tag, count_size) in [(*b"CFF ", 2), (*b"CFF2", 4)] {
        let (file, start) = with_index(tag, count_size);
        let big = vec![b'z'; 300];
        let patch = glyph_patch(&FIXTURE_ID, &[(tag, vec![(1, big.clone())])], &same);
        let url = expand_template(&[128], EntryId::Number(1)).unwrap();
        let patched = apply(&file, vec![(url, patch)]).unwrap();
        let table = font_table(&patched, &tag).unwrap();
        assert_eq!(table[..start], [1, 0, 4, 1], "what comes before the INDEX stays");
        assert_eq!(table[start + count_size], 2, "two-byte offsets");
        let offsets = start + count_size + 1;
        let offset = |index: usize| table.u16_at(offsets + index * 2).unwrap() as usize;
        assert_eq!([offset(0), offset(1), offset(2), offset(3)], [1, 3, 303, 306]);
        let data = offsets + 8 - 1;
        assert_eq!(table[data + 1..data + 3], *b"aa");
        assert_eq!(table[data + 3..data + 303], big[..]);
        assert_eq!(table[data + 303..data + 306], *b"ccc");
    }
}

#[test]
fn a_patch_for_another_font_or_with_bad_structure_is_refused() {
    let inter = font(INTER);
    let fixture = incremental_font(&inter, &[&code_points("a")], &same);
    let (url, good) = fixture.patches[0].clone();
    let refused = |patch: Vec<u8>| assert!(apply(&fixture.font, vec![(url.clone(), patch)]).is_err());
    let mut other = good.clone();
    other[9] ^= 1;
    refused(other);
    let mut wrong = good.clone();
    wrong[0] = b'x';
    refused(wrong);
    refused(good[..20].to_vec());
    let mut short = good.clone();
    short[25..29].copy_from_slice(&1u32.to_be_bytes());
    refused(short);
    let id = FIXTURE_ID;
    let glyph = |id_value: u16| (id_value, vec![0u8; 2]);
    refused(glyph_patch(&id, &[(*b"glyf", vec![glyph(5), glyph(5)])], &same));
    refused(glyph_patch(&id, &[(*b"glyf", vec![glyph(5), glyph(4)])], &same));
    refused(glyph_patch(&id, &[(*b"gvar", vec![glyph(1)])], &same));
    let mut declared = glyph_patch(&id, &[(*b"glyf", vec![glyph(1)])], &same);
    let body = 29;
    // The first data offset, moved past the end of the patch.
    declared[body + 5 + 2 + 4..body + 5 + 2 + 8].copy_from_slice(&u32::MAX.to_be_bytes());
    refused(declared);
}

#[test]
fn tables_a_patch_may_not_touch_are_ignored() {
    let inter = font(INTER);
    let fixture = incremental_font(&inter, &[&code_points("a")], &same);
    let patch = glyph_patch(&FIXTURE_ID, &[(*b"cmap", vec![(1, vec![1, 2, 3])])], &same);
    let patched = apply(&fixture.font, vec![(fixture.patches[0].0.clone(), patch)]).unwrap();
    assert_eq!(font_table(&patched, b"cmap"), font_table(&fixture.font, b"cmap"));
}

#[test]
fn a_short_loca_that_would_overflow_is_refused() {
    let inter = font(INTER);
    let mut tables = font_tables(&inter);
    let count = tables.iter().find(|(tag, _)| tag == b"maxp").unwrap().1.u16_at(4).unwrap() as usize;
    for (tag, data) in &mut tables {
        match &*tag {
            b"head" => data[50..52].fill(0),
            b"glyf" => data.clear(),
            b"loca" => *data = vec![0; (count + 1) * 2],
            _ => {}
        }
    }
    tables.push((IFT_TABLE, patch_map(&FIXTURE_ID, &[128], &[&[97]], 3, None)));
    let mut references: Vec<(Tag, &[u8])> = tables.iter().map(|(tag, data)| (*tag, data.as_slice())).collect();
    let file = assemble(TRUETYPE, &mut references, &WebFontLimits::DEFAULT).unwrap();
    let patch = glyph_patch(&FIXTURE_ID, &[(*b"glyf", vec![(1, vec![0; 0x2_0000])])], &same);
    let url = expand_template(&[128], EntryId::Number(1)).unwrap();
    assert!(apply(&file, vec![(url, patch)]).is_err());
}

/// A small random generator, so that a failure can be repeated.
fn random(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

#[test]
fn corrupt_maps_and_patches_never_panic() {
    let inter = font(INTER);
    let fixture = incremental_font(&inter, &[&code_points("abc"), &code_points("xyz")], &same);
    let map = font_table(&fixture.font, &IFT_TABLE).unwrap();
    let (url, patch) = fixture.patches[0].clone();
    let mut state = 0x1234_5678_9ABC_DEF1u64;
    let target = SubsetTarget::new(code_points("abcxyz"), DEFAULT_FEATURES.iter().copied(), Vec::new());
    for _ in 0..3000 {
        let mut bytes = map.clone();
        for _ in 0..1 + random(&mut state) % 4 {
            let at = random(&mut state) as usize % bytes.len();
            bytes[at] = random(&mut state) as u8;
        }
        if random(&mut state) % 4 == 0 {
            bytes.truncate(random(&mut state) as usize % bytes.len());
        }
        if let Ok(parsed) = parse_patch_map(IFT_TABLE, &bytes) {
            let _ = plan_patches(&[parsed], &target, |_| false);
        }
    }
    for _ in 0..300 {
        let mut bytes = patch.clone();
        for _ in 0..1 + random(&mut state) % 6 {
            // Mostly the structure at the start of the patch, past the compatibility id.
            let span = if random(&mut state) % 4 == 0 { bytes.len() } else { bytes.len().min(160) };
            let at = 25 + random(&mut state) as usize % (span - 25);
            bytes[at] = random(&mut state) as u8;
        }
        let _ = apply(&fixture.font, vec![(url.clone(), bytes)]);
    }
}

// --- table-keyed patches ---------------------------------------------------------------------

/// A stand-in for a Brotli decoder with a dictionary: the dictionary, then the stream after its
/// first byte (the byte of WBITS). It shows that a table patch is decoded with the table of the
/// font as its dictionary; real streams are decoded in the web font crate.
struct DictionaryEcho {
    output: Vec<u8>,
    at: usize,
    started: bool,
}

impl IBrotliDecoder for DictionaryEcho {
    fn decompress(&mut self, input: &[u8], in_at: &mut usize, output: &mut [u8], out_at: &mut usize) -> BrotliStatus {
        if !self.started {
            self.output.extend_from_slice(&input[*in_at + 1..]);
            *in_at = input.len();
            self.started = true;
        }
        let count = (self.output.len() - self.at).min(output.len() - *out_at);
        output[*out_at..*out_at + count].copy_from_slice(&self.output[self.at..self.at + count]);
        self.at += count;
        *out_at += count;
        if self.at == self.output.len() {
            BrotliStatus::Finished
        } else {
            BrotliStatus::NeedsMoreOutput
        }
    }
}

fn echo(dictionary: &[u8]) -> Box<dyn IBrotliDecoder> {
    Box::new(DictionaryEcho { output: dictionary.to_vec(), at: 0, started: false })
}

/// WBITS 16 (a window of 65,520 bytes) and WBITS 24 (16 MiB less 16), as the first byte of a stream.
const WINDOW_16: u8 = 0b0;
const WINDOW_24: u8 = 0b1111;

/// The decoder of streams decoded alone in these tests: the stream after its first byte.
fn unwrapped() -> Box<dyn IBrotliDecoder> {
    echo(&[])
}

fn table_keyed(url: &str) -> PlannedPatch {
    PlannedPatch { url: url.to_string(), table: IFT_TABLE, table_keyed: true }
}

/// Inter with a map of one full-invalidation entry, and that map.
fn table_keyed_font() -> Vec<u8> {
    add_table(&font(INTER), IFT_TABLE, patch_map(&FIXTURE_ID, &[128], &[&[97]], 1, None))
}

fn apply_table_patch(font: &[u8], patch: Vec<u8>) -> Result<Vec<u8>, FontDecodeError> {
    let maps = read_patch_maps(font, &WebFontLimits::DEFAULT)?;
    let mut job =
        PatchJob::new(font.to_vec(), maps, vec![(table_keyed("1"), patch)], unwrapped, echo, WebFontLimits::DEFAULT)?;
    loop {
        if let Some(font) = job.step(97)? {
            return Ok(font);
        }
    }
}

#[test]
fn the_window_of_a_stream_is_read_from_its_first_bits() {
    assert_eq!(stream_window_bits(&[0b0]), Some(16));
    assert_eq!(stream_window_bits(&[0b1011]), Some(22), "1, then 5: 17 + 5");
    assert_eq!(stream_window_bits(&[WINDOW_24]), Some(24));
    assert_eq!(stream_window_bits(&[0b0000_0001]), Some(17), "1, 000, 000");
    assert_eq!(stream_window_bits(&[0b0010_0001]), Some(10), "1, 000, 010");
    assert_eq!(stream_window_bits(&[0b0111_0001]), Some(15));
    assert_eq!(stream_window_bits(&[0b0001_0001]), None, "1, 000, 001: the large window");
    assert_eq!(stream_window_bits(&[]), None);
    assert_eq!(stream_window(&[0b0]), Some(65_520));
    assert_eq!(stream_window_bits(&crate::woff2::testing::dictionary_brotli(22, 0, &[])), Some(22));
    assert_eq!(stream_window_bits(&crate::woff2::testing::stored_brotli(b"x")), Some(16));
}

#[test]
fn invalidating_entries_are_planned_alone_full_then_partial_then_glyph_keyed() {
    // The first entry is glyph-keyed, the second partial invalidation, the third full.
    let map = patch_map_with_formats(&FIXTURE_ID, &[128], &[&[97], &[97], &[97]], 3, &[None, Some(2), Some(1)], None);
    let file = add_table(&font(INTER), IFT_TABLE, map);
    let maps = read_patch_maps(&file, &WebFontLimits::DEFAULT).unwrap();
    let target = SubsetTarget::new([97], [], Vec::new());
    let url = |index: u32| expand_template(&[128], EntryId::Number(index)).unwrap();
    let plan = plan_patches(&maps, &target, |_| false).unwrap();
    assert_eq!(plan.apply, [PlannedPatch { url: url(3), table: IFT_TABLE, table_keyed: true }], "full invalidation first");
    let plan = plan_patches(&maps, &target, |applied| applied == url(3)).unwrap();
    assert_eq!(plan.apply, [PlannedPatch { url: url(2), table: IFT_TABLE, table_keyed: true }], "then partial");
    let plan = plan_patches(&maps, &target, |applied| applied == url(3) || applied == url(2)).unwrap();
    assert_eq!(plan.apply, [PlannedPatch { url: url(1), table: IFT_TABLE, table_keyed: false }], "then glyph-keyed");
}

#[test]
fn a_table_patch_is_decoded_with_the_table_of_the_font_as_its_dictionary() {
    let base = table_keyed_font();
    let post = font_table(&base, b"post").unwrap();
    let mut stream = vec![WINDOW_24];
    stream.extend_from_slice(b"+more");
    let patch = table_patch(&FIXTURE_ID, &[(*b"post", 0, (post.len() + 5) as u32, stream)]);
    let patched = apply_table_patch(&base, patch).unwrap();
    let mut expected = post.clone();
    expected.extend_from_slice(b"+more");
    assert_eq!(font_table(&patched, b"post").unwrap(), expected);
    assert_eq!(font_table(&patched, b"glyf"), font_table(&base, b"glyf"), "what the patch does not name stays");
}

#[test]
fn a_replaced_table_has_no_dictionary_and_a_new_table_is_added() {
    let base = table_keyed_font();
    let mut stream = vec![WINDOW_16];
    stream.extend_from_slice(b"new name");
    let patch = table_patch(
        &FIXTURE_ID,
        &[(*b"name", REPLACE_TABLE, 8, stream.clone()), (*b"Zzzz", REPLACE_TABLE, 8, stream)],
    );
    let patched = apply_table_patch(&base, patch).unwrap();
    assert_eq!(font_table(&patched, b"name").unwrap(), b"new name");
    assert_eq!(font_table(&patched, b"Zzzz").unwrap(), b"new name");
}

#[test]
fn a_dropped_table_is_removed_and_its_stream_is_not_read() {
    let base = table_keyed_font();
    let patch = table_patch(&FIXTURE_ID, &[(*b"post", DROP_TABLE, 0, Vec::new())]);
    let patched = apply_table_patch(&base, patch).unwrap();
    assert!(font_table(&patched, b"post").is_none());
    assert!(font_table(&patched, b"glyf").is_some());
}

#[test]
fn a_patch_whose_dictionary_and_output_exceed_the_window_is_refused_before_decoding() {
    let base = table_keyed_font();
    let glyf = font_table(&base, b"glyf").unwrap();
    assert!(glyf.len() > 65_520, "the fixture's glyf is larger than a window of 16 bits");
    let patch = table_patch(&FIXTURE_ID, &[(*b"glyf", 0, glyf.len() as u32, vec![WINDOW_16, 0])]);
    assert!(matches!(apply_table_patch(&base, patch), Err(FontDecodeError::Unsupported(_))));
    // The same patch with a window of 24 bits fits.
    let patch = table_patch(&FIXTURE_ID, &[(*b"glyf", 0, glyf.len() as u32 + 1, vec![WINDOW_24, 0])]);
    assert!(apply_table_patch(&base, patch).is_ok());
    // A stream of the large-window format is refused when it has a dictionary.
    let patch = table_patch(&FIXTURE_ID, &[(*b"post", 0, 1000, vec![0b0001_0001, 0])]);
    assert!(matches!(apply_table_patch(&base, patch), Err(FontDecodeError::Unsupported(_))));
    // A stream decoded alone has no dictionary to fit.
    let patch = table_patch(&FIXTURE_ID, &[(*b"glyf", REPLACE_TABLE, 2, vec![WINDOW_16, 0])]);
    assert!(apply_table_patch(&base, patch).is_ok());
}

#[test]
fn table_patches_are_checked_before_they_are_decoded() {
    let base = table_keyed_font();
    let other_font = *b"another font!!!!";
    let patch = table_patch(&other_font, &[(*b"name", REPLACE_TABLE, 4, vec![WINDOW_16])]);
    assert!(matches!(apply_table_patch(&base, patch), Err(FontDecodeError::Malformed(_))), "another font's patch");
    let twice = table_patch(
        &FIXTURE_ID,
        &[(*b"name", REPLACE_TABLE, 4, vec![WINDOW_16]), (*b"name", DROP_TABLE, 0, Vec::new())],
    );
    assert!(matches!(apply_table_patch(&base, twice), Err(FontDecodeError::Malformed(_))), "a table twice");
    let long = table_patch(&FIXTURE_ID, &[(*b"name", REPLACE_TABLE, 2, vec![WINDOW_16, 1, 2, 3])]);
    assert!(matches!(apply_table_patch(&base, long), Err(FontDecodeError::LimitExceeded(_))), "longer than its limit");
    let mut cut = table_patch(&FIXTURE_ID, &[(*b"name", REPLACE_TABLE, 4, vec![WINDOW_16])]);
    cut.truncate(28);
    assert!(apply_table_patch(&base, cut).is_err(), "cut short");
    let glyph = glyph_patch(&FIXTURE_ID, &[], &same);
    assert!(matches!(apply_table_patch(&base, glyph), Err(FontDecodeError::Unsupported(_))), "a glyph-keyed patch");
}

#[test]
fn a_table_keyed_patch_is_applied_alone() {
    let base = table_keyed_font();
    let maps = read_patch_maps(&base, &WebFontLimits::DEFAULT).unwrap();
    let patch = table_patch(&FIXTURE_ID, &[(*b"post", DROP_TABLE, 0, Vec::new())]);
    let two = vec![(table_keyed("1"), patch.clone()), (table_keyed("2"), patch)];
    assert!(PatchJob::new(base, maps, two, plain, echo, WebFontLimits::DEFAULT).is_err());
}

#[test]
fn the_maps_of_the_patched_font_are_read_again() {
    let base = table_keyed_font();
    // The patch replaces the map with one of a new id whose entry is glyph-keyed.
    let new_id = *b"after the patch!";
    let new_map = patch_map(&new_id, &[128], &[&[98]], 3, None);
    let mut stream = vec![WINDOW_16];
    stream.extend_from_slice(&new_map);
    let patch = table_patch(&FIXTURE_ID, &[(IFT_TABLE, REPLACE_TABLE, new_map.len() as u32, stream)]);
    let patched = apply_table_patch(&base, patch).unwrap();
    assert_eq!(font_table(&patched, &IFT_TABLE).unwrap(), new_map);
    let maps = read_patch_maps(&patched, &WebFontLimits::DEFAULT).unwrap();
    assert_eq!(maps[0].compatibility_id(), &new_id);
    let plan = plan_patches(&maps, &SubsetTarget::new([98], [], Vec::new()), |_| false).unwrap();
    assert_eq!(plan.apply.len(), 1);
    assert!(!plan.apply[0].table_keyed, "what the new map plans is glyph-keyed");
}
