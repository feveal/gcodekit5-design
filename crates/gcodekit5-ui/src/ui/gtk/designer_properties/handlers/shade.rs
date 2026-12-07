//! Shade engraving property handlers for the properties panel.
//!
//! Every edit is applied to all selected shades as a single undoable change.
//! Text entries apply on commit (Enter / focus-out) via [`super::connect_entry_commit`].

use super::{change_selected_with_undo, connect_entry_commit};
use crate::ui::gtk::common::text_dropdown::TextDropDownExt;
use crate::ui::gtk::designer_properties::PropertiesPanel;
use gcodekit5_core::{Shared, SharedOption};
use gcodekit5_designer::designer_state::DesignerState;
use gcodekit5_designer::model::{DesignShade, Shape};
use gtk4::prelude::*;
use gtk4::{DropDown, Entry};
use std::rc::Rc;

/// Callback type used to redraw the canvas and refresh the panel.
type RedrawCallback = SharedOption<Rc<dyn Fn()>>;

/// Applies `modify` to every selected shade as one undo step, then redraws.
fn apply_to_selected_shades<F>(
    state: &Shared<DesignerState>,
    redraw_callback: &RedrawCallback,
    name: &str,
    modify: F,
) where
    F: Fn(&mut DesignShade) -> bool,
{
    let changed = {
        let mut designer_state = state.borrow_mut();
        change_selected_with_undo(&mut designer_state, name, |obj| match &mut obj.shape {
            Shape::Shade(shade) => modify(shade),
            _ => false,
        })
    };
    if changed {
        let cb = redraw_callback.borrow().clone();
        if let Some(cb) = cb {
            cb();
        }
    }
}

/// Replaces `*field` with `value`, returning whether it changed.
fn set_f64(field: &mut f64, value: f64) -> bool {
    let changed = (*field - value).abs() > f64::EPSILON;
    *field = value;
    changed
}

/// Connects a numeric shade entry: parses an `f64`, clamps it and stores it on commit.
fn setup_numeric_entry(
    panel: &PropertiesPanel,
    entry: &Entry,
    name: &'static str,
    clamp: fn(f64) -> f64,
    store: fn(&mut DesignShade, f64) -> bool,
) {
    let state = panel.state.clone();
    let redraw_callback = panel.redraw_callback.clone();
    let apply_state = state.clone();
    connect_entry_commit(
        entry,
        state,
        panel.updating.clone(),
        panel.has_focus.clone(),
        move |entry| match entry.text().trim().replace(',', ".").parse::<f64>() {
            Ok(value) => {
                entry.remove_css_class("entry-invalid");
                let value = clamp(value);
                apply_to_selected_shades(&apply_state, &redraw_callback, name, |shade| {
                    store(shade, value)
                });
            }
            Err(_) => entry.add_css_class("entry-invalid"),
        },
    );
}

/// Connects the feed, travel, power, resolution and scan direction widgets of the
/// "Shade Engraving" section.
pub fn setup_shade_handlers(panel: &PropertiesPanel) {
    setup_numeric_entry(
        panel,
        &panel.shade_feed_rate_entry,
        "Change Shade Feed Rate",
        |v| v.max(0.0),
        |shade, v| set_f64(&mut shade.feed_rate, v),
    );
    setup_numeric_entry(
        panel,
        &panel.shade_travel_rate_entry,
        "Change Shade Travel Rate",
        |v| v.max(0.0),
        |shade, v| set_f64(&mut shade.travel_rate, v),
    );
    setup_numeric_entry(
        panel,
        &panel.shade_power_entry,
        "Change Shade Power",
        |v| v.clamp(0.0, 100.0),
        |shade, v| set_f64(&mut shade.power_percent, v),
    );
    setup_numeric_entry(
        panel,
        &panel.shade_ppi_entry,
        "Change Shade Resolution",
        |v| v.max(1.0),
        |shade, v| set_f64(&mut shade.ppi, v),
    );

    let state = panel.state.clone();
    let redraw_callback = panel.redraw_callback.clone();
    let updating = panel.updating.clone();
    let combo: &DropDown = &panel.shade_scan_direction_combo;
    combo.connect_changed(move |combo| {
        if *updating.borrow() {
            return;
        }
        if let Some(direction) = combo.active_id() {
            let direction = direction.to_string();
            apply_to_selected_shades(&state, &redraw_callback, "Change Scan Direction", |shade| {
                let changed = shade.scan_direction != direction;
                shade.scan_direction = direction.clone();
                changed
            });
        }
    });
}
