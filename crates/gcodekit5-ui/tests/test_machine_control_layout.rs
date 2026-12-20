//! Tests for the Machine Control panel layout.

use gcodekit5_core::shared;
use gcodekit5_devicedb::{DeviceManager, DeviceUiController};
use gcodekit5_settings::{SettingsController, SettingsDialog, SettingsPersistence};
use gcodekit5_ui::ui::gtk::device_manager::DeviceManagerWindow;
use gcodekit5_ui::ui::gtk::machine_control::MachineControlView;
use gtk4::prelude::*;
use gtk4::{Box, Orientation, Paned, ScrolledWindow};
use std::rc::Rc;
use std::sync::Arc;

fn device_manager() -> Rc<DeviceManagerWindow> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/temp/device-manager-layout.json");
    let controller = Rc::new(DeviceUiController::new(Arc::new(DeviceManager::new(path))));
    let settings = Rc::new(SettingsController::new(
        shared(SettingsDialog::new()),
        shared(SettingsPersistence::new()),
    ));
    DeviceManagerWindow::new(controller, settings)
}

#[test]
fn test_machine_control_places_device_manager_above_both_lower_panels() {
    if !crate::gtk_available("test_machine_control_places_device_manager_above_both_lower_panels") {
        return;
    }

    let manager = device_manager();
    let view = MachineControlView::new(None, None, None, None, None);
    let manager_scroller = manager
        .widget
        .parent()
        .expect("manager is embedded")
        .parent()
        .expect("manager viewport is embedded")
        .downcast::<ScrolledWindow>()
        .expect("manager is scrollable");
    let center = manager_scroller
        .parent()
        .expect("manager has a parent")
        .downcast::<Paned>()
        .expect("center uses a vertical split");

    assert_eq!(center.orientation(), Orientation::Vertical);
    assert_eq!(
        center.start_child(),
        Some(manager_scroller.clone().upcast())
    );
    let lower = center
        .end_child()
        .expect("lower panels exist")
        .downcast::<Box>()
        .expect("lower panels are in a row");
    assert_eq!(lower.orientation(), Orientation::Horizontal);
    assert!(lower.is_homogeneous());
    let first = lower.first_child().expect("visualizer exists");
    let second = first.next_sibling().expect("machine controls exist");
    assert!(second.next_sibling().is_none());
    assert!(center.is_ancestor(&view.widget));

    view.widget.allocate(2400, 1600, -1, None);
    center.set_position(800);
    view.widget.allocate(2400, 1600, -1, None);
    let manager_height = manager_scroller.height();
    let manager_widget_height = manager.widget.height();
    let lower_height = lower.height();
    view.widget.allocate(2400, 2000, -1, None);
    assert_eq!(manager_scroller.height(), manager_height + 400);
    assert_eq!(manager.widget.height(), manager_widget_height + 400);
    assert_eq!(lower.height(), lower_height);
}

#[test]
fn test_device_manager_sidebar_keeps_its_minimum_width() {
    if !crate::gtk_available("test_device_manager_sidebar_keeps_its_minimum_width") {
        return;
    }

    let manager = device_manager();
    let sidebar = manager.widget.start_child().expect("device sidebar exists");

    assert!(!manager.widget.shrinks_start_child());
    assert!(sidebar.measure(Orientation::Horizontal, -1).0 >= 250);
}
