//! Regression tests for designer shortcuts after focus leaves the canvas.

use std::rc::Rc;

use gcodekit5_core::shared;
use gcodekit5_settings::{SettingsController, SettingsDialog, SettingsPersistence};
use gcodekit5_ui::ui::gtk::common::text_dropdown::TextDropDownExt;
use gcodekit5_ui::ui::gtk::designer::DesignerView;
use gcodekit5_ui::ui::gtk::designer_properties::PropertiesPanel;
use glib::translate::IntoGlib;
use gtk4::gdk::{Key, ModifierType};
use gtk4::prelude::*;

#[test]
fn test_designer_sidebar_fits_at_1280_by_800() {
    if !crate::gtk_available("test_designer_sidebar_fits_at_1280_by_800") {
        return;
    }

    let resource_bytes = glib::Bytes::from_static(include_bytes!(concat!(
        env!("OUT_DIR"),
        "/gcodekit5.gresource"
    )));
    let resource = gtk4::gio::Resource::from_data(&resource_bytes).unwrap();
    gtk4::gio::resources_register(&resource);
    let provider = gtk4::CssProvider::new();
    provider.load_from_string(include_str!("../src/ui/gtk/style.css"));
    gtk4::style_context_add_provider_for_display(
        &gtk4::gdk::Display::default().unwrap(),
        &provider,
        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );

    let settings = Rc::new(SettingsController::new(
        shared(SettingsDialog::new()),
        shared(SettingsPersistence::new()),
    ));
    let view = DesignerView::new(None, settings.clone(), None);
    let sidebar = view.toolbox.widget.parent().expect("sidebar");
    let controls = sidebar.last_child().expect("view controls");
    let container = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let header = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    header.set_height_request(150);
    container.append(&header);
    let stack = gtk4::Stack::new();
    stack.set_vhomogeneous(false);
    stack.add_named(&view.widget, Some("designer"));
    let machine = gcodekit5_ui::ui::gtk::machine_control::MachineControlView::new(
        None, None, None, None, None,
    );
    stack.add_named(&machine.widget, Some("machine"));
    let cam = gcodekit5_ui::ui::gtk::cam_tools::CamToolsView::new(settings, None, |_| {});
    stack.add_named(cam.widget(), Some("cam"));
    stack.set_visible_child_name("designer");
    container.append(&stack);
    let outer = gtk4::ScrolledWindow::new();
    outer.set_child(Some(&container));
    let window = gtk4::Window::builder()
        .default_width(1280)
        .default_height(800)
        .child(&outer)
        .build();
    window.present();
    let context = glib::MainContext::default();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while (controls.height() == 0 || window.height() == 0) && std::time::Instant::now() < deadline {
        while context.pending() {
            context.iteration(false);
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let bounds = controls.compute_bounds(&window).expect("controls bounds");
    let adjustment = outer.vadjustment();
    let mode_frame = view
        .toolbox
        .widget
        .first_child()
        .and_downcast::<gtk4::ScrolledWindow>()
        .and_then(|scroll| scroll.child())
        .and_downcast::<gtk4::Viewport>()
        .and_then(|viewport| viewport.child())
        .and_then(|content| content.last_child())
        .expect("mode frame");
    let frame_bounds = mode_frame.compute_bounds(&window).expect("mode bounds");
    let gap = bounds.y() - (frame_bounds.y() + frame_bounds.height());
    assert!(bounds.y() + bounds.height() <= window.height() as f32);
    assert!(adjustment.upper() <= adjustment.page_size());
    assert!(gap <= 30.0, "unused sidebar space: {gap}px");

    let sidebar_scroll = sidebar
        .parent()
        .and_then(|viewport| viewport.parent())
        .and_downcast::<gtk4::ScrolledWindow>()
        .expect("sidebar scroller");
    window.set_default_size(1280, 400);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while window.height() > 400 && std::time::Instant::now() < deadline {
        while context.pending() {
            context.iteration(false);
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let sidebar_adjustment = sidebar_scroll.vadjustment();
    let toolbox_adjustment = view
        .toolbox
        .widget
        .first_child()
        .and_downcast::<gtk4::ScrolledWindow>()
        .expect("toolbox scroller")
        .vadjustment();
    let outer_adjustment = outer.vadjustment();
    assert!(
        [&sidebar_adjustment, &toolbox_adjustment, &outer_adjustment]
            .iter()
            .any(|adjustment| adjustment.upper() > adjustment.page_size())
    );
    for adjustment in [&sidebar_adjustment, &toolbox_adjustment, &outer_adjustment] {
        adjustment.set_value(adjustment.upper() - adjustment.page_size());
    }
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(200);
    while std::time::Instant::now() < deadline {
        while context.pending() {
            context.iteration(false);
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let bounds = controls
        .compute_bounds(&window)
        .expect("scrolled controls bounds");
    assert!(bounds.y() + bounds.height() <= window.height() as f32);
    window.close();
}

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

fn find_mask_button(widget: &gtk4::Widget) -> Option<gtk4::Button> {
    if widget.has_css_class("mask-group-button") {
        return widget.clone().downcast::<gtk4::Button>().ok();
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(button) = find_mask_button(&current) {
            return Some(button);
        }
        child = current.next_sibling();
    }
    None
}

fn find_generate_button(widget: &gtk4::Widget) -> Option<gtk4::Button> {
    if let Some(button) = widget.downcast_ref::<gtk4::Button>()
        && button
            .child()
            .and_then(|child| child.downcast::<gtk4::Label>().ok())
            .is_some_and(|label| label.text() == "Generate G-Code")
    {
        return Some(button.clone());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(button) = find_generate_button(&current) {
            return Some(button);
        }
        child = current.next_sibling();
    }
    None
}

fn find_frame(widget: &gtk4::Widget, title: &str) -> Option<gtk4::Frame> {
    if let Some(frame) = widget.downcast_ref::<gtk4::Frame>()
        && frame
            .label_widget()
            .and_then(|label| label.downcast::<gtk4::Label>().ok())
            .is_some_and(|label| label.text() == title)
    {
        return Some(frame.clone());
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(frame) = find_frame(&current, title) {
            return Some(frame);
        }
        child = current.next_sibling();
    }
    None
}

fn commit_entry(entry: &gtk4::Entry, value: &str) {
    entry.set_text(value);
    entry.emit_by_name::<()>("activate", &[]);
    let controllers = entry.observe_controllers();
    for index in 0..controllers.n_items() {
        if let Some(focus) = controllers
            .item(index)
            .and_then(|item| item.downcast::<gtk4::EventControllerFocus>().ok())
        {
            focus.emit_by_name::<()>("leave", &[]);
        }
    }
}

fn find_toplevel_button(label: &str) -> Option<gtk4::Button> {
    gtk4::Window::list_toplevels()
        .into_iter()
        .find_map(|window| find_button_with_label(&window, label))
}

fn count_group_badges(widget: &gtk4::Widget, text: &str) -> usize {
    let mut count = usize::from(
        widget.has_css_class("group-badge")
            && widget
                .downcast_ref::<gtk4::Label>()
                .is_some_and(|label| label.text() == text),
    );
    let mut child = widget.first_child();
    while let Some(current) = child {
        count += count_group_badges(&current, text);
        child = current.next_sibling();
    }
    count
}

fn wait_for_toolbar_refresh() {
    std::thread::sleep(std::time::Duration::from_millis(200));
    let context = gtk4::glib::MainContext::default();
    while context.pending() {
        context.iteration(false);
    }
}

fn assert_circle_burns_are_clipped(gcode: &str) {
    let (mut x, mut y, mut power, mut laser_on) = (0.0_f64, 0.0_f64, 0_u32, false);
    let mut burns = 0;
    for line in gcode.lines() {
        let (mut next_x, mut next_y, mut moving) = (x, y, false);
        for word in line.split(';').next().unwrap().split_whitespace() {
            if let Some(value) = word.strip_prefix('X') {
                next_x = value.parse().unwrap();
                moving = true;
            } else if let Some(value) = word.strip_prefix('Y') {
                next_y = value.parse().unwrap();
                moving = true;
            } else if let Some(value) = word.strip_prefix('S') {
                power = value.parse().unwrap();
            } else if word == "M4" || word == "M3" {
                laser_on = true;
            } else if word == "M5" {
                laser_on = false;
            }
        }
        if moving && laser_on && power > 0 {
            for (px, py) in [(x, y), (next_x, next_y)] {
                assert!((px - 50.0).hypot(py - 50.0) <= 1.0 + 1e-8, "{line}");
            }
            burns += 1;
        }
        (x, y) = (next_x, next_y);
    }
    assert!(burns > 0, "{gcode}");
}

#[test]
fn test_mask_toolbar_selection_and_group_creation() {
    use gcodekit5_designer::model::{
        DesignCircle, DesignEllipse, DesignLine, DesignPath, DesignRectangle, DesignTriangle,
        Point, RasterImage, Shape,
    };

    if !crate::gtk_available("test_mask_toolbar_selection_and_group_creation") {
        return;
    }
    let resource_bytes = glib::Bytes::from_static(include_bytes!(concat!(
        env!("OUT_DIR"),
        "/gcodekit5.gresource"
    )));
    let resource = gtk4::gio::Resource::from_data(&resource_bytes).unwrap();
    gtk4::gio::resources_register(&resource);
    let settings = Rc::new(SettingsController::new(
        shared(SettingsDialog::new()),
        shared(SettingsPersistence::new()),
    ));
    let view = DesignerView::new(None, settings, None);
    let button = find_mask_button(view.widget.upcast_ref()).expect("mask button");
    let union = find_button_with_tooltip(view.widget.upcast_ref(), "Union").expect("union button");
    assert!(button.prev_sibling().unwrap().is::<gtk4::Separator>());
    assert!(!button.is_sensitive());

    let (image, circle, rectangle, triangle, ellipse, line, open, closed) = {
        let mut state = view.canvas.state.borrow_mut();
        let image = state.add_shape_with_undo(Shape::RasterImage(RasterImage::default()));
        let circle =
            state.add_shape_with_undo(Shape::Circle(DesignCircle::new(Point::new(0.0, 0.0), 5.0)));
        let rectangle =
            state.add_shape_with_undo(Shape::Rectangle(DesignRectangle::new(0.0, 0.0, 10.0, 10.0)));
        let triangle = state.add_shape_with_undo(Shape::Triangle(DesignTriangle::new(
            Point::new(0.0, 0.0),
            10.0,
            10.0,
        )));
        let ellipse = state.add_shape_with_undo(Shape::Ellipse(DesignEllipse::new(
            Point::new(0.0, 0.0),
            5.0,
            3.0,
        )));
        let line = state.add_shape_with_undo(Shape::Line(DesignLine::new(
            Point::new(0.0, 0.0),
            Point::new(10.0, 10.0),
        )));
        let points = [
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 10.0),
        ];
        let open = state.add_shape_with_undo(Shape::Path(DesignPath::from_points(&points, false)));
        let closed = state.add_shape_with_undo(Shape::Path(DesignPath::from_points(&points, true)));
        state.canvas.deselect_all();
        state.canvas.select_shape(image, false);
        state.canvas.select_shape(line, true);
        (
            image, circle, rectangle, triangle, ellipse, line, open, closed,
        )
    };
    wait_for_toolbar_refresh();
    assert!(!button.is_sensitive());
    assert!(!union.is_sensitive());
    {
        let mut state = view.canvas.state.borrow_mut();
        state.canvas.select_shape(image, false);
        state.canvas.select_shape(open, true);
    }
    wait_for_toolbar_refresh();
    assert!(!button.is_sensitive());
    for boundary in [rectangle, triangle, ellipse, closed] {
        let mut state = view.canvas.state.borrow_mut();
        state.canvas.select_shape(image, false);
        state.canvas.select_shape(boundary, true);
        drop(state);
        wait_for_toolbar_refresh();
        assert!(button.is_sensitive());
    }
    {
        let mut state = view.canvas.state.borrow_mut();
        state.canvas.deselect_all();
        state.canvas.select_shape(image, false);
        state.canvas.select_shape(circle, true);
    }
    wait_for_toolbar_refresh();
    assert!(button.is_sensitive());
    assert!(!union.is_sensitive());
    button.emit_clicked();
    let state = view.canvas.state.borrow();
    let group = state.canvas.get_shape(image).unwrap().group_id.unwrap();
    assert_eq!(
        state.canvas.get_shape(circle).unwrap().group_id,
        Some(group)
    );
    assert_eq!(state.canvas.get_shape(rectangle).unwrap().group_id, None);
    assert_eq!(state.canvas.get_shape(line).unwrap().group_id, None);
    drop(state);
    assert_eq!(
        count_group_badges(view.widget.upcast_ref(), &format!("G:{group}")),
        2
    );
    wait_for_toolbar_refresh();
    assert!(!button.is_sensitive());
}

#[test]
fn test_mask_group_shows_and_edits_raster_properties() {
    use gcodekit5_designer::DesignerState;
    use gcodekit5_designer::designer_state::MachineMode;
    use gcodekit5_designer::model::{
        DesignCircle, DesignEllipse, DesignRectangle, DesignTriangle, Point, RasterImage, Shape,
    };
    use std::io::Cursor;

    if !crate::gtk_available("test_mask_group_shows_and_edits_raster_properties") {
        return;
    }
    let mut png = Cursor::new(Vec::new());
    image::DynamicImage::ImageLuma8(image::GrayImage::from_pixel(10, 10, image::Luma([255])))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let state = shared(DesignerState::new());
    let (image_id, circle_id) = {
        let mut state = state.borrow_mut();
        state.set_machine_mode(MachineMode::Laser2D);
        let mut image =
            RasterImage::new(0, Point::new(7.0, 7.0), 10.0, 10.0, png.into_inner(), None);
        image.ppi = 25.4;
        image.invert = false;
        let image_id = state.add_shape_with_undo(Shape::RasterImage(image));
        let circle_id =
            state.add_shape_with_undo(Shape::Circle(DesignCircle::new(Point::new(7.0, 7.0), 3.0)));
        state.canvas.deselect_all();
        state.canvas.select_shape(image_id, false);
        state.canvas.select_shape(circle_id, true);
        state.create_mask_group().unwrap();
        (image_id, circle_id)
    };
    let panel = PropertiesPanel::new(
        state.clone(),
        shared(SettingsPersistence::new()),
        shared(Vec::<Shape>::new()),
    );
    let image_frame = find_frame(panel.widget.upcast_ref(), "Laser Engraving").unwrap();
    let object_frame = find_frame(panel.widget.upcast_ref(), "Laser Config (Object)").unwrap();
    let grid = image_frame
        .child()
        .unwrap()
        .downcast::<gtk4::Grid>()
        .unwrap();
    let feed = grid
        .child_at(1, 0)
        .unwrap()
        .downcast::<gtk4::Entry>()
        .unwrap();
    let power = grid
        .child_at(1, 3)
        .unwrap()
        .downcast::<gtk4::Entry>()
        .unwrap();
    let scan = grid
        .child_at(1, 5)
        .unwrap()
        .downcast::<gtk4::DropDown>()
        .unwrap();

    for selected in [circle_id, image_id] {
        state.borrow_mut().canvas.select_shape(selected, false);
        panel.update_from_selection();
        assert!(image_frame.is_visible());
        assert!(!object_frame.is_visible());
        assert_eq!(feed.text(), "5000");
    }
    commit_entry(&feed, "1650");
    commit_entry(&power, "40");
    scan.set_active_id(Some("vertical"));
    {
        let state = state.borrow();
        let Shape::RasterImage(image) = &state.canvas.get_shape(image_id).unwrap().shape else {
            panic!("expected raster image");
        };
        assert_eq!(image.feed_rate, 1650.0);
        assert_eq!(image.max_power, 40.0);
        assert_eq!(image.scan_direction, "vertical");
    }
    let gcode = state.borrow_mut().generate_gcode(None);
    assert!(gcode.contains("F1650"), "{gcode}");
    assert!(gcode.contains("S400"), "{gcode}");
    assert!(gcode.contains("G0 Y"), "{gcode}");
    state.borrow_mut().undo();
    {
        let state = state.borrow();
        let Shape::RasterImage(image) = &state.canvas.get_shape(image_id).unwrap().shape else {
            panic!("expected raster image");
        };
        assert_eq!(image.scan_direction, "horizontal");
    }
    state.borrow_mut().undo();
    state.borrow_mut().redo();
    {
        let state = state.borrow();
        let Shape::RasterImage(image) = &state.canvas.get_shape(image_id).unwrap().shape else {
            panic!("expected raster image");
        };
        assert_eq!(image.max_power, 40.0);
    }

    {
        let mut state = state.borrow_mut();
        state.canvas.deselect_all();
        state.canvas.get_shape_mut(circle_id).unwrap().selected = true;
        state.canvas.set_selected_id(Some(circle_id));
    }
    panel.update_from_selection();
    assert!(image_frame.is_visible());
    assert!(!object_frame.is_visible());
    scan.set_active_id(Some("vertical"));
    {
        let state = state.borrow();
        let image_obj = state.canvas.get_shape(image_id).unwrap();
        assert!(!image_obj.selected);
        let Shape::RasterImage(image) = &image_obj.shape else {
            panic!("expected raster image");
        };
        assert_eq!(image.scan_direction, "vertical");
    }
    let gcode = state.borrow_mut().generate_gcode(None);
    assert!(
        gcode.contains(&format!("Raster Image ID={image_id}")),
        "{gcode}"
    );
    assert!(gcode.contains("F1650"), "{gcode}");
    assert!(gcode.contains("S400"), "{gcode}");

    let rectangle_id = state
        .borrow_mut()
        .add_shape_with_undo(Shape::Rectangle(DesignRectangle::new(30.0, 30.0, 2.0, 2.0)));
    {
        let mut state = state.borrow_mut();
        state.canvas.select_shape(circle_id, false);
        state.canvas.select_shape(rectangle_id, true);
    }
    panel.update_from_selection();
    assert!(!image_frame.is_visible());

    state.borrow_mut().canvas.select_shape(circle_id, false);
    state.borrow_mut().ungroup_selected();
    state.borrow_mut().canvas.select_shape(circle_id, false);
    panel.update_from_selection();
    assert!(!image_frame.is_visible());
    assert!(object_frame.is_visible());

    state.borrow_mut().canvas.select_shape(image_id, false);
    panel.update_from_selection();
    assert!(image_frame.is_visible());
    assert!(!object_frame.is_visible());
    commit_entry(&feed, "1800");
    {
        let state = state.borrow();
        let Shape::RasterImage(image) = &state.canvas.get_shape(image_id).unwrap().shape else {
            panic!("expected raster image");
        };
        assert_eq!(image.feed_rate, 1800.0);
    }

    for boundary in [
        Shape::Rectangle(DesignRectangle::new(4.0, 4.0, 6.0, 5.0)),
        Shape::Triangle(DesignTriangle::new(Point::new(7.0, 7.0), 6.0, 5.0)),
        Shape::Ellipse(DesignEllipse::new(Point::new(7.0, 7.0), 3.0, 2.0)),
    ] {
        let boundary_id = {
            let mut state = state.borrow_mut();
            let boundary_id = state.add_shape_with_undo(boundary);
            state.canvas.select_shape(image_id, false);
            state.canvas.select_shape(boundary_id, true);
            state.create_mask_group().unwrap();
            state.canvas.select_shape(boundary_id, false);
            boundary_id
        };
        panel.update_from_selection();
        assert!(image_frame.is_visible());
        assert!(!object_frame.is_visible());
        assert_eq!(feed.text(), "1800");
        let gcode = state.borrow_mut().generate_gcode(None);
        assert!(gcode.contains("F1800"), "{gcode}");
        assert!(
            !gcode.contains(&format!("Shape ID={boundary_id},")),
            "{gcode}"
        );
        {
            let mut state = state.borrow_mut();
            state.ungroup_selected();
            state.canvas.remove_shape_return(boundary_id);
        }
    }
}

#[test]
fn test_mask_gcode_generation_and_invalid_boundary() {
    use gcodekit5_designer::model::{DesignCircle, Point, RasterImage, Shape};
    use std::cell::RefCell;
    use std::io::Cursor;

    if !crate::gtk_available("test_mask_gcode_generation_and_invalid_boundary") {
        return;
    }
    let resource_bytes = glib::Bytes::from_static(include_bytes!(concat!(
        env!("OUT_DIR"),
        "/gcodekit5.gresource"
    )));
    let resource = gtk4::gio::Resource::from_data(&resource_bytes).unwrap();
    gtk4::gio::resources_register(&resource);
    let settings = Rc::new(SettingsController::new(
        shared(SettingsDialog::new()),
        shared(SettingsPersistence::new()),
    ));
    let view = DesignerView::new(None, settings.clone(), None);
    let window = gtk4::Window::builder().child(&view.widget).build();
    window.present();
    let mut png = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        2,
        2,
        image::Rgba([0, 0, 0, 255]),
    ))
    .write_to(&mut png, image::ImageFormat::Png)
    .unwrap();
    let (image, circle) = {
        let mut state = view.canvas.state.borrow_mut();
        let mut image =
            RasterImage::new(0, Point::new(50.0, 50.0), 4.0, 4.0, png.into_inner(), None);
        image.ppi = 25.4;
        let image = state.add_shape_with_undo(Shape::RasterImage(image));
        let circle = state.add_shape_with_undo(Shape::Circle(DesignCircle::new(
            Point::new(50.0, 50.0),
            1.0,
        )));
        state.canvas.deselect_all();
        state.canvas.select_shape(image, false);
        state.canvas.select_shape(circle, true);
        state.create_mask_group().unwrap();
        (image, circle)
    };
    let generated = Rc::new(RefCell::new(Vec::new()));
    let generated_callback = generated.clone();
    view.set_on_gcode_generated(move |gcode| generated_callback.borrow_mut().push(gcode));
    let button = find_generate_button(view.widget.upcast_ref()).expect("generate button");

    for selected in [image, circle] {
        view.canvas
            .state
            .borrow_mut()
            .canvas
            .select_shape(selected, false);
        button.emit_clicked();
        wait_for_toolbar_refresh();
        let output = generated.borrow();
        let gcode = output
            .last()
            .expect("masked G-code generated without confirmation");
        assert!(
            gcode.contains(&format!("Raster Image ID={image}")),
            "{gcode}"
        );
        assert!(!gcode.contains(&format!("Shape ID={circle},")), "{gcode}");
        assert_circle_burns_are_clipped(gcode);
    }

    {
        let mut persistence = settings.persistence.borrow_mut();
        persistence.config_mut().machine.x_limit = 49.0;
        persistence.config_mut().machine.y_limit = 100.0;
    }
    button.emit_clicked();
    wait_for_toolbar_refresh();
    assert_eq!(generated.borrow().len(), 3);
    find_toplevel_button("OK")
        .expect("out of limits warning")
        .emit_clicked();
    wait_for_toolbar_refresh();
    settings
        .persistence
        .borrow_mut()
        .config_mut()
        .machine
        .x_limit = 100.0;
    {
        let mut state = view.canvas.state.borrow_mut();
        state.canvas.deselect_all();
        let boundary = state.canvas.get_shape_mut(circle).unwrap();
        boundary.selected = true;
        state.canvas.set_selected_id(Some(circle));
    }
    button.emit_clicked();
    wait_for_toolbar_refresh();
    assert_eq!(generated.borrow().len(), 4);
    assert_circle_burns_are_clipped(generated.borrow().last().unwrap());
    if let Shape::Circle(circle) = &mut view
        .canvas
        .state
        .borrow_mut()
        .canvas
        .get_shape_mut(circle)
        .unwrap()
        .shape
    {
        circle.radius = 0.0;
    }
    button.emit_clicked();
    wait_for_toolbar_refresh();
    assert_eq!(generated.borrow().len(), 4);
    find_toplevel_button("OK")
        .expect("invalid mask warning")
        .emit_clicked();
    wait_for_toolbar_refresh();
    {
        let mut state = view.canvas.state.borrow_mut();
        if let Shape::Circle(circle) = &mut state.canvas.get_shape_mut(circle).unwrap().shape {
            circle.radius = 1.0;
        }
        if let Shape::RasterImage(image) = &mut state.canvas.get_shape_mut(image).unwrap().shape {
            image.image_data.clear();
        }
    }
    button.emit_clicked();
    wait_for_toolbar_refresh();
    assert_eq!(generated.borrow().len(), 4);
    find_toplevel_button("OK")
        .expect("invalid image warning")
        .emit_clicked();
    window.close();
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
    let content = view
        .toolbox
        .widget
        .first_child()
        .unwrap()
        .downcast::<gtk4::ScrolledWindow>()
        .unwrap()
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
    assert_eq!(frames.len(), 2);
    let generate = frames[1]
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
        .downcast::<gtk4::ToggleButton>()
        .unwrap();
    let cnc = laser
        .next_sibling()
        .unwrap()
        .downcast::<gtk4::ToggleButton>()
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

    let settings_frame_height = frames[0].height();
    view_controls.set_expanded(false);
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(150);
    while std::time::Instant::now() < deadline {
        while context.pending() {
            context.iteration(false);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(
        frames[0].height(),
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
    for label in [
        "G-Code erzeugen",
        "Générer le G-code",
        "Genera G-Code",
        "Gerar G-Code",
    ] {
        generate_label.set_text(label);
        for frame in &frames {
            assert!(
                frame.measure(gtk4::Orientation::Horizontal, -1).1 <= bounds.width() as i32,
                "{label}: frame width exceeds tool grid"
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
