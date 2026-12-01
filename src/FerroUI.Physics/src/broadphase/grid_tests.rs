use super::SpatialHashGrid;

fn neighbors(grid: &SpatialHashGrid, x: f32, y: f32) -> Vec<u32> {
    let mut hits = Vec::new();
    grid.query_neighbors(x, y, |id| hits.push(id));
    hits
}

#[test]
fn queries_preserve_cell_order_and_each_cells_insertion_order() {
    let mut grid = SpatialHashGrid::new(1.0);
    for (id, x, y) in [
        (60, 1.2, 0.2),
        (10, -0.8, -0.8),
        (40, 0.2, 0.2),
        (20, 0.2, -0.8),
        (11, -0.6, -0.6),
        (80, 1.2, 1.2),
        (30, -0.8, 0.2),
        (50, 0.4, 0.4),
        (70, -0.8, 1.2),
        (99, 2.2, 0.2),
    ] {
        grid.insert_point(id, x, y);
    }
    assert_eq!(
        neighbors(&grid, 0.2, 0.2),
        [10, 11, 20, 30, 40, 50, 60, 70, 80]
    );
}

#[test]
fn clear_reuses_storage_across_density_changes_without_retaining_old_cells() {
    let mut grid = SpatialHashGrid::new(1.0);
    for id in 0..64 {
        grid.insert_point(id, id as f32 * 2.0, 0.0);
    }
    let cell_capacity = grid.cells.capacity();
    let entry_capacity = grid.entries.capacity();
    let entry_storage = grid.entries.as_ptr();
    for frame in 1..32 {
        grid.clear();
        assert!(grid.cells.is_empty());
        assert!(grid.entries.is_empty());
        assert!(neighbors(&grid, 0.0, 0.0).is_empty());
        let clustered = frame % 2 == 0;
        let origin = frame as f32 * 1000.0;
        for id in 0..64 {
            let x = origin + if clustered { 0.0 } else { id as f32 * 2.0 };
            grid.insert_point(id, x, 0.0);
        }
        assert_eq!(grid.cells.len(), if clustered { 1 } else { 64 });
        assert_eq!(grid.entries.len(), 64);
        assert_eq!(grid.cells.capacity(), cell_capacity);
        assert_eq!(grid.entries.capacity(), entry_capacity);
        assert_eq!(grid.entries.as_ptr(), entry_storage);
        assert!(neighbors(&grid, 0.0, 0.0).is_empty());
        if clustered {
            assert_eq!(neighbors(&grid, origin, 0.0), (0..64).collect::<Vec<_>>());
        } else {
            assert_eq!(neighbors(&grid, origin, 0.0), [0]);
        }
    }
}

#[test]
fn arbitrary_and_duplicate_ids_are_data_not_link_indices() {
    let mut grid = SpatialHashGrid::new(1.0);
    grid.insert_point(u32::MAX, 0.2, 0.2);
    grid.insert_point(0, 0.2, 0.2);
    grid.insert_point(42, 1.2, 0.2);
    grid.insert_point(u32::MAX, 0.2, 0.2);
    grid.insert_point(0, 0.2, 0.2);
    assert_eq!(neighbors(&grid, 0.2, 0.2), [u32::MAX, 0, u32::MAX, 0, 42]);
}

#[test]
fn extreme_coordinates_skip_overflowing_neighbor_cells() {
    let mut grid = SpatialHashGrid::new(1.0);
    let points = [
        (u32::MAX, f32::MAX, f32::MAX),
        (1, f32::MAX, -f32::MAX),
        (2, -f32::MAX, f32::MAX),
        (3, -f32::MAX, -f32::MAX),
    ];
    for (id, x, y) in points {
        grid.insert_point(id, x, y);
    }
    grid.insert_point(4, 0.0, 0.0);
    assert_eq!(grid.cell_coord(f32::MAX, f32::MAX), (i32::MAX, i32::MAX));
    assert_eq!(grid.cell_coord(-f32::MAX, -f32::MAX), (i32::MIN, i32::MIN));
    for (id, x, y) in points {
        assert_eq!(neighbors(&grid, x, y), [id]);
    }
    assert_eq!(neighbors(&grid, 0.0, 0.0), [4]);
}
