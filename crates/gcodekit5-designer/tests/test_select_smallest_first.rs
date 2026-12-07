//! Tests that a click picks the smallest object under the pointer.

#![allow(clippy::unwrap_used)]

use gcodekit5_designer::DesignerState;
use gcodekit5_designer::Point;
use gcodekit5_designer::model::{DesignPath, Shape};

fn path(data: &str) -> Shape {
    Shape::Path(DesignPath::from_svg_path(data).unwrap())
}

#[test]
fn test_select_at_prefers_small_object_over_big_path_with_inner_contour() {
    let mut state = DesignerState::new();
    let small = state.add_shape_with_undo(path("M 40 40 L 60 40 L 60 60 L 40 60 Z"));
    // Added last (on top); its inner subpath runs along the small shape's edge.
    let big = state.add_shape_with_undo(path(
        "M 0 0 L 100 0 L 100 100 L 0 100 Z M 40 40 L 60 40 L 60 60 L 40 60 Z",
    ));

    let hit = state
        .canvas
        .select_at(&Point::new(40.0, 50.0), 1.0, false, false);
    assert_eq!(hit, Some(small));

    let hit = state
        .canvas
        .select_at(&Point::new(0.0, 50.0), 1.0, false, false);
    assert_eq!(hit, Some(big));
}
