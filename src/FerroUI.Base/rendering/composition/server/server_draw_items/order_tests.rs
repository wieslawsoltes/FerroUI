//! What is drawn again when the items of a list change places: every pixel whose picture is another one, and not the items
//! between those that moved.

use super::super::{
    BatchQueue, IServerObject, ReadbackIndices, ServerCompositionDrawListVisual, ServerObjectId, VisualReadback,
};
use super::*;
use crate::media::BoxShadows;
use crate::rendering::composition::drawing::RenderDataStream;
use crate::rendering::composition::transport::{BatchStreamData, BatchStreamWriter};
use crate::rendering::composition::CompositionOptions;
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

/// The child visuals that are painted before the item `index` of `tiles`.
fn children_before(tiles: &[Tile], index: usize) -> Vec<u32> {
    let children = tiles.iter().filter(|tile| tile.is_child_visual).zip(list(tiles).1);
    let mut before: Vec<u32> =
        children.filter(|(_, position)| *position as usize <= index).map(|(child, _)| child.id).collect();
    before.sort_unstable();
    before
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
        let mut rects = Vec::new();
        self.items.drain_dirty_rects(&mut |rect| rects.push(rect));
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
        let added = &now[first..now.len() - last];
        writer.write(first as u32);
        writer.write((before.len() - first - last) as u32);
        writer.write(added.len() as u32);
        for item in added {
            writer.write_server_object(item.draws.then(|| self.drawing(item.id, item.size)));
            writer.write(f64::from(item.offset.0));
            writer.write(f64::from(item.offset.1));
            writer.write(u8::from(item.clips));
            if item.clips {
                writer.write(f64::from(item.size.0));
                writer.write(f64::from(item.size.1));
            }
            writer.write(match (item.visible, redrawn.contains(&item.id)) {
                (false, _) => 0_u8,
                (true, false) => 1,
                (true, true) => 2,
            });
            writer.write(item.below);
        }
        writer.write(1_u8);
        writer.write(positions.len() as u32);
        positions.iter().for_each(|position| writer.write(*position));
        let updated: Vec<usize> = (0..now.len())
            .filter(|index| !(first..now.len() - last).contains(index) && redrawn.contains(&now[*index].id))
            .collect();
        writer.write(updated.len() as u32);
        for index in updated {
            writer.write(index as u32);
            writer.write(DRAW_ITEM_REDRAWN);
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

/// One that goes from the start of a list to its end, or back, is all that is drawn again, and one that leaves is as well.
#[test]
fn what_an_item_moves_past_is_not_drawn_again() {
    let scene = Scene::new();
    // Without fills: a clip that nothing is drawn with is known by what it cuts.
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
            // An item with the place it had, but with other child visuals before it, is not in the batch.
            let stays = |old: usize, now: usize| children_before(&tiles, old) == children_before(&new, now);
            let same = before.iter().zip(&now).take_while(|(old, new)| old == new).count();
            let same_end = before.iter().rev().zip(now.iter().rev()).take_while(|(old, new)| old == new).count();
            let same_end = same_end.min(before.len().min(now.len()) - same);
            if !(0..same).all(|index| stays(index, index))
                || !(1..=same_end).all(|back| stays(before.len() - back, now.len() - back))
            {
                continue;
            }

            let around = next(&mut seed, 4) * next(&mut seed, 3);
            let old_items = scene.items.items();
            scene.apply(&before, &now, &positions, around, &now_redrawn);
            let items = scene.items.items();
            kept += items.iter().filter(|item| old_items.iter().any(|old| Rc::ptr_eq(old, item))).count();
            redrawn.extend(now_redrawn);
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

            let mut rects = Vec::new();
            scene.items.drain_dirty_rects(&mut |rect| rects.push(rect));
            // What the items have to do with: a child visual that comes, goes or passes another one is not told here, but
            // each item that it passes is.
            let child_visuals = |tiles: &[Tile]| -> Vec<u32> {
                tiles.iter().filter(|tile| tile.is_child_visual).map(|tile| tile.id).collect()
            };
            let (old_children, new_children) = (child_visuals(&shown), child_visuals(&tiles));
            let with = |ids: &[u32], child: Option<u32>| -> Vec<u32> {
                let is_child = |id: &u32| old_children.contains(id) || new_children.contains(id);
                ids.iter().copied().filter(|id| !is_child(id) || Some(*id) == child).collect()
            };
            let (old_picture, new_picture, is_covered) = (picture(&shown), picture(&tiles), covered(&rects));
            for (index, (old, new)) in old_picture.iter().zip(&new_picture).enumerate() {
                let stayed = old.iter().filter(|id| old_children.contains(id) && new.contains(id)).copied();
                let mut with_each = std::iter::once(None).chain(stayed.map(Some));
                let is_other = with_each.any(|child| with(old, child) != with(new, child))
                    || new.iter().any(|id| redrawn.contains(id));
                assert!(!is_other || is_covered[index], "pixel {index}: {old:?} is {new:?}, not in {rects:?}");
                drawn_again += usize::from(!is_other && is_covered[index]);
            }
            shown = tiles.clone();
            redrawn.clear();
        }
    }
    assert!(kept > 50_000, "{kept} items stayed");
    assert!(drawn_again != 0);
}

/// The fewest are taken for moved.
#[test]
fn the_items_that_moved_are_the_fewest_there_can_be() {
    const NEW: u32 = NEW_ITEM;
    assert!(find_moved(&[]).is_empty());
    assert!(find_moved(&[NEW, 0, 3, NEW, 4, 9]).is_empty());
    assert_eq!(vec![true, false, false, false], find_moved(&[3, 0, 1, 2]));
    assert_eq!(vec![false, false, false, true], find_moved(&[1, 2, 3, 0]));
    let moved = |found: &[u32]| find_moved(found).iter().filter(|moved| **moved).count();
    assert_eq!(1, moved(&[1, 0]));
    assert_eq!(2, moved(&[1, 0, 2, 3, 5, 4]));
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
    each(&mut order, 0, &mut |order| {
        let longest = (0..64_u32).filter(|stay| {
            let row: Vec<u32> = (0..6).filter(|at| stay >> at & 1 != 0).map(|at| order[at]).collect();
            row.windows(2).all(|two| two[0] < two[1])
        });
        let longest = longest.map(u32::count_ones).max().unwrap() as usize;
        assert_eq!(6 - longest, moved(order), "{order:?}");
        let moved = find_moved(order);
        let row: Vec<u32> = (0..6).filter(|at| !moved.get(*at).unwrap_or(&false)).map(|at| order[at]).collect();
        assert!(row.windows(2).all(|two| two[0] < two[1]));
    });
}
