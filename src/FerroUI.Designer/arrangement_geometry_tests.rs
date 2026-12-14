use super::*;

#[test]
fn touching_items_contribute_zero_gap_without_changing_endpoints() {
    let bounds = [
        (3, Rect::new(13.0, 35.0, 12.0, 5.0)),
        (1, Rect::new(9.0, 0.0, 12.0, 10.0)),
        (2, Rect::new(0.0, 10.0, 30.0, 10.0)),
    ];
    let model = draft(&bounds, ArrangementOperation::Gap, None).unwrap();
    assert!(matches!(model.axis, ArrangementAxis::Vertical));
    assert_eq!(model.gaps.unwrap(), [0.0, 15.0]);
    assert_eq!(model.gap, Some(7.5));
    assert_eq!(model.items[0].before, model.items[0].after);
    assert_eq!(model.items[1].after, Rect::new(0.0, 17.5, 30.0, 10.0));
    assert_eq!(model.items[2].before, model.items[2].after);
}

#[test]
fn a_chain_of_pairwise_overlap_is_not_one_shared_cross_axis_band() {
    let bounds = [
        (1, Rect::new(0.0, 0.0, 10.0, 10.0)),
        (2, Rect::new(20.0, 5.0, 10.0, 10.0)),
        (3, Rect::new(40.0, 11.0, 10.0, 10.0)),
    ];
    assert!(draft(&bounds, ArrangementOperation::Gap, Some(12.0)).is_err());
}

#[test]
fn align_uses_the_union_center_across_unrelated_cross_axis_spans() {
    let bounds = [
        (2, Rect::new(40.0, 100.0, 20.0, 30.0)),
        (1, Rect::new(0.0, 0.0, 10.0, 10.0)),
    ];
    let model = draft(&bounds, ArrangementOperation::AlignHorizontalCenter, None).unwrap();
    assert!(matches!(model.axis, ArrangementAxis::Horizontal));
    assert!(model.gap.is_none() && model.gaps.is_none());
    assert_eq!(model.items[0].node, 2);
    assert_eq!(model.items[0].after, Rect::new(20.0, 100.0, 20.0, 30.0));
    assert_eq!(model.items[1].after, Rect::new(25.0, 0.0, 10.0, 10.0));
}

#[test]
fn distribution_preserves_full_extent_when_the_last_item_did_not_own_it() {
    let bounds = [
        (1, Rect::new(0.0, 0.0, 8.0, 10.0)),
        (2, Rect::new(70.0, 30.0, 80.0, 10.0)),
        (3, Rect::new(98.0, 60.0, 26.0, 10.0)),
    ];
    let model = draft(&bounds, ArrangementOperation::DistributeHorizontal, None).unwrap();
    assert_eq!(model.gap, Some(18.0));
    assert_eq!(model.gaps.unwrap(), [62.0, -52.0]);
    assert_eq!(model.items[0].after, bounds[0].1);
    assert_eq!(model.items[1].after, Rect::new(26.0, 30.0, 80.0, 10.0));
    assert_eq!(model.items[2].after, Rect::new(124.0, 60.0, 26.0, 10.0));
    assert!(
        draft(
            &bounds[..2],
            ArrangementOperation::DistributeHorizontal,
            None
        )
        .is_err()
    );
}
