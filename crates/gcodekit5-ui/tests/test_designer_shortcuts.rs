//! Regression tests for designer shortcuts after focus leaves the canvas.

use std::rc::Rc;

use gcodekit5_core::shared;
use gcodekit5_settings::{SettingsController, SettingsDialog, SettingsPersistence};
use gcodekit5_ui::ui::gtk::designer::DesignerView;
use glib::translate::IntoGlib;
use gtk4::gdk::{Key, ModifierType};
use gtk4::prelude::*;

fn find_help_button(widget: &gtk4::Widget) -> Option<gtk4::Button> {
    if let Some(button) = widget.downcast_ref::<gtk4::Button>()
        && button.label().as_deref() == Some("?")
    {
        return Some(button.clone());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(button) = find_help_button(&current) {
            return Some(button);
        }
        child = current.next_sibling();
    }
    None
}

fn press(controller: &gtk4::EventControllerKey, key: Key, modifiers: ModifierType) -> bool {
    controller.emit_by_name("key-pressed", &[&key.into_glib(), &0_u32, &modifiers])
}

#[test]
fn test_designer_shortcuts_after_toolbar_focus_and_during_text_entry() {
    if !crate::gtk_available("test_designer_shortcuts_after_toolbar_focus_and_during_text_entry") {
        return;
    }

    let settings = Rc::new(SettingsController::new(
        shared(SettingsDialog::new()),
        shared(SettingsPersistence::new()),
    ));
    let view = DesignerView::new(None, settings, None);
    let entry = gtk4::Entry::new();
    view.widget.append(&entry);
    let window = gtk4::Window::builder()
        .default_width(1000)
        .default_height(700)
        .child(&view.widget)
        .build();
    window.present();
    let context = glib::MainContext::default();
    while context.pending() {
        context.iteration(false);
    }

    let controllers = view.widget.observe_controllers();
    let controller = (0..controllers.n_items())
        .filter_map(|index| controllers.item(index))
        .find_map(|item| item.downcast::<gtk4::EventControllerKey>().ok())
        .expect("designer shortcut controller");
    assert_eq!(
        controller.propagation_phase(),
        gtk4::PropagationPhase::Capture
    );
    assert_eq!(controller.propagation_limit(), gtk4::PropagationLimit::None);

    let help = find_help_button(view.widget.upcast_ref()).expect("help button");
    help.grab_focus();
    help.emit_clicked();
    while context.pending() {
        context.iteration(false);
    }
    let zoom = view.canvas.state.borrow().canvas.zoom();
    assert!(press(&controller, Key::plus, ModifierType::empty()));
    assert!(view.canvas.state.borrow().canvas.zoom() > zoom);
    assert!(press(&controller, Key::minus, ModifierType::empty()));
    assert!((view.canvas.state.borrow().canvas.zoom() - zoom).abs() < 1e-9);
    for key in [Key::f, Key::d] {
        view.canvas.state.borrow_mut().canvas.set_zoom(0.1);
        assert!(press(&controller, key, ModifierType::empty()));
        assert_ne!(view.canvas.state.borrow().canvas.zoom(), 0.1);
    }
    assert!(press(&controller, Key::r, ModifierType::empty()));
    assert_eq!(view.canvas.state.borrow().canvas.zoom(), 1.0);

    if let Some(popover) = help.first_child().and_downcast::<gtk4::Popover>() {
        popover.popdown();
    }
    entry.grab_focus();
    assert!(
        !press(&controller, Key::plus, ModifierType::empty()),
        "typing must not trigger designer shortcuts"
    );
    assert!(!press(&controller, Key::Delete, ModifierType::empty()));
    assert!(!press(&controller, Key::c, ModifierType::CONTROL_MASK));
    assert_eq!(view.canvas.state.borrow().canvas.zoom(), 1.0);
    window.close();
}
