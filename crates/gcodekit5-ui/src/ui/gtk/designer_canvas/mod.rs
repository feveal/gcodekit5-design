//! Designer Canvas - Drawing area and interaction handling for the designer
//!
//! This module contains the DesignerCanvas struct which handles:
//! - Canvas rendering and drawing
//! - Mouse and keyboard interaction
//! - Shape creation and manipulation
//! - Tool operations
//! - Toolpath preview generation

pub mod array_dialog;
mod editing;
mod input;
mod rendering;
mod toolpath_preview;

use crate::t;
use crate::ui::gtk::common::dialog_window::DialogWindow;
use crate::ui::gtk::designer_layers::LayersPanel;
use crate::ui::gtk::designer_properties::PropertiesPanel;
use crate::ui::gtk::designer_toolbox::{DesignerTool, DesignerToolbox};
use gcodekit5_core::constants as core_constants;
use gcodekit5_core::{Shared, SharedOption, SharedVec, shared, shared_none};
use gcodekit5_designer::designer_state::{DesignerState, MachineMode};
use gcodekit5_designer::model::{Point, Shape};
use gcodekit5_designer::toolpath::Toolpath;
use gcodekit5_devicedb::DeviceManager;
use gcodekit5_settings::controller::SettingsController;
use gtk4::gdk::ModifierType;
use gtk4::prelude::*;
use gtk4::{
    CheckButton, DrawingArea, DropDown, Entry, EventControllerMotion, GestureClick, GestureDrag,
};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

pub(crate) const MM_PER_PT: f64 = 25.4 / 72.0;

pub(crate) fn mm_to_pt(mm: f64) -> f64 {
    mm / MM_PER_PT
}

pub(crate) fn pt_to_mm(pt: f64) -> f64 {
    pt * MM_PER_PT
}

pub(crate) fn format_font_points(mm: f64) -> String {
    format!("{:.2}", mm_to_pt(mm))
}

pub(crate) fn parse_font_points_mm(s: &str) -> Option<f64> {
    let s = s.trim().trim_end_matches("pt").trim().replace(',', ".");
    let pt = s.parse::<f64>().ok()?;
    if pt <= 0.0 {
        return None;
    }
    Some(pt_to_mm(pt))
}

/// Helper to compute device bounding box from optional DeviceManager
pub(crate) fn compute_device_bbox(
    device_manager: &Option<Arc<DeviceManager>>,
) -> (f64, f64, f64, f64) {
    if let Some(dm) = device_manager
        && let Some(profile) = dm.get_active_profile()
    {
        return (
            profile.x_axis.min,
            profile.y_axis.min,
            profile.x_axis.max,
            profile.y_axis.max,
        );
    }
    (
        0.0,
        0.0,
        core_constants::DEFAULT_WORK_WIDTH_MM,
        core_constants::DEFAULT_WORK_HEIGHT_MM,
    )
}

/// Handle positions for resize operations
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ResizeHandle {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone)]
// Complex type due to GTK widget, signal, and state fields.
#[allow(clippy::type_complexity)]
pub struct DesignerCanvas {
    pub widget: DrawingArea,
    pub state: Shared<DesignerState>,
    pub mouse_pos: Shared<(f64, f64)>, // Canvas coordinates
    pub(crate) toolbox: Option<Rc<DesignerToolbox>>,
    pub(crate) properties: SharedOption<Rc<PropertiesPanel>>,
    pub(crate) layers: SharedOption<Rc<LayersPanel>>,
    // Shape creation state
    pub(crate) creation_start: SharedOption<(f64, f64)>,
    pub(crate) creation_current: SharedOption<(f64, f64)>,
    // Track last drag offset for incremental movement
    pub(crate) last_drag_offset: Shared<(f64, f64)>,
    // Total movement actually applied to the selection during a move-drag (after any
    // Shift axis constraint); used to record an exact undo command.
    pub(crate) drag_applied_move: Shared<(f64, f64)>,
    // Track if a drag operation occurred
    pub(crate) did_drag: Shared<bool>,
    // Resize handle state
    pub(crate) active_resize_handle: SharedOption<(ResizeHandle, u64)>, // (handle, shape_id)
    pub(crate) resize_original_bounds: SharedOption<(f64, f64, f64, f64)>, // (x, y, width, height)
    pub(crate) resize_original_shapes: SharedOption<Vec<(u64, Shape)>>,
    // Scroll adjustments
    pub(crate) hadjustment: SharedOption<gtk4::Adjustment>,
    pub(crate) vadjustment: SharedOption<gtk4::Adjustment>,
    // Keyboard state
    pub shift_pressed: Shared<bool>,
    pub(crate) ctrl_pressed: Shared<bool>,
    // Polyline state
    pub(crate) polyline_points: SharedVec<Point>,
    // Preview shapes (e.g. for offset/fillet)
    pub preview_shapes: SharedVec<Shape>,
    pub(crate) pending_fast_shape: SharedOption<Shape>,
    pub(crate) pending_path_split: SharedOption<u64>,
    pub(crate) path_split_in_progress: Rc<std::cell::Cell<bool>>,
    pub(crate) path_split_generation: Rc<std::cell::Cell<u64>>,
    // Toolpath preview
    pub(crate) preview_toolpaths: SharedVec<Toolpath>,
    pub preview_generating: Rc<std::cell::Cell<bool>>,
    pub(crate) preview_pending: Rc<std::cell::Cell<bool>>,
    pub preview_cancel: Arc<AtomicBool>,
    pub(crate) text_tool_dialog: SharedOption<(
        DialogWindow,
        Entry,
        DropDown,
        CheckButton,
        CheckButton,
        Entry,
    )>,
    pub(crate) text_tool_last_font_family: Shared<String>,
    pub(crate) text_tool_last_bold: Shared<bool>,
    pub(crate) text_tool_last_italic: Shared<bool>,
    pub(crate) text_tool_last_size_mm: Shared<f64>,
    pub(crate) text_tool_pending_pos: SharedOption<(f64, f64)>,
    pub(crate) device_manager: Option<Arc<DeviceManager>>,
    pub(crate) status_bar: Option<crate::ui::gtk::status_bar::StatusBar>,
    pub(crate) settings_controller: Option<Rc<SettingsController>>,
    /// Contornos offseteados por herramienta (Internal/External), para el preview
    /// visual en CNC 3D. Se dibujan siempre con punteado azul.
    pub preview_tool_offset_shapes: SharedVec<(u64, Shape)>,
}

impl DesignerCanvas {
    pub fn new(
        state: Shared<DesignerState>,
        toolbox: Option<Rc<DesignerToolbox>>,
        device_manager: Option<Arc<DeviceManager>>,
        status_bar: Option<crate::ui::gtk::status_bar::StatusBar>,
        settings_controller: Option<Rc<SettingsController>>,
    ) -> Rc<Self> {
        let widget = DrawingArea::builder()
            .hexpand(true)
            .vexpand(true)
            .css_classes(vec!["designer-canvas"])
            .build();
        widget.set_focusable(true);

        let mouse_pos = shared((0.0, 0.0));
        let creation_start = shared_none();
        let creation_current = shared_none();
        let last_drag_offset = shared((0.0, 0.0));
        let did_drag = shared(false);
        let polyline_points = shared(Vec::new());
        let preview_shapes = shared(Vec::new());
        let pending_fast_shape = shared_none();
        let pending_path_split = shared_none();
        let path_split_in_progress = Rc::new(std::cell::Cell::new(false));
        let path_split_generation = Rc::new(std::cell::Cell::new(0));
        let preview_toolpaths = shared(Vec::new());

        let state_clone = state.clone();
        let mouse_pos_clone = mouse_pos.clone();
        let creation_start_clone = creation_start.clone();
        let creation_current_clone = creation_current.clone();
        let polyline_points_clone = polyline_points.clone();
        let preview_shapes_clone = preview_shapes.clone();
        let preview_tool_offset_shapes = shared(Vec::new());
        let preview_tool_offset_shapes_clone = preview_tool_offset_shapes.clone();
        let pending_fast_shape_clone = pending_fast_shape.clone();
        let preview_toolpaths_clone = preview_toolpaths.clone();
        let device_manager_draw = device_manager.clone();
        let settings_draw = settings_controller.clone();

        let state_draw = state_clone.clone();
        widget.set_draw_func(move |drawing_area, cr, width, height| {
            // Update viewport size to match widget dimensions
            if let Ok(mut state) = state_draw.try_borrow_mut() {
                state.canvas.set_canvas_size(width as f64, height as f64);
            }

            let state = state_draw.borrow();
            let mouse = *mouse_pos_clone.borrow();
            let preview_start = *creation_start_clone.borrow();
            let preview_current = *creation_current_clone.borrow();
            let poly_points = polyline_points_clone.borrow();
            let preview_shapes = preview_shapes_clone.borrow();
            let toolpaths = preview_toolpaths_clone.borrow();
            let pending_fast_shape = pending_fast_shape_clone.borrow().clone();
            let bounds = compute_device_bbox(&device_manager_draw);

            // Get grid line widths from settings (defaults if not available)
            let (grid_major_width, grid_minor_width) = if let Some(ref settings) = settings_draw {
                let config = settings.persistence.borrow();
                (
                    config.config().ui.grid_major_line_width,
                    config.config().ui.grid_minor_line_width,
                )
            } else {
                (2.0, 1.0)
            };

            let fg_color = drawing_area.color();
            let preview_tool_offset_shapes = preview_tool_offset_shapes_clone.borrow();

            Self::draw(
                cr,
                &state,
                width as f64,
                height as f64,
                mouse,
                preview_start,
                preview_current,
                &poly_points,
                &preview_shapes,
                &preview_tool_offset_shapes,
                &toolpaths,
                pending_fast_shape,
                bounds,
                fg_color,
                grid_major_width,
                grid_minor_width,
            );
        });

        let canvas = Rc::new(Self {
            widget: widget.clone(),
            state: state.clone(),
            mouse_pos: mouse_pos.clone(),
            toolbox: toolbox.clone(),
            properties: shared_none(),
            layers: shared_none(),
            creation_start: creation_start.clone(),
            creation_current: creation_current.clone(),
            last_drag_offset: last_drag_offset.clone(),
            drag_applied_move: shared((0.0, 0.0)),
            did_drag: did_drag.clone(),
            active_resize_handle: shared_none(),
            resize_original_bounds: shared_none(),
            resize_original_shapes: shared_none(),
            hadjustment: shared_none(),
            vadjustment: shared_none(),
            shift_pressed: shared(false),
            ctrl_pressed: shared(false),
            polyline_points: polyline_points.clone(),
            preview_shapes: preview_shapes.clone(),
            preview_tool_offset_shapes: preview_tool_offset_shapes.clone(),
            pending_fast_shape: pending_fast_shape.clone(),
            pending_path_split: pending_path_split.clone(),
            path_split_in_progress: path_split_in_progress.clone(),
            path_split_generation: path_split_generation.clone(),
            preview_toolpaths: preview_toolpaths.clone(),
            preview_generating: Rc::new(std::cell::Cell::new(false)),
            preview_pending: Rc::new(std::cell::Cell::new(false)),
            preview_cancel: Arc::new(AtomicBool::new(false)),
            text_tool_dialog: shared_none(),
            text_tool_last_font_family: shared("Sans".to_string()),
            text_tool_last_bold: shared(false),
            text_tool_last_italic: shared(false),
            text_tool_last_size_mm: shared(pt_to_mm(20.0)),
            text_tool_pending_pos: shared_none(),
            device_manager: device_manager.clone(),
            status_bar,
            settings_controller: settings_controller.clone(),
        });

        // Mouse motion tracking
        let motion_ctrl = EventControllerMotion::new();
        let mouse_pos_motion = mouse_pos.clone();
        let widget_motion = widget.clone();
        let state_motion = state_clone.clone();
        let canvas_motion = canvas.clone();

        motion_ctrl.connect_motion(move |_, x, y| {
            // Convert screen coords to canvas coords
            let _width = widget_motion.width() as f64;
            let height = widget_motion.height() as f64;

            let state = state_motion.borrow();
            let zoom = state.canvas.zoom();
            let pan_x = state.canvas.pan_x();
            let pan_y = state.canvas.pan_y();
            let snap_enabled = state.snap_enabled;
            let snap_step = state.snap_threshold_mm.max(0.0);
            drop(state);

            // Screen (x, y) -> Canvas (cx, cy)
            let y_flipped = height - y;
            let canvas_x = (x - pan_x) / zoom;
            let canvas_y = (y_flipped - pan_y) / zoom;
            let (cursor_x, cursor_y) = if snap_enabled && snap_step > f64::EPSILON {
                (
                    (canvas_x / snap_step).round() * snap_step,
                    (canvas_y / snap_step).round() * snap_step,
                )
            } else {
                (canvas_x, canvas_y)
            };

            *mouse_pos_motion.borrow_mut() = (cursor_x, cursor_y);

            // Update cursor based on tool
            let tool = canvas_motion
                .toolbox
                .as_ref()
                .map(|t| t.current_tool())
                .unwrap_or(DesignerTool::Select);

            if canvas_motion.path_split_in_progress.get() {
                widget_motion.set_cursor_from_name(Some("wait"));
                return;
            }

            if canvas_motion.pending_path_split.borrow().is_some() {
                if tool != DesignerTool::Select {
                    canvas_motion.cancel_path_division();
                } else {
                    widget_motion.set_cursor_from_name(Some("crosshair"));
                    widget_motion.queue_draw();
                    return;
                }
            }

            if canvas_motion.pending_fast_shape.borrow().is_some() {
                widget_motion.set_cursor_from_name(Some("crosshair"));
                widget_motion.queue_draw();
                return;
            }

            match tool {
                DesignerTool::Select => widget_motion.set_cursor(None), // default arrow

                DesignerTool::Text => widget_motion.set_cursor_from_name(Some("text")),
                // Drawing tools
                DesignerTool::Rectangle
                | DesignerTool::Circle
                | DesignerTool::Line
                | DesignerTool::Ellipse
                | DesignerTool::Triangle
                | DesignerTool::Polygon
                | DesignerTool::Polyline => widget_motion.set_cursor_from_name(Some("pencil")),
            }

            widget_motion.queue_draw();
        });
        widget.add_controller(motion_ctrl);

        // Wheel zooms at the pointer, Shift+wheel scrolls horizontally and
        // Ctrl+wheel scrolls vertically — matches Visualizer
        let scroll_ctrl =
            gtk4::EventControllerScroll::new(gtk4::EventControllerScrollFlags::BOTH_AXES);
        let canvas_scroll = canvas.clone();
        // Raw pointer position in the same (y-up) screen space as the viewport pan;
        // `mouse_pos` holds snapped canvas coordinates and cannot anchor the zoom.
        let scroll_anchor = Rc::new(std::cell::Cell::new((0.0_f64, 0.0_f64)));
        let anchor_motion = EventControllerMotion::new();
        {
            let scroll_anchor = scroll_anchor.clone();
            let widget_anchor = widget.clone();
            anchor_motion.connect_motion(move |_, x, y| {
                scroll_anchor.set((x, widget_anchor.height() as f64 - y));
            });
        }
        widget.add_controller(anchor_motion);
        scroll_ctrl.connect_scroll(move |ctrl, dx, dy| {
            canvas_scroll.cancel_path_division();
            let modifiers = ctrl.current_event_state();
            let is_ctrl = modifiers.contains(ModifierType::CONTROL_MASK);
            let is_shift = modifiers.contains(ModifierType::SHIFT_MASK);
            if !is_ctrl && !is_shift && dy != 0.0 {
                let (anchor_x, anchor_y) = scroll_anchor.get();

                let (current_zoom, pan_x, pan_y) = {
                    let state = canvas_scroll.state.borrow();
                    (
                        state.canvas.zoom(),
                        state.canvas.pan_x(),
                        state.canvas.pan_y(),
                    )
                };

                let zoom_factor = if dy > 0.0 { 1.0 / 1.2 } else { 1.2 };

                // Apply the zoom first and use the zoom actually set (it is clamped),
                // so the point under the pointer stays fixed:
                // pan_new = anchor - (anchor - pan_old) * ratio
                let (new_pan_x, new_pan_y) = {
                    let mut state = canvas_scroll.state.borrow_mut();
                    state.canvas.set_zoom(current_zoom * zoom_factor);
                    let ratio = state.canvas.zoom() / current_zoom;
                    let new_pan_x = anchor_x - (anchor_x - pan_x) * ratio;
                    let new_pan_y = anchor_y - (anchor_y - pan_y) * ratio;
                    state.canvas.set_pan(new_pan_x, new_pan_y);
                    (new_pan_x, new_pan_y)
                };
                // Actualizar los adjustments
                if let Some(adj) = canvas_scroll.hadjustment.borrow().as_ref() {
                    adj.set_value(-new_pan_x);
                }
                if let Some(adj) = canvas_scroll.vadjustment.borrow().as_ref() {
                    adj.set_value(new_pan_y);
                }

                canvas_scroll.widget.queue_draw();
            } else {
                let pan_step = 20.0;
                // Shift+wheel may arrive as a vertical delta; map it to horizontal.
                let (scroll_x, scroll_y) = if is_ctrl {
                    (0.0, dy)
                } else if is_shift {
                    (if dx != 0.0 { dx } else { dy }, 0.0)
                } else {
                    (dx, dy)
                };
                let mut state = canvas_scroll.state.borrow_mut();
                let pan_x = state.canvas.pan_x();
                let pan_y = state.canvas.pan_y();
                state
                    .canvas
                    .set_pan(pan_x - scroll_x * pan_step, pan_y + scroll_y * pan_step);
                let pan_x = state.canvas.pan_x();
                let pan_y = state.canvas.pan_y();
                drop(state);

                if let Some(adj) = canvas_scroll.hadjustment.borrow().as_ref() {
                    adj.set_value(-pan_x);
                }
                if let Some(adj) = canvas_scroll.vadjustment.borrow().as_ref() {
                    adj.set_value(pan_y);
                }

                canvas_scroll.widget.queue_draw();
            }
            gtk4::glib::Propagation::Stop
        });
        widget.add_controller(scroll_ctrl);

        // Interaction controllers
        let click_gesture = GestureClick::new();
        click_gesture.set_button(1); // Left click only
        let canvas_click = canvas.clone();
        click_gesture.connect_pressed(move |gesture, n_press, x, y| {
            canvas_click.widget.grab_focus();
            let modifiers = gesture.current_event_state();
            let ctrl_pressed = modifiers.contains(ModifierType::CONTROL_MASK);
            canvas_click.handle_click(x, y, ctrl_pressed, n_press);
        });

        let canvas_release = canvas.clone();
        click_gesture.connect_released(move |gesture, _n_press, x, y| {
            let modifiers = gesture.current_event_state();
            let ctrl_pressed = modifiers.contains(ModifierType::CONTROL_MASK);
            canvas_release.handle_release(x, y, ctrl_pressed);
        });

        widget.add_controller(click_gesture);

        // Right click gesture
        let right_click_gesture = GestureClick::new();
        right_click_gesture.set_button(3); // Right click
        let canvas_right_click = canvas.clone();
        right_click_gesture.connect_released(move |_gesture, _n_press, x, y| {
            canvas_right_click.handle_right_click(x, y);
        });
        widget.add_controller(right_click_gesture);

        let drag_gesture = GestureDrag::new();
        drag_gesture.set_button(1); // Left click only
        let canvas_drag = canvas.clone();
        drag_gesture.connect_drag_begin(move |_gesture, x, y| {
            canvas_drag.handle_drag_begin(x, y);
        });

        // Middle button drag for panning (like Visualizer)
        let pan_drag_gesture = GestureDrag::new();
        pan_drag_gesture.set_button(2);

        let last_offset = Rc::new(std::cell::RefCell::new((0.0, 0.0)));

        let canvas_pan = canvas.clone();
        let last_offset_begin = last_offset.clone();
        pan_drag_gesture.connect_drag_begin(move |_gesture, _x, _y| {
            canvas_pan.cancel_path_division();
            canvas_pan.widget.set_cursor_from_name(Some("grabbing"));
            *last_offset_begin.borrow_mut() = (0.0, 0.0);
        });

        let canvas_pan_update = canvas.clone();
        let last_offset_update = last_offset.clone();
        pan_drag_gesture.connect_drag_update(move |_gesture, offset_x, offset_y| {
            let (last_x, last_y) = *last_offset_update.borrow();

            let delta_x = offset_x - last_x;
            let delta_y = offset_y - last_y;

            *last_offset_update.borrow_mut() = (offset_x, offset_y);

            let (pan_x, pan_y, zoom) = {
                let state = canvas_pan_update.state.borrow();
                (
                    state.canvas.pan_x(),
                    state.canvas.pan_y(),
                    state.canvas.zoom(),
                )
            };

            let zoom_factor = zoom.max(0.01); // Evitar división por cero
            let sensitivity = zoom_factor.powf(0.1) * 1.6; // factor de pan segun zoom

            let dx = delta_x * sensitivity;
            let dy = delta_y * sensitivity;

            let new_pan_x = pan_x + dx;
            let new_pan_y = pan_y - dy;

            {
                let mut state = canvas_pan_update.state.borrow_mut();
                state.canvas.set_pan(new_pan_x, new_pan_y);
            }

            if let Some(adj) = canvas_pan_update.hadjustment.borrow().as_ref() {
                adj.set_value(-new_pan_x);
            }
            if let Some(adj) = canvas_pan_update.vadjustment.borrow().as_ref() {
                adj.set_value(new_pan_y);
            }

            canvas_pan_update.widget.queue_draw();
        });

        let canvas_pan_end = canvas.clone();
        pan_drag_gesture.connect_drag_end(move |_gesture, _offset_x, _offset_y| {
            canvas_pan_end.widget.set_cursor_from_name(Some("grab"));
        });

        widget.add_controller(pan_drag_gesture);

        let canvas_drag_update = canvas.clone();
        drag_gesture.connect_drag_update(move |_gesture, offset_x, offset_y| {
            canvas_drag_update.handle_drag_update(offset_x, offset_y);
        });

        let canvas_drag_end = canvas.clone();
        drag_gesture.connect_drag_end(move |_gesture, offset_x, offset_y| {
            canvas_drag_end.handle_drag_end(offset_x, offset_y);
        });
        widget.add_controller(drag_gesture);

        // Keyboard controller for Delete, Escape, etc.
        let key_controller = gtk4::EventControllerKey::new();
        let shift_pressed_key = canvas.shift_pressed.clone();
        let ctrl_pressed_key = canvas.ctrl_pressed.clone();
        let canvas_key = Rc::downgrade(&canvas);

        key_controller.connect_key_pressed(move |_controller, keyval, _keycode, _modifier| {
            if keyval == gtk4::gdk::Key::Shift_L || keyval == gtk4::gdk::Key::Shift_R {
                *shift_pressed_key.borrow_mut() = true;
                return glib::Propagation::Proceed;
            }
            if keyval == gtk4::gdk::Key::Control_L || keyval == gtk4::gdk::Key::Control_R {
                *ctrl_pressed_key.borrow_mut() = true;
                return glib::Propagation::Proceed;
            }
            let Some(canvas) = canvas_key.upgrade() else {
                return glib::Propagation::Proceed;
            };

            if canvas.pending_path_split.borrow().is_some() || canvas.path_split_in_progress.get() {
                if keyval == gtk4::gdk::Key::Escape {
                    canvas.cancel_path_division();
                    return glib::Propagation::Stop;
                }
                canvas.cancel_path_division();
            }

            match keyval {
                gtk4::gdk::Key::Delete | gtk4::gdk::Key::BackSpace => {
                    let has_selection = canvas.state.borrow().selected_count() > 0;
                    if has_selection {
                        canvas.delete_selected();
                        return glib::Propagation::Stop;
                    }
                }
                gtk4::gdk::Key::Escape => {
                    if canvas.pending_fast_shape.borrow_mut().take().is_some() {
                        canvas.widget.set_cursor(None);
                        canvas.widget.queue_draw();
                        return glib::Propagation::Stop;
                    }

                    // Cancel polyline creation
                    if canvas.cancel_polyline() {
                        return glib::Propagation::Stop;
                    }

                    // Deselect all
                    canvas.state.borrow_mut().canvas.deselect_all();
                    canvas.refresh_panels();
                    canvas.widget.queue_draw();
                    return glib::Propagation::Stop;
                }
                // Enter finishes the polyline as an OPEN path (double-click or
                // right-click finish it closed).
                gtk4::gdk::Key::Return | gtk4::gdk::Key::KP_Enter
                    if canvas.finish_polyline(false) =>
                {
                    return glib::Propagation::Stop;
                }
                _ => {}
            }

            glib::Propagation::Proceed
        });

        // Añadir debajo del connect_key_pressed para limpiar el estado al soltar las teclas
        let shift_released_key = canvas.shift_pressed.clone();
        let ctrl_released_key = canvas.ctrl_pressed.clone();

        key_controller.connect_key_released(move |_controller, keyval, _keycode, _modifier| {
            if keyval == gtk4::gdk::Key::Shift_L || keyval == gtk4::gdk::Key::Shift_R {
                *shift_released_key.borrow_mut() = false;
            }
            if keyval == gtk4::gdk::Key::Control_L || keyval == gtk4::gdk::Key::Control_R {
                *ctrl_released_key.borrow_mut() = false;
            }
        });
        widget.add_controller(key_controller);
        canvas
    }

    /// Fit the canvas to the active device working area (or a 250x250 mm fallback)
    pub fn fit_to_device_area(&self) {
        let (min_x, min_y, max_x, max_y) = compute_device_bbox(&self.device_manager);

        self.state.borrow_mut().canvas.fit_to_bounds(
            min_x,
            min_y,
            max_x,
            max_y,
            core_constants::VIEW_PADDING,
        );
    }
    /// Refreshes the panels that mirror the model and selection (properties and
    /// layers).
    ///
    /// Call this after any change to the selection or the shapes; the panels are not
    /// polled. Must be called without holding a borrow of the designer state.
    pub fn refresh_panels(&self) {
        let props = self.properties.borrow().clone();
        if let Some(props) = props {
            props.update_from_selection();
        }
        let layers = self.layers.borrow().clone();
        if let Some(layers) = layers {
            layers.refresh(&self.state);
        }
    }

    /// Refreshes everything that depends on the model after an edit: the side panels,
    /// the toolpath preview (when shown) and the canvas itself.
    ///
    /// Must be called without holding a borrow of the designer state.
    pub fn notify_model_changed(&self) {
        self.cancel_path_division();
        self.refresh_panels();
        let show_toolpaths = self.state.borrow().show_toolpaths;
        if show_toolpaths {
            self.generate_preview_toolpaths();
        }
        self.refresh_tool_offset_preview();
        self.widget.queue_draw();
    }

    /// Hit-tolerance in screen pixels used when clicking shapes.
    pub(crate) const HIT_TOLERANCE_PX: f64 = 6.0;

    /// Converts [`Self::HIT_TOLERANCE_PX`] to world millimetres at `zoom` (px per mm).
    pub(crate) fn hit_tolerance_mm(zoom: f64) -> f64 {
        Self::HIT_TOLERANCE_PX / zoom.max(1e-6)
    }

    /// Returns the topmost shape (in draw order) containing `point` within `tolerance`.
    ///
    /// This is the same order `Canvas::select_at` uses, so clicks and selection agree.
    pub(crate) fn topmost_shape_at(
        state: &DesignerState,
        point: &Point,
        tolerance: f64,
    ) -> Option<u64> {
        let store = &state.canvas.shape_store;
        store.draw_order_iter().rev().find(|id| {
            store
                .get(*id)
                .is_some_and(|obj| obj.visible && obj.contains_point(point, tolerance))
        })
    }

    /// Sets the panel used to edit the selected shapes' properties.
    pub fn set_properties_panel(&self, panel: Rc<PropertiesPanel>) {
        *self.properties.borrow_mut() = Some(panel);
    }

    /// Sets the layers (objects) panel kept in sync with the canvas.
    pub fn set_layers_panel(&self, panel: Rc<LayersPanel>) {
        *self.layers.borrow_mut() = Some(panel);
    }

    pub fn set_pending_fast_shape(&self, shape: Shape) {
        *self.pending_fast_shape.borrow_mut() = Some(shape);
        // Ensure keyboard handlers (Escape) are received by the canvas.
        self.widget.grab_focus();
        self.widget.set_cursor_from_name(Some("crosshair"));
        self.widget.queue_draw();
    }

    pub fn set_adjustments(&self, hadj: gtk4::Adjustment, vadj: gtk4::Adjustment) {
        *self.hadjustment.borrow_mut() = Some(hadj);
        *self.vadjustment.borrow_mut() = Some(vadj);
    }

    /// Import a raster image (JPG, PNG, etc.) and convert it to toolpath
    pub fn import_raster_image(&self) {
        if self.state.borrow().machine_mode() == MachineMode::Cnc3D {
            if let Some(status_bar) = &self.status_bar {
                status_bar.set_state(&t!("Raster image import is only available in 2D mode"));
            }
            tracing::warn!("Raster image import blocked in 3D/CNC mode");
            return;
        }

        use crate::ui::gtk::file_dialog::FileDialogHelpers;

        let parent = crate::ui::gtk::file_dialog::parent_window(&self.widget);
        let dialog = crate::ui::gtk::file_dialog::open_dialog(&t!("Import Image"));
        let filter_name_str = t!("Image files");

        let filter = gtk4::FileFilter::new();
        filter.add_mime_type("image/jpeg");
        filter.add_mime_type("image/png");
        filter.add_mime_type("image/bmp");
        filter.add_mime_type("image/tiff");
        filter.add_mime_type("image/webp");
        filter.set_name(Some(&filter_name_str));
        dialog.add_filter(&filter);

        crate::ui::gtk::file_dialog::set_last_working_directory(
            &dialog,
            self.settings_controller.as_deref(),
        );

        let canvas = self.clone();
        let settings_controller = self.settings_controller.clone();
        dialog.pick_open(parent.as_ref(), move |file| {
            if let Some(path) = file.path() {
                // Persist the last-used directory so later dialogs default to it.
                if let Some(controller) = settings_controller.as_ref()
                    && let Ok(mut persistence) = controller.persistence.try_borrow_mut()
                {
                    persistence.config_mut().file_processing.output_directory = path.clone();
                    persistence.persist_or_log();
                }
                canvas.process_imported_image(path);
            }
        });
    }

    /// Process the imported image and convert it to a toolpath
    fn process_imported_image(&self, path: std::path::PathBuf) {
        use gcodekit5_designer::image_importer::ImageImporter;
        if let Some(status_bar) = &self.status_bar {
            status_bar.set_state(&t!("Importing image..."));
        }

        let canvas = self.clone();
        let status_bar = self.status_bar.clone();
        let state = self.state.clone();

        glib::MainContext::default().spawn_local(async move {
            let result = ImageImporter::import(&path);

            match result {
                Ok(shape) => {
                    state.borrow_mut().add_shape_with_undo(shape);
                    canvas.notify_model_changed();

                    if let Some(status_bar) = &status_bar {
                        status_bar.set_state(&t!("Image imported successfully"));
                    }
                }
                Err(e) => {
                    tracing::error!("Image import failed: {}", e);
                    if let Some(status_bar) = &status_bar {
                        status_bar.set_state(&format!("{}: {}", t!("Import error"), e));
                    }
                }
            }
        });
    }

    /// Recalcula los contornos offseteados por herramienta para el preview visual.
    ///
    /// Solo aplica en CNC 3D (en láser no hay radio de herramienta) y solo a los
    /// shapes seleccionados con `tool_offset_mode != Center`.
    pub fn refresh_tool_offset_preview(&self) {
        let (is_cnc, tool_radius, shapes_with_offset): (
            bool,
            f64,
            Vec<(u64, Shape, gcodekit5_designer::model::ToolOffsetMode)>,
        ) = {
            let state = self.state.borrow();
            (
                state.machine_mode() == MachineMode::Cnc3D,
                state.tool_settings.tool_diameter / 2.0,
                state
                    .canvas
                    .shapes()
                    .filter(|s| {
                        s.tool_offset_mode != gcodekit5_designer::model::ToolOffsetMode::Center
                    })
                    .map(|s| (s.id, s.get_effective_shape(), s.tool_offset_mode))
                    .collect(),
            )
        };

        if !is_cnc || shapes_with_offset.is_empty() {
            self.preview_tool_offset_shapes.borrow_mut().clear();
            self.widget.queue_draw();
            return;
        }

        let preview: Vec<(u64, Shape)> = shapes_with_offset
            .iter()
            .filter_map(|(id, shape, mode)| {
                gcodekit5_designer::ops::tool_offset_distance(*mode, tool_radius)
                    .map(|d| (*id, gcodekit5_designer::ops::perform_offset(shape, d)))
            })
            .collect();

        *self.preview_tool_offset_shapes.borrow_mut() = preview;
        self.widget.queue_draw();
    }

    /// Limpia todos los previews (offset de geometría, offset de herramienta,
    /// trayectorias) y repinta el canvas.
    pub fn clear_previews(&self) {
        self.preview_shapes.borrow_mut().clear();
        self.preview_tool_offset_shapes.borrow_mut().clear();
        self.preview_toolpaths.borrow_mut().clear();
        self.widget.queue_draw();
    }
}
