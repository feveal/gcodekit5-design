//! # Machine Control UI Builders
//!
//! Helper functions for constructing the Machine Control panel UI elements.

use crate::t;
use crate::ui::gtk::common::text_dropdown::new_text_dropdown;
use gtk4::prelude::*;
use gtk4::{
    Align, Box, Button, CheckButton, DropDown, Entry, Grid, Image, Label, Orientation, SpinButton,
    ToggleButton, accessible::Property as AccessibleProperty,
};

/// Create a button with an icon and label
pub fn make_icon_label_button(icon: &str, label: &str) -> Button {
    let btn = Button::new();
    set_button_icon_label(&btn, icon, label);
    btn
}

/// Set a button's content to an icon and label
pub fn set_button_icon_label(btn: &Button, icon: &str, label: &str) {
    let content = Box::new(Orientation::Horizontal, 6);
    content.set_halign(Align::Center);
    content.set_valign(Align::Center);

    let img = Image::from_icon_name(icon);
    img.set_pixel_size(16);

    let lbl = Label::new(Some(label));
    lbl.set_valign(Align::Center);

    content.append(&img);
    content.append(&lbl);

    btn.set_child(Some(&content));
}

/// Create a toggle button with an icon and label
pub fn make_icon_label_toggle(icon: &str, label: &str) -> ToggleButton {
    let btn = ToggleButton::new();
    let content = Box::new(Orientation::Horizontal, 6);
    content.set_halign(Align::Center);
    content.set_valign(Align::Center);

    let img = Image::from_icon_name(icon);
    img.set_pixel_size(16);

    let lbl = Label::new(Some(label));
    lbl.set_valign(Align::Center);

    content.append(&img);
    content.append(&lbl);

    btn.set_child(Some(&content));
    btn
}

/// Create a section with a title and child widget
pub fn make_section(title: &str, child: &impl IsA<gtk4::Widget>) -> Box {
    let section = Box::new(Orientation::Vertical, 4);
    section.add_css_class("mc-section");

    let header = Label::new(Some(title));
    header.add_css_class("mc-section-title");
    header.set_halign(Align::Start);

    section.append(&header);
    section.append(child);
    section
}

/// Create a DRO (Digital Readout) widget for an axis
pub fn create_dro(axis: &str, display: &str) -> (Box, Label, Button) {
    let b = Box::new(Orientation::Horizontal, 4);
    b.add_css_class("dro-axis");
    b.set_height_request(20);
    b.set_halign(Align::Center);

    let l = Label::new(Some(display));
    l.add_css_class("dro-label");
    l.add_css_class("mc-dro-label");
    l.set_width_request(20);

    let v = Label::new(Some("0.000"));
    v.add_css_class("dro-value");
    v.add_css_class("mc-dro-value");
    v.set_width_chars(8); // Reserva ancho fijo para "-000.000" sin estirar
    v.set_xalign(1.0); // Alinea los números a la derecha dentro de sus 8 caracteres

    let z = make_icon_label_button("edit-clear-symbolic", &t!("Zero"));
    z.add_css_class("circular");
    z.add_css_class("mc-compact-btn"); // Quita padding lateral extra
    z.set_valign(Align::Center);
    let tooltip = format!("{} {axis}", t!("Set work axis to zero"));
    z.set_tooltip_text(Some(&tooltip));
    let a11y_label = format!("{} {axis}", t!("Zero"));
    z.update_property(&[AccessibleProperty::Label(&a11y_label)]);

    b.append(&l);
    b.append(&v);
    b.append(&z);
    (b, v, z)
}

/// Widgets del panel de Override (Avance y Husillo)
pub struct OverridePanel {
    pub container: Box,
    pub feed_value: Label,
    pub feed_dec10: Button,
    pub feed_dec1: Button,
    pub feed_reset: Button,
    pub feed_inc1: Button,
    pub feed_inc10: Button,
    pub spindle_value: Label,
    pub spindle_dec10: Button,
    pub spindle_dec1: Button,
    pub spindle_reset: Button,
    pub spindle_stop: Button,
    pub spindle_inc1: Button,
    pub spindle_inc10: Button,
}

/// Construye la sección de Feed & Spindle Override (2 líneas por bloque, alineadas a la izquierda)
pub fn build_override_panel(
    feed_target: &SpinButton,
    feed_set: &Button,
    spindle_target: &SpinButton,
    spindle_set: &Button,
) -> OverridePanel {
    // Helper para crear los botones de override estrechos
    let compact_ovr_btn = |label: &str, tooltip: &str| -> Button {
        let btn = Button::with_label(label);
        btn.set_tooltip_text(Some(tooltip));
        btn.add_css_class("mc-compact-btn");
        btn.set_width_request(24);
        btn
    };

    // 1. CREACIÓN DE CONTENEDORES
    let container = Box::new(Orientation::Vertical, 6);
    container.set_halign(Align::Center);
    container.set_margin_bottom(8);

    let override_box = Box::new(Orientation::Vertical, 4);
    override_box.set_halign(Align::Center);

    let feed_row = Box::new(Orientation::Vertical, 4);
    feed_row.set_halign(Align::Center);
    let feed_header = Box::new(Orientation::Horizontal, 6);
    feed_header.set_halign(Align::Center);
    let feed_controls = Box::new(Orientation::Horizontal, 2);

    let spindle_row = Box::new(Orientation::Vertical, 4);
    spindle_row.set_halign(Align::Center);
    let spindle_header = Box::new(Orientation::Horizontal, 6);
    spindle_header.set_halign(Align::Center);
    let spindle_controls = Box::new(Orientation::Horizontal, 2);

    // 2. CREACIÓN DE WIDGETS
    let override_title = Label::new(Some(&t!("Current Feed & Spindle")));
    override_title.add_css_class("dim-label");
    override_title.set_halign(Align::Center);

    // Feed
    let feed_label = Label::new(Some(&t!("Feed:")));
    feed_label.add_css_class("dim-label");
    let feed_value = Label::new(Some("0.0 mm/min (100%)"));
    feed_value.add_css_class("mc-override-value");

    let feed_dec10 = compact_ovr_btn("-10", &t!("Decrease feed rate by 10%"));
    let feed_dec1 = compact_ovr_btn("-1", &t!("Decrease feed rate by 1%"));
    let feed_reset = compact_ovr_btn("⟲", &t!("Reset feed rate to 100%"));
    let feed_inc1 = compact_ovr_btn("+1", &t!("Increase feed rate by 1%"));
    let feed_inc10 = compact_ovr_btn("+10", &t!("Increase feed rate by 10%"));

    feed_target.set_width_chars(3);
    feed_set.add_css_class("mc-compact-btn");
    feed_set.set_width_request(32);

    // Spindle
    let spindle_label = Label::new(Some(&t!("Spindle:")));
    spindle_label.add_css_class("dim-label");
    let spindle_value = Label::new(Some("0 S (100%)"));
    spindle_value.add_css_class("mc-override-value");

    let spindle_dec10 = compact_ovr_btn("-10", &t!("Decrease spindle speed by 10%"));
    let spindle_dec1 = compact_ovr_btn("-1", &t!("Decrease spindle speed by 1%"));
    let spindle_reset = compact_ovr_btn("⟲", &t!("Reset spindle speed to 100%"));
    let spindle_stop = compact_ovr_btn("■", &t!("Stop spindle"));
    spindle_stop.add_css_class("destructive-action");
    let spindle_inc1 = compact_ovr_btn("+1", &t!("Increase spindle speed by 1%"));
    let spindle_inc10 = compact_ovr_btn("+10", &t!("Increase spindle speed by 10%"));

    spindle_target.set_width_chars(3);
    spindle_set.add_css_class("mc-compact-btn");
    spindle_set.set_width_request(32);

    // 3. MONTAJE DEL ÁRBOL
    feed_header.append(&feed_label);
    feed_header.append(&feed_value);

    feed_controls.append(&feed_dec10);
    feed_controls.append(&feed_dec1);
    feed_controls.append(&feed_reset);
    feed_controls.append(&feed_inc1);
    feed_controls.append(&feed_inc10);
    feed_controls.append(feed_target);
    feed_controls.append(feed_set);

    feed_row.append(&feed_header);
    feed_row.append(&feed_controls);

    spindle_header.append(&spindle_label);
    spindle_header.append(&spindle_value);

    spindle_controls.append(&spindle_dec10);
    spindle_controls.append(&spindle_dec1);
    spindle_controls.append(&spindle_reset);
    spindle_controls.append(&spindle_stop);
    spindle_controls.append(&spindle_inc1);
    spindle_controls.append(&spindle_inc10);
    spindle_controls.append(spindle_target);
    spindle_controls.append(spindle_set);

    spindle_row.append(&spindle_header);
    spindle_row.append(&spindle_controls);

    override_box.append(&feed_row);
    override_box.append(&spindle_row);

    container.append(&override_title);
    container.append(&override_box);

    OverridePanel {
        container,
        feed_value,
        feed_dec10,
        feed_dec1,
        feed_reset,
        feed_inc1,
        feed_inc10,
        spindle_value,
        spindle_dec10,
        spindle_dec1,
        spindle_reset,
        spindle_stop,
        spindle_inc1,
        spindle_inc10,
    }
}

/// Widgets del panel de Jog y Parada de Emergencia
pub struct JogPanel {
    pub container: Box,
    pub z_box: Box,
    pub step_label: Label,
    pub step_combo: DropDown,
    pub continuous_jog_check: CheckButton,
    pub jog_feed_entry: Entry,
    pub jog_feed_units: Label,
    pub jog_x_pos: Button,
    pub jog_x_neg: Button,
    pub jog_y_pos: Button,
    pub jog_y_neg: Button,
    pub jog_z_pos: Button,
    pub jog_z_neg: Button,
    pub estop_btn: Button,
}

/// Construye la sección de control manual (Paso/Avance + Crucetas XY/Z + E-Stop)
pub fn build_jog_panel() -> JogPanel {
    // 1. CREACIÓN DE CONTENEDORES
    let container = Box::new(Orientation::Vertical, 8);
    container.set_halign(Align::Start);
    container.set_valign(Align::End);
    container.set_margin_top(12);

    let jog_controls_box = Box::new(Orientation::Vertical, 6);
    jog_controls_box.set_halign(Align::Center);

    let step_box = Box::new(Orientation::Horizontal, 6);
    step_box.set_halign(Align::Center);

    let feed_box = Box::new(Orientation::Horizontal, 6);
    feed_box.set_halign(Align::Center);

    let xy_grid = Grid::new();
    xy_grid.set_column_spacing(4);
    xy_grid.set_row_spacing(4);

    let z_box = Box::new(Orientation::Vertical, 4);
    z_box.set_valign(Align::Center);

    let jog_pads_column = Box::new(Orientation::Vertical, 6);
    jog_pads_column.set_halign(Align::Center);

    let xy_z_row = Box::new(Orientation::Horizontal, 12);
    xy_z_row.set_halign(Align::Center);

    let pads_box = Box::new(Orientation::Horizontal, 16);
    pads_box.set_halign(Align::Start);
    pads_box.set_valign(Align::End);

    // 2. CREACIÓN DE WIDGETS
    // Paso y continuo
    let step_label = Label::new(None);
    step_label.add_css_class("dim-label");

    let step_combo = new_text_dropdown();
    step_combo.set_width_request(85);

    let continuous_jog_check = CheckButton::with_label(&t!("Continuous"));
    continuous_jog_check.set_tooltip_text(Some(&t!(
        "Hold a jog button or numpad key to jog continuously; release to stop. \
         Moves in short increments, so a soft limit stops the jog safely."
    )));

    // Avance de jog
    let feed_label = Label::new(Some(&t!("Jog Feed:")));
    feed_label.add_css_class("dim-label");

    let jog_feed_entry = Entry::new();
    jog_feed_entry.set_width_chars(6);
    jog_feed_entry.set_max_width_chars(7);
    jog_feed_entry.set_width_request(65);

    let jog_feed_units = Label::new(None);
    jog_feed_units.add_css_class("dim-label");

    // Cruceta XY
    let jog_y_pos = make_icon_label_button("go-up-symbolic", "Y+");
    jog_y_pos.set_tooltip_text(Some(&t!("Jog Y+")));
    jog_y_pos.update_property(&[AccessibleProperty::Label(&t!("Jog Y+"))]);

    let jog_x_neg = make_icon_label_button("go-previous-symbolic", "X-");
    jog_x_neg.set_tooltip_text(Some(&t!("Jog X-")));
    jog_x_neg.update_property(&[AccessibleProperty::Label(&t!("Jog X-"))]);

    let jog_x_pos = make_icon_label_button("go-next-symbolic", "X+");
    jog_x_pos.set_tooltip_text(Some(&t!("Jog X+")));
    jog_x_pos.update_property(&[AccessibleProperty::Label(&t!("Jog X+"))]);

    let jog_y_neg = make_icon_label_button("go-down-symbolic", "Y-");
    jog_y_neg.set_tooltip_text(Some(&t!("Jog Y-")));
    jog_y_neg.update_property(&[AccessibleProperty::Label(&t!("Jog Y-"))]);

    let home_center = Label::new(Some("XY"));

    for btn in [&jog_y_pos, &jog_x_neg, &jog_x_pos, &jog_y_neg] {
        btn.set_width_request(38);
        btn.set_height_request(38);
        btn.add_css_class("mc-compact-btn");
    }

    // Cruceta Z
    let jog_z_pos = make_icon_label_button("go-up-symbolic", "Z+");
    jog_z_pos.set_tooltip_text(Some(&t!("Jog Z+")));
    jog_z_pos.update_property(&[AccessibleProperty::Label(&t!("Jog Z+"))]);

    let z_label = Label::new(Some("Z"));
    z_label.set_width_request(38);
    z_label.set_height_request(38);
    z_label.set_halign(Align::Center);
    z_label.set_valign(Align::Center);

    let jog_z_neg = make_icon_label_button("go-down-symbolic", "Z-");
    jog_z_neg.set_tooltip_text(Some(&t!("Jog Z-")));
    jog_z_neg.update_property(&[AccessibleProperty::Label(&t!("Jog Z-"))]);

    for btn in [&jog_z_pos, &jog_z_neg] {
        btn.set_width_request(38);
        btn.set_height_request(38);
        btn.add_css_class("mc-compact-btn");
    }

    // Pista de teclado
    let kb_hint = Label::new(Some(&t!("Keyboard jog: 8/2/4/6 (XY), 9/3 (Z)")));
    kb_hint.add_css_class("dim-label");
    kb_hint.set_halign(Align::Center);

    // Botón E-Stop cuadrado
    let estop_btn = Button::new();
    let estop_content = Box::new(Orientation::Vertical, 2);
    estop_content.set_halign(Align::Center);
    estop_content.set_valign(Align::Center);

    let estop_picture = Image::from_resource("/com/gcodekit5/images/eStop2.png");
    estop_picture.set_pixel_size(64);

    let estop_text = Label::new(Some(&t!("E-STOP")));
    estop_text.add_css_class("caption-heading");
    estop_text.set_wrap(true);
    estop_text.set_wrap_mode(gtk4::pango::WrapMode::Word);
    estop_text.set_justify(gtk4::Justification::Center);
    estop_text.set_width_chars(9);
    estop_text.set_max_width_chars(9);

    estop_content.append(&estop_picture);
    estop_content.append(&estop_text);
    estop_btn.set_child(Some(&estop_content));
    estop_btn.set_tooltip_text(Some(&t!("Emergency stop (soft reset Ctrl-X)")));
    estop_btn.update_property(&[AccessibleProperty::Label(&t!("Emergency stop"))]);

    estop_btn.add_css_class("estop-big");
    estop_btn.add_css_class("mc-compact-btn");
    estop_btn.set_size_request(100, 100);
    estop_btn.set_hexpand(false);
    estop_btn.set_vexpand(false);
    estop_btn.set_halign(Align::Start);
    estop_btn.set_valign(Align::End);
    estop_btn.set_margin_start(8);

    // 3. MONTAJE DEL ÁRBOL
    step_box.append(&step_label);
    step_box.append(&step_combo);
    step_box.append(&continuous_jog_check);

    feed_box.append(&feed_label);
    feed_box.append(&jog_feed_entry);
    feed_box.append(&jog_feed_units);

    jog_controls_box.append(&step_box);
    jog_controls_box.append(&feed_box);

    xy_grid.attach(&jog_y_pos, 1, 0, 1, 1);
    xy_grid.attach(&jog_x_neg, 0, 1, 1, 1);
    xy_grid.attach(&home_center, 1, 1, 1, 1);
    xy_grid.attach(&jog_x_pos, 2, 1, 1, 1);
    xy_grid.attach(&jog_y_neg, 1, 2, 1, 1);

    z_box.append(&jog_z_pos);
    z_box.append(&z_label);
    z_box.append(&jog_z_neg);

    xy_z_row.append(&xy_grid);
    xy_z_row.append(&z_box);

    jog_pads_column.append(&jog_controls_box);
    jog_pads_column.append(&kb_hint);
    jog_pads_column.append(&xy_z_row);

    pads_box.append(&estop_btn);
    pads_box.append(&jog_pads_column);

    container.append(&pads_box);

    JogPanel {
        container,
        z_box,
        step_label,
        step_combo,
        continuous_jog_check,
        jog_feed_entry,
        jog_feed_units,
        jog_x_pos,
        jog_x_neg,
        jog_y_pos,
        jog_y_neg,
        jog_z_pos,
        jog_z_neg,
        estop_btn,
    }
}

/// Widgets de coordenadas (WPos y MPos) y botones de puesta a cero / sonda rápida
pub struct DroPanel {
    pub container: Box,
    pub z_box: Box,
    pub x_dro: Label,
    pub y_dro: Label,
    pub z_dro: Label,
    pub x_zero_btn: Button,
    pub y_zero_btn: Button,
    pub z_zero_btn: Button,
    pub a_box: Box,
    pub b_box: Box,
    pub c_box: Box,
    pub a_dro: Label,
    pub b_dro: Label,
    pub c_dro: Label,
    pub a_zero_btn: Button,
    pub b_zero_btn: Button,
    pub c_zero_btn: Button,
    pub jog_a_neg: Button,
    pub jog_a_pos: Button,
    pub jog_b_neg: Button,
    pub jog_b_pos: Button,
    pub jog_c_neg: Button,
    pub jog_c_pos: Button,
    pub zero_all_btn: Button,
    pub goto_zero_btn: Button,
    pub goto_zero_include_z: CheckButton,
    pub probe_z_btn: Button,
    pub probe_x_neg_btn: Button,
    pub probe_x_pos_btn: Button,
    pub probe_y_neg_btn: Button,
    pub probe_y_pos_btn: Button,
    pub world_x: Label,
    pub world_y: Label,
    pub world_z: Label,
    pub world_a: Label,
    pub world_b: Label,
    pub world_c: Label,
}

/// Construye el bloque de visualización de coordenadas (WPos/MPos) y botones de cero/sonda
pub fn build_dro_panel() -> DroPanel {
    // 1. CREACIÓN DE CONTENEDORES
    let container = Box::new(Orientation::Vertical, 4);

    let dro_container = Box::new(Orientation::Horizontal, 12);
    dro_container.set_hexpand(true);
    dro_container.set_halign(Align::Center);

    let dro_box = Box::new(Orientation::Vertical, 4);

    let zero_actions = Box::new(Orientation::Vertical, 8);
    zero_actions.set_valign(Align::Center);

    let goto_zero_row = Box::new(Orientation::Horizontal, 8);
    goto_zero_row.set_halign(Align::Start);

    let edge_probe_row = Box::new(Orientation::Horizontal, 4);
    edge_probe_row.set_halign(Align::Center);
    edge_probe_row.set_tooltip_text(Some(&t!("Quick edge find in direction")));

    let world_box = Box::new(Orientation::Vertical, 2);
    world_box.set_halign(Align::Center);
    world_box.set_margin_top(8);

    let world_vals = Box::new(Orientation::Horizontal, 20);
    world_vals.set_halign(Align::Center);

    // 2. CREACIÓN DE WIDGETS
    let work_title = Label::new(Some(&t!("Work Coordinates (WPos)")));
    work_title.add_css_class("dim-label");

    let (x_box, x_dro, x_zero_btn) = create_dro("X", "WX");
    let (y_box, y_dro, y_zero_btn) = create_dro("Y", "WY");
    let (z_box, z_dro, z_zero_btn) = create_dro("Z", "WZ");

    let (a_box, a_dro, a_zero_btn) = create_dro("A", "WA");
    let (b_box, b_dro, b_zero_btn) = create_dro("B", "WB");
    let (c_box, c_dro, c_zero_btn) = create_dro("C", "WC");

    // Botones de jog rotativo dentro de cada fila A/B/C
    let rotary_jog = |axis_box: &Box, axis: char| -> (Button, Button) {
        let neg = Button::with_label("-");
        neg.set_tooltip_text(Some(&format!("{} {axis}-", t!("Jog"))));
        let pos = Button::with_label("+");
        pos.set_tooltip_text(Some(&format!("{} {axis}+", t!("Jog"))));
        for btn in [&neg, &pos] {
            btn.add_css_class("circular");
            btn.set_valign(Align::Center);
            axis_box.append(btn);
        }
        (neg, pos)
    };
    let (jog_a_neg, jog_a_pos) = rotary_jog(&a_box, 'A');
    let (jog_b_neg, jog_b_pos) = rotary_jog(&b_box, 'B');
    let (jog_c_neg, jog_c_pos) = rotary_jog(&c_box, 'C');

    a_box.set_visible(false);
    b_box.set_visible(false);
    c_box.set_visible(false);

    // Acciones de cero y sonda
    let zero_all_btn = make_icon_label_button("edit-clear-symbolic", &t!("Zero All Axes"));
    zero_all_btn.set_tooltip_text(Some(&t!("Set active work position to 0 for X/Y/Z")));
    zero_all_btn.add_css_class("destructive-action");

    let goto_zero_btn = make_icon_label_button("go-jump-symbolic", &t!("Go to Work Zero"));
    goto_zero_btn.set_tooltip_text(Some(&t!(
        "Rapid move to work origin (X/Y, or X/Y/Z if Include Z is checked)"
    )));

    let goto_zero_include_z = CheckButton::with_label(&t!("Include Z"));
    goto_zero_include_z.set_active(false);
    goto_zero_include_z.set_tooltip_text(Some(&t!(
        "When checked, Go to Work Zero will also move to Z0"
    )));

    let probe_z_btn = make_icon_label_button("input-touchpad-symbolic", &t!("Probe Z"));
    probe_z_btn.set_tooltip_text(Some(&t!("Quick Z-touch probe at current XY position")));
    probe_z_btn.add_css_class("suggested-action");

    let probe_x_neg_btn = Button::from_icon_name("go-previous-symbolic");
    probe_x_neg_btn.set_tooltip_text(Some(&t!("Probe X- edge")));
    let probe_x_pos_btn = Button::from_icon_name("go-next-symbolic");
    probe_x_pos_btn.set_tooltip_text(Some(&t!("Probe X+ edge")));
    let probe_y_neg_btn = Button::from_icon_name("go-down-symbolic");
    probe_y_neg_btn.set_tooltip_text(Some(&t!("Probe Y- edge")));
    let probe_y_pos_btn = Button::from_icon_name("go-up-symbolic");
    probe_y_pos_btn.set_tooltip_text(Some(&t!("Probe Y+ edge")));

    for btn in [
        &probe_x_neg_btn,
        &probe_x_pos_btn,
        &probe_y_neg_btn,
        &probe_y_pos_btn,
    ] {
        btn.set_size_request(32, 32);
        btn.add_css_class("flat");
    }

    let edge_probe_label = Label::new(Some(&t!("Edge:")));
    edge_probe_label.add_css_class("dim-label");
    edge_probe_label.set_margin_end(4);

    // Coordenadas de máquina (MPos)
    let world_title = Label::new(Some(&t!("Machine Coordinates (MPos)")));
    world_title.add_css_class("dim-label");

    let world_x = Label::new(Some("MX: 0.000"));
    let world_y = Label::new(Some("MY: 0.000"));
    let world_z = Label::new(Some("MZ: 0.000"));
    let world_a = Label::new(Some("MA: 0.000"));
    let world_b = Label::new(Some("MB: 0.000"));
    let world_c = Label::new(Some("MC: 0.000"));
    world_a.set_visible(false);
    world_b.set_visible(false);
    world_c.set_visible(false);

    // 3. MONTAJE DEL ÁRBOL
    dro_box.append(&work_title);
    dro_box.append(&x_box);
    dro_box.append(&y_box);
    dro_box.append(&z_box);
    dro_box.append(&a_box);
    dro_box.append(&b_box);
    dro_box.append(&c_box);

    goto_zero_row.append(&goto_zero_btn);
    goto_zero_row.append(&goto_zero_include_z);

    edge_probe_row.append(&edge_probe_label);
    edge_probe_row.append(&probe_x_neg_btn);
    edge_probe_row.append(&probe_x_pos_btn);
    edge_probe_row.append(&probe_y_neg_btn);
    edge_probe_row.append(&probe_y_pos_btn);

    zero_actions.append(&zero_all_btn);
    zero_actions.append(&goto_zero_row);
    zero_actions.append(&probe_z_btn);
    zero_actions.append(&edge_probe_row);

    dro_container.append(&dro_box);
    dro_container.append(&zero_actions);

    world_vals.append(&world_x);
    world_vals.append(&world_y);
    world_vals.append(&world_z);
    world_vals.append(&world_a);
    world_vals.append(&world_b);
    world_vals.append(&world_c);

    for lbl in [&world_x, &world_y, &world_z, &world_a, &world_b, &world_c] {
        lbl.add_css_class("mc-mpos-value");
    }

    world_box.append(&world_title);
    world_box.append(&world_vals);

    container.append(&dro_container);
    container.append(&world_box);

    DroPanel {
        container,
        z_box,
        x_dro,
        y_dro,
        z_dro,
        x_zero_btn,
        y_zero_btn,
        z_zero_btn,
        a_box,
        b_box,
        c_box,
        a_dro,
        b_dro,
        c_dro,
        a_zero_btn,
        b_zero_btn,
        c_zero_btn,
        jog_a_neg,
        jog_a_pos,
        jog_b_neg,
        jog_b_pos,
        jog_c_neg,
        jog_c_pos,
        zero_all_btn,
        goto_zero_btn,
        goto_zero_include_z,
        probe_z_btn,
        probe_x_neg_btn,
        probe_x_pos_btn,
        probe_y_neg_btn,
        probe_y_pos_btn,
        world_x,
        world_y,
        world_z,
        world_a,
        world_b,
        world_c,
    }
}
