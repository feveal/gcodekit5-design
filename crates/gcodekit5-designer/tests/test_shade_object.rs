//! Tests creation, persistence and G-code exclusion of Shade objects.

#![allow(clippy::unwrap_used)]

use gcodekit5_designer::DesignerState;
use gcodekit5_designer::designer_state::CreateShadeError;
use gcodekit5_designer::designer_state::MachineMode;
use gcodekit5_designer::model::{DesignPath, DesignerShape, Shape};
use gcodekit5_designer::serialization::DesignFile;

fn make_path(data: &str) -> DesignPath {
    DesignPath::from_svg_path(data).expect("valid SVG path")
}

fn state_with_selected_path(data: &str) -> (DesignerState, u64) {
    let mut state = DesignerState::new();
    let id = state.add_shape_with_undo(Shape::Path(make_path(data)));
    state.canvas.select_shape(id, false);
    (state, id)
}

#[test]
fn test_shade_create_from_closed_path_keeps_original_and_undoes() {
    let (mut state, path_id) = state_with_selected_path("M 0 0 L 10 0 L 10 10 L 0 10 Z");
    let shade_id = state.create_shade().expect("closed path shades");
    assert_eq!(state.canvas.shape_count(), 2);
    assert!(state.canvas.get_shape(path_id).is_some());
    assert!(matches!(
        state.canvas.get_shape(shade_id).unwrap().shape,
        Shape::Shade(_)
    ));
    let group = state.canvas.get_shape(path_id).unwrap().group_id.unwrap();
    assert_eq!(
        state.canvas.get_shape(shade_id).unwrap().group_id,
        Some(group)
    );
    state.canvas.deselect_all();
    state.canvas.select_shape(path_id, false);
    assert_eq!(state.canvas.selected_count(), 2);
    state.move_selected(5.0, 3.0);
    assert_eq!(
        state.canvas.get_shape(path_id).unwrap().shape.bounds(),
        state.canvas.get_shape(shade_id).unwrap().shape.bounds()
    );
    state.undo();
    state.undo();
    assert_eq!(state.canvas.shape_count(), 1);
    assert_eq!(state.canvas.get_shape(path_id).unwrap().group_id, None);
    state.redo();
    assert_eq!(
        state.canvas.get_shape(path_id).unwrap().group_id,
        Some(group)
    );
    assert_eq!(
        state.canvas.get_shape(shade_id).unwrap().group_id,
        Some(group)
    );
}

#[test]
fn test_shade_joins_existing_group_without_splitting_draw_order() {
    let (mut state, path_id) = state_with_selected_path("M 0 0 L 10 0 L 10 10 L 0 10 Z");
    let member_id = state.canvas.add_rectangle(20.0, 0.0, 10.0, 10.0);
    state.canvas.select_shape(member_id, true);
    state.group_selected();
    let group = state.canvas.get_shape(path_id).unwrap().group_id.unwrap();
    let other_id = state.canvas.add_rectangle(40.0, 0.0, 10.0, 10.0);
    state.canvas.deselect_all();
    state.canvas.get_shape_mut(path_id).unwrap().selected = true;

    let shade_id = state.create_shade().unwrap();
    assert_eq!(
        state.canvas.get_shape(shade_id).unwrap().group_id,
        Some(group)
    );
    assert_eq!(
        state.canvas.get_shape(member_id).unwrap().group_id,
        Some(group)
    );
    let order = state.canvas.shape_store.draw_order();
    assert!(
        order.iter().position(|&id| id == shade_id).unwrap()
            < order.iter().position(|&id| id == other_id).unwrap()
    );
    state.undo();
    assert_eq!(
        state.canvas.get_shape(path_id).unwrap().group_id,
        Some(group)
    );
    assert!(state.canvas.get_shape(shade_id).is_none());
    state.redo();
    assert_eq!(
        state.canvas.get_shape(shade_id).unwrap().group_id,
        Some(group)
    );
}

#[test]
fn test_shade_create_rejects_open_path_and_bad_selection() {
    let (mut state, _) = state_with_selected_path("M 0 0 L 10 0 L 10 10");
    assert_eq!(state.create_shade(), Err(CreateShadeError::OpenContour));

    let mut state = DesignerState::new();
    assert_eq!(
        state.create_shade(),
        Err(CreateShadeError::InvalidSelection)
    );

    let rect = state.canvas.add_rectangle(0.0, 0.0, 10.0, 10.0);
    state.canvas.select_shape(rect, false);
    assert_eq!(
        state.create_shade(),
        Err(CreateShadeError::InvalidSelection)
    );
}

#[test]
fn test_shade_survives_serialization_round_trip() {
    let (mut state, _) = state_with_selected_path("M 0 0 L 10 0 L 10 10 L 0 10 Z");
    let shade_id = state.create_shade().unwrap();
    if let Shape::Shade(shade) = &mut state.canvas.get_shape_mut(shade_id).unwrap().shape {
        shade.power_percent = 42.0;
        shade.ppi = 127.0;
        shade.scan_direction = "vertical".to_string();
    }
    let obj = state.canvas.get_shape(shade_id).unwrap();
    let data = DesignFile::from_drawing_object(obj);
    assert_eq!(data.shape_type, "shade");
    let restored = DesignFile::to_drawing_object(&data, 7).unwrap();
    let Shape::Shade(shade) = restored.shape else {
        panic!("expected shade");
    };
    assert_eq!(shade.power_percent, 42.0);
    assert_eq!(shade.ppi, 127.0);
    assert_eq!(shade.scan_direction, "vertical");
}

fn shade_gcode(data: &str, edit: impl Fn(&mut gcodekit5_designer::model::DesignShade)) -> String {
    let (mut state, path_id) = state_with_selected_path(data);
    state.set_machine_mode(MachineMode::Laser2D);
    let shade_id = state.create_shade().unwrap();
    state.canvas.remove_shape(path_id);
    state.canvas.deselect_all();
    if let Some(obj) = state.canvas.get_shape_mut(shade_id)
        && let Shape::Shade(s) = &mut obj.shape
    {
        edit(s);
    }
    state.generate_gcode(None)
}

fn count_lines(gcode: &str, prefix: &str) -> usize {
    gcode.lines().filter(|l| l.starts_with(prefix)).count()
}

#[test]
fn test_shade_gcode_line_count_and_power() {
    // 10 mm square at 254 PPI (0.1 mm) -> 100 scan lines, power 20% -> S200.
    let gcode = shade_gcode("M 0 0 L 10 0 L 10 10 L 0 10 Z", |s| s.power_percent = 20.0);
    assert_eq!(count_lines(&gcode, "G1 X"), 100, "{gcode}");
    assert!(gcode.contains("S200"), "{gcode}");
}

#[test]
fn test_shade_gcode_vertical_scans_along_y() {
    let gcode = shade_gcode("M 0 0 L 10 0 L 10 10 L 0 10 Z", |s| {
        s.scan_direction = "vertical".to_string();
    });
    assert_eq!(count_lines(&gcode, "G1 Y"), 100, "{gcode}");
}

#[test]
fn test_shade_gcode_excludes_holes() {
    let solid = shade_gcode("M 0 0 L 10 0 L 10 10 L 0 10 Z", |_| {});
    let holed = shade_gcode(
        "M 0 0 L 10 0 L 10 10 L 0 10 Z M 3 3 L 7 3 L 7 7 L 3 7 Z",
        |_| {},
    );
    // Lines crossing the hole carry an extra laser-off gap move.
    assert!(
        count_lines(&holed, "G1 X") > count_lines(&solid, "G1 X"),
        "{holed}"
    );
}
