//! Tests the timing pulley diameter entry and rendered hole.

use gcodekit5_core::shared;
use gcodekit5_designer::DesignerState;
use gcodekit5_designer::model::{DesignTimingPulley, DesignerShape, Point, Shape};
use gcodekit5_settings::SettingsPersistence;
use gcodekit5_ui::ui::gtk::designer_properties::PropertiesPanel;
use gtk4::prelude::*;

fn find_hole_entry(widget: &gtk4::Widget) -> Option<gtk4::Entry> {
    if let Ok(grid) = widget.clone().downcast::<gtk4::Grid>()
        && grid
            .child_at(1, 0)
            .is_some_and(|w| w.is::<gtk4::DropDown>())
        && grid.child_at(1, 1).is_some_and(|w| w.is::<gtk4::Entry>())
        && let Some(entry) = grid
            .child_at(1, 2)
            .and_then(|w| w.downcast::<gtk4::Entry>().ok())
    {
        return Some(entry);
    }

    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(entry) = find_hole_entry(&current) {
            return Some(entry);
        }
        child = current.next_sibling();
    }
    None
}

#[test]
fn test_timing_pulley_diameter_entry_matches_rendered_hole() {
    if !crate::gtk_available("test_timing_pulley_diameter_entry_matches_rendered_hole") {
        return;
    }

    let state = shared(DesignerState::new());
    let id = state
        .borrow_mut()
        .canvas
        .add_shape(Shape::TimingPulley(DesignTimingPulley::new(
            Point::new(0.0, 0.0),
            5.0,
            20,
            9.0,
            8.0,
        )));
    state.borrow_mut().canvas.select_shape(id, false);
    let panel = PropertiesPanel::new(
        state.clone(),
        shared(SettingsPersistence::new()),
        shared(Vec::<Shape>::new()),
    );
    let refresh_panel = panel.clone();
    panel.set_redraw_callback(move || refresh_panel.update_from_selection());
    panel.update_from_selection();
    let entry = find_hole_entry(panel.widget.upcast_ref()).expect("hole diameter entry exists");
    assert_eq!(entry.text(), "8.00");

    entry.set_text("12");
    entry.emit_by_name::<()>("activate", &[]);
    assert_eq!(entry.text(), "12.00");

    {
        let state = state.borrow();
        let shape = &state.canvas.get_shape(id).expect("pulley exists").shape;
        let Shape::TimingPulley(pulley) = shape else {
            panic!("expected timing pulley");
        };
        assert_eq!(pulley.hole_diameter, 12.0);
        let path = pulley.render();
        let starts: Vec<_> = path
            .iter()
            .filter_map(|event| match event {
                lyon::path::Event::Begin { at } => Some(at),
                _ => None,
            })
            .collect();
        assert_eq!(starts.len(), 2);
        assert!((starts[1].x.hypot(starts[1].y) - 6.0).abs() < 1e-5);
    }

    entry.set_text("0");
    entry.emit_by_name::<()>("activate", &[]);
    assert_eq!(entry.text(), "0.00");
    let state = state.borrow();
    let shape = &state.canvas.get_shape(id).expect("pulley exists").shape;
    let Shape::TimingPulley(pulley) = shape else {
        panic!("expected timing pulley");
    };
    assert_eq!(pulley.hole_diameter, 0.0);
    assert_eq!(
        pulley
            .render()
            .iter()
            .filter(|event| matches!(event, lyon::path::Event::Begin { .. }))
            .count(),
        1
    );
}
