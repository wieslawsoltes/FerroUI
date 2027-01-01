//! What is drawn again when the items of a list change places: every pixel whose picture is another one, and not the items
//! between those that moved.

use super::super::child_order::ChildOrder;
use super::super::{
    BatchQueue, IServerObject, ReadbackIndices, ServerCompositionDrawListVisual, ServerObjectId, VisualReadback,
};
use super::*;
use crate::media::BoxShadows;
use crate::drawing::RenderDataStream;
use crate::item_runs::{write_item, ItemRuns, ToldItem};
use crate::transport::{BatchStreamData, BatchStreamWriter};
use crate::CompositionOptions;
use std::sync::Arc;
use std::time::Duration;

/// The width and the height of the picture of a test.
const SIDE: usize = 48;

/// An element of a test that draws, and clips the elements in it when `clips`, or a child visual among them.
#[derive(Clone, Debug)]
struct Tile {
    /// The number of its drawing. The drawings of its parts have the numbers after it.
    id: u32,
    at: (i32, i32),
    size: (i32, i32),
    clips: bool,
    fills: bool,
    visible: bool,
    parts: Vec<((i32, i32), (i32, i32))>,
    is_child_visual: bool,
}

impl Tile {
    fn bounds(&self) -> LtrbRect {
        let ((x, y), (width, height)) = (self.at, self.size);
        LtrbRect::new(x.into(), y.into(), (x + width).into(), (y + height).into())
    }
}

/// An item as the UI thread has it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Item {
    /// The number of its drawing, or of its element where it draws nothing.
    id: u32,
    draws: bool,
    offset: (i32, i32),
    size: (i32, i32),
    clips: bool,
    visible: bool,
    below: u32,
}

/// An item with the drawing it has on the server.
struct ToldAs {
    item: Item,
    drawing: Option<ServerObjectId>,
}

impl ScopedItem for ToldAs {
    fn below(&self) -> u32 {
        self.item.below
    }

    fn scope(&self) -> u32 {
        unreachable!("the server finds the scopes itself")
    }
}

impl ToldItem for ToldAs {
    fn drawing(&self) -> Option<ServerObjectId> {
        self.drawing
    }

    fn place(&self) -> (f64, f64) {
        (f64::from(self.item.offset.0), f64::from(self.item.offset.1))
    }

    fn own_clip(&self) -> Option<ItemClip> {
        let size = (f64::from(self.item.size.0), f64::from(self.item.size.1));
        self.item.clips.then_some(ItemClip { size, corners: CornerRadius::default() })
    }

    fn is_shown(&self) -> bool {
        self.item.visible
    }
}

impl Item {
    /// What the server is told of the item, which was `old`.
    fn changes(&self, old: &Item, is_redrawn: bool) -> u8 {
        let bit = |is_other: bool, bit: u8| if is_other { bit } else { 0 };
        bit(self.draws != old.draws, DRAW_ITEM_CONTENT)
            | bit(is_redrawn, DRAW_ITEM_REDRAWN)
            | bit(self.offset != old.offset, DRAW_ITEM_OFFSET)
            | bit((self.clips, self.size) != (old.clips, old.size), DRAW_ITEM_CLIP)
            | bit(self.visible != old.visible, DRAW_ITEM_VISIBLE)
            | bit(self.below != old.below, DRAW_ITEM_BELOW)
    }
}

/// The items of `tiles` and the positions of the child visuals.
fn list(tiles: &[Tile]) -> (Vec<Item>, Vec<u32>) {
    let (mut items, mut positions) = (Vec::new(), Vec::new());
    for tile in tiles {
        if tile.is_child_visual {
            positions.push(items.len() as u32);
            continue;
        }
        let below = if tile.clips { tile.parts.len() as u32 } else { 0 };
        if tile.fills || tile.clips {
            let Tile { id, at, size, fills, clips, visible, .. } = *tile;
            items.push(Item { id, draws: fills, offset: at, size, clips, visible, below });
        }
        for (part, &((x, y), size)) in tile.parts.iter().enumerate() {
            let offset = if tile.clips { (x, y) } else { (tile.at.0 + x, tile.at.1 + y) };
            let (id, visible) = (tile.id + 1 + part as u32, tile.visible);
            items.push(Item { id, draws: true, offset, size, clips: false, visible, below: 0 });
        }
    }
    (items, positions)
}

/// For each pixel the drawings that cover it, from the lowest.
fn picture(tiles: &[Tile]) -> Vec<Vec<u32>> {
    let mut pixels = vec![Vec::new(); SIDE * SIDE];
    let mut draw = |id: u32, (x, y): (i32, i32), size: (i32, i32), clip: Option<((i32, i32), (i32, i32))>| {
        let (at, within) = clip.unwrap_or(((0, 0), (SIDE as i32, SIDE as i32)));
        for y in y.max(at.1).max(0)..(y + size.1).min(at.1 + within.1).min(SIDE as i32) {
            for x in x.max(at.0).max(0)..(x + size.0).min(at.0 + within.0).min(SIDE as i32) {
                pixels[y as usize * SIDE + x as usize].push(id);
            }
        }
    };
    for tile in tiles.iter().filter(|tile| tile.visible) {
        if tile.fills || tile.is_child_visual {
            draw(tile.id, tile.at, tile.size, None);
        }
        for (part, ((x, y), size)) in tile.parts.iter().enumerate() {
            let clip = tile.clips.then_some((tile.at, tile.size));
            draw(tile.id + 1 + part as u32, (tile.at.0 + x, tile.at.1 + y), *size, clip);
        }
    }
    pixels
}

struct Scene {
    compositor: Rc<ServerCompositor>,
    visual: Rc<ServerCompositionVisual>,
    items: ServerDrawItems,
}

impl Scene {
    fn new() -> Scene {
        let compositor = ServerCompositor::new(
            None,
            CompositionOptions::default(),
            Arc::new(BatchQueue::default()),
            Arc::new(ReadbackIndices::new()),
            Rc::new(|| Duration::ZERO),
        );
        let visual = ServerCompositionVisual::new(
            &compositor,
            None,
            Arc::new(VisualReadback::new()),
            Box::new(ServerCompositionDrawListVisual::new()),
        );
        Scene { compositor, visual, items: ServerDrawItems::default() }
    }

    /// The drawing `id`, a rectangle of `size`.
    fn drawing(&self, id: u32, size: (i32, i32)) -> ServerObjectId {
        let object = ServerObjectId(id + 100);
        if self.compositor.get::<ServerCompositionRenderData>(object).is_none() {
            let drawing = ServerCompositionRenderData::new(&self.compositor);
            let mut stream = RenderDataStream::new();
            let rect = Rect::new(0.0, 0.0, f64::from(size.0), f64::from(size.1));
            stream.draw_rectangle(None, None, None, RoundedRect::from_rect(rect), &BoxShadows::default());
            let mut data = BatchStreamData::new();
            stream.serialize_to(&mut BatchStreamWriter::new(&mut data));
            drawing.deserialize_changes_core(&mut BatchStreamReader::new(&mut data), Duration::ZERO);
            self.compositor.insert_object(object, drawing);
        }
        object
    }

    /// [`apply`](Self::apply), and the rectangles that are drawn again in the frame after it.
    fn send(&self, before: &[Item], now: &[Item], positions: &[u32], around: usize, redrawn: &[u32]) -> Vec<LtrbRect> {
        self.apply(before, now, positions, around, redrawn);
        self.settle(&[], &[]);
        self.drain(&[])
    }

    /// The end of a batch in which the child visuals are those of `now` and were those of `before`, and the bounds of the child visuals that are drawn
    /// again themselves.
    fn settle(&self, before: &[Tile], now: &[Tile]) -> Vec<LtrbRect> {
        let child_visuals = |tiles: &[Tile]| -> Vec<Tile> { tiles.iter().filter(|tile| tile.is_child_visual).cloned().collect() };
        let (before, now) = (child_visuals(before), child_visuals(now));
        let order = ChildOrder::between(0, &before, &now, 0, |tile| tile.id as usize);
        self.items.settle_order(order.as_ref());
        let Some(order) = order else { return Vec::new() };
        let ids = |tiles: &[Tile]| tiles.iter().map(|tile| tile.id).collect::<Vec<u32>>();
        let (ids_before, ids) = (ids(&before), ids(&now));
        // Each that stays is one that was there, in the order there was, and the others are found nowhere.
        let stay: Vec<(u32, u32)> = (0..order.count()).map(|place| order.numbers(place)).collect();
        assert!(stay.iter().all(|(before, now)| ids_before[*before as usize] == ids[*now as usize]));
        assert!(stay.windows(2).all(|two| two[0].0 < two[1].0 && two[0].1 < two[1].1));
        assert_eq!(ids.iter().filter(|id| ids_before.contains(id)).count(), stay.len() + order.moved.len());
        for before in 0..=ids_before.len() as u32 {
            let now = stay.iter().find(|stays| stays.0 == before).map(|stays| stays.1);
            assert_eq!(now, order.number_now(before));
        }
        let left = before.iter().filter(|tile| !ids.contains(&tile.id));
        let came = now.iter().filter(|tile| !ids_before.contains(&tile.id));
        left.chain(came).chain(order.moved.iter().map(|index| &now[*index as usize])).map(Tile::bounds).collect()
    }

    /// The rectangles that are drawn again in the next frame, with the child visuals of `tiles`.
    fn drain(&self, tiles: &[Tile]) -> Vec<LtrbRect> {
        let children: Vec<_> = tiles.iter().filter(|tile| tile.is_child_visual).map(Tile::bounds).collect();
        let mut rects = Vec::new();
        self.items.drain_dirty_rects(&|child| children.get(child).copied(), &mut |rect| rects.push(rect));
        rects
    }

    /// A batch with the items `now` in the place of `before`, as one range that holds every item that is another one and
    /// `around` more of each end.
    fn apply(&self, before: &[Item], now: &[Item], positions: &[u32], around: usize, redrawn: &[u32]) {
        let same = |(old, new): &(&Item, &Item)| old == new;
        let first = before.iter().zip(now).take_while(same).count();
        let last = before.iter().rev().zip(now.iter().rev()).take(before.len().min(now.len()) - first);
        let last = last.take_while(same).count().saturating_sub(around);
        let first = first.saturating_sub(around);

        let mut data = BatchStreamData::new();
        let mut writer = BatchStreamWriter::new(&mut data);
        let mut runs = ItemRuns::of(before.len());
        let place = |item: &Item| before.iter().position(|old| old.id == item.id);
        runs.replace([(first..before.len() - last, now[first..now.len() - last].iter().map(place))]);
        let write = |item: &Item, bits: u8, writer: &mut BatchStreamWriter<'_>| {
            let drawing = item.draws.then(|| self.drawing(item.id, item.size));
            write_item(&ToldAs { item: *item, drawing }, bits, writer);
        };
        runs.write(&mut writer, |new, writer| now[new].iter().for_each(|item| write(item, WHOLE_ITEM, writer)));
        writer.write(1_u8);
        writer.write(positions.len() as u32);
        positions.iter().for_each(|position| writer.write(*position));
        let changes = |(index, item): (usize, &Item)| {
            let bits = item.changes(&before[place(item)?], redrawn.contains(&item.id));
            (bits != 0).then_some((index, bits))
        };
        let updated: Vec<(usize, u8)> = now.iter().enumerate().filter_map(changes).collect();
        writer.write(updated.len() as u32);
        for (index, bits) in updated {
            writer.write(index as u32);
            writer.write(bits);
            write(&now[index], bits, &mut writer);
        }
        self.items.deserialize(&self.visual, &mut BatchStreamReader::new(&mut data));
    }
}

/// Which pixels are in `rects`.
fn covered(rects: &[LtrbRect]) -> Vec<bool> {
    let mut pixels = vec![false; SIDE * SIDE];
    for rect in rects {
        let end = |edge: f64| (edge as usize).min(SIDE);
        for y in end(rect.top)..end(rect.bottom) {
            pixels[y * SIDE..][end(rect.left)..end(rect.right)].fill(true);
        }
    }
    pixels
}

/// Forty tiles in a row of rows, with a fill, a clip and two texts each.
fn wall() -> Vec<Tile> {
    let tile = |index: i32| Tile {
        id: index as u32 * 4,
        at: (index % 8 * 6, index / 8 * 6),
        size: (5, 5),
        clips: true,
        fills: true,
        visible: true,
        parts: vec![((1, 1), (9, 1)), ((1, 3), (2, 1))],
        is_child_visual: false,
    };
    (0..40).map(tile).collect()
}

/// Two neighbours change places, and two others far from them: the batch has one range around both, and only the four are
/// drawn again.
#[test]
fn what_is_between_two_moves_is_not_drawn_again() {
    let scene = Scene::new();
    let mut tiles = wall();
    let (mut before, positions) = list(&tiles);
    scene.send(&[], &before, &positions, 0, &[]);
    let shown = scene.items.items();

    for (one, other) in [(1, 38), (2, 30), (0, 12)] {
        for at in [one, other] {
            // Each takes the place of the other on screen as well.
            let (left, right) = (tiles[at].at, tiles[at + 1].at);
            (tiles[at].at, tiles[at + 1].at) = (right, left);
            tiles.swap(at, at + 1);
        }
        let (now, positions) = list(&tiles);
        let rects = scene.send(&before, &now, &positions, 0, &[]);
        before = now;

        let is_covered = covered(&rects);
        for (index, tile) in tiles.iter().enumerate() {
            let is_moved = [one, one + 1, other, other + 1].contains(&index);
            let pixel = tile.at.1 as usize * SIDE + tile.at.0 as usize;
            assert_eq!(is_moved, is_covered[pixel], "tile {index} of {rects:?}");
        }
        assert!(rects.len() <= 8, "a tile is where it was and where it is: {rects:?}");
        // The items are those there were, in their new order.
        let items = scene.items.items();
        assert!(items.iter().all(|item| shown.iter().any(|shown| Rc::ptr_eq(shown, item))));
    }
}

/// A visual and its holder leave the tree together: the drawing is disposed and the list of the holder still has the item,
/// whose bounds are asked for once more when another item of the list changed.
#[test]
fn the_bounds_of_a_list_with_a_disposed_drawing_are_known() {
    let scene = Scene::new();
    let mut tiles = wall();
    tiles.truncate(2);
    let (before, positions) = list(&tiles);
    scene.send(&[], &before, &positions, 0, &[]);
    let shown = scene.items.bounds();
    scene.items.items().last().and_then(|item| item.data()).expect("a drawing").dispose();
    tiles[0].at.1 += 1;
    let (now, positions) = list(&tiles);
    scene.apply(&before, &now, &positions, 0, &[]);
    assert!(shown.is_some() && scene.items.bounds().is_some());
}

/// One that goes from the start of a list to its end, or back, is all that is drawn again, and one that leaves is as well.
#[test]
fn what_an_item_moves_past_is_not_drawn_again() {
    let scene = Scene::new();
    // Without fills: a clip that nothing is drawn with stays as well.
    let mut tiles: Vec<Tile> = wall().into_iter().map(|tile| Tile { fills: tile.id % 8 == 0, ..tile }).collect();
    let (mut before, positions) = list(&tiles);
    scene.send(&[], &before, &positions, 0, &[]);

    let mut moves = |change: &dyn Fn(&mut Vec<Tile>) -> Tile| {
        let moved = change(&mut tiles);
        let (now, positions) = list(&tiles);
        let rects = scene.send(&before, &now, &positions, 0, &[]);
        before = now;
        for (index, _) in covered(&rects).iter().enumerate().filter(|(_, covered)| **covered) {
            let (x, y) = ((index % SIDE) as i32 - moved.at.0, (index / SIDE) as i32 - moved.at.1);
            assert!((0..5).contains(&x) && (0..5).contains(&y), "{moved:?}: {rects:?}");
        }
        assert!(!rects.is_empty());
    };
    moves(&|tiles| {
        let tile = tiles.remove(0);
        tiles.push(tile.clone());
        tile
    });
    moves(&|tiles| {
        let tile = tiles.remove(38);
        tiles.insert(2, tile.clone());
        tile
    });
    moves(&|tiles| tiles.remove(7));
    moves(&|tiles| tiles.remove(12));
}

/// After any changes of a list, in one batch or several, every pixel whose picture is another one is drawn again.
#[test]
fn every_pixel_that_changed_is_drawn_again() {
    fn next(seed: &mut u64, below: usize) -> usize {
        *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*seed >> 33) as usize % below
    }
    fn tile(seed: &mut u64, id: &mut u32) -> Tile {
        let place = |seed: &mut u64, below| next(seed, below) as i32;
        let parts = (0..next(seed, 4)).map(|_| {
            ((place(seed, 12) - 2, place(seed, 12) - 2), (1 + place(seed, 12), 1 + place(seed, 12)))
        });
        let parts: Vec<_> = parts.collect();
        *id += 8;
        Tile {
            id: *id,
            at: (place(seed, 40) - 3, place(seed, 40) - 3),
            size: (2 + place(seed, 14), 2 + place(seed, 14)),
            clips: next(seed, 2) == 0 && !parts.is_empty(),
            fills: next(seed, 3) != 0,
            visible: next(seed, 8) != 0,
            parts,
            is_child_visual: false,
        }
    }

    let (mut kept, mut drawn_again) = (0, 0);
    for seed in 1..=300u64 {
        let mut seed = seed;
        let mut id = 0;
        let scene = Scene::new();
        let mut tiles: Vec<Tile> = (0..3 + next(&mut seed, 20)).map(|_| tile(&mut seed, &mut id)).collect();
        for _ in 0..next(&mut seed, 3) {
            let at = next(&mut seed, tiles.len());
            let visual = Tile { is_child_visual: true, visible: true, parts: Vec::new(), ..tile(&mut seed, &mut id) };
            tiles.insert(at, visual);
        }
        let (items, positions) = list(&tiles);
        scene.send(&[], &items, &positions, 0, &[]);
        // What the last frame showed, and what was drawn again since.
        let (mut shown, mut redrawn): (Vec<Tile>, Vec<u32>) = (tiles.clone(), Vec::new());
        // The child visuals that came, left or moved among each other since: each is drawn again itself.
        let mut other_children: Vec<LtrbRect> = Vec::new();
        // Tiles that left the list and may come back.
        let mut away: Vec<Tile> = Vec::new();

        for _ in 0..30 {
            let mut new = tiles.clone();
            let mut left = away.clone();
            let mut now_redrawn = Vec::new();
            for _ in 0..1 + next(&mut seed, 3) {
                let (from, to) = (next(&mut seed, new.len()), next(&mut seed, new.len()));
                let is_child_visual = new[from].is_child_visual;
                match next(&mut seed, 12) {
                    0..=2 => {
                        let moved = new.remove(from);
                        new.insert(to, moved);
                    }
                    3 => {
                        let added = tile(&mut seed, &mut id);
                        let is_child_visual = next(&mut seed, 6) == 0;
                        let parts = if is_child_visual { Vec::new() } else { added.parts.clone() };
                        new.insert(from, Tile { is_child_visual, visible: true, parts, ..added });
                    }
                    4 if new.len() > 3 => {
                        let removed = new.remove(from);
                        if !is_child_visual {
                            left.push(removed);
                        }
                    }
                    5 if !left.is_empty() => {
                        let returned = left.remove(next(&mut seed, left.len()));
                        new.insert(from, returned);
                    }
                    6 if !is_child_visual => new[from].at = (next(&mut seed, 40) as i32, next(&mut seed, 40) as i32),
                    7 if !new[from].parts.is_empty() => new[from].clips = !new[from].clips,
                    8 if !is_child_visual => new[from].fills = !new[from].fills,
                    9 if !is_child_visual => now_redrawn.push(new[from].id),
                    10 if !is_child_visual => new[from].visible = !new[from].visible,
                    // Other drawings.
                    11 if !is_child_visual => {
                        id += 8;
                        new[from].id = id;
                    }
                    _ => {}
                }
            }
            let ((before, _), (now, positions)) = (list(&tiles), list(&new));
            let around = next(&mut seed, 4) * next(&mut seed, 3);
            let old_items = scene.items.items();
            scene.apply(&before, &now, &positions, around, &now_redrawn);
            let items = scene.items.items();
            kept += items.iter().filter(|item| old_items.iter().any(|old| Rc::ptr_eq(old, item))).count();
            redrawn.extend(now_redrawn);
            other_children.extend(scene.settle(&tiles, &new));
            (tiles, away) = (new, left);
            // What the list has is what one that is read at once has.
            let fresh = Scene::new();
            fresh.apply(&[], &now, &positions, 0, &[]);
            let bounds = |scene: &Scene| {
                let items = scene.items.items();
                items.iter().map(|item| item.bounds(&items)).collect::<Vec<_>>()
            };
            assert_eq!(bounds(&fresh), bounds(&scene));
            assert_eq!(fresh.items.bounds(), scene.items.bounds());
            // The next batch may come before the frame.
            if next(&mut seed, 3) == 0 {
                continue;
            }

            let rects = scene.drain(&tiles);
            let is_covered = covered(&[rects.as_slice(), &other_children].concat());
            for (index, (old, new)) in picture(&shown).iter().zip(&picture(&tiles)).enumerate() {
                let is_other = old != new || new.iter().any(|id| redrawn.contains(id));
                assert!(!is_other || is_covered[index], "pixel {index}: {old:?} is {new:?}, not in {rects:?}");
                drawn_again += usize::from(!is_other && is_covered[index]);
            }
            other_children.clear();
            shown = tiles.clone();
            redrawn.clear();
        }
    }
    assert!(kept > 50_000, "{kept} items stayed");
    assert!(drawn_again != 0);
}

/// An item and a child visual change places, and neither is another one: what both of them cover is drawn again, and nothing else.
#[test]
fn what_an_item_and_a_child_visual_that_change_places_cover_is_drawn_again() {
    let tile = |id: u32, at, is_child_visual| Tile {
        id,
        at,
        size: (10, 10),
        clips: false,
        fills: true,
        visible: true,
        parts: Vec::new(),
        is_child_visual,
    };
    let (other, item, child) = (tile(1, (30, 30), false), tile(2, (4, 4), false), tile(3, (8, 6), true));
    let both = LtrbRect::new(8.0, 6.0, 14.0, 14.0);
    let orders = [
        // The number of items before the child visual is another one, and the list is the same.
        [vec![&other, &item, &child], vec![&other, &child, &item]],
        [vec![&child, &item, &other], vec![&item, &child, &other]],
        // As many items as before, one of them another one.
        [vec![&other, &child, &item], vec![&item, &child]],
    ];
    for [before, now] in orders.map(|order| order.map(|tiles| tiles.into_iter().cloned().collect::<Vec<Tile>>())) {
        let scene = Scene::new();
        let ((items_before, positions_before), (items, positions)) = (list(&before), list(&now));
        scene.apply(&[], &items_before, &positions_before, 0, &[]);
        scene.settle(&[], &before);
        scene.drain(&before);
        scene.apply(&items_before, &items, &positions, 0, &[]);
        assert!(scene.settle(&before, &now).is_empty());
        let mut rects = scene.drain(&now);
        // The one that is gone.
        rects.retain(|rect| *rect != other.bounds());
        assert_eq!(vec![both], rects, "{before:?} to {now:?}");
        assert!(scene.drain(&now).is_empty());
    }
}

/// A child visual that leaves gives those after it other numbers, and one of them that passes an item in the same batch is found all the same. A second
/// batch before the frame gives them other numbers again.
#[test]
fn a_child_visual_that_passes_an_item_is_known_when_others_come_and_go() {
    let tile = |id: u32, at: i32, is_child_visual| Tile {
        id,
        at: (at, 4),
        size: (6, 6),
        clips: false,
        fills: true,
        visible: true,
        parts: Vec::new(),
        is_child_visual,
    };
    let (first, second, third) = (tile(1, 0, true), tile(2, 20, true), tile(3, 40, true));
    let (item, over) = (tile(4, 23, false), tile(5, 40, false));
    let lists = [
        vec![&first, &over, &item, &second, &third],
        vec![&over, &second, &item, &third],
        vec![&first, &over, &second, &item, &third],
    ]
    .map(|tiles| tiles.into_iter().cloned().collect::<Vec<Tile>>());
    let scene = Scene::new();
    let (mut before, mut before_items) = (Vec::new(), Vec::new());
    for now in lists {
        let (items, positions) = list(&now);
        scene.apply(&before_items, &items, &positions, 0, &[]);
        let drawn_again = scene.settle(&before, &now);
        if before.is_empty() {
            scene.drain(&now);
        } else {
            assert_eq!(vec![first.bounds()], drawn_again);
        }
        (before, before_items) = (now, items);
    }
    assert_eq!(vec![LtrbRect::new(23.0, 4.0, 26.0, 10.0)], scene.drain(&before));
}

/// An item that comes or goes before many child visuals gives each of them another place in the list, and none of them passes an item.
#[test]
fn a_child_visual_with_another_number_of_items_before_it_passes_none_of_those_that_stay() {
    let mut tiles = wall();
    (0..5).for_each(|at| tiles[at * 7 + 3].is_child_visual = true);
    let scene = Scene::new();
    let (mut before, positions) = list(&tiles);
    scene.apply(&[], &before, &positions, 0, &[]);
    scene.settle(&[], &tiles);
    scene.drain(&tiles);
    // The last of them is a child visual.
    for from in [0, 20, 36, 9] {
        let left = tiles.clone();
        let gone = tiles.remove(from).bounds();
        let (now, positions) = list(&tiles);
        scene.apply(&before, &now, &positions, 0, &[]);
        assert_eq!(usize::from(left[from].is_child_visual), scene.settle(&left, &tiles).len());
        before = now;
        for rect in scene.drain(&tiles) {
            assert!(gone.contains_rect(rect), "{rect:?} is drawn again as {gone:?} is gone");
        }
    }
}

/// The runs with the fewest items are taken for moved.
#[test]
fn the_items_that_moved_are_the_fewest_there_can_be() {
    /// The runs of a list whose items come from the places `items`.
    fn runs_of(items: &[Option<usize>]) -> Vec<ItemRun> {
        let mut data = BatchStreamData::new();
        let mut runs = ItemRuns::of(1000);
        // With one before it and one after it that is not next to any of them.
        runs.replace([(0..1000, [Some(999)].into_iter().chain(items.iter().copied()).chain([Some(998)]))]);
        runs.write(&mut BatchStreamWriter::new(&mut data), |_, _| {});
        let runs = read_runs(&mut BatchStreamReader::new(&mut data), |_| {}).1;
        runs[1..runs.len() - 1].to_vec()
    }
    let row = |start: usize, count: usize| (start..start + count).map(Some);
    let find_moved = |runs: &[ItemRun]| find_moved(runs.len(), |index| runs[index].kept().map(|kept| (kept.start, kept.len())));

    assert!(find_moved(&[]).is_empty());
    assert!(find_moved(&runs_of(&[None, Some(0), Some(3), None, Some(4), Some(9)])).is_empty());
    // One item that goes to the start, or to the end, past a run of many.
    let to_start: Vec<_> = row(500, 1).chain(row(3, 300)).collect();
    assert_eq!(vec![true, false], find_moved(&runs_of(&to_start)));
    let to_end: Vec<_> = row(3, 300).chain(row(1, 1)).collect();
    assert_eq!(vec![false, true], find_moved(&runs_of(&to_end)));
    // Two short ones together are more than one that is longer than each of them.
    let two: Vec<_> = row(100, 3).chain(row(10, 2)).chain([None]).chain(row(20, 2)).collect();
    assert_eq!(vec![true, false, true, false], find_moved(&runs_of(&two)));

    // Every order of six: as many as a search over every choice of those that stay finds.
    let mut order = [0, 1, 2, 3, 4, 5];
    fn each(order: &mut [u32; 6], from: usize, visit: &mut dyn FnMut(&[u32; 6])) {
        if from == order.len() {
            return visit(order);
        }
        for at in from..order.len() {
            order.swap(from, at);
            each(order, from + 1, visit);
            order.swap(from, at);
        }
    }
    // With one to three items in each.
    for lengths in (0..3_usize.pow(6)).step_by(61) {
        let length = |run: u32| 1 + lengths / 3_usize.pow(run) % 3;
        each(&mut order, 0, &mut |order| {
            let items: Vec<_> = order.iter().flat_map(|run| row(*run as usize * 10, length(*run))).collect();
            let runs = runs_of(&items);
            assert_eq!(6, runs.len());
            let most = (0..64_u32).filter_map(|stay| {
                let stay: Vec<u32> = (0..6).filter(|at| stay >> at & 1 != 0).map(|at| order[at]).collect();
                let rises = stay.windows(2).all(|two| two[0] < two[1]);
                rises.then(|| stay.iter().map(|run| length(*run)).sum::<usize>())
            });
            let moved = find_moved(&runs);
            let stay: Vec<usize> = (0..6).filter(|at| !moved.get(*at).unwrap_or(&false)).collect();
            assert!(stay.windows(2).all(|two| order[two[0]] < order[two[1]]));
            assert_eq!(most.max(), Some(stay.iter().map(|at| runs[*at].len()).sum()), "{order:?} of {lengths}");
        });
    }
}
