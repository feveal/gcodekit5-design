use gcodekit5_designer::model::DesignText;
use gcodekit5_designer::{DesignerState, Shape};

#[test]
fn convert_text_to_path_uses_glyph_outlines_not_bounding_box() {
    let mut state = DesignerState::new();
    state.add_shape_with_undo(Shape::Text(DesignText::new(
        "Hi".to_string(),
        50.0,
        50.0,
        20.0,
    )));
    state.select_all();

    state.convert_selected_to_path();

    let shapes: Vec<_> = state.canvas.shapes().collect();
    assert_eq!(shapes.len(), 1);
    let Shape::Path(path) = &shapes[0].shape else {
        panic!("expected a path shape");
    };
    let contours = path
        .original_path
        .as_ref()
        .map(|p| {
            p.iter()
                .filter(|e| matches!(e, lyon::path::Event::Begin { .. }))
                .count()
        })
        .unwrap_or(0);
    // 'H' and 'i' (stem + dot) give more than a single rectangle contour.
    assert!(contours >= 3, "got {contours} contours");
}

#[test]
fn keep_original_cuts_original_and_offset_shapes() {
    use gcodekit5_designer::Rectangle;

    let count_cuts = |keep: bool| {
        let mut state = DesignerState::new();
        state.add_shape_with_undo(Shape::Rectangle(Rectangle::new(0.0, 0.0, 20.0, 20.0)));
        state.select_all();
        state.set_offset_selected(2.0);
        state.set_keep_original_selected(keep);
        let gcode = state.generate_gcode(None);
        gcode.lines().filter(|l| l.starts_with("M4 ")).count()
    };

    let without = count_cuts(false);
    let with = count_cuts(true);
    assert_eq!(without, 1);
    assert_eq!(with, 2);
}

#[test]
fn fillet_is_kept_when_offset_is_applied() {
    use gcodekit5_designer::canvas::DrawingObject;
    use gcodekit5_designer::model::DesignPath;

    let area = |obj: &DrawingObject| {
        use gcodekit5_designer::model::DesignerShape;
        use lyon::path::{Event, iterator::PathIterator};
        let mut pts = Vec::new();
        for e in obj.get_effective_shape().render().iter().flattened(0.01) {
            match e {
                Event::Begin { at } => pts.push(at),
                Event::Line { to, .. } => pts.push(to),
                _ => {}
            }
        }
        let n = pts.len();
        (0..n)
            .map(|i| {
                let (a, b) = (pts[i], pts[(i + 1) % n]);
                (a.x * b.y - b.x * a.y) as f64
            })
            .sum::<f64>()
            .abs()
            / 2.0
    };

    let square = DesignPath::from_points(
        &[
            gcodekit5_designer::model::Point::new(0.0, 0.0),
            gcodekit5_designer::model::Point::new(20.0, 0.0),
            gcodekit5_designer::model::Point::new(20.0, 20.0),
            gcodekit5_designer::model::Point::new(0.0, 20.0),
        ],
        true,
    );
    let mut obj = DrawingObject::new(1, Shape::Path(square));
    obj.fillet = 5.0;
    obj.offset = 2.0;

    // A positive offset shrinks the outline: 16x16 square whose corner radius is
    // 5 - 2 = 3: 256 - (4 - pi) * 9 = ~247.4. Filleting after the offset would give
    // corner radius 5 and ~234.5.
    let a = area(&obj);
    assert!((a - 247.4).abs() < 1.5, "area {a}");
}

#[test]
fn keep_original_retains_fillet() {
    use gcodekit5_designer::canvas::DrawingObject;

    let mut obj = DrawingObject::new(
        1,
        Shape::Rectangle(gcodekit5_designer::Rectangle::new(0.0, 0.0, 20.0, 20.0)),
    );
    obj.fillet = 3.0;
    obj.offset = 2.0;
    obj.keep_original = true;

    let original = obj.original_copy().expect("original copy");
    assert_eq!(original.offset, 0.0);
    assert_eq!(original.fillet, 3.0);
}
