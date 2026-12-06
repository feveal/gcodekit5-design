//! Tests selection drag thresholds through the canvas gesture handlers.

use gcodekit5_core::shared;
use gcodekit5_designer::DesignerState;
use gcodekit5_designer::model::DesignerShape;
use gcodekit5_ui::ui::gtk::designer_canvas::DesignerCanvas;
use gtk4::prelude::*;

fn gestures(canvas: &DesignerCanvas) -> (gtk4::GestureClick, gtk4::GestureDrag) {
    let controllers = canvas.widget.observe_controllers();
    let mut click = None;
    let mut drag = None;
    for index in 0..controllers.n_items() {
        let controller = controllers.item(index).unwrap();
        if let Ok(gesture) = controller.clone().downcast::<gtk4::GestureClick>()
            && gesture.button() == 1
        {
            click = Some(gesture);
        }
        if let Ok(gesture) = controller.downcast::<gtk4::GestureDrag>()
            && gesture.button() == 1
        {
            drag = Some(gesture);
        }
    }
    (click.unwrap(), drag.unwrap())
}

fn press(click: &gtk4::GestureClick, drag: &gtk4::GestureDrag, x: f64, y: f64) {
    click.emit_by_name::<()>("pressed", &[&1_i32, &x, &y]);
    drag.emit_by_name::<()>("drag-begin", &[&x, &y]);
}

fn update(drag: &gtk4::GestureDrag, x: f64, y: f64) {
    drag.emit_by_name::<()>("drag-update", &[&x, &y]);
}

fn end(drag: &gtk4::GestureDrag, x: f64, y: f64) {
    drag.emit_by_name::<()>("drag-end", &[&x, &y]);
}

#[test]
fn test_small_selection_motion_does_not_snap_or_resize() {
    let _guard = crate::global_env_lock();
    if !crate::gtk_available("test_small_selection_motion_does_not_snap_or_resize") {
        return;
    }
    let state = shared(DesignerState::new());
    let id = state
        .borrow_mut()
        .canvas
        .add_rectangle(0.0, 0.0, 100.0, 100.0);
    state.borrow_mut().canvas.set_pan(0.0, 0.0);
    state.borrow_mut().canvas.select_shape(id, false);
    let canvas = DesignerCanvas::new(state.clone(), None, None, None, None);
    let (click, drag) = gestures(&canvas);
    let original = state.borrow().canvas.get_shape(id).unwrap().shape.bounds();
    let threshold = gtk4::Settings::default().unwrap().gtk_dnd_drag_threshold() as f64;
    let small_motion = threshold.clamp(0.2, 3.0);

    press(&click, &drag, 49.49, -0.1);
    update(&drag, 0.2, 0.0);
    update(&drag, small_motion, 0.0);
    end(&drag, small_motion, 0.0);
    click.emit_by_name::<()>("released", &[&1_i32, &(49.49 + small_motion), &-0.1_f64]);
    assert_eq!(
        state.borrow().canvas.get_shape(id).unwrap().shape.bounds(),
        original
    );
    assert!(!state.borrow().can_undo());

    press(&click, &drag, 0.0, 0.0);
    update(&drag, small_motion, 0.0);
    end(&drag, small_motion, 0.0);
    assert_eq!(
        state.borrow().canvas.get_shape(id).unwrap().shape.bounds(),
        original
    );
    assert!(!state.borrow().can_undo());
}

#[test]
fn test_selection_drag_moves_and_undoes_accumulated_motion() {
    let _guard = crate::global_env_lock();
    if !crate::gtk_available("test_selection_drag_moves_and_undoes_accumulated_motion") {
        return;
    }
    let state = shared(DesignerState::new());
    let id = state
        .borrow_mut()
        .canvas
        .add_rectangle(0.0, 0.0, 100.0, 100.0);
    let second = state
        .borrow_mut()
        .canvas
        .add_rectangle(200.0, 0.0, 100.0, 100.0);
    state.borrow_mut().canvas.set_pan(0.0, 0.0);
    state.borrow_mut().canvas.select_shape(id, false);
    state.borrow_mut().canvas.select_shape(second, true);
    let canvas = DesignerCanvas::new(state.clone(), None, None, None, None);
    let (click, drag) = gestures(&canvas);
    let threshold = gtk4::Settings::default().unwrap().gtk_dnd_drag_threshold() as f64;
    let distance = threshold + 2.0;

    press(&click, &drag, 49.49, -0.1);
    update(&drag, distance, 0.0);
    end(&drag, distance, 0.0);
    assert_eq!(
        state
            .borrow()
            .canvas
            .get_shape(id)
            .unwrap()
            .shape
            .bounds()
            .0,
        distance
    );
    assert!(state.borrow().can_undo());
    assert_eq!(
        state
            .borrow()
            .canvas
            .get_shape(second)
            .unwrap()
            .shape
            .bounds()
            .0,
        200.0 + distance
    );
    state.borrow_mut().undo();
    assert_eq!(
        state
            .borrow()
            .canvas
            .get_shape(id)
            .unwrap()
            .shape
            .bounds()
            .0,
        0.0
    );
    assert_eq!(
        state
            .borrow()
            .canvas
            .get_shape(second)
            .unwrap()
            .shape
            .bounds()
            .0,
        200.0
    );
    state.borrow_mut().redo();
    assert_eq!(
        state
            .borrow()
            .canvas
            .get_shape(id)
            .unwrap()
            .shape
            .bounds()
            .0,
        distance
    );

    state.borrow_mut().clear_history();
    state.borrow_mut().snap_enabled = false;
    press(&click, &drag, distance + 49.49, -0.1);
    update(&drag, distance, 0.0);
    update(&drag, 0.005, 0.0);
    end(&drag, 0.005, 0.0);
    assert!(state.borrow().can_undo());
    state.borrow_mut().undo();
    assert!(
        (state
            .borrow()
            .canvas
            .get_shape(id)
            .unwrap()
            .shape
            .bounds()
            .0
            - distance)
            .abs()
            < 1e-9
    );
}

#[test]
fn test_small_motion_preserves_click_selection_behavior() {
    let _guard = crate::global_env_lock();
    if !crate::gtk_available("test_small_motion_preserves_click_selection_behavior") {
        return;
    }
    let state = shared(DesignerState::new());
    let first = state
        .borrow_mut()
        .canvas
        .add_rectangle(0.0, 0.0, 100.0, 100.0);
    let second = state
        .borrow_mut()
        .canvas
        .add_rectangle(200.0, 0.0, 100.0, 100.0);
    state.borrow_mut().canvas.set_pan(0.0, 0.0);
    state.borrow_mut().canvas.select_shape(first, false);
    state.borrow_mut().canvas.select_shape(second, true);
    let canvas = DesignerCanvas::new(state.clone(), None, None, None, None);
    let (click, drag) = gestures(&canvas);

    press(&click, &drag, 49.49, -0.1);
    update(&drag, 0.2, 0.0);
    click.emit_by_name::<()>("released", &[&1_i32, &49.69_f64, &-0.1_f64]);
    end(&drag, 0.2, 0.0);
    assert_eq!(state.borrow().canvas.selected_count(), 1);
    assert!(state.borrow().canvas.get_shape(first).unwrap().selected);
    assert!(!state.borrow().can_undo());
}
