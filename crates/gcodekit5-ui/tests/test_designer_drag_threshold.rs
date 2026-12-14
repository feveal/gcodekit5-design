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

fn canvas_pixel(canvas: &DesignerCanvas, x: usize, y: usize) -> [u8; 4] {
    canvas.widget.queue_draw();
    std::thread::sleep(std::time::Duration::from_millis(100));
    let context = gtk4::glib::MainContext::default();
    while context.pending() {
        context.iteration(false);
    }

    let width = canvas.widget.width();
    let height = canvas.widget.height();
    let paintable = gtk4::WidgetPaintable::new(Some(&canvas.widget));
    let snapshot = gtk4::Snapshot::new();
    paintable.snapshot(&snapshot, f64::from(width), f64::from(height));
    let node = snapshot.to_node().expect("canvas snapshot");
    let mut surface =
        gtk4::cairo::ImageSurface::create(gtk4::cairo::Format::ARgb32, width, height).unwrap();
    let cr = gtk4::cairo::Context::new(&surface).unwrap();
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.paint().unwrap();
    node.draw(&cr);
    drop(cr);
    surface.flush();
    let stride = surface.stride() as usize;
    let data = surface.data().unwrap();
    let offset = y * stride + x * 4;
    data[offset..offset + 4].try_into().unwrap()
}

fn is_red(pixel: [u8; 4]) -> bool {
    pixel[2] > 200 && pixel[1] < 60 && pixel[0] < 60
}

#[test]
fn test_mask_canvas_preview_and_ungroup_restore_original() {
    use gcodekit5_designer::model::{
        DesignCircle, DesignEllipse, DesignPath, DesignPolygon, DesignRectangle, DesignTriangle,
        Point, RasterImage, Shape,
    };
    use std::io::Cursor;

    if !crate::gtk_available("test_mask_canvas_preview_and_ungroup_restore_original") {
        return;
    }
    let mut png = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        8,
        8,
        image::Rgba([255, 0, 0, 255]),
    ))
    .write_to(&mut png, image::ImageFormat::Png)
    .unwrap();
    let state = shared(DesignerState::new());
    {
        let mut state = state.borrow_mut();
        state.show_grid = false;
        state.canvas.set_zoom(1.0);
        state.canvas.set_pan(0.0, 0.0);
        state.add_shape_with_undo(Shape::RasterImage(RasterImage::new(
            0,
            Point::new(60.0, 60.0),
            80.0,
            80.0,
            png.into_inner(),
            None,
        )));
    }
    let canvas = DesignerCanvas::new(state.clone(), None, None, None, None);
    let window = gtk4::Window::builder()
        .default_width(200)
        .default_height(200)
        .child(&canvas.widget)
        .build();
    window.present();
    wait_for_canvas_frame();
    let height = canvas.widget.height() as usize;
    assert!(is_red(canvas_pixel(&canvas, 30, height - 30)));

    let mut polygon = DesignPolygon::new(Point::new(60.0, 60.0), 25.0, 4);
    polygon.rotation = 45.0;
    let mut rectangle = DesignRectangle::new(35.0, 40.0, 50.0, 40.0);
    rectangle.rotation = 25.0;
    let triangle = DesignTriangle::new(Point::new(65.0, 65.0), 60.0, 60.0);
    let mut ellipse = DesignEllipse::new(Point::new(60.0, 60.0), 25.0, 16.0);
    ellipse.rotation = 35.0;
    let mut polyline = DesignPath::from_points(
        &[
            Point::new(40.0, 40.0),
            Point::new(80.0, 40.0),
            Point::new(80.0, 80.0),
            Point::new(40.0, 80.0),
        ],
        true,
    );
    polyline.rotation = 25.0;
    for boundary in [
        Shape::Circle(DesignCircle::new(Point::new(60.0, 60.0), 25.0)),
        Shape::Polygon(polygon),
        Shape::Rectangle(rectangle),
        Shape::Triangle(triangle),
        Shape::Ellipse(ellipse),
        Shape::Path(polyline),
    ] {
        let (image_id, boundary_id) = {
            let mut state = state.borrow_mut();
            let image_id = state.canvas.shapes().next().unwrap().id;
            let boundary_id = state.add_shape_with_undo(boundary);
            state.canvas.deselect_all();
            state.canvas.select_shape(image_id, false);
            state.canvas.select_shape(boundary_id, true);
            state.create_mask_group().unwrap();
            state.canvas.deselect_all();
            (image_id, boundary_id)
        };
        assert!(is_red(canvas_pixel(&canvas, 60, height - 60)));
        assert!(!is_red(canvas_pixel(&canvas, 30, height - 30)));
        {
            let mut state = state.borrow_mut();
            state.canvas.select_shape(image_id, false);
            state.move_selected(10.0, 0.0);
            state.canvas.deselect_all();
        }
        assert!(is_red(canvas_pixel(&canvas, 70, height - 60)));
        assert!(!is_red(canvas_pixel(&canvas, 40, height - 30)));
        {
            let mut state = state.borrow_mut();
            state.canvas.select_shape(image_id, false);
            state.ungroup_selected();
            state.canvas.deselect_all();
        }
        assert!(is_red(canvas_pixel(&canvas, 40, height - 30)));
        state.borrow_mut().undo();
        assert!(!is_red(canvas_pixel(&canvas, 40, height - 30)));
        state.borrow_mut().redo();
        assert!(is_red(canvas_pixel(&canvas, 40, height - 30)));
        {
            let mut state = state.borrow_mut();
            state.canvas.remove_shape_return(boundary_id);
            state.canvas.select_shape(image_id, false);
            state.move_selected(-10.0, 0.0);
            state.canvas.deselect_all();
        }
    }
    {
        let mut state = state.borrow_mut();
        let image_id = state.canvas.shapes().next().unwrap().id;
        let boundary = state.add_shape_with_undo(Shape::Circle(DesignCircle::new(
            Point::new(20.0, 60.0),
            25.0,
        )));
        state.canvas.deselect_all();
        state.canvas.select_shape(image_id, false);
        state.canvas.select_shape(boundary, true);
        state.create_mask_group().unwrap();
        state.canvas.deselect_all();
    }
    assert!(is_red(canvas_pixel(&canvas, 25, height - 60)));
    assert!(!is_red(canvas_pixel(&canvas, 10, height - 60)));
    assert!(!is_red(canvas_pixel(&canvas, 60, height - 60)));
    window.close();
}

fn wait_for_canvas_frame() {
    std::thread::sleep(std::time::Duration::from_millis(100));
    let context = gtk4::glib::MainContext::default();
    while context.pending() {
        context.iteration(false);
    }
}

#[test]
fn test_shade_group_moves_after_selecting_shade_in_object_list() {
    use gcodekit5_designer::model::{DesignPath, Shape};

    let _guard = crate::global_env_lock();
    if !crate::gtk_available("test_shade_group_moves_after_selecting_shade_in_object_list") {
        return;
    }
    let state = shared(DesignerState::new());
    let (path_id, shade_id) = {
        let mut state = state.borrow_mut();
        let path = DesignPath::from_svg_path("M 0 0 L 100 0 L 100 100 L 0 100 Z").unwrap();
        let path_id = state.add_shape_with_undo(Shape::Path(path));
        state.canvas.select_shape(path_id, false);
        let shade_id = state.create_shade().unwrap();
        state.canvas.deselect_all();
        state.canvas.get_shape_mut(shade_id).unwrap().selected = true;
        state
            .canvas
            .selection_manager
            .set_selected_id(Some(shade_id));
        state.canvas.set_pan(0.0, 0.0);
        (path_id, shade_id)
    };
    let canvas = DesignerCanvas::new(state.clone(), None, None, None, None);
    let (click, drag) = gestures(&canvas);
    let distance = gtk4::Settings::default().unwrap().gtk_dnd_drag_threshold() as f64 + 2.0;
    press(&click, &drag, 49.49, -50.0);
    update(&drag, distance, 0.0);
    end(&drag, distance, 0.0);
    {
        let state = state.borrow();
        let path_bounds = state.canvas.get_shape(path_id).unwrap().shape.bounds();
        let shade_bounds = state.canvas.get_shape(shade_id).unwrap().shape.bounds();
        assert_eq!(path_bounds, shade_bounds);
        assert_eq!(path_bounds.0, distance);
    }

    {
        let mut state = state.borrow_mut();
        state.canvas.deselect_all();
        state.canvas.get_shape_mut(shade_id).unwrap().selected = true;
        state
            .canvas
            .selection_manager
            .set_selected_id(Some(shade_id));
    }
    press(&click, &drag, distance, 0.0);
    assert_eq!(state.borrow().canvas.selected_count(), 2);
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
