//! Tests the designer object-list visibility control.

use gcodekit5_core::shared;
use gcodekit5_designer::DesignerState;
use gcodekit5_ui::ui::gtk::designer_layers::LayersPanel;
use gtk4::prelude::*;

fn visibility_button(widget: &gtk4::Widget) -> Option<gtk4::Button> {
    if widget.has_css_class("object-visibility") {
        return widget.clone().downcast::<gtk4::Button>().ok();
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(button) = visibility_button(&current) {
            return Some(button);
        }
        child = current.next_sibling();
    }
    None
}

#[test]
fn test_object_list_leaves_space_for_editable_name() {
    if !crate::gtk_available("test_object_list_leaves_space_for_editable_name") {
        return;
    }
    let state = shared(DesignerState::new());
    let id = state
        .borrow_mut()
        .canvas
        .add_rectangle(0.0, 0.0, 20.0, 10.0);
    let panel = LayersPanel::new(state.clone(), gtk4::DrawingArea::new());
    panel.refresh(&state);

    let scrolled = panel.widget.last_child().unwrap().prev_sibling().unwrap();
    let list = scrolled
        .downcast::<gtk4::ScrolledWindow>()
        .unwrap()
        .child()
        .unwrap()
        .first_child()
        .unwrap()
        .downcast::<gtk4::ListBox>()
        .unwrap();
    let row = list
        .first_child()
        .unwrap()
        .downcast::<gtk4::ListBoxRow>()
        .unwrap();
    let row_box = row.child().unwrap().downcast::<gtk4::Box>().unwrap();
    let button = row_box.first_child().unwrap();
    let position = button.next_sibling().unwrap();
    let type_label = position
        .next_sibling()
        .unwrap()
        .downcast::<gtk4::Label>()
        .unwrap();
    let name = type_label
        .next_sibling()
        .unwrap()
        .next_sibling()
        .unwrap()
        .downcast::<gtk4::Entry>()
        .unwrap();
    type_label.set_text("Trazado");

    let window = gtk4::Window::builder()
        .default_width(250)
        .default_height(300)
        .child(&panel.widget)
        .build();
    window.present();
    let context = gtk4::glib::MainContext::default();
    while context.pending() {
        context.iteration(false);
    }
    assert!(
        name.width() >= 60 && name.width() > type_label.width(),
        "editable name width: {}, type label width: {}",
        name.width(),
        type_label.width()
    );
    name.set_text("Renamed object");
    assert_eq!(
        state.borrow().canvas.get_shape(id).unwrap().name,
        "Renamed object"
    );
    window.close();
}

#[test]
fn test_object_visibility_button_toggles_and_survives_refresh() {
    if !crate::gtk_available("test_object_visibility_button_toggles_and_survives_refresh") {
        return;
    }
    let state = shared(DesignerState::new());
    let id = state
        .borrow_mut()
        .canvas
        .add_rectangle(0.0, 0.0, 20.0, 10.0);
    let panel = LayersPanel::new(state.clone(), gtk4::DrawingArea::new());
    panel.refresh(&state);

    let button = visibility_button(panel.widget.upcast_ref()).expect("visibility button exists");
    assert_eq!(button.icon_name().as_deref(), Some("view-reveal-symbolic"));
    button.emit_clicked();
    assert!(!state.borrow().canvas.get_shape(id).unwrap().visible);
    assert!(state.borrow().is_modified);
    assert_eq!(button.icon_name().as_deref(), Some("view-conceal-symbolic"));

    panel.refresh(&state);
    let button = visibility_button(panel.widget.upcast_ref()).expect("visibility button exists");
    assert_eq!(button.icon_name().as_deref(), Some("view-conceal-symbolic"));
    button.emit_clicked();
    assert!(state.borrow().canvas.get_shape(id).unwrap().visible);
    assert_eq!(button.icon_name().as_deref(), Some("view-reveal-symbolic"));
}
