//! Tests persistence of per-object CAM cutter offset modes in GCKD files.

#![allow(clippy::unwrap_used)]

use gcodekit5_designer::DesignerState;
use gcodekit5_designer::model::{DesignRectangle, ToolOffsetMode};
use gcodekit5_designer::serialization::{DesignFile, ShapeData};
use std::path::Path;

#[test]
fn test_tool_offset_mode_survives_gckd_save_and_load() {
    let scratch_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/temp");
    std::fs::create_dir_all(&scratch_dir).expect("create test scratch directory");
    let file = tempfile::Builder::new()
        .suffix(".gckd")
        .tempfile_in(scratch_dir)
        .expect("create temporary GCKD file");
    let path = file.path();

    let mut state = DesignerState::new();
    let shape_id = state.canvas.add_rectangle(0.0, 0.0, 20.0, 10.0);
    state
        .canvas
        .get_shape_mut(shape_id)
        .expect("shape exists")
        .selected = true;
    for mode in [
        ToolOffsetMode::Center,
        ToolOffsetMode::Internal,
        ToolOffsetMode::External,
    ] {
        state.set_selected_tool_offset_mode(mode);
        assert_eq!(
            state
                .canvas
                .get_shape(shape_id)
                .expect("shape exists")
                .tool_offset_mode,
            mode
        );
        state.save_to_file(path).expect("save GCKD file");

        let mut restored = DesignerState::new();
        restored.load_from_file(path).expect("load GCKD file");
        let restored_mode = restored
            .canvas
            .get_shape(shape_id)
            .expect("restored shape exists")
            .tool_offset_mode;
        assert_eq!(restored_mode, mode);
    }
}

#[test]
fn test_missing_tool_offset_mode_defaults_to_center() {
    let mut shape = gcodekit5_designer::canvas::DrawingObject::new(
        1,
        gcodekit5_designer::model::Shape::Rectangle(DesignRectangle::new(0.0, 0.0, 20.0, 10.0)),
    );
    shape.tool_offset_mode = ToolOffsetMode::External;
    let data = DesignFile::from_drawing_object(&shape);
    let mut json = serde_json::to_value(data).expect("serialize shape data");
    json.as_object_mut()
        .expect("shape data is an object")
        .remove("tool_offset_mode");

    let legacy: ShapeData = serde_json::from_value(json).expect("deserialize legacy shape data");
    let restored = DesignFile::to_drawing_object(&legacy, 1).expect("restore legacy shape");
    assert_eq!(restored.tool_offset_mode, ToolOffsetMode::Center);
}

#[test]
fn test_object_visibility_survives_save_and_legacy_load_defaults_visible() {
    let scratch_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/temp");
    std::fs::create_dir_all(&scratch_dir).expect("create test scratch directory");
    let file = tempfile::Builder::new()
        .suffix(".gckd")
        .tempfile_in(scratch_dir)
        .expect("create temporary design");
    let mut state = DesignerState::new();
    let id = state.canvas.add_rectangle(0.0, 0.0, 20.0, 10.0);
    state.canvas.get_shape_mut(id).unwrap().visible = false;
    state.save_to_file(file.path()).unwrap();

    let mut restored = DesignerState::new();
    restored.load_from_file(file.path()).unwrap();
    let object = restored.canvas.get_shape(id).unwrap();
    assert!(!object.visible);

    let mut json = serde_json::to_value(DesignFile::from_drawing_object(object)).unwrap();
    json.as_object_mut().unwrap().remove("visible");
    let legacy: ShapeData = serde_json::from_value(json).unwrap();
    assert!(
        DesignFile::to_drawing_object(&legacy, id as i32)
            .unwrap()
            .visible
    );
}

#[test]
fn test_hidden_objects_are_not_hit_or_selected_from_canvas() {
    use gcodekit5_designer::model::Point;

    let mut state = DesignerState::new();
    let visible = state.canvas.add_rectangle(0.0, 0.0, 20.0, 20.0);
    let hidden = state.canvas.add_rectangle(0.0, 0.0, 20.0, 20.0);
    state.canvas.get_shape_mut(visible).unwrap().group_id = Some(7);
    let object = state.canvas.get_shape_mut(hidden).unwrap();
    object.group_id = Some(7);
    object.visible = false;

    assert_eq!(
        state
            .canvas
            .select_at(&Point::new(1.0, 1.0), 0.1, false, false),
        Some(visible)
    );
    assert!(!state.canvas.get_shape(hidden).unwrap().selected);
    state.canvas.select_in_rect(-20.0, -20.0, 40.0, 40.0, false);
    assert!(state.canvas.get_shape(visible).unwrap().selected);
    assert!(!state.canvas.get_shape(hidden).unwrap().selected);
    state.canvas.select_all();
    assert!(!state.canvas.get_shape(hidden).unwrap().selected);
    assert_eq!(
        state
            .canvas
            .select_next_at_position(&Point::new(1.0, 1.0), 0.1),
        Some(visible)
    );
    state.canvas.select_shape(hidden, false);
    assert!(state.canvas.get_shape(hidden).unwrap().selected);
    assert_eq!(state.canvas.selected_id(), Some(hidden));
}

#[test]
fn test_hidden_object_is_excluded_from_generated_gcode() {
    let mut state = DesignerState::new();
    let id = state.canvas.add_rectangle(10.0, 10.0, 20.0, 10.0);
    let visible_gcode = state.generate_gcode(None);
    assert!(visible_gcode.contains("G01"));

    state.canvas.get_shape_mut(id).unwrap().visible = false;
    let hidden_gcode = state.generate_gcode(None);
    assert_ne!(hidden_gcode, visible_gcode);
    assert!(!hidden_gcode.contains("Shape ID=1"));
    assert!(!hidden_gcode.contains("G01"));
}
