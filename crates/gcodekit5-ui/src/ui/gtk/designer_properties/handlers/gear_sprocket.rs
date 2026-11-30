//! Gear, sprocket, and timing pulley property handlers.

use super::connect_entry_commit;
use crate::ui::gtk::common::text_dropdown::TextDropDownExt;
use crate::ui::gtk::designer_properties::get_standards;
use gcodekit5_core::{Shared, SharedOption};
use gcodekit5_designer::designer_state::DesignerState;
use gcodekit5_designer::model::Shape;
use gtk4::prelude::*;
use gtk4::{CheckButton, DropDown, Entry, Label};
use std::rc::Rc;

/// Setup the "Standard" check: ticking it restores the standard dimensions of the
/// selected gears, sprockets and timing pulleys that were scaled by hand.
pub fn setup_standard_handler(
    standard_check: &CheckButton,
    state: Shared<DesignerState>,
    redraw_callback: SharedOption<Rc<dyn Fn()>>,
    updating: Shared<bool>,
) {
    standard_check.connect_toggled(move |check| {
        if *updating.borrow() || !check.is_active() {
            return;
        }
        state.borrow_mut().restore_selected_standard();
        if let Some(cb) = redraw_callback.borrow().clone() {
            gtk4::glib::idle_add_local_once(move || cb());
        }
    });
}

/// Setup a gear or sprocket hole diameter entry handler; `apply` stores the value
/// (0 means no hole) on the selected shapes.
pub fn setup_hole_diameter_handler(
    hole_entry: &Entry,
    state: Shared<DesignerState>,
    redraw_callback: SharedOption<Rc<dyn Fn()>>,
    updating: Shared<bool>,
    has_focus: Shared<bool>,
    apply: fn(&mut DesignerState, f64),
) {
    let commit_state = state.clone();
    let commit_updating = updating.clone();
    connect_entry_commit(
        hole_entry,
        commit_state,
        commit_updating,
        has_focus,
        move |entry| {
            if *updating.borrow() {
                return;
            }
            match entry.text().parse::<f64>() {
                Ok(val) if val >= 0.0 => {
                    entry.remove_css_class("entry-invalid");
                    apply(&mut state.borrow_mut(), val);
                    if let Some(ref cb) = *redraw_callback.borrow() {
                        cb();
                    }
                }
                _ => entry.add_css_class("entry-invalid"),
            }
        },
    );
}

/// Setup gear pressure angle dropdown handler
pub fn setup_gear_pressure_angle_handler(
    gear_pressure_angle_combo: &DropDown,
    state: Shared<DesignerState>,
    redraw_callback: SharedOption<Rc<dyn Fn()>>,
    updating: Shared<bool>,
) {
    gear_pressure_angle_combo.connect_selected_notify(move |combo| {
        if *updating.borrow() {
            return;
        }
        if let Some(id) = combo.active_id()
            && let Ok(val_deg) = id.parse::<f64>()
        {
            let mut designer_state = state.borrow_mut();
            let (module, teeth) = designer_state
                .canvas
                .shapes()
                .find(|s| s.selected)
                .and_then(|s| {
                    if let Shape::Gear(g) = &s.shape {
                        Some((g.module, g.teeth))
                    } else {
                        None
                    }
                })
                .unwrap_or((2.0, 20));

            designer_state.set_selected_gear_properties(module, teeth, val_deg);
            drop(designer_state);
            if let Some(ref cb) = *redraw_callback.borrow() {
                cb();
            }
        }
    });
}

/// Setup gear module dropdown handler
pub fn setup_gear_module_handler(
    gear_module_combo: &DropDown,
    state: Shared<DesignerState>,
    redraw_callback: SharedOption<Rc<dyn Fn()>>,
    updating: Shared<bool>,
) {
    gear_module_combo.connect_selected_notify(move |combo| {
        if *updating.borrow() {
            return;
        }
        if let Some(id) = combo.active_id()
            && let Ok(val) = id.parse::<f64>()
        {
            let mut designer_state = state.borrow_mut();
            let (teeth, pa_deg) = designer_state
                .canvas
                .shapes()
                .find(|s| s.selected)
                .and_then(|s| {
                    if let Shape::Gear(g) = &s.shape {
                        Some((g.teeth, g.pressure_angle_deg))
                    } else {
                        None
                    }
                })
                .unwrap_or((20, 20.0));

            designer_state.set_selected_gear_properties(val, teeth, pa_deg);
            drop(designer_state);
            if let Some(ref cb) = *redraw_callback.borrow() {
                cb();
            }
        }
    });
}

/// Setup gear teeth entry handler
pub fn setup_gear_teeth_handler(
    gear_teeth_entry: &Entry,
    state: Shared<DesignerState>,
    redraw_callback: SharedOption<Rc<dyn Fn()>>,
    updating: Shared<bool>,
    has_focus: Shared<bool>,
) {
    let commit_state = state.clone();
    let commit_updating = updating.clone();
    connect_entry_commit(
        gear_teeth_entry,
        commit_state,
        commit_updating,
        has_focus,
        move |entry| {
            if *updating.borrow() {
                return;
            }
            if let Ok(val) = entry.text().parse::<usize>() {
                if val >= 3 {
                    entry.remove_css_class("entry-invalid");
                    let mut designer_state = state.borrow_mut();
                    let (module, pa_deg) = designer_state
                        .canvas
                        .shapes()
                        .find(|s| s.selected)
                        .and_then(|s| {
                            if let Shape::Gear(g) = &s.shape {
                                Some((g.module, g.pressure_angle_deg))
                            } else {
                                None
                            }
                        })
                        .unwrap_or((2.0, 20.0));

                    designer_state.set_selected_gear_properties(module, val, pa_deg);
                    drop(designer_state);
                    if let Some(ref cb) = *redraw_callback.borrow() {
                        cb();
                    }
                } else {
                    entry.add_css_class("entry-invalid");
                }
            } else {
                entry.add_css_class("entry-invalid");
            }
        },
    );
}

/// Setup sprocket chain standard dropdown handler
pub fn setup_sprocket_pitch_handler(
    sprocket_std_combo: &DropDown,
    sprocket_roller_label: &Label,
    state: Shared<DesignerState>,
    redraw_callback: SharedOption<Rc<dyn Fn()>>,
    updating: Shared<bool>,
) {
    let roller_label = sprocket_roller_label.clone();
    sprocket_std_combo.connect_selected_notify(move |combo| {
        if *updating.borrow() {
            return;
        }
        if let Some(id) = combo.active_id()
            && let Some(std_item) = get_standards()
                .sprockets
                .iter()
                .find(|sp| sp.id == id.as_str())
        {
            roller_label.set_text(&format!("{:.2} mm", std_item.roller_diameter));

            let mut designer_state = state.borrow_mut();
            let teeth = designer_state
                .canvas
                .shapes()
                .find(|s| s.selected)
                .and_then(|s| {
                    if let Shape::Sprocket(sp) = &s.shape {
                        Some(sp.teeth)
                    } else {
                        None
                    }
                })
                .unwrap_or(15);

            designer_state.set_selected_sprocket_properties(
                std_item.pitch,
                teeth,
                std_item.roller_diameter,
            );
            drop(designer_state);

            if let Some(ref cb) = *redraw_callback.borrow() {
                cb();
            }
        }
    });
}

/// Setup sprocket teeth entry handler
pub fn setup_sprocket_teeth_handler(
    sprocket_teeth_entry: &Entry,
    state: Shared<DesignerState>,
    redraw_callback: SharedOption<Rc<dyn Fn()>>,
    updating: Shared<bool>,
    has_focus: Shared<bool>,
) {
    let commit_state = state.clone();
    let commit_updating = updating.clone();
    connect_entry_commit(
        sprocket_teeth_entry,
        commit_state,
        commit_updating,
        has_focus,
        move |entry| {
            if *updating.borrow() {
                return;
            }
            if let Ok(val) = entry.text().parse::<usize>() {
                if val >= 3 {
                    entry.remove_css_class("entry-invalid");
                    let mut designer_state = state.borrow_mut();
                    let (pitch, roller) = designer_state
                        .canvas
                        .shapes()
                        .find(|s| s.selected)
                        .and_then(|s| {
                            if let Shape::Sprocket(sp) = &s.shape {
                                Some((sp.pitch, sp.roller_diameter))
                            } else {
                                None
                            }
                        })
                        .unwrap_or((12.7, 7.95));

                    designer_state.set_selected_sprocket_properties(pitch, val, roller);
                    drop(designer_state);
                    if let Some(ref cb) = *redraw_callback.borrow() {
                        cb();
                    }
                } else {
                    entry.add_css_class("entry-invalid");
                }
            } else {
                entry.add_css_class("entry-invalid");
            }
        },
    );
}

/// Setup timing pulley profile dropdown handler
pub fn setup_timing_pulley_pitch_handler(
    pulley_profile_combo: &DropDown,
    state: Shared<DesignerState>,
    redraw_callback: SharedOption<Rc<dyn Fn()>>,
    updating: Shared<bool>,
) {
    pulley_profile_combo.connect_selected_notify(move |combo| {
        if *updating.borrow() {
            return;
        }
        if let Some(id) = combo.active_id()
            && let Some(profile) = get_standards()
                .timing_pulleys
                .iter()
                .find(|p| p.id == id.as_str())
        {
            let mut designer_state = state.borrow_mut();
            let (teeth, belt_width, hole_diameter) = designer_state
                .canvas
                .shapes()
                .find(|s| s.selected)
                .and_then(|s| {
                    if let Shape::TimingPulley(tp) = &s.shape {
                        Some((tp.teeth, tp.belt_width, tp.hole_diameter))
                    } else {
                        None
                    }
                })
                .unwrap_or((20, 6.0, 5.0));

            designer_state.set_selected_timing_pulley_properties(
                profile.pitch,
                teeth,
                belt_width,
                hole_diameter,
            );
            drop(designer_state);
            if let Some(cb) = redraw_callback.borrow().clone() {
                gtk4::glib::idle_add_local_once(move || {
                    cb();
                });
            }
        }
    });
}

/// Setup timing pulley teeth entry handler
pub fn setup_timing_pulley_teeth_handler(
    timing_pulley_teeth_entry: &Entry,
    state: Shared<DesignerState>,
    redraw_callback: SharedOption<Rc<dyn Fn()>>,
    updating: Shared<bool>,
    has_focus: Shared<bool>,
) {
    let commit_state = state.clone();
    let commit_updating = updating.clone();
    connect_entry_commit(
        timing_pulley_teeth_entry,
        commit_state,
        commit_updating,
        has_focus,
        move |entry| {
            if *updating.borrow() {
                return;
            }
            if let Ok(teeth) = entry.text().parse::<usize>() {
                if teeth >= 6 {
                    entry.remove_css_class("entry-invalid");
                    let mut designer_state = state.borrow_mut();

                    let (pitch, belt_width, hole_diameter) = designer_state
                        .canvas
                        .shapes()
                        .find(|s| s.selected)
                        .and_then(|s| {
                            if let Shape::TimingPulley(tp) = &s.shape {
                                Some((tp.pitch, tp.belt_width, tp.hole_diameter))
                            } else {
                                None
                            }
                        })
                        .unwrap_or((2.0, 6.0, 5.0));

                    designer_state.set_selected_timing_pulley_properties(
                        pitch,
                        teeth,
                        belt_width,
                        hole_diameter,
                    );
                    drop(designer_state);
                    if let Some(ref cb) = *redraw_callback.borrow() {
                        cb();
                    }
                } else {
                    entry.add_css_class("entry-invalid");
                }
            } else {
                entry.add_css_class("entry-invalid");
            }
        },
    );
}

/// Setup timing pulley hole diameter entry handler
pub fn setup_timing_pulley_hole_diameter_handler(
    timing_pulley_hole_diameter_entry: &Entry,
    state: Shared<DesignerState>,
    redraw_callback: SharedOption<Rc<dyn Fn()>>,
    updating: Shared<bool>,
    has_focus: Shared<bool>,
) {
    let commit_state = state.clone();
    let commit_updating = updating.clone();
    connect_entry_commit(
        timing_pulley_hole_diameter_entry,
        commit_state,
        commit_updating,
        has_focus,
        move |entry| {
            if *updating.borrow() {
                return;
            }
            if let Ok(hole_diameter) = entry.text().parse::<f64>() {
                if hole_diameter >= 0.0 {
                    entry.remove_css_class("entry-invalid");
                    let mut designer_state = state.borrow_mut();

                    let (pitch, teeth, belt_width) = designer_state
                        .canvas
                        .shapes()
                        .find(|s| s.selected)
                        .and_then(|s| {
                            if let Shape::TimingPulley(tp) = &s.shape {
                                Some((tp.pitch, tp.teeth, tp.belt_width))
                            } else {
                                None
                            }
                        })
                        .unwrap_or((5.0, 20, 9.0));

                    designer_state.set_selected_timing_pulley_properties(
                        pitch,
                        teeth,
                        belt_width,
                        hole_diameter,
                    );
                    drop(designer_state);
                    if let Some(ref cb) = *redraw_callback.borrow() {
                        cb();
                    }
                } else {
                    entry.add_css_class("entry-invalid");
                }
            } else {
                entry.add_css_class("entry-invalid");
            }
        },
    );
}
