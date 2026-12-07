//! Regression tests for designer shortcuts after focus leaves the canvas.

use std::rc::Rc;

use gcodekit5_core::shared;
use gcodekit5_settings::{SettingsController, SettingsDialog, SettingsPersistence};
use gcodekit5_ui::ui::gtk::common::text_dropdown::TextDropDownExt;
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

fn find_button_with_label(widget: &gtk4::Widget, label: &str) -> Option<gtk4::Button> {
    if let Some(button) = widget.downcast_ref::<gtk4::Button>()
        && button.label().as_deref() == Some(label)
    {
        return Some(button.clone());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(button) = find_button_with_label(&current, label) {
            return Some(button);
        }
        child = current.next_sibling();
    }
    None
}

fn find_button_with_tooltip(widget: &gtk4::Widget, tooltip: &str) -> Option<gtk4::Button> {
    if let Some(button) = widget.downcast_ref::<gtk4::Button>()
        && button.tooltip_text().as_deref() == Some(tooltip)
    {
        return Some(button.clone());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(button) = find_button_with_tooltip(&current, tooltip) {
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
fn test_designer_sidebar_can_be_narrowed_and_scrolled() {
    if !crate::gtk_available("test_designer_sidebar_can_be_narrowed_and_scrolled") {
        return;
    }

    let resource_bytes = glib::Bytes::from_static(include_bytes!(concat!(
        env!("OUT_DIR"),
        "/gcodekit5.gresource"
    )));
    let resource = gtk4::gio::Resource::from_data(&resource_bytes).unwrap();
    gtk4::gio::resources_register(&resource);
    let display = gtk4::gdk::Display::default().unwrap();
    let provider = gtk4::CssProvider::new();
    provider.load_from_string(include_str!("../src/ui/gtk/style.css"));
    gtk4::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let settings = Rc::new(SettingsController::new(
        shared(SettingsDialog::new()),
        shared(SettingsPersistence::new()),
    ));
    let view = DesignerView::new(None, settings, None);
    let paned = view
        .widget
        .first_child()
        .unwrap()
        .first_child()
        .unwrap()
        .downcast::<gtk4::Paned>()
        .unwrap();
    let scroll = paned
        .start_child()
        .unwrap()
        .downcast::<gtk4::ScrolledWindow>()
        .unwrap();
    let sidebar = scroll
        .child()
        .unwrap()
        .downcast::<gtk4::Viewport>()
        .unwrap()
        .child()
        .unwrap()
        .downcast::<gtk4::Box>()
        .unwrap();
    let view_controls = sidebar
        .last_child()
        .unwrap()
        .downcast::<gtk4::Expander>()
        .unwrap();
    assert_eq!(view_controls.label().as_deref(), Some("Visualization"));
    view_controls.set_label(Some("Visualización"));
    let controls = view_controls
        .child()
        .unwrap()
        .downcast::<gtk4::Box>()
        .unwrap();
    let grid_toggle = controls
        .first_child()
        .unwrap()
        .downcast::<gtk4::CheckButton>()
        .unwrap();
    grid_toggle.set_label(Some("Mostrar rejilla"));
    let grid_spacing = grid_toggle
        .next_sibling()
        .unwrap()
        .downcast::<gtk4::DropDown>()
        .unwrap();
    assert_eq!(grid_spacing.tooltip_text().as_deref(), Some("Grid spacing"));
    assert_eq!(
        grid_spacing.active_id().unwrap().parse::<f64>().unwrap(),
        view.canvas.state.borrow().grid_spacing_mm
    );
    assert_eq!(grid_spacing.active_id().as_deref(), Some("50"));
    assert_eq!(grid_spacing.active_text().as_deref(), Some("50.000 mm"));
    assert!(grid_spacing.set_active_id(Some("25")));
    assert_eq!(view.canvas.state.borrow().grid_spacing_mm, 25.0);
    grid_toggle.set_active(false);
    assert!(!view.canvas.state.borrow().show_grid);
    let snap_toggle = grid_spacing
        .next_sibling()
        .unwrap()
        .next_sibling()
        .unwrap()
        .downcast::<gtk4::CheckButton>()
        .unwrap();
    snap_toggle.set_label(Some("Forzar cursor"));
    snap_toggle.set_active(true);
    assert!(view.canvas.state.borrow().snap_enabled);
    let threshold = snap_toggle
        .next_sibling()
        .unwrap()
        .downcast::<gtk4::SpinButton>()
        .unwrap();
    assert_eq!(
        threshold.tooltip_text().as_deref(),
        Some("Snap threshold in mm")
    );
    threshold.set_value(2.5);
    assert_eq!(view.canvas.state.borrow().snap_threshold_mm, 2.5);
    sidebar.append(&gtk4::Label::new(Some(
        "A deliberately long control label to exercise horizontal scrolling",
    )));

    let library = find_button_with_label(view.toolbox.widget.upcast_ref(), "Library")
        .expect("library button");
    let settings = find_button_with_tooltip(view.toolbox.widget.upcast_ref(), "Tool Settings")
        .expect("tool settings button");
    let stock = find_button_with_tooltip(view.toolbox.widget.upcast_ref(), "Stock Settings")
        .expect("stock settings button");
    let toolbox_scroll = view
        .toolbox
        .widget
        .first_child()
        .unwrap()
        .downcast::<gtk4::ScrolledWindow>()
        .unwrap();
    let content = toolbox_scroll
        .child()
        .unwrap()
        .downcast::<gtk4::Viewport>()
        .unwrap()
        .child()
        .unwrap();
    let mut frames = Vec::new();
    let mut child = content.first_child();
    while let Some(current) = child {
        child = current.next_sibling();
        if let Ok(frame) = current.downcast::<gtk4::Frame>() {
            frames.push(frame);
        }
    }
    assert_eq!(frames.len(), 3);
    frames[0].set_label(Some("Tipo de Máquina"));
    let generate = frames[2]
        .child()
        .unwrap()
        .first_child()
        .unwrap()
        .downcast::<gtk4::Button>()
        .unwrap();
    let generate_label = generate.child().unwrap().downcast::<gtk4::Label>().unwrap();
    generate_label.set_text("Generar G-Code");
    library.set_label("Biblioteca");
    for button in [&settings, &stock] {
        let image = button.child().unwrap().downcast::<gtk4::Picture>().unwrap();
        let paintable = image.paintable().expect("settings icon loaded");
        assert_eq!(
            (paintable.intrinsic_width(), paintable.intrinsic_height()),
            (48, 48)
        );
    }
    assert!(!stock.is_sensitive());
    let laser = frames[0]
        .child()
        .unwrap()
        .first_child()
        .unwrap()
        .downcast::<gtk4::CheckButton>()
        .unwrap();
    let cnc = laser
        .next_sibling()
        .unwrap()
        .downcast::<gtk4::CheckButton>()
        .unwrap();
    cnc.set_active(true);
    assert!(stock.is_sensitive());
    laser.set_active(true);
    assert!(!stock.is_sensitive());
    cnc.set_active(true);

    let window = gtk4::Window::builder()
        .default_width(1400)
        .default_height(700)
        .child(&view.widget)
        .build();
    window.present();
    let context = glib::MainContext::default();
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(250);
    while std::time::Instant::now() < deadline {
        while context.pending() {
            context.iteration(false);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(
        scroll.width() <= 145,
        "initial sidebar width: {}",
        scroll.width()
    );
    paned.set_position(140);
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(100);
    while std::time::Instant::now() < deadline {
        while context.pending() {
            context.iteration(false);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }

    let settings_frame_height = frames[1].height();
    view_controls.set_expanded(false);
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(150);
    while std::time::Instant::now() < deadline {
        while context.pending() {
            context.iteration(false);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(
        frames[1].height(),
        settings_frame_height,
        "settings frame expanded when visualization was collapsed"
    );
    for button in [&settings, &stock] {
        let image = button.child().unwrap();
        assert_eq!((image.width(), image.height()), (48, 48));
    }
    view_controls.set_expanded(true);
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(150);
    while std::time::Instant::now() < deadline {
        while context.pending() {
            context.iteration(false);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }

    assert!(scroll.width() <= 145, "sidebar width: {}", scroll.width());
    let adjustment = scroll.hadjustment();
    assert!(adjustment.upper() > adjustment.page_size());
    let grid = content
        .first_child()
        .unwrap()
        .downcast::<gtk4::Grid>()
        .unwrap();
    let bounds = grid.compute_bounds(&scroll).unwrap();
    let view_bounds = view_controls.compute_bounds(&scroll).unwrap();
    assert!(
        view_bounds.x() + view_bounds.width() <= scroll.width() as f32,
        "view controls bounds: {view_bounds:?}, sidebar width: {}",
        scroll.width()
    );
    assert!(
        bounds.x() >= 0.0 && bounds.x() + bounds.width() <= scroll.width() as f32,
        "tool grid bounds: {bounds:?}, sidebar width: {}",
        scroll.width()
    );
    for frame in &frames {
        let frame_bounds = frame.compute_bounds(&scroll).unwrap();
        assert!(
            frame_bounds.x() + frame_bounds.width() <= scroll.width() as f32,
            "frame bounds: {frame_bounds:?}, sidebar width: {}",
            scroll.width()
        );
        assert!(
            frame_bounds.width() <= bounds.width(),
            "frame width: {}, tool grid width: {}",
            frame_bounds.width(),
            bounds.width()
        );
    }
    assert_eq!(generate_label.text(), "Generar G-Code");
    assert!(
        generate_label.layout().pixel_size().0 <= generate_label.width(),
        "G-code label exceeds its allocated width"
    );
    for (mode, label) in [
        ("Maschinenmodus", "G-Code erzeugen"),
        ("Mode machine", "Générer le G-code"),
        ("Modalità macchina", "Genera G-Code"),
        ("Modo da máquina", "Gerar G-Code"),
    ] {
        frames[0].set_label(Some(mode));
        generate_label.set_text(label);
        for frame in [&frames[0], &frames[2]] {
            assert!(
                frame.measure(gtk4::Orientation::Horizontal, -1).1 <= bounds.width() as i32,
                "{mode}: {label}: frame width exceeds tool grid"
            );
        }
    }
    for button in [&library, &settings, &stock] {
        let bounds = button.compute_bounds(&scroll).unwrap();
        assert!(
            bounds.x() >= 0.0 && bounds.x() + bounds.width() <= scroll.width() as f32,
            "button {:?} bounds: {bounds:?}, sidebar width: {}",
            button.label(),
            scroll.width()
        );
    }
    for button in [&settings, &stock] {
        let image = button.child().unwrap().downcast::<gtk4::Picture>().unwrap();
        assert_eq!(
            (image.width(), image.height()),
            (48, 48),
            "settings image allocation"
        );
        assert_eq!(
            button.width(),
            button.height(),
            "settings button should be square"
        );
    }
    adjustment.set_value(adjustment.upper() - adjustment.page_size());
    assert!(adjustment.value() > 0.0);
    for (button, title) in [(&settings, "Tool Settings"), (&stock, "Stock Settings")] {
        button.emit_clicked();
        let dialog = gtk4::Window::list_toplevels()
            .into_iter()
            .filter_map(|widget| widget.downcast::<gtk4::Window>().ok())
            .find(|window| window.title().as_deref() == Some(title) && window.is_visible())
            .expect("settings dialog is visible");
        dialog.set_visible(false);
    }
    window.close();
    gtk4::style_context_remove_provider_for_display(&display, &provider);
    gtk4::gio::resources_unregister(&resource);
}

#[test]
fn test_designer_view_controls_use_imperial_units() {
    if !crate::gtk_available("test_designer_view_controls_use_imperial_units") {
        return;
    }

    let persistence = shared(SettingsPersistence::new());
    persistence.borrow_mut().config_mut().ui.measurement_system =
        gcodekit5_core::units::MeasurementSystem::Imperial;
    let settings = Rc::new(SettingsController::new(
        shared(SettingsDialog::new()),
        persistence,
    ));
    let view = DesignerView::new(None, settings, None);
    let paned = view
        .widget
        .first_child()
        .unwrap()
        .first_child()
        .unwrap()
        .downcast::<gtk4::Paned>()
        .unwrap();
    let sidebar = paned
        .start_child()
        .unwrap()
        .downcast::<gtk4::ScrolledWindow>()
        .unwrap()
        .child()
        .unwrap()
        .downcast::<gtk4::Viewport>()
        .unwrap()
        .child()
        .unwrap();
    let expander = sidebar
        .last_child()
        .unwrap()
        .downcast::<gtk4::Expander>()
        .unwrap();
    let controls = expander.child().unwrap().downcast::<gtk4::Box>().unwrap();
    let spacing = controls
        .first_child()
        .unwrap()
        .next_sibling()
        .unwrap()
        .downcast::<gtk4::DropDown>()
        .unwrap();
    assert_eq!(spacing.active_text().as_deref(), Some("1.969 in"));
    assert_eq!(spacing.active_id().as_deref(), Some("50"));
    let threshold = spacing
        .next_sibling()
        .unwrap()
        .next_sibling()
        .unwrap()
        .next_sibling()
        .unwrap()
        .downcast::<gtk4::SpinButton>()
        .unwrap();
    assert_eq!(
        threshold.tooltip_text().as_deref(),
        Some("Snap threshold in inches")
    );
    threshold.set_value(0.1);
    assert!((view.canvas.state.borrow().snap_threshold_mm - 2.54).abs() < 1e-6);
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
