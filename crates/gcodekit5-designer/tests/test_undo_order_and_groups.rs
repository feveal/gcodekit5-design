//! Undo/redo regression tests for draw order, group membership, multi-shape
//! transactions and property setters that previously bypassed the undo stack.

#![allow(clippy::unwrap_used)]

use gcodekit5_designer::DesignerState;
use gcodekit5_designer::commands::{DesignerCommand, RemoveShape};
use gcodekit5_designer::model::{DesignRectangle, DesignerShape, Shape};

/// Adds an `n`-shape design (10 mm squares spaced 20 mm apart) and returns the ids.
fn state_with_rects(n: usize) -> (DesignerState, Vec<u64>) {
    let mut state = DesignerState::new();
    let ids = (0..n)
        .map(|i| {
            let x = i as f64 * 20.0;
            state.add_shape_with_undo(Shape::Rectangle(DesignRectangle::new(x, 0.0, 10.0, 10.0)))
        })
        .collect();
    (state, ids)
}

fn draw_order(state: &DesignerState) -> Vec<u64> {
    state.canvas.shape_store.draw_order_iter().collect()
}

fn select_only(state: &mut DesignerState, ids: &[u64]) {
    state.canvas.deselect_all();
    for (i, id) in ids.iter().enumerate() {
        state.canvas.select_shape(*id, i > 0);
    }
}

fn group_of(state: &DesignerState, id: u64) -> Option<u64> {
    state.canvas.get_shape(id).expect("shape exists").group_id
}

#[test]
fn test_undo_delete_restores_middle_shape_draw_order() {
    let (mut state, ids) = state_with_rects(3);
    let before = draw_order(&state);

    select_only(&mut state, &[ids[1]]);
    state.delete_selected();
    assert_eq!(draw_order(&state), vec![ids[0], ids[2]]);

    state.undo();
    assert_eq!(draw_order(&state), before);

    state.redo();
    assert_eq!(draw_order(&state), vec![ids[0], ids[2]]);
    state.undo();
    assert_eq!(draw_order(&state), before);
}

#[test]
fn test_undo_delete_multiple_restores_order_in_one_step() {
    let (mut state, ids) = state_with_rects(4);
    let before = draw_order(&state);

    select_only(&mut state, &[ids[0], ids[2]]);
    state.delete_selected();
    assert_eq!(draw_order(&state), vec![ids[1], ids[3]]);

    // One undo step brings back every deleted shape at its original z-position.
    state.undo();
    assert_eq!(draw_order(&state), before);
}

#[test]
fn test_undo_remove_shape_command_restores_index() {
    let (mut state, ids) = state_with_rects(3);
    let before = draw_order(&state);

    state.push_command(DesignerCommand::RemoveShape(RemoveShape {
        id: ids[0],
        object: None,
    }));
    assert_eq!(draw_order(&state), vec![ids[1], ids[2]]);
    state.undo();
    assert_eq!(draw_order(&state), before);
}

#[test]
fn test_undo_group_restores_previous_group_ids() {
    let (mut state, ids) = state_with_rects(3);

    select_only(&mut state, &[ids[0], ids[1]]);
    state.group_selected();
    let first_group = group_of(&state, ids[0]);
    assert!(first_group.is_some());
    assert_eq!(group_of(&state, ids[1]), first_group);

    select_only(&mut state, &[ids[0], ids[1], ids[2]]);
    state.group_selected();
    let second_group = group_of(&state, ids[2]);
    assert!(second_group.is_some());
    assert_ne!(second_group, first_group);
    assert_eq!(group_of(&state, ids[0]), second_group);

    state.undo();
    assert_eq!(group_of(&state, ids[0]), first_group);
    assert_eq!(group_of(&state, ids[1]), first_group);
    assert_eq!(group_of(&state, ids[2]), None);

    state.redo();
    assert_eq!(group_of(&state, ids[0]), second_group);
    assert_eq!(group_of(&state, ids[2]), second_group);
}

#[test]
fn test_undo_set_selected_position_and_size_is_single_step() {
    let (mut state, ids) = state_with_rects(2);
    select_only(&mut state, &ids);
    let before: Vec<_> = ids
        .iter()
        .map(|id| state.canvas.get_shape(*id).expect("shape").shape.bounds())
        .collect();

    state.set_selected_x(50.0);
    let moved = state
        .canvas
        .get_shape(ids[0])
        .expect("shape")
        .shape
        .bounds();
    assert!((moved.0 - 50.0).abs() < 1e-9, "x not applied: {moved:?}");
    state.set_selected_width(5.0);
    let resized = state
        .canvas
        .get_shape(ids[0])
        .expect("shape")
        .shape
        .bounds();
    assert!(
        ((resized.2 - resized.0) - 5.0).abs() < 1e-9,
        "width: {resized:?}"
    );

    state.undo(); // width
    state.undo(); // x
    let after: Vec<_> = ids
        .iter()
        .map(|id| state.canvas.get_shape(*id).expect("shape").shape.bounds())
        .collect();
    assert_eq!(before, after);
}

#[test]
fn test_undo_set_selected_y_and_height_record_undo() {
    let (mut state, ids) = state_with_rects(1);
    select_only(&mut state, &ids);

    state.set_selected_y(30.0);
    let b = state
        .canvas
        .get_shape(ids[0])
        .expect("shape")
        .shape
        .bounds();
    assert!((b.1 - 30.0).abs() < 1e-9, "y: {b:?}");
    state.set_selected_height(4.0);
    let b = state
        .canvas
        .get_shape(ids[0])
        .expect("shape")
        .shape
        .bounds();
    assert!(((b.3 - b.1) - 4.0).abs() < 1e-9, "height: {b:?}");

    state.undo();
    state.undo();
    let b = state
        .canvas
        .get_shape(ids[0])
        .expect("shape")
        .shape
        .bounds();
    assert_eq!(b, (0.0, 0.0, 10.0, 10.0));
}

#[test]
fn test_undo_noop_position_edit_records_nothing() {
    let (mut state, ids) = state_with_rects(1);
    // Discard the history of the shape creation so only the edit could be recorded.
    state.clear_history();
    select_only(&mut state, &ids);

    // Re-applying the current centre and size must not create an undo step.
    state.set_selected_position_and_size_with_flags(5.0, 5.0, 10.0, 10.0, true, true);
    assert!(!state.can_undo());
    state.set_selected_x(0.0);
    state.set_selected_rotation(0.0);
    assert!(!state.can_undo());
}

#[test]
fn test_undo_single_rotation_restores_and_keeps_index() {
    let (mut state, ids) = state_with_rects(1);
    select_only(&mut state, &ids);

    state.set_selected_rotation(30.0);
    assert!(
        (state
            .canvas
            .get_shape(ids[0])
            .expect("shape")
            .shape
            .rotation()
            - 30.0)
            .abs()
            < 1e-9
    );
    state.undo();
    assert!(
        state
            .canvas
            .get_shape(ids[0])
            .expect("shape")
            .shape
            .rotation()
            .abs()
            < 1e-9
    );

    // The spatial index must still find the shape at its location after undo.
    let point = gcodekit5_designer::model::Point::new(5.0, 5.0);
    let hit = state.canvas.select_at(&point, 0.5, false, false);
    assert_eq!(hit, Some(ids[0]));
}

#[test]
fn test_undo_multi_rotation_is_relative_and_single_step() {
    let (mut state, ids) = state_with_rects(2);
    select_only(&mut state, &ids);

    state.set_selected_rotation(45.0);
    for id in &ids {
        let rot = state.canvas.get_shape(*id).expect("shape").shape.rotation();
        assert!((rot - 45.0).abs() < 1e-9, "rotation {rot}");
    }
    state.undo();
    for id in &ids {
        let rot = state.canvas.get_shape(*id).expect("shape").shape.rotation();
        assert!(rot.abs() < 1e-9, "rotation {rot}");
    }
    assert!(state.can_undo(), "shape creation steps must remain");
}

#[test]
fn test_group_rotation_orbits_raster_image_center() {
    use gcodekit5_designer::model::{Point, RasterImage};

    let mut state = DesignerState::new();
    let rect =
        state.add_shape_with_undo(Shape::Rectangle(DesignRectangle::new(0.0, 0.0, 10.0, 10.0)));
    let image = state.add_shape_with_undo(Shape::RasterImage(RasterImage {
        center: Point::new(40.0, 5.0),
        width_mm: 10.0,
        height_mm: 10.0,
        ..RasterImage::default()
    }));
    select_only(&mut state, &[rect, image]);

    // Group bounds are x 0..45, y 0..10, so the pivot is (22.5, 5). A 90 degree
    // turn moves the image centre from (40, 5) to (22.5, 22.5).
    state.set_selected_rotation(90.0);

    let obj = state.canvas.get_shape(image).expect("image");
    let Shape::RasterImage(img) = &obj.shape else {
        panic!("expected a raster image");
    };
    assert!(
        (img.center.x - 22.5).abs() < 1e-6 && (img.center.y - 22.5).abs() < 1e-6,
        "image centre {:?}",
        (img.center.x, img.center.y)
    );
    assert!(
        (img.rotation - 90.0).abs() < 1e-6,
        "rotation {}",
        img.rotation
    );
}

#[test]
fn test_mask_group_ungroup_edit_and_reapply() {
    use gcodekit5_designer::model::{DesignCircle, Point, RasterImage};

    let mut state = DesignerState::new();
    let image = state.add_shape_with_undo(Shape::RasterImage(RasterImage::new(
        0,
        Point::new(0.0, 0.0),
        20.0,
        20.0,
        vec![1, 2, 3],
        None,
    )));
    let circle =
        state.add_shape_with_undo(Shape::Circle(DesignCircle::new(Point::new(0.0, 0.0), 5.0)));
    select_only(&mut state, &[image, circle]);

    let group = state.create_mask_group().expect("create mask group");
    assert_eq!(group_of(&state, image), Some(group));
    assert_eq!(group_of(&state, circle), Some(group));
    assert!(!state.can_perform_boolean_op());
    state.perform_boolean_union();
    assert_eq!(group_of(&state, image), Some(group));
    assert_eq!(group_of(&state, circle), Some(group));
    let Shape::RasterImage(raster) = &state.canvas.get_shape(image).unwrap().shape else {
        panic!("expected image");
    };
    assert!(raster.mask_group);
    assert_eq!(raster.image_data, vec![1, 2, 3]);

    state.move_selected(10.0, 5.0);
    assert_eq!(
        state.canvas.get_shape(image).unwrap().shape.bounds(),
        (0.0, -5.0, 20.0, 15.0)
    );
    assert_eq!(
        state.canvas.get_shape(circle).unwrap().shape.bounds(),
        (5.0, 0.0, 15.0, 10.0)
    );
    state.ungroup_selected();
    assert_eq!(group_of(&state, image), None);
    assert_eq!(group_of(&state, circle), None);
    let Shape::RasterImage(raster) = &state.canvas.get_shape(image).unwrap().shape else {
        panic!("expected image");
    };
    assert!(!raster.mask_group);
    assert_eq!(raster.image_data, vec![1, 2, 3]);

    state.undo();
    assert_eq!(group_of(&state, image), Some(group));
    assert_eq!(group_of(&state, circle), Some(group));
    let Shape::RasterImage(raster) = &state.canvas.get_shape(image).unwrap().shape else {
        panic!("expected image");
    };
    assert!(raster.mask_group);
    state.redo();
    assert_eq!(group_of(&state, image), None);

    select_only(&mut state, &[circle]);
    let old_state = state.canvas.get_shape(circle).unwrap().clone();
    let mut new_state = old_state.clone();
    new_state.shape.resize(3, -2.0, -2.0);
    state.push_command(DesignerCommand::ChangeProperty(
        gcodekit5_designer::commands::ChangeProperty {
            id: circle,
            old_state,
            new_state,
        },
    ));
    select_only(&mut state, &[image, circle]);
    let new_group = state.create_mask_group().expect("reapply mask");
    assert_eq!(group_of(&state, image), Some(new_group));
    assert_eq!(group_of(&state, circle), Some(new_group));
    let bounds = state.canvas.get_shape(circle).unwrap().shape.bounds();
    assert!((bounds.2 - bounds.0 - 6.0).abs() < 1e-9);
}

#[test]
fn test_mask_group_creation_undo_redo_and_polygon() {
    use gcodekit5_designer::model::{DesignPolygon, Point, RasterImage};

    let mut state = DesignerState::new();
    let image = state.add_shape_with_undo(Shape::RasterImage(RasterImage::default()));
    let polygon = state.add_shape_with_undo(Shape::Polygon(DesignPolygon::new(
        Point::new(0.0, 0.0),
        5.0,
        5,
    )));
    select_only(&mut state, &[polygon, image]);
    assert!(state.can_create_mask_group());
    let group = state.create_mask_group().unwrap();
    assert!(!state.can_create_mask_group());
    state.undo();
    assert_eq!(group_of(&state, image), None);
    assert_eq!(group_of(&state, polygon), None);
    let Shape::RasterImage(raster) = &state.canvas.get_shape(image).unwrap().shape else {
        panic!("expected image");
    };
    assert!(!raster.mask_group);

    state.redo();
    assert_eq!(group_of(&state, image), Some(group));
    assert_eq!(group_of(&state, polygon), Some(group));
    let Shape::RasterImage(raster) = &state.canvas.get_shape(image).unwrap().shape else {
        panic!("expected image");
    };
    assert!(raster.mask_group);
}

#[test]
fn test_mask_group_rejects_invalid_and_grouped_selections() {
    use gcodekit5_designer::designer_state::CreateMaskGroupError;
    use gcodekit5_designer::model::{DesignCircle, DesignLine, DesignPath, Point, RasterImage};

    let mut state = DesignerState::new();
    let image = state.add_shape_with_undo(Shape::RasterImage(RasterImage::default()));
    let circle =
        state.add_shape_with_undo(Shape::Circle(DesignCircle::new(Point::new(0.0, 0.0), 5.0)));
    let rectangle =
        state.add_shape_with_undo(Shape::Rectangle(DesignRectangle::new(0.0, 0.0, 10.0, 10.0)));
    let line = state.add_shape_with_undo(Shape::Line(DesignLine::new(
        Point::new(0.0, 0.0),
        Point::new(10.0, 10.0),
    )));
    let open = state.add_shape_with_undo(Shape::Path(DesignPath::from_points(
        &[
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 10.0),
        ],
        false,
    )));
    select_only(&mut state, &[]);
    assert!(!state.can_create_mask_group());
    select_only(&mut state, &[image]);
    assert!(!state.can_create_mask_group());
    select_only(&mut state, &[image, line]);
    assert!(!state.can_create_mask_group());
    select_only(&mut state, &[image, open]);
    assert!(!state.can_create_mask_group());
    state.clear_history();
    assert_eq!(
        state.create_mask_group(),
        Err(CreateMaskGroupError::InvalidSelection)
    );
    assert!(!state.can_undo());

    select_only(&mut state, &[circle, image]);
    assert!(state.can_create_mask_group());
    select_only(&mut state, &[circle, image, rectangle]);
    assert!(!state.can_create_mask_group());
    select_only(&mut state, &[circle, image]);
    state.group_selected();
    assert!(!state.can_create_mask_group());
    assert_eq!(
        state.create_mask_group(),
        Err(CreateMaskGroupError::AlreadyGrouped)
    );
}

#[test]
fn test_mask_group_supports_rectangle_triangle_ellipse_and_closed_polyline() {
    use gcodekit5_designer::model::{
        DesignEllipse, DesignPath, DesignTriangle, Point, RasterImage,
    };

    for boundary in [
        Shape::Rectangle(DesignRectangle::new(0.0, 0.0, 10.0, 8.0)),
        Shape::Triangle(DesignTriangle::new(Point::new(5.0, 4.0), 10.0, 8.0)),
        Shape::Ellipse(DesignEllipse::new(Point::new(5.0, 4.0), 5.0, 4.0)),
        Shape::Path(DesignPath::from_points(
            &[
                Point::new(0.0, 0.0),
                Point::new(10.0, 0.0),
                Point::new(6.0, 8.0),
                Point::new(0.0, 6.0),
            ],
            true,
        )),
    ] {
        let mut state = DesignerState::new();
        let image = state.add_shape_with_undo(Shape::RasterImage(RasterImage::default()));
        let boundary = state.add_shape_with_undo(boundary);
        select_only(&mut state, &[boundary, image]);
        assert!(state.can_create_mask_group());
        let group = state.create_mask_group().unwrap();
        assert_eq!(state.mask_boundary(image).unwrap().unwrap().id, boundary);
        state.undo();
        assert_eq!(group_of(&state, image), None);
        state.redo();
        assert_eq!(group_of(&state, image), Some(group));
        state.ungroup_selected();
        assert_eq!(group_of(&state, image), None);
        assert!(state.mask_boundary(image).unwrap().is_none());
    }
}

#[test]
fn test_mask_group_cannot_be_merged_and_partial_ungroup_removes_mask() {
    use gcodekit5_designer::model::{DesignCircle, Point, RasterImage};

    let mut state = DesignerState::new();
    let image = state.add_shape_with_undo(Shape::RasterImage(RasterImage::default()));
    let circle =
        state.add_shape_with_undo(Shape::Circle(DesignCircle::new(Point::new(0.0, 0.0), 5.0)));
    let rectangle =
        state.add_shape_with_undo(Shape::Rectangle(DesignRectangle::new(0.0, 0.0, 10.0, 10.0)));
    select_only(&mut state, &[image, circle]);
    let group = state.create_mask_group().unwrap();
    state.canvas.get_shape_mut(circle).unwrap().selected = false;
    state.canvas.get_shape_mut(rectangle).unwrap().selected = true;
    assert!(!state.can_group());
    state.group_selected();
    assert_eq!(group_of(&state, image), Some(group));
    assert_eq!(group_of(&state, circle), Some(group));
    assert_eq!(group_of(&state, rectangle), None);

    state.canvas.get_shape_mut(rectangle).unwrap().selected = false;
    state.ungroup_selected();
    assert_eq!(group_of(&state, image), None);
    assert_eq!(group_of(&state, circle), None);
    let Shape::RasterImage(raster) = &state.canvas.get_shape(image).unwrap().shape else {
        panic!("expected image");
    };
    assert!(!raster.mask_group);
    state.undo();
    assert_eq!(group_of(&state, image), Some(group));
    assert_eq!(group_of(&state, circle), Some(group));
}
