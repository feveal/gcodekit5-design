//! # Machine Control Panel
//!
//! UI panel for real-time CNC machine control including jogging,
//! homing, work coordinate setting, spindle/laser control,
//! and job execution (start/pause/stop).

use crate::ui::gtk::common::text_dropdown::{TextDropDownExt, new_text_dropdown};
use gcodekit5_communication::firmware::grbl::status_parser::{
    FeedSpindleState, OverrideState, StatusParser, WorkCoordinateOffset,
};
use gcodekit5_communication::{
    Communicator, ConnectionDriver, ConnectionParams, SerialCommunicator,
};
use gcodekit5_core::units::{
    FeedRateUnits, MeasurementSystem, format_feed_rate, format_length, get_unit_label,
};
use gcodekit5_settings::controller::SettingsController;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Box, Button, CheckButton, DropDown, EventControllerKey, Grid, Label, Orientation,
    Overlay, Paned, PolicyType, ScrolledWindow, SizeGroup, SizeGroupMode, SpinButton, ToggleButton,
    accessible::Property as AccessibleProperty, pango::EllipsizeMode,
};
use std::cell::Cell;

use crate::device_status;
use crate::t;
use crate::ui::gtk::device_console::DeviceConsoleView;
use crate::ui::gtk::editor::GcodeEditor;
use crate::ui::gtk::help_browser;
use crate::ui::gtk::machine_control::continuous_jog::{ContinuousJogState, numpad_jog};
use crate::ui::gtk::machine_control::direct_sender::{DirectSender, JobOutcome, SenderEvent};
use crate::ui::gtk::machine_control::grbl_stream::{
    format_probe_move, jog_step_presets, nearest_jog_step_preset, parse_jog_feed,
    prepare_program_with_arc_linearization,
};
use crate::ui::gtk::machine_control::status_report::QuickProbeState;
use crate::ui::gtk::status_bar::StatusBar;
use crate::ui::gtk::visualizer::GcodeVisualizer;
use gcodekit5_communication::firmware::Sender;
use gcodekit5_communication::firmware::repetier::RepetierSender;
use gcodekit5_core::{
    ThreadSafe, ThreadSafeDeque, ThreadSafeOption, thread_safe, thread_safe_deque, thread_safe_none,
};
use std::cell::RefCell;
use std::rc::Rc;

mod connection;
mod continuous_jog;
mod direct_sender;
pub mod grbl_stream;
mod state;
mod status_report;
mod ui_builders;

use gcodekit5_communication::firmware::grbl::error_decoder;

/// Quick Z probe: signed distance (mm) along Z.
const PROBE_Z_MOVE: (char, f32) = ('Z', -20.0);
/// Quick edge-find probe distance (mm).
const PROBE_EDGE_DISTANCE_MM: f32 = 10.0;
/// Quick probe feed (mm/min).
const PROBE_FEED_MM_PER_MIN: f32 = 100.0;

pub use ui_builders::{create_dro, make_section};

fn set_button_icon_label(btn: &Button, icon: &str, label: &str) {
    ui_builders::set_button_icon_label(btn, icon, label);
}

fn make_icon_label_button(icon: &str, label: &str) -> Button {
    ui_builders::make_icon_label_button(icon, label)
}

fn make_icon_label_toggle(icon: &str, label: &str) -> ToggleButton {
    ui_builders::make_icon_label_toggle(icon, label)
}

/// Minimum width in px of the G-code editor/console column on Machine Control.
const EDITOR_COLUMN_MIN_WIDTH: i32 = 360;

/// Longest wait for a feed hold to complete before Stop sends the reset.
const STOP_HOLD_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

#[derive(Clone)]
pub struct MachineControlView {
    pub widget: Paned,
    pub port_combo: DropDown,
    pub connect_btn: Button,
    pub refresh_btn: Button,
    pub send_btn: Button,
    pub stop_btn: Button,
    pub pause_btn: Button,
    pub resume_btn: Button,

    // Sidebar status + state details
    pub conn_status_port: Label,
    pub conn_status_baud: Label,
    pub conn_status_state: Label,
    pub disabled_reason_label: Label,

    pub state_label: Label,
    pub state_feed_label: Label,
    pub state_spindle_label: Label,
    pub state_buffer_label: Label,

    pub home_btn: Button,
    pub unlock_btn: Button,
    pub wcs_btns: Vec<ToggleButton>,

    // Feed Rate & Spindle Override Controls
    pub feed_value: Label,
    pub feed_dec10: Button,
    pub feed_dec1: Button,
    pub feed_reset: Button,
    pub feed_inc1: Button,
    pub feed_inc10: Button,
    /// Target feed override (%) applied by `feed_set`.
    pub feed_target: SpinButton,
    /// Sets the feed override to exactly `feed_target`, one confirmed step at a time.
    pub feed_set: Button,
    pub spindle_value: Label,
    pub spindle_dec10: Button,
    pub spindle_dec1: Button,
    pub spindle_reset: Button,
    pub spindle_stop: Button,
    pub spindle_inc1: Button,
    pub spindle_inc10: Button,
    /// Target spindle override (%) applied by `spindle_set`.
    pub spindle_target: SpinButton,
    /// Sets the spindle override to exactly `spindle_target`, one confirmed step at a time.
    pub spindle_set: Button,

    pub x_dro: Label,
    pub y_dro: Label,
    pub z_dro: Label,
    pub x_zero_btn: Button,
    pub y_zero_btn: Button,
    pub z_zero_btn: Button,
    pub zero_all_btn: Button,
    pub goto_zero_btn: Button,
    pub goto_zero_include_z: CheckButton,
    pub world_x: Label,
    pub world_y: Label,
    pub world_z: Label,
    // Rotary axis DRO labels (A, B, C)
    pub a_dro: Option<Label>,
    pub b_dro: Option<Label>,
    pub c_dro: Option<Label>,
    pub world_a: Option<Label>,
    pub world_b: Option<Label>,
    pub world_c: Option<Label>,
    // Rotary axis DRO containers (for visibility control)
    pub z_dro_container: Option<gtk4::Box>,
    pub a_dro_container: Option<gtk4::Box>,
    pub b_dro_container: Option<gtk4::Box>,
    pub c_dro_container: Option<gtk4::Box>,
    // Rotary axis jog buttons
    pub jog_z_box: Option<gtk4::Box>,
    pub jog_a_pos: Option<Button>,
    pub jog_a_neg: Option<Button>,
    pub jog_b_pos: Option<Button>,
    pub jog_b_neg: Option<Button>,
    pub jog_c_pos: Option<Button>,
    pub jog_c_neg: Option<Button>,
    // Rotary axis zero buttons
    pub a_zero_btn: Option<Button>,
    pub b_zero_btn: Option<Button>,
    pub c_zero_btn: Option<Button>,
    // Machine limits display labels
    pub limits_x: Option<Label>,
    pub limits_y: Option<Label>,
    pub limits_z: Option<Label>,
    pub limits_a: Option<Label>,
    pub limits_b: Option<Label>,
    pub limits_c: Option<Label>,
    // Rotary axis limit rows (label + value), shown with their axis
    pub limits_a_row: Option<gtk4::Box>,
    pub limits_b_row: Option<gtk4::Box>,
    pub limits_c_row: Option<gtk4::Box>,
    // Axis count for dynamic UI
    pub axis_count: std::rc::Rc<std::cell::Cell<u8>>,
    // Coolant controls
    pub coolant_mist_btn: Option<Button>,
    pub coolant_flood_btn: Option<Button>,
    pub coolant_off_btn: Option<Button>,
    // Probe controls
    pub probe_single_btn: Option<Button>,
    pub probe_continuous_btn: Option<Button>,
    pub probe_to_surface_btn: Option<Button>,
    // Quick probe buttons (Milestone 6)
    pub probe_z_btn: Option<Button>,
    pub probe_x_neg_btn: Option<Button>,
    pub probe_x_pos_btn: Option<Button>,
    pub probe_y_neg_btn: Option<Button>,
    pub probe_y_pos_btn: Option<Button>,
    pub step_combo: DropDown,
    pub step_label: Label,
    /// When active, holding a jog button or numpad key jogs continuously.
    pub continuous_jog_check: CheckButton,
    /// State of the continuous jog in progress, shared with the status poller.
    pub continuous_jog: ThreadSafe<ContinuousJogState>,
    pub jog_feed_entry: gtk4::Entry,
    pub jog_feed_units: Label,
    pub jog_step_mm: ThreadSafe<f32>,
    /// Rotary jog step in degrees (Preferences > Machine > Rotary Jog Step).
    pub jog_step_deg: ThreadSafe<f32>,
    /// Preferences, read when a job is prepared.
    settings_controller: Option<Rc<SettingsController>>,
    pub jog_feed_mm_per_min: ThreadSafe<f32>,
    pub current_feed_units: ThreadSafe<FeedRateUnits>,
    pub jog_x_pos: Button,
    pub jog_x_neg: Button,
    pub jog_y_pos: Button,
    pub jog_y_neg: Button,
    pub jog_z_pos: Button,
    pub jog_z_neg: Button,
    pub estop_btn: Button,
    pub communicator: ThreadSafe<SerialCommunicator>,
    pub status_bar: Option<StatusBar>,
    pub device_console: Option<Rc<DeviceConsoleView>>,
    pub editor: Option<Rc<GcodeEditor>>,
    pub visualizer: Option<Rc<GcodeVisualizer>>,
    pub send_queue: ThreadSafeDeque<String>,
    pub total_lines: ThreadSafe<usize>,
    pub is_streaming: ThreadSafe<bool>,
    pub is_paused: ThreadSafe<bool>,
    pub waiting_for_ack: ThreadSafe<bool>,
    pub current_units: ThreadSafe<MeasurementSystem>,
    pub last_overrides: ThreadSafe<OverrideState>,
    pub job_start_time: ThreadSafeOption<std::time::Instant>,
    /// The sender of the current (or last) job, whatever the protocol.
    pub active_sender: Rc<RefCell<Option<Rc<dyn Sender>>>>,
    /// Last Work Coordinate Offset reported (GRBL only sends WCO in some reports).
    pub(crate) last_wco: Rc<Cell<Option<WorkCoordinateOffset>>>,
    /// Set when a status report shows the machine running again after a
    /// pause the panel did not end (cycle-start button, console `~`); the
    /// poller then sends the next queued line.
    pub(crate) resumed_externally: Rc<Cell<bool>>,
    /// The report units (`$13`) `last_wco` was read in; when they change the
    /// cached offset is dropped until the controller sends a new one.
    pub(crate) wco_in_inches: Rc<Cell<bool>>,
    /// Progress of a quick probe started from the panel.
    pub(crate) quick_probe: Rc<Cell<QuickProbeState>>,
    /// Bumped on every connect so a stale status poller stops itself.
    pub(crate) poll_generation: Rc<Cell<u64>>,
    /// Index (0 = G54) of the work coordinate system last selected.
    pub(crate) active_wcs: Rc<Cell<usize>>,
    /// Set while a WCS toggle is being reverted, so the revert sends nothing.
    pub(crate) wcs_reverting: Rc<Cell<bool>>,
    /// Device profiles; the active profile chooses serial vs. network connection.
    pub(crate) device_manager:
        Rc<std::cell::RefCell<Option<std::sync::Arc<gcodekit5_devicedb::DeviceManager>>>>,
    /// Línea que el `DirectSender` tenía en vuelo cuando el firmware rechazó
    /// el job. Compartida con el worker del sender (Arc<Mutex<...>>) y entre
    /// los clones del panel (Rc<RefCell<...>>).
    #[allow(clippy::type_complexity)]
    pub(crate) last_sender_line:
        Rc<RefCell<Option<std::sync::Arc<std::sync::Mutex<Option<(usize, String)>>>>>>,
}

impl MachineControlView {
    pub fn new(
        status_bar: Option<StatusBar>,
        device_console: Option<Rc<DeviceConsoleView>>,
        editor: Option<Rc<GcodeEditor>>,
        visualizer: Option<Rc<GcodeVisualizer>>,
        settings_controller: Option<Rc<SettingsController>>,
    ) -> Self {
        let widget = Paned::new(Orientation::Horizontal);
        widget.set_hexpand(true);
        widget.set_vexpand(true);

        use crate::ui::gtk::machine_control::ui_builders::make_section;

        // ═════════════════════════════════════════════
        // LEFT SIDEBAR
        // ═════════════════════════════════════════════
        let sidebar = Box::new(Orientation::Vertical, 8);
        sidebar.add_css_class("sidebar");
        sidebar.set_margin_start(8);
        sidebar.set_margin_end(8);
        sidebar.set_margin_top(8);
        sidebar.set_margin_bottom(8);

        let sidebar_scroller = ScrolledWindow::new();
        sidebar_scroller.set_hexpand(true);
        sidebar_scroller.set_vexpand(true);
        sidebar_scroller.set_policy(PolicyType::Never, PolicyType::Automatic);
        sidebar_scroller.set_child(Some(&sidebar));
        // Ancho fijo del sidebar de máquina
        sidebar_scroller.set_width_request(280);

        // Connection status strip (always visible)
        let status_strip = Box::new(Orientation::Horizontal, 10);
        status_strip.add_css_class("mc-status-strip");

        let conn_status_port = Label::new(Some(&t!("Port: -")));
        conn_status_port.add_css_class("dim-label");
        conn_status_port.set_halign(Align::Start);
        conn_status_port.set_single_line_mode(true);
        conn_status_port.set_ellipsize(EllipsizeMode::End);

        let conn_status_baud = Label::new(Some(&t!("Baud: 115200")));
        conn_status_baud.add_css_class("dim-label");
        conn_status_baud.set_halign(Align::Start);
        conn_status_baud.set_single_line_mode(true);
        conn_status_baud.set_ellipsize(EllipsizeMode::End);

        let conn_status_state = Label::new(Some(&t!("State: Disconnected")));
        conn_status_state.add_css_class("dim-label");
        conn_status_state.set_halign(Align::Start);
        conn_status_state.set_single_line_mode(true);
        conn_status_state.set_ellipsize(EllipsizeMode::End);
        conn_status_state.set_hexpand(true);

        status_strip.append(&conn_status_port);
        status_strip.append(&conn_status_baud);
        status_strip.append(&conn_status_state);
        sidebar.append(&status_strip);

        // Connection Section
        let conn_box = Box::new(Orientation::Vertical, 4);

        let port_combo = new_text_dropdown();
        port_combo.append(Some("none"), &t!("No ports available"));
        port_combo.set_active_id(Some("none"));
        conn_box.append(&port_combo);

        let conn_btn_box = Box::new(Orientation::Horizontal, 6);
        let connect_btn = make_icon_label_button("network-wired-symbolic", &t!("Connect"));
        connect_btn.add_css_class("suggested-action");
        connect_btn.set_hexpand(true);

        let refresh_btn = Button::from_icon_name("view-refresh-symbolic");
        refresh_btn.set_tooltip_text(Some(&t!("Refresh ports")));
        refresh_btn.update_property(&[AccessibleProperty::Label(&t!("Refresh ports"))]);
        conn_btn_box.append(&connect_btn);
        conn_btn_box.append(&refresh_btn);
        conn_box.append(&conn_btn_box);
        sidebar.append(&make_section(&t!("Connection"), &conn_box));

        // Machine State Section
        let state_box = Box::new(Orientation::Vertical, 4);

        let state_label = Label::new(Some(&t!("Disconnected")));
        state_label.add_css_class("title-2");
        state_label.set_height_request(32);
        state_box.append(&state_label);

        let state_details = Box::new(Orientation::Horizontal, 10);
        let state_feed_label = Label::new(Some(&t!("Feed: -")));
        state_feed_label.add_css_class("dim-label");
        state_feed_label.set_halign(Align::Start);
        state_feed_label.set_single_line_mode(true);
        state_feed_label.set_ellipsize(EllipsizeMode::End);

        let state_spindle_label = Label::new(Some(&t!("Spindle: -")));
        state_spindle_label.add_css_class("dim-label");
        state_spindle_label.set_halign(Align::Start);
        state_spindle_label.set_single_line_mode(true);
        state_spindle_label.set_ellipsize(EllipsizeMode::End);

        let state_buffer_label = Label::new(Some(&t!("Buffer: -")));
        state_buffer_label.add_css_class("dim-label");
        state_buffer_label.set_halign(Align::Start);
        state_buffer_label.set_single_line_mode(true);
        state_buffer_label.set_ellipsize(EllipsizeMode::End);
        state_buffer_label.set_hexpand(true);

        state_details.append(&state_feed_label);
        state_details.append(&state_spindle_label);
        state_details.append(&state_buffer_label);
        state_box.append(&state_details);

        let state_btn_box = Box::new(Orientation::Horizontal, 6);
        let home_btn = make_icon_label_button("go-home-symbolic", &t!("Home"));
        home_btn.set_tooltip_text(Some(&t!("Home machine ($H)")));
        home_btn.set_hexpand(true);

        let unlock_btn = make_icon_label_button("lock-open-symbolic", &t!("Unlock"));
        unlock_btn.set_tooltip_text(Some(&t!("Unlock from ALARM ($X)")));
        unlock_btn.set_hexpand(true);

        state_btn_box.append(&home_btn);
        state_btn_box.append(&unlock_btn);
        state_box.append(&state_btn_box);
        sidebar.append(&make_section(&t!("Machine State"), &state_box));

        // Work Coordinates Section
        let wcs_box = Box::new(Orientation::Vertical, 4);

        let wcs_grid = Grid::new();
        wcs_grid.set_column_spacing(6);
        wcs_grid.set_row_spacing(6);
        wcs_grid.set_halign(Align::Center);

        let mut wcs_btns: Vec<ToggleButton> = Vec::new();
        for i in 0..6 {
            let label = format!("G{}", 54 + i);
            let btn = make_icon_label_toggle("bookmark-new-symbolic", &label);
            btn.add_css_class("mc-wcs-toggle");
            btn.set_hexpand(true);

            if let Some(first) = wcs_btns.first() {
                btn.set_group(Some(first));
            }

            wcs_btns.push(btn.clone());
            wcs_grid.attach(&btn, i % 3, i / 3, 1, 1);
        }
        if let Some(first) = wcs_btns.first() {
            first.set_active(true);
        }
        wcs_box.append(&wcs_grid);
        sidebar.append(&make_section(&t!("Work Coordinates"), &wcs_box));

        // Machine Limits Section (compact display for 6 axes)
        let limits_box = Box::new(Orientation::Vertical, 4);

        // Axis limits grid - shows min/max for each configured axis
        let limits_grid = Grid::new();
        limits_grid.set_column_spacing(8);
        limits_grid.set_row_spacing(4);
        limits_grid.set_halign(Align::Start);

        // Create limit labels for all axes
        let limits_title = Label::new(Some(&t!("Machine Limits:")));
        limits_title.add_css_class("dim-label");
        limits_title.set_halign(Align::Start);
        limits_box.append(&limits_title);

        // X axis limits
        let limits_x_row = Box::new(Orientation::Horizontal, 8);
        let limits_x_label = Label::new(Some("X:"));
        limits_x_label.add_css_class("dim-label");
        let limits_x = Label::new(Some("0.0 - 200.0"));
        limits_x.add_css_class("mc-limits-value");
        limits_x_row.append(&limits_x_label);
        limits_x_row.append(&limits_x);
        limits_grid.attach(&limits_x_row, 0, 0, 1, 1);

        // Y axis limits
        let limits_y_row = Box::new(Orientation::Horizontal, 8);
        let limits_y_label = Label::new(Some("Y:"));
        limits_y_label.add_css_class("dim-label");
        let limits_y = Label::new(Some("0.0 - 200.0"));
        limits_y.add_css_class("mc-limits-value");
        limits_y_row.append(&limits_y_label);
        limits_y_row.append(&limits_y);
        limits_grid.attach(&limits_y_row, 0, 1, 1, 1);

        // Z axis limits
        let limits_z_row = Box::new(Orientation::Horizontal, 8);
        let limits_z_label = Label::new(Some("Z:"));
        limits_z_label.add_css_class("dim-label");
        let limits_z = Label::new(Some("0.0 - 100.0"));
        limits_z.add_css_class("mc-limits-value");
        limits_z_row.append(&limits_z_label);
        limits_z_row.append(&limits_z);
        limits_grid.attach(&limits_z_row, 0, 2, 1, 1);

        // A axis limits (rotary - hidden by default)
        let limits_a_row = Box::new(Orientation::Horizontal, 8);
        let limits_a_label = Label::new(Some("A:"));
        limits_a_label.add_css_class("dim-label");
        let limits_a = Label::new(Some("0.0° - 360.0°"));
        limits_a.add_css_class("mc-limits-value");
        limits_a_row.append(&limits_a_label);
        limits_a_row.append(&limits_a);
        limits_a_row.set_visible(false); // Hidden until axis_count >= 4
        limits_grid.attach(&limits_a_row, 1, 0, 1, 1);

        // B axis limits (rotary - hidden by default)
        let limits_b_row = Box::new(Orientation::Horizontal, 8);
        let limits_b_label = Label::new(Some("B:"));
        limits_b_label.add_css_class("dim-label");
        let limits_b = Label::new(Some("0.0° - 360.0°"));
        limits_b.add_css_class("mc-limits-value");
        limits_b_row.append(&limits_b_label);
        limits_b_row.append(&limits_b);
        limits_b_row.set_visible(false); // Hidden until axis_count >= 5
        limits_grid.attach(&limits_b_row, 1, 1, 1, 1);

        // C axis limits (rotary - hidden by default)
        let limits_c_row = Box::new(Orientation::Horizontal, 8);
        let limits_c_label = Label::new(Some("C:"));
        limits_c_label.add_css_class("dim-label");
        let limits_c = Label::new(Some("0.0° - 360.0°"));
        limits_c.add_css_class("mc-limits-value");
        limits_c_row.append(&limits_c_label);
        limits_c_row.append(&limits_c);
        limits_c_row.set_visible(false); // Hidden until axis_count >= 6
        limits_grid.attach(&limits_c_row, 1, 2, 1, 1);

        limits_box.append(&limits_grid);
        sidebar.append(&make_section(&t!("Machine Limits"), &limits_box));

        // Transmission / Job controls
        let trans_box = Box::new(Orientation::Vertical, 4);
        let trans_row1 = Box::new(Orientation::Horizontal, 6);

        // Keep job control buttons aligned/same width.
        let job_btn_group = SizeGroup::new(SizeGroupMode::Horizontal);

        let send_btn = make_icon_label_button("mail-send-symbolic", &t!("Send"));
        send_btn.set_tooltip_text(Some(&t!("Send G-code from the editor")));
        send_btn.add_css_class("suggested-action");
        send_btn.set_hexpand(true);
        job_btn_group.add_widget(&send_btn);

        let stop_btn = make_icon_label_button("media-playback-stop-symbolic", &t!("Stop"));
        stop_btn.set_tooltip_text(Some(&t!(
            "Stop job: feed hold, then reset the controller once stopped (keeps position)"
        )));
        stop_btn.add_css_class("destructive-action");
        stop_btn.set_hexpand(true);
        job_btn_group.add_widget(&stop_btn);

        trans_row1.append(&send_btn);
        trans_row1.append(&stop_btn);
        trans_box.append(&trans_row1);

        let trans_row2 = Box::new(Orientation::Horizontal, 6);
        let pause_btn = make_icon_label_button("media-playback-pause-symbolic", &t!("Pause"));
        pause_btn.set_tooltip_text(Some(&t!("Pause streaming (!)")));
        pause_btn.set_hexpand(true);
        job_btn_group.add_widget(&pause_btn);

        let resume_btn = make_icon_label_button("media-playback-start-symbolic", &t!("Resume"));
        resume_btn.set_tooltip_text(Some(&t!("Resume streaming (~)")));
        resume_btn.set_hexpand(true);
        job_btn_group.add_widget(&resume_btn);

        trans_row2.append(&pause_btn);
        trans_row2.append(&resume_btn);
        trans_box.append(&trans_row2);

        let stop_hint = Label::new(Some(&t!(
            "Stop holds the feed, then resets; E‑Stop resets the controller at once."
        )));
        stop_hint.add_css_class("dim-label");
        stop_hint.set_wrap(true);
        stop_hint.set_halign(Align::Start);
        trans_box.append(&stop_hint);

        sidebar.append(&make_section(&t!("Job Control"), &trans_box));

        let disabled_reason_label = Label::new(Some(&t!("Connect to enable controls.")));
        disabled_reason_label.add_css_class("dim-label");
        disabled_reason_label.set_halign(Align::Start);
        disabled_reason_label.set_margin_top(4);
        disabled_reason_label.set_single_line_mode(true);
        disabled_reason_label.set_ellipsize(EllipsizeMode::End);
        sidebar.append(&disabled_reason_label);

        // ═════════════════════════════════════════════
        // MAIN AREA
        // ═════════════════════════════════════════════
        let control_area = Box::new(Orientation::Vertical, 12);
        control_area.add_css_class("mc-section");
        control_area.set_hexpand(true); // Permite usar todo el ancho del panel central
        control_area.set_vexpand(true); // Permite usar todo el alto del panel central
        control_area.set_halign(Align::End); // Empuja el bloque a la derecha
        control_area.set_valign(Align::End); // Empuja el bloque abajo
        control_area.set_margin_top(12);
        control_area.set_margin_bottom(12);
        control_area.set_margin_start(12);
        control_area.set_margin_end(12);

        let (feed_target, feed_set) = Self::override_target_widgets(
            &t!("Target feed override (%)"),
            &t!("Set the feed override to exactly the target percentage"),
        );
        let (spindle_target, spindle_set) = Self::override_target_widgets(
            &t!("Target spindle override (%)"),
            &t!("Set the spindle override to exactly the target percentage"),
        );

        let ovr = ui_builders::build_override_panel(
            &feed_target,
            &feed_set,
            &spindle_target,
            &spindle_set,
        );
        control_area.append(&ovr.container);

        // DROs + Acciones de cero y sonda
        let dros = ui_builders::build_dro_panel();
        control_area.append(&dros.container);

        let ui_builders::DroPanel {
            container: _,
            z_box: dro_z_box,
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
        } = dros;

        // Jog Controls + E-Stop
        let jog_step_mm = thread_safe(1.0_f32);
        let jog_feed_mm_per_min = thread_safe(2000.0_f32);
        let jog = ui_builders::build_jog_panel();
        control_area.append(&jog.container);

        let ui_builders::JogPanel {
            container: _,
            z_box: jog_z_box,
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
        } = jog;

        // ═════════════════════════════════════════════
        // CONTENEDOR CENTRAL: VISUALIZADOR Y CONTROLES
        // ═════════════════════════════════════════════

        // --- 1. CUADRANTE INFERIOR IZQUIERDO: VISUALIZADOR ---
        let visualizer_frame = Box::new(Orientation::Vertical, 4);
        visualizer_frame.add_css_class("mc-section");
        visualizer_frame.set_hexpand(true);
        visualizer_frame.set_vexpand(true);
        visualizer_frame.set_valign(Align::Fill);

        let vis_header = Box::new(Orientation::Horizontal, 6);
        let vis_title = Label::new(Some(&t!("Visualizer")));
        vis_title.add_css_class("mc-section-title");
        vis_title.set_halign(Align::Center);
        vis_title.set_hexpand(true);

        let vis_help_btn = help_browser::make_help_button("visualizer");
        vis_help_btn.add_css_class("flat");
        vis_help_btn.add_css_class("mc-compact-btn");

        let vis_expand_btn = Button::from_icon_name("view-fullscreen-symbolic");
        vis_expand_btn.add_css_class("flat");
        vis_expand_btn.add_css_class("mc-compact-btn");
        vis_expand_btn.set_tooltip_text(Some(&t!("Expand visualizer")));

        vis_header.append(&vis_title);
        vis_header.append(&vis_help_btn);
        vis_header.append(&vis_expand_btn);
        visualizer_frame.append(&vis_header);

        // Contenedor móvil: viajará entre visualizer_frame (normal) y visualizer_expanded_box
        let visualizer_content = Box::new(Orientation::Vertical, 0);
        visualizer_content.set_hexpand(true);
        visualizer_content.set_vexpand(true);

        if let Some(ref vis) = visualizer {
            if vis.widget.parent().is_none() {
                vis.widget.set_hexpand(true);
                vis.widget.set_vexpand(true);
                visualizer_content.append(&vis.widget);
            }
        } else {
            let vis_placeholder = Label::new(Some(&t!("Visualizer")));
            vis_placeholder.add_css_class("dim-label");
            vis_placeholder.set_halign(Align::Center);
            vis_placeholder.set_valign(Align::Center);
            vis_placeholder.set_hexpand(true);
            vis_placeholder.set_vexpand(true);
            visualizer_content.append(&vis_placeholder);
        }

        visualizer_frame.append(&visualizer_content);

        // --- 2. CUADRANTE INFERIOR DERECHO: CONTROLES DE MÁQUINA ---
        let ctrl_frame = Box::new(Orientation::Vertical, 4);
        ctrl_frame.add_css_class("mc-section");
        ctrl_frame.set_hexpand(true);
        ctrl_frame.set_vexpand(true);
        ctrl_frame.set_valign(Align::Fill);

        // Quitar mc-section de control_area y ponerle solo el fondo oscuro interior
        control_area.remove_css_class("mc-section");
        control_area.add_css_class("mc-dark-panel");
        control_area.set_margin_top(0);
        control_area.set_margin_bottom(0);
        control_area.set_margin_start(0);
        control_area.set_margin_end(0);
        control_area.set_hexpand(true);
        control_area.set_vexpand(true);
        control_area.set_halign(Align::Fill);
        control_area.set_valign(Align::Fill);

        let ctrl_header = Box::new(Orientation::Horizontal, 6);
        let ctrl_title = Label::new(Some(&t!("Machine Control")));
        ctrl_title.add_css_class("mc-section-title");
        ctrl_title.set_halign(Align::Center);
        ctrl_title.set_hexpand(true);

        let ctrl_help_btn = help_browser::make_help_button("machine_control");
        ctrl_help_btn.add_css_class("flat");
        ctrl_help_btn.add_css_class("mc-compact-btn");

        ctrl_header.append(&ctrl_title);
        ctrl_header.append(&ctrl_help_btn);
        ctrl_frame.append(&ctrl_header);

        // Hacer que cada subbloque (Overrides, DROs, Jog) se acople al ancho y alto del panel
        let mut child = control_area.first_child();
        while let Some(w) = child {
            w.set_hexpand(true);
            w.set_vexpand(true);
            w.set_halign(Align::Fill);
            w.set_valign(Align::Fill);
            child = w.next_sibling();
        }

        let ctrl_scroller = ScrolledWindow::new();
        ctrl_scroller.set_policy(PolicyType::Automatic, PolicyType::Automatic);
        ctrl_scroller.set_hexpand(true);
        ctrl_scroller.set_vexpand(true);
        ctrl_scroller.set_child(Some(&control_area));
        ctrl_frame.append(&ctrl_scroller);

        // ---

        // --- MONTAJE DIRECTO DEL ÁREA CENTRAL (VISUALIZADOR + CONTROLES) ---
        let bottom_row = Box::new(Orientation::Horizontal, 12);
        bottom_row.set_homogeneous(true); // 50% ancho cada cuadrante
        bottom_row.set_hexpand(true);
        bottom_row.set_vexpand(true);
        bottom_row.set_valign(Align::Fill);
        bottom_row.set_width_request(900);
        bottom_row.set_height_request(620);
        bottom_row.set_margin_top(12);
        bottom_row.set_margin_bottom(12);
        bottom_row.set_margin_start(12);
        bottom_row.set_margin_end(12);
        bottom_row.append(&visualizer_frame);
        bottom_row.append(&ctrl_frame);

        // ScrolledWindow horizontal y vertical para resoluciones menores (1280x800)
        let center_scroller = ScrolledWindow::new();
        center_scroller.set_policy(PolicyType::Automatic, PolicyType::Automatic);
        center_scroller.set_hexpand(true);
        center_scroller.set_vexpand(true);
        center_scroller.set_child(Some(&bottom_row));

        // 3. OVERLAY PARA EXPANDIR EL VISUALIZADOR
        let center_overlay = Overlay::new();
        center_overlay.set_hexpand(true);
        center_overlay.set_vexpand(true);
        center_overlay.set_child(Some(&center_scroller));

        let visualizer_expanded_box = Box::new(Orientation::Vertical, 4);
        visualizer_expanded_box.add_css_class("mc-expanded-overlay");
        visualizer_expanded_box.set_halign(Align::Start);
        visualizer_expanded_box.set_valign(Align::End);
        visualizer_expanded_box.set_margin_start(12);
        visualizer_expanded_box.set_margin_bottom(12);
        visualizer_expanded_box.set_visible(false);
        center_overlay.add_overlay(&visualizer_expanded_box);

        // Lógica del botón Expandir / Replegar
        let vis_expanded = Rc::new(Cell::new(false));
        {
            let vis_expanded = vis_expanded.clone();
            let center_overlay = center_overlay.clone();
            let visualizer_frame = visualizer_frame.clone();
            let visualizer_expanded_box = visualizer_expanded_box.clone();
            let vis_header = vis_header.clone();
            let visualizer_content = visualizer_content.clone();

            vis_expand_btn.connect_clicked(move |btn| {
                let next_state = !vis_expanded.get();
                vis_expanded.set(next_state);

                if next_state {
                    let w = ((center_overlay.width() - 24) as f64).max(300.0) as i32;
                    let h = ((center_overlay.height() - 24) as f64 * 0.8).max(300.0) as i32;
                    visualizer_expanded_box.set_size_request(w, h);

                    visualizer_frame.remove(&vis_header);
                    visualizer_frame.remove(&visualizer_content);
                    visualizer_expanded_box.append(&vis_header);
                    visualizer_expanded_box.append(&visualizer_content);
                    visualizer_expanded_box.set_visible(true);

                    btn.set_icon_name("view-restore-symbolic");
                    btn.set_tooltip_text(Some(&t!("Restore visualizer")));
                } else {
                    visualizer_expanded_box.set_visible(false);
                    visualizer_expanded_box.remove(&vis_header);
                    visualizer_expanded_box.remove(&visualizer_content);
                    visualizer_frame.append(&vis_header);
                    visualizer_frame.append(&visualizer_content);
                    btn.set_icon_name("view-fullscreen-symbolic");
                    btn.set_tooltip_text(Some(&t!("Expand visualizer")));
                }
            });
        }

        // Conectar center_overlay a inner_paned
        let inner_paned = Paned::new(Orientation::Horizontal);
        inner_paned.set_start_child(Some(&center_overlay));

        // ==========================================
        // PANEL DERECHO DIVIDIDO VERTICALMENTE
        // ==========================================
        let right_vpaned = Paned::new(Orientation::Vertical);
        right_vpaned.set_vexpand(true);
        right_vpaned.set_hexpand(true);
        right_vpaned.set_margin_top(12);
        right_vpaned.set_margin_bottom(12);
        right_vpaned.set_margin_end(12);

        // ---- Editor de G-code (PARTE SUPERIOR) ----
        let editor_scroller = ScrolledWindow::new();
        editor_scroller.set_policy(PolicyType::Automatic, PolicyType::Automatic);
        editor_scroller.set_vexpand(true);
        editor_scroller.set_hexpand(true);

        if let Some(editor) = &editor {
            editor.widget.set_vexpand(true);
            editor.widget.set_hexpand(true);
            editor_scroller.set_child(Some(&editor.widget));
        } else {
            let placeholder = Label::new(Some(&t!("Editor not available")));
            placeholder.set_halign(Align::Center);
            placeholder.set_valign(Align::Center);
            editor_scroller.set_child(Some(&placeholder));
        }

        // Toolbar para el editor
        let editor_header = Box::new(Orientation::Horizontal, 6);
        editor_header.set_margin_start(6);
        editor_header.set_margin_end(6);
        editor_header.set_margin_top(6);
        let editor_title = Label::new(Some(&t!("G-Code Editor")));
        editor_title.add_css_class("mc-section-title");
        editor_title.set_halign(Align::Start);
        editor_title.set_hexpand(true);
        editor_header.append(&editor_title);

        let clear_editor_btn = Button::from_icon_name("edit-clear-symbolic");
        clear_editor_btn.set_tooltip_text(Some(&t!("Clear editor")));
        editor_header.append(&clear_editor_btn);

        let save_editor_btn = Button::from_icon_name("document-save-symbolic");
        save_editor_btn.set_tooltip_text(Some(&t!("Save G-code")));
        editor_header.append(&save_editor_btn);

        let editor_container = Box::new(Orientation::Vertical, 0);
        editor_container.add_css_class("mc-section");
        editor_container.set_vexpand(true);
        editor_container.append(&editor_header);
        editor_container.append(&editor_scroller);

        right_vpaned.set_start_child(Some(&editor_container));

        // ---- Consola del dispositivo (PARTE INFERIOR) ----
        let console_container = Box::new(Orientation::Vertical, 6);
        console_container.add_css_class("mc-section");
        console_container.set_hexpand(true);
        console_container.set_vexpand(true);
        console_container.set_margin_top(6);

        // Device Console header
        let console_header = Box::new(Orientation::Horizontal, 6);
        console_header.set_hexpand(true);

        let console_title = Label::new(Some(&t!("Device Console")));
        console_title.add_css_class("mc-section-title");
        console_title.set_halign(Align::Start);
        console_title.set_hexpand(true);

        let console_clear_btn = Button::from_icon_name("user-trash-symbolic");
        console_clear_btn.set_tooltip_text(Some(&t!("Clear console")));
        let console_copy_err_btn = Button::from_icon_name("edit-copy-symbolic");
        console_copy_err_btn.set_tooltip_text(Some(&t!("Copy last error")));
        let help_btn = help_browser::make_help_button("machine_control");

        console_header.append(&console_title);
        console_header.append(&console_clear_btn);
        console_header.append(&console_copy_err_btn);
        console_header.append(&help_btn);

        console_container.append(&console_header);

        // Embed Device Console
        if let Some(ref console_view) = device_console {
            if console_view.widget.parent().is_none() {
                console_container.append(&console_view.widget);
            }
        } else {
            let placeholder = Label::new(Some(&t!("Device Console not available")));
            placeholder.set_halign(Align::Center);
            console_container.append(&placeholder);
        }

        let console_scroller = ScrolledWindow::new();
        console_scroller.set_hexpand(true);
        console_scroller.set_vexpand(true);
        console_scroller.set_policy(PolicyType::Never, PolicyType::Automatic);
        console_scroller.set_child(Some(&console_container));

        right_vpaned.set_end_child(Some(&console_scroller));

        // Configurar porcentaje (70% editor, 30% consola)
        let right_vpaned_sized = Rc::new(Cell::new(false));
        right_vpaned.add_tick_callback({
            let right_vpaned_sized = right_vpaned_sized.clone();
            let right_vpaned = right_vpaned.clone();
            move |_, _| {
                if right_vpaned_sized.get() {
                    return glib::ControlFlow::Break;
                }
                let height = right_vpaned.height();
                if height > 0 {
                    // 70% para el editor (arriba), 30% para la consola (abajo)
                    right_vpaned.set_position((height as f64 * 0.7) as i32);
                    right_vpaned_sized.set(true);
                }
                glib::ControlFlow::Continue
            }
        });

        // Conectar botones del editor
        if let Some(editor) = &editor {
            let editor_clone = editor.clone();
            clear_editor_btn.connect_clicked(move |btn| {
                if editor_clone.get_text().trim().is_empty() {
                    editor_clone.set_text("");
                    return;
                }
                let editor = editor_clone.clone();
                let parent = btn.root().and_downcast::<gtk4::Window>();
                crate::ui::gtk::common::dialog::show_question(
                    &t!("Clear the editor?"),
                    &t!("All G-code in the editor will be removed."),
                    parent.as_ref(),
                    move |resp| {
                        if resp == gtk4::ResponseType::Yes {
                            editor.set_text("");
                        }
                    },
                );
            });

            let editor_clone_save = editor.clone();
            save_editor_btn.connect_clicked(move |_| {
                editor_clone_save.save_file();
            });
        }

        // Conectar botones de consola
        {
            let console_view = device_console.clone();
            console_clear_btn.connect_clicked(move |_| {
                if let Some(c) = console_view.as_ref() {
                    c.clear_log();
                }
            });
        }

        {
            let console_view = device_console.clone();
            let console_container = console_container.clone();
            console_copy_err_btn.connect_clicked(move |_| {
                let Some(c) = console_view.as_ref() else {
                    return;
                };
                let text = c.get_log_text();
                let mut last = None;
                for line in text.lines().rev() {
                    let l = line.trim();
                    if l.is_empty() || l == "ok" || l.starts_with('<') {
                        continue;
                    }
                    let low = l.to_lowercase();
                    if low.contains("error") || low.contains("alarm") {
                        last = Some(l.to_string());
                        break;
                    }
                }
                if let Some(line) = last {
                    let clipboard = console_container.display().clipboard();
                    clipboard.set_text(&line);
                }
            });
        }

        inner_paned.set_end_child(Some(&right_vpaned));

        // The editor column hosts the editor's search/replace overlay, which needs
        // about 300px; never let the column shrink below that.
        right_vpaned.set_width_request(EDITOR_COLUMN_MIN_WIDTH);
        inner_paned.set_shrink_end_child(false);
        inner_paned.set_resize_start_child(true);
        inner_paned.set_resize_end_child(false);

        // Posicionar el divisor inicial de la columna derecha
        let inner_sized = Rc::new(Cell::new(false));
        inner_paned.add_tick_callback({
            let inner_sized = inner_sized.clone();
            move |paned, _| {
                if inner_sized.get() {
                    return glib::ControlFlow::Break;
                }
                let width = paned.width();
                if width > 0 {
                    let right_col_width = 360;
                    let pos = (width - right_col_width).max(EDITOR_COLUMN_MIN_WIDTH);
                    paned.set_position(pos);
                    inner_sized.set(true);
                }
                glib::ControlFlow::Continue
            }
        });

        let console_show_panel = Box::new(Orientation::Horizontal, 0);
        console_show_panel.add_css_class("osd");
        console_show_panel.set_halign(Align::End);
        console_show_panel.set_valign(Align::Start);
        console_show_panel.set_margin_end(12);
        console_show_panel.set_margin_top(12);
        console_show_panel.set_visible(false);

        let inner_overlay = Overlay::new();
        inner_overlay.set_child(Some(&inner_paned));
        inner_overlay.add_overlay(&console_show_panel);
        inner_overlay.set_hexpand(true);
        inner_overlay.set_vexpand(true);

        widget.set_start_child(Some(&sidebar_scroller));
        widget.set_end_child(Some(&inner_overlay));

        // Fix Size 280
        let outer_sized = Rc::new(Cell::new(false));
        widget.add_tick_callback({
            let outer_sized = outer_sized.clone();
            move |paned, _clock| {
                if outer_sized.get() {
                    return glib::ControlFlow::Break;
                }
                let width = paned.width();
                if width <= 0 {
                    return glib::ControlFlow::Continue;
                }
                paned.set_position(280);
                outer_sized.set(true);
                glib::ControlFlow::Break
            }
        });

        // Sidebar izquierdo: ancho fijo, no se encoge ni se expande.
        widget.set_shrink_start_child(false);
        widget.set_resize_start_child(false);

        // El overlay de la derecha (centro + editor) absorbe todo el espacio sobrante.
        widget.set_shrink_end_child(false);
        widget.set_resize_end_child(true);

        let communicator = thread_safe(SerialCommunicator::new());

        // Initialize units from settings if available
        let initial_units = if let Some(controller) = &settings_controller {
            controller
                .persistence
                .borrow()
                .config()
                .ui
                .measurement_system
        } else {
            MeasurementSystem::Metric
        };
        let current_units = thread_safe(initial_units);

        let initial_feed_units = if let Some(controller) = &settings_controller {
            controller.persistence.borrow().config().ui.feed_rate_units
        } else {
            FeedRateUnits::default()
        };
        let current_feed_units = thread_safe(initial_feed_units);

        // Populate jog UI from Preferences > Machine (jog step, jog feed and
        // per-axis direction inversion).
        {
            let (step_pref, feed_pref) = match &settings_controller {
                Some(controller) => {
                    let p = controller.persistence.borrow();
                    let machine = &p.config().machine;
                    for axis in ['X', 'Y', 'Z', 'A', 'B', 'C'] {
                        let inverted = machine
                            .axis_direction_invert
                            .get(&axis.to_string())
                            .copied()
                            .unwrap_or(false);
                        device_status::set_jog_inverted(axis, inverted);
                    }
                    (machine.jog_increment as f32, machine.jog_feed_rate as f32)
                }
                None => (1.0, 2000.0),
            };
            let unit_label = get_unit_label(initial_units);
            step_label.set_text(&format!("{} ({unit_label}):", t!("Step")));
            let step_mm = Self::populate_exact_step(&step_combo, initial_units, step_pref);
            *jog_step_mm.lock() = step_mm;

            jog_feed_units.set_text(&initial_feed_units.to_string());
            jog_feed_entry.set_text(&format_feed_rate(feed_pref, initial_feed_units));
            *jog_feed_mm_per_min.lock() = feed_pref;
        }

        // Listen for unit changes
        if let Some(controller) = &settings_controller {
            let units_clone = current_units.clone();
            let step_label_clone = step_label.clone();
            let step_combo_clone = step_combo.clone();
            let jog_step_mm_clone = jog_step_mm.clone();

            let feed_units_clone = current_feed_units.clone();
            let jog_feed_units_clone = jog_feed_units.clone();
            let jog_feed_entry_clone = jog_feed_entry.clone();
            let jog_feed_mm_per_min_clone = jog_feed_mm_per_min.clone();
            let probe_btns = [
                probe_z_btn.clone(),
                probe_x_neg_btn.clone(),
                probe_x_pos_btn.clone(),
                probe_y_neg_btn.clone(),
                probe_y_pos_btn.clone(),
            ];

            controller.on_setting_changed(move |key, value| {
                if let Some(axis) = key.strip_prefix("invert_")
                    && let Some(axis) = axis.chars().next()
                {
                    device_status::set_jog_inverted(axis.to_ascii_uppercase(), value == "true");
                }

                if key == "jog_increment_linear"
                    && let Ok(step) = value.parse::<f32>()
                {
                    let units = *units_clone.lock();
                    let step_mm = Self::populate_exact_step(&step_combo_clone, units, step);
                    *jog_step_mm_clone.lock() = step_mm;
                }

                if key == "jog_feed_rate"
                    && let Ok(feed) = value.parse::<f32>()
                    && feed > 0.0
                {
                    *jog_feed_mm_per_min_clone.lock() = feed;
                    // Read the units first: set_text runs the entry's
                    // changed handler, which locks the same mutex.
                    let units = *feed_units_clone.lock();
                    jog_feed_entry_clone.set_text(&format_feed_rate(feed, units));
                }

                if key == "measurement_system" {
                    let new_units = match value {
                        "Imperial" => MeasurementSystem::Imperial,
                        _ => MeasurementSystem::Metric,
                    };
                    {
                        let mut u = units_clone.lock();
                        *u = new_units;
                    }

                    let units = new_units;
                    let unit_label = get_unit_label(units);
                    step_label_clone.set_text(&format!("{} ({unit_label}):", t!("Step")));

                    // Inch mode offers inch presets; the nearest one replaces the
                    // current step. The value stays in mm internally.
                    let selected_mm = *jog_step_mm_clone.lock();
                    let step_mm =
                        Self::populate_step_presets(&step_combo_clone, units, selected_mm);
                    *jog_step_mm_clone.lock() = step_mm;
                    Self::update_probe_tooltips(&probe_btns, units, *feed_units_clone.lock());
                }

                if key == "feed_rate_units" {
                    let new_units = match value {
                        "mm/sec" => FeedRateUnits::MmPerSec,
                        "in/min" => FeedRateUnits::InPerMin,
                        "in/sec" => FeedRateUnits::InPerSec,
                        _ => FeedRateUnits::MmPerMin,
                    };
                    *feed_units_clone.lock() = new_units;
                    Self::update_probe_tooltips(&probe_btns, *units_clone.lock(), new_units);
                    jog_feed_units_clone.set_text(&new_units.to_string());
                    let current_mm_per_min = *jog_feed_mm_per_min_clone.lock();
                    jog_feed_entry_clone.set_text(&format_feed_rate(current_mm_per_min, new_units));
                }
            });
        }

        let ui_builders::OverridePanel {
            container: _,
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
        } = ovr;

        let view = Self {
            widget,
            port_combo,
            connect_btn,
            refresh_btn,
            send_btn,
            stop_btn,
            pause_btn,
            resume_btn,

            conn_status_port,
            conn_status_baud,
            conn_status_state,
            disabled_reason_label,

            state_label,
            state_feed_label,
            state_spindle_label,
            state_buffer_label,

            home_btn,
            unlock_btn,
            wcs_btns,

            feed_value,
            feed_dec10,
            feed_dec1,
            feed_reset,
            feed_inc1,
            feed_inc10,
            feed_target,
            feed_set,
            spindle_value,
            spindle_dec10,
            spindle_dec1,
            spindle_reset,
            spindle_stop,
            spindle_inc1,
            spindle_inc10,
            spindle_target,
            spindle_set,

            x_dro,
            y_dro,
            z_dro,
            x_zero_btn,
            y_zero_btn,
            z_zero_btn,
            zero_all_btn,
            goto_zero_btn,
            goto_zero_include_z,
            world_x,
            world_y,
            world_z,

            // Rotary axis DRO and machine coordinates (initially None)
            a_dro: Some(a_dro),
            b_dro: Some(b_dro),
            c_dro: Some(c_dro),
            world_a: Some(world_a),
            world_b: Some(world_b),
            world_c: Some(world_c),
            // Rotary axis DRO containers (for visibility control)
            z_dro_container: Some(dro_z_box),
            a_dro_container: Some(a_box),
            b_dro_container: Some(b_box),
            c_dro_container: Some(c_box),
            // Rotary axis jog buttons
            jog_a_pos: Some(jog_a_pos),
            jog_a_neg: Some(jog_a_neg),
            jog_b_pos: Some(jog_b_pos),
            jog_b_neg: Some(jog_b_neg),
            jog_c_pos: Some(jog_c_pos),
            jog_c_neg: Some(jog_c_neg),
            jog_step_deg: thread_safe(
                settings_controller
                    .as_ref()
                    .map(|c| c.persistence.borrow().config().machine.jog_increment_rotary as f32)
                    .unwrap_or(1.0),
            ),
            // Rotary axis zero buttons
            a_zero_btn: Some(a_zero_btn),
            b_zero_btn: Some(b_zero_btn),
            c_zero_btn: Some(c_zero_btn),
            // Machine limits display labels (initially None)
            limits_x: Some(limits_x),
            limits_y: Some(limits_y),
            limits_z: Some(limits_z),
            limits_a: Some(limits_a),
            limits_b: Some(limits_b),
            limits_c: Some(limits_c),
            limits_a_row: Some(limits_a_row),
            limits_b_row: Some(limits_b_row),
            limits_c_row: Some(limits_c_row),
            // Axis count for dynamic UI
            axis_count: std::rc::Rc::new(std::cell::Cell::new(3)),
            // Coolant controls (initially None)
            coolant_mist_btn: None,
            coolant_flood_btn: None,
            coolant_off_btn: None, // Probe controls (initially None)
            probe_single_btn: None,
            probe_continuous_btn: None,
            probe_to_surface_btn: None,
            // Quick probe buttons (Milestone 6)
            probe_z_btn: Some(probe_z_btn.clone()),
            probe_x_neg_btn: Some(probe_x_neg_btn.clone()),
            probe_x_pos_btn: Some(probe_x_pos_btn.clone()),
            probe_y_neg_btn: Some(probe_y_neg_btn.clone()),
            probe_y_pos_btn: Some(probe_y_pos_btn.clone()),
            step_combo,
            step_label,
            continuous_jog_check,
            continuous_jog: thread_safe(ContinuousJogState::default()),
            jog_feed_entry,
            jog_feed_units,
            jog_step_mm: jog_step_mm.clone(),
            settings_controller: settings_controller.clone(),
            jog_feed_mm_per_min: jog_feed_mm_per_min.clone(),
            current_feed_units: current_feed_units.clone(),
            jog_x_pos,
            jog_x_neg,
            jog_y_pos,
            jog_y_neg,
            jog_z_pos,
            jog_z_neg,
            jog_z_box: Some(jog_z_box),
            estop_btn,
            communicator,
            status_bar: status_bar.clone(),
            device_console: device_console.clone(),
            editor,
            visualizer,
            send_queue: thread_safe_deque(),
            total_lines: thread_safe(0),
            is_streaming: thread_safe(false),
            is_paused: thread_safe(false),
            waiting_for_ack: thread_safe(false),
            current_units,
            last_overrides: thread_safe(OverrideState {
                feed: 100,
                rapid: 100,
                spindle: 100,
            }),
            job_start_time: thread_safe_none(),
            active_sender: Rc::new(RefCell::new(None)),
            last_wco: Rc::new(Cell::new(None)),
            resumed_externally: Rc::new(Cell::new(false)),
            wco_in_inches: Rc::new(Cell::new(false)),
            quick_probe: Rc::new(Cell::new(QuickProbeState::Idle)),
            poll_generation: Rc::new(Cell::new(0)),
            active_wcs: Rc::new(Cell::new(0)),
            wcs_reverting: Rc::new(Cell::new(false)),
            device_manager: Rc::new(std::cell::RefCell::new(None)),
            last_sender_line: Rc::new(RefCell::new(None)),
        };

        Self::update_probe_tooltips(
            &[
                probe_z_btn.clone(),
                probe_x_neg_btn.clone(),
                probe_x_pos_btn.clone(),
                probe_y_neg_btn.clone(),
                probe_y_pos_btn.clone(),
            ],
            initial_units,
            initial_feed_units,
        );
        view.update_axis_visibility(device_status::get_active_num_axes());

        // Keep internal jog values in base units (mm, mm/min)
        {
            let jog_step_mm = view.jog_step_mm.clone();
            view.step_combo.connect_changed(move |c| {
                if let Some(id) = c.active_id()
                    && let Ok(v) = id.parse::<f32>()
                {
                    *jog_step_mm.lock() = v;
                }
            });
        }

        {
            let jog_feed_mm_per_min = view.jog_feed_mm_per_min.clone();
            let current_feed_units = view.current_feed_units.clone();
            view.jog_feed_entry.connect_changed(move |e| {
                let units = *current_feed_units.lock();
                match parse_jog_feed(&e.text(), units) {
                    Ok(v) => {
                        *jog_feed_mm_per_min.lock() = v;
                        e.remove_css_class("error");
                        e.set_tooltip_text(None);
                    }
                    Err(err) => {
                        // Keep the last valid feed, but make the problem visible.
                        if !e.has_css_class("error") {
                            tracing::warn!(
                                entry = %e.text(),
                                kept_mm_per_min = *jog_feed_mm_per_min.lock(),
                                "Invalid jog feed entry: {err}"
                            );
                        }
                        e.add_css_class("error");
                        e.set_tooltip_text(Some(&format!(
                            "{} {:.2} {}",
                            t!("Invalid jog feed; still using"),
                            format_feed_rate(*jog_feed_mm_per_min.lock(), units)
                                .parse::<f32>()
                                .unwrap_or_default(),
                            units
                        )));
                    }
                }
            });
        }

        view.refresh_ports();

        // Disable all controls initially (until connected)
        view.set_connection_controls(false);
        Self::wire_jog_controls(&view);
        Self::wire_rotary_controls(&view);
        view.refresh_limit_labels();
        Self::wire_job_controls(&view);
        Self::wire_machine_state_controls(&view);
        Self::wire_estop_probe_console(&view);

        // Quick probe buttons (Milestone 6). Distances/feeds are fixed in mm (sent with
        // G21); the log and tooltips show them in the display units.
        for (btn, name, axis_move) in [
            (&probe_z_btn, t!("Quick Z-touch probe"), PROBE_Z_MOVE),
            (
                &probe_x_neg_btn,
                t!("Probe X- edge"),
                ('X', -PROBE_EDGE_DISTANCE_MM),
            ),
            (
                &probe_x_pos_btn,
                t!("Probe X+ edge"),
                ('X', PROBE_EDGE_DISTANCE_MM),
            ),
            (
                &probe_y_neg_btn,
                t!("Probe Y- edge"),
                ('Y', -PROBE_EDGE_DISTANCE_MM),
            ),
            (
                &probe_y_pos_btn,
                t!("Probe Y+ edge"),
                ('Y', PROBE_EDGE_DISTANCE_MM),
            ),
        ] {
            let view_probe = view.clone();
            btn.connect_clicked(move |_| view_probe.start_quick_probe(&name, axis_move));
        }

        // Setup override handlers
        Self::setup_override_handlers(&view);

        view
    }

    /// True (and logs why) when a job is streaming or a Stop is in progress,
    /// so a manual command must not be sent.
    fn job_running(
        is_streaming: &ThreadSafe<bool>,
        console: &Option<Rc<DeviceConsoleView>>,
    ) -> bool {
        if *is_streaming.lock() {
            if let Some(c) = console {
                c.append_log(&format!("{}\n", t!("Command ignored: a job is running.")));
            }
            return true;
        }
        if device_status::stop_pending() {
            if let Some(c) = console {
                c.append_log(&format!(
                    "{}\n",
                    t!("Command ignored: the machine is stopping.")
                ));
            }
            return true;
        }
        false
    }

    /// Connects the panel's handlers: jog buttons, numpad shortcuts and continuous jog.
    fn wire_jog_controls(view: &Self) {
        fn send_jog(
            axis: char,
            delta: f32,
            communicator: &ThreadSafe<SerialCommunicator>,
            feed_mm_per_min: f32,
            console: &Option<Rc<DeviceConsoleView>>,
            is_streaming: &ThreadSafe<bool>,
        ) {
            // Jogging (buttons or numpad shortcuts) must never inject motion into a running
            // job, and must not log commands that were never sent while disconnected.
            if *is_streaming.lock() {
                if let Some(c) = console {
                    c.append_log(&format!("{}\n", t!("Jog ignored: a job is running.")));
                }
                return;
            }
            let mut comm = communicator.lock();
            if !comm.is_connected() {
                return;
            }
            // Preferences > Machine > Invert reverses an axis's jog direction.
            let delta = delta * device_status::jog_direction(axis);
            // G21 makes the jog explicitly metric: internal jog values are always mm and
            // mm/min, regardless of the controller's current G20/G21 modal state.
            let jog_cmd = format!("$J=G21 G91 {axis}{delta} F{feed_mm_per_min}\n");
            if let Some(c) = console {
                c.append_log(&format!("> {}\n", jog_cmd.trim()));
            }
            let _ = comm.send(jog_cmd.as_bytes());
        }

        {
            let communicator = view.communicator.clone();
            let jog_step_mm = view.jog_step_mm.clone();
            let jog_feed_mm_per_min = view.jog_feed_mm_per_min.clone();
            let console = view.device_console.clone();
            let is_streaming = view.is_streaming.clone();
            let continuous = view.continuous_jog_check.clone();
            view.jog_x_pos.connect_clicked(move |_| {
                if continuous.is_active() {
                    return;
                }
                let step = *jog_step_mm.lock();
                let feed = *jog_feed_mm_per_min.lock();
                send_jog('X', step, &communicator, feed, &console, &is_streaming);
            });
        }
        {
            let communicator = view.communicator.clone();
            let jog_step_mm = view.jog_step_mm.clone();
            let jog_feed_mm_per_min = view.jog_feed_mm_per_min.clone();
            let console = view.device_console.clone();
            let is_streaming = view.is_streaming.clone();
            let continuous = view.continuous_jog_check.clone();
            view.jog_x_neg.connect_clicked(move |_| {
                if continuous.is_active() {
                    return;
                }
                let step = *jog_step_mm.lock();
                let feed = *jog_feed_mm_per_min.lock();
                send_jog('X', -step, &communicator, feed, &console, &is_streaming);
            });
        }
        {
            let communicator = view.communicator.clone();
            let jog_step_mm = view.jog_step_mm.clone();
            let jog_feed_mm_per_min = view.jog_feed_mm_per_min.clone();
            let console = view.device_console.clone();
            let is_streaming = view.is_streaming.clone();
            let continuous = view.continuous_jog_check.clone();
            view.jog_y_pos.connect_clicked(move |_| {
                if continuous.is_active() {
                    return;
                }
                let step = *jog_step_mm.lock();
                let feed = *jog_feed_mm_per_min.lock();
                send_jog('Y', step, &communicator, feed, &console, &is_streaming);
            });
        }
        {
            let communicator = view.communicator.clone();
            let jog_step_mm = view.jog_step_mm.clone();
            let jog_feed_mm_per_min = view.jog_feed_mm_per_min.clone();
            let console = view.device_console.clone();
            let is_streaming = view.is_streaming.clone();
            let continuous = view.continuous_jog_check.clone();
            view.jog_y_neg.connect_clicked(move |_| {
                if continuous.is_active() {
                    return;
                }
                let step = *jog_step_mm.lock();
                let feed = *jog_feed_mm_per_min.lock();
                send_jog('Y', -step, &communicator, feed, &console, &is_streaming);
            });
        }
        {
            let communicator = view.communicator.clone();
            let jog_step_mm = view.jog_step_mm.clone();
            let jog_feed_mm_per_min = view.jog_feed_mm_per_min.clone();
            let console = view.device_console.clone();
            let is_streaming = view.is_streaming.clone();
            let continuous = view.continuous_jog_check.clone();
            view.jog_z_pos.connect_clicked(move |_| {
                if continuous.is_active() {
                    return;
                }
                let step = *jog_step_mm.lock();
                let feed = *jog_feed_mm_per_min.lock();
                send_jog('Z', step, &communicator, feed, &console, &is_streaming);
            });
        }
        {
            let communicator = view.communicator.clone();
            let jog_step_mm = view.jog_step_mm.clone();
            let jog_feed_mm_per_min = view.jog_feed_mm_per_min.clone();
            let console = view.device_console.clone();
            let is_streaming = view.is_streaming.clone();
            let continuous = view.continuous_jog_check.clone();
            view.jog_z_neg.connect_clicked(move |_| {
                if continuous.is_active() {
                    return;
                }
                let step = *jog_step_mm.lock();
                let feed = *jog_feed_mm_per_min.lock();
                send_jog('Z', -step, &communicator, feed, &console, &is_streaming);
            });
        }

        // Keyboard jog shortcuts (when console entry is not focused)
        {
            let controller = EventControllerKey::new();
            let communicator = view.communicator.clone();
            let jog_step_mm = view.jog_step_mm.clone();
            let jog_feed_mm_per_min = view.jog_feed_mm_per_min.clone();
            let console_entry = view
                .device_console
                .as_ref()
                .map(|c| c.command_entry.clone());
            let console = view.device_console.clone();
            let is_streaming = view.is_streaming.clone();

            let view_keys = view.clone();
            let console_entry_release = console_entry.clone();
            let view_release = view.clone();
            controller.connect_key_released(move |_, key, _, _| {
                if let Some(entry) = console_entry_release.as_ref()
                    && entry.has_focus()
                {
                    return;
                }
                if key.to_unicode().and_then(numpad_jog).is_some() {
                    view_release.stop_continuous_jog();
                }
            });
            controller.connect_key_pressed(move |_, key, _, _| {
                if let Some(entry) = console_entry.as_ref()
                    && entry.has_focus()
                {
                    return glib::Propagation::Proceed;
                }

                let Some(ch) = key.to_unicode() else {
                    return glib::Propagation::Proceed;
                };

                if view_keys.continuous_jog_enabled() {
                    let Some((axis, direction)) = numpad_jog(ch) else {
                        return glib::Propagation::Proceed;
                    };
                    view_keys.start_continuous_jog(axis, direction);
                    return glib::Propagation::Stop;
                }

                let step = *jog_step_mm.lock();
                let feed = *jog_feed_mm_per_min.lock();

                match ch {
                    '8' => send_jog('Y', step, &communicator, feed, &console, &is_streaming),
                    '2' => send_jog('Y', -step, &communicator, feed, &console, &is_streaming),
                    '4' => send_jog('X', -step, &communicator, feed, &console, &is_streaming),
                    '6' => send_jog('X', step, &communicator, feed, &console, &is_streaming),
                    '9' => send_jog('Z', step, &communicator, feed, &console, &is_streaming),
                    '3' => send_jog('Z', -step, &communicator, feed, &console, &is_streaming),
                    _ => return glib::Propagation::Proceed,
                }

                glib::Propagation::Stop
            });

            view.widget.add_controller(controller);

            // A key release can be missed if focus leaves the panel mid-jog: stop then too.
            let focus = gtk4::EventControllerFocus::new();
            let view_focus = view.clone();
            focus.connect_leave(move |_| view_focus.stop_continuous_jog());
            view.widget.add_controller(focus);
        }

        // Continuous (hold-to-jog) mode for the jog buttons.
        view.attach_continuous_jog(&view.jog_x_pos, 'X', 1.0);
        view.attach_continuous_jog(&view.jog_x_neg, 'X', -1.0);
        view.attach_continuous_jog(&view.jog_y_pos, 'Y', 1.0);
        view.attach_continuous_jog(&view.jog_y_neg, 'Y', -1.0);
        view.attach_continuous_jog(&view.jog_z_pos, 'Z', 1.0);
        view.attach_continuous_jog(&view.jog_z_neg, 'Z', -1.0);
        {
            let view_toggle = view.clone();
            view.continuous_jog_check.connect_toggled(move |c| {
                if !c.is_active() {
                    view_toggle.stop_continuous_jog();
                }
            });
        }

        let view_clone = view.clone();
        view.refresh_btn.connect_clicked(move |_| {
            view_clone.refresh_ports();
        });
    }

    /// Fills the "Machine Limits" rows: X/Y/Z from the controller's max
    /// travel (`$130`-`$132`) once read, otherwise Preferences > Machine >
    /// X/Y/Z limit; A/B/C from Preferences (degrees).
    pub(crate) fn refresh_limit_labels(&self) {
        let machine = self
            .settings_controller
            .as_ref()
            .map(|c| c.persistence.borrow().config().machine.clone());
        let pref = |axis: char| -> Option<f64> {
            let m = machine.as_ref()?;
            Some(match axis {
                'X' => m.x_limit,
                'Y' => m.y_limit,
                'Z' => m.z_limit,
                'A' => m.a_limit,
                'B' => m.b_limit,
                _ => m.c_limit,
            })
        };
        let units = *self.current_units.lock();
        for (label, axis, grbl) in [
            (&self.limits_x, 'X', Some(130)),
            (&self.limits_y, 'Y', Some(131)),
            (&self.limits_z, 'Z', Some(132)),
            (&self.limits_a, 'A', None),
            (&self.limits_b, 'B', None),
            (&self.limits_c, 'C', None),
        ] {
            let Some(label) = label else {
                continue;
            };
            let max = grbl
                .and_then(device_status::get_grbl_setting_numeric)
                .or_else(|| pref(axis));
            let Some(max) = max else {
                continue;
            };
            let text = if grbl.is_some() {
                format!(
                    "0 - {} {}",
                    format_length(max as f32, units),
                    get_unit_label(units)
                )
            } else {
                format!("0 - {max:.1}\u{b0}")
            };
            if label.text() != text {
                label.set_text(&text);
            }
        }
    }

    /// Connects the rotary axis controls and Preferences: the A/B/C jog
    /// buttons (rotary jog step, in degrees, at the jog feed), the rotary jog
    /// step itself, and steps per degree, which is sent to the controller
    /// (`$103`-`$105`) when changed while it is connected and idle.
    fn wire_rotary_controls(view: &Self) {
        for (btn, axis, direction) in [
            (&view.jog_a_neg, 'A', -1.0_f32),
            (&view.jog_a_pos, 'A', 1.0),
            (&view.jog_b_neg, 'B', -1.0),
            (&view.jog_b_pos, 'B', 1.0),
            (&view.jog_c_neg, 'C', -1.0),
            (&view.jog_c_pos, 'C', 1.0),
        ] {
            let Some(btn) = btn else {
                continue;
            };
            let communicator = view.communicator.clone();
            let step = view.jog_step_deg.clone();
            let feed = view.jog_feed_mm_per_min.clone();
            let console = view.device_console.clone();
            let is_streaming = view.is_streaming.clone();
            btn.connect_clicked(move |_| {
                if Self::job_running(&is_streaming, &console) {
                    return;
                }
                let delta = *step.lock() * direction * device_status::jog_direction(axis);
                let cmd = grbl_stream::rotary_jog_command(axis, delta, *feed.lock());
                let mut comm = communicator.lock();
                if !comm.is_connected() {
                    return;
                }
                if let Some(c) = console.as_ref() {
                    c.append_log(&format!("> {}\n", cmd.trim()));
                }
                if let Err(e) = comm.send(cmd.as_bytes()) {
                    tracing::warn!(error = %e, "Rotary jog not sent");
                }
            });
        }

        let Some(controller) = view.settings_controller.as_ref() else {
            return;
        };
        let step = view.jog_step_deg.clone();
        let communicator = view.communicator.clone();
        let console = view.device_console.clone();
        controller.on_setting_changed(move |key, value| {
            if key == "jog_increment_rotary"
                && let Ok(deg) = value.parse::<f32>()
                && deg > 0.0
            {
                *step.lock() = deg;
            }
            let setting = match key {
                "steps_per_degree_a" => 103,
                "steps_per_degree_b" => 104,
                "steps_per_degree_c" => 105,
                _ => return,
            };
            let Some(steps) = grbl_stream::steps_per_degree_to_send(value) else {
                return;
            };
            let log = |text: String| {
                if let Some(c) = console.as_ref() {
                    c.append_log(&format!("{text}\n"));
                }
            };
            let mut comm = communicator.lock();
            if !comm.is_connected() {
                return;
            }
            if let Some(reason) = device_status::settings_command_blocked() {
                log(format!("${setting} {}: {reason}", t!("not sent")));
                return;
            }
            let cmd = format!("${setting}={steps}");
            log(format!("> {cmd}"));
            if let Err(e) = comm.send_command(&cmd) {
                log(format!("{} {e}", t!("Error sending")));
            }
        });
    }

    /// Connects the panel's handlers: send, pause, resume and stop of a job.
    fn wire_job_controls(view: &Self) {
        // Transmission Controls
        {
            let communicator = view.communicator.clone();
            let is_paused = view.is_paused.clone();
            let console = view.device_console.clone();
            let view_pause = view.clone();

            // Boton de pausa
            view.pause_btn.connect_clicked(move |_| {
                if !view_pause.job_active() {
                    return;
                }
                if let Some(c) = console.as_ref() {
                    c.append_log("> ! (Pause)\n");
                }

                let already_paused = *is_paused.lock();

                // Detectar modo láser: leer $32, si no disponible → CNC (false)
                let is_laser = device_status::get_grbl_setting(32)
                    .and_then(|v| v.parse::<i32>().ok())
                    .map(|v| v == 1)
                    .unwrap_or(false); // ← Default: CNC

                let flow_control = Self::is_flow_control_protocol();
                let sender = view_pause.active_sender.borrow().clone();
                match sender.as_ref().filter(|s| s.is_streaming()) {
                    // The sender sends its protocol's pause itself (GRBL: feed hold `!`).
                    Some(sender) => sender.pause(),
                    None if !flow_control => {
                        let mut comm = communicator.lock();
                        let _ = comm.send(b"!");
                    }
                    None => {}
                }

                // CNC: stop the spindle with the realtime spindle-stop override (0x9E).
                // A queued `M5` line would only execute after the buffered moves, i.e.
                // *after* resume, and the job would continue cutting with the spindle off.
                // GRBL restores the spindle automatically on resume (~). Only send it on the
                // first pause, because 0x9E toggles and a second press would restore it.
                // Láser: solo enviar ! (GRBL apaga el láser automáticamente)
                if !flow_control && !is_laser && !already_paused {
                    let mut comm = communicator.lock();
                    let _ = comm.send(&[0x9E]);
                    if let Some(c) = console.as_ref() {
                        c.append_log("> 0x9E (Spindle stop)\n");
                    }
                }

                *is_paused.lock() = true;
                view_pause.update_job_controls();
            });
        }

        {
            let communicator = view.communicator.clone();
            let is_paused = view.is_paused.clone();
            let is_streaming = view.is_streaming.clone();
            let waiting_for_ack = view.waiting_for_ack.clone();
            let send_queue = view.send_queue.clone();
            let console = view.device_console.clone();
            let view_resume = view.clone();

            view.resume_btn.connect_clicked(move |_| {
                if !view_resume.job_active() {
                    return;
                }
                if let Some(c) = console.as_ref() {
                    c.append_log("> ~ (Resume)\n");
                }
                // Send the cycle-start byte exactly once (DirectSender sends it itself).
                let sender = view_resume.active_sender.borrow().clone();
                match sender.as_ref().filter(|s| s.is_streaming()) {
                    Some(sender) => sender.resume(),
                    None if !Self::is_flow_control_protocol() => {
                        let mut comm = communicator.lock();
                        let _ = comm.send(b"~");
                    }
                    None => {}
                }
                *is_paused.lock() = false;
                view_resume.update_job_controls();

                // Kickstart if stalled
                if *is_streaming.lock() && !*waiting_for_ack.lock() {
                    let mut queue = send_queue.lock();
                    if let Some(cmd) = queue.pop_front() {
                        if let Some(c) = console.as_ref() {
                            c.append_log(&format!("> {}\n", cmd));
                        }
                        {
                            let mut comm = communicator.lock();
                            let _ = comm.send_command(&cmd);
                            *waiting_for_ack.lock() = true;
                        }
                    }
                }
            });
        }

        {
            let communicator = view.communicator.clone();
            let is_streaming = view.is_streaming.clone();
            let is_paused = view.is_paused.clone();
            let waiting_for_ack = view.waiting_for_ack.clone();
            let send_queue = view.send_queue.clone();
            let status_bar = view.status_bar.clone();
            let job_start_time = view.job_start_time.clone();
            let console = view.device_console.clone();
            let view_stop = view.clone();

            view.stop_btn.connect_clicked(move |_| {
                // Stop the sender before the reset so it cannot write lines after it
                // (the GRBL worker re-checks this flag while holding the communicator lock).
                let sender = view_stop.active_sender.borrow().clone();
                if let Some(sender) = sender.as_ref() {
                    sender.stop();
                }

                // GRBL-style controllers: feed hold, then soft reset once the machine
                // has stopped, so the reset does not raise "reset while in motion"
                // and lose the position. Flow-control protocols (Repetier) have no
                // realtime reset; their sender's stop() ends the job.
                let flow_control = Self::is_flow_control_protocol();
                if !flow_control {
                    let view_done = view_stop.clone();
                    Self::feed_hold_then_reset(&communicator, &console, move || {
                        // The machine is stopped: Send is available again.
                        view_done.send_btn.set_sensitive(true);
                        view_done.update_job_controls();
                    });
                }

                *is_streaming.lock() = false;
                *is_paused.lock() = false;
                *waiting_for_ack.lock() = false;
                *job_start_time.lock() = None;
                send_queue.lock().clear();

                if let Some(sb) = status_bar.as_ref() {
                    sb.set_progress(0.0, "", "");
                }
                // Pause/Resume/Stop follow the (now ended) job state. Send stays off
                // until a GRBL stop sequence has reset the controller.
                view_stop.send_btn.set_sensitive(flow_control);
                view_stop.update_job_controls();
            });
        }

        {
            let editor = view.editor.clone();
            let widget_for_dialog = view.widget.clone();
            let view_clone = view.clone();
            let communicator_clone = view.communicator.clone();

            view.send_btn.connect_clicked(move |_| {
                // Never start a second stream on top of a running one (DirectSender::new
                // would otherwise reset the shared streaming flag mid-job).
                let previous_still_running = view_clone
                    .active_sender
                    .borrow()
                    .as_ref()
                    .is_some_and(|s| s.is_streaming());
                if *view_clone.is_streaming.lock()
                    || previous_still_running
                    || device_status::stop_pending()
                {
                    if let Some(c) = view_clone.device_console.as_ref() {
                        c.append_log(&format!("{}\n", t!("A job is already running.")));
                    }
                    return;
                }

                let mut content = String::new();
                if let Some(ed) = editor.as_ref() {
                    content = ed.get_text();
                }

                if content.trim().is_empty() {
                    let parent = widget_for_dialog.root().and_downcast::<gtk4::Window>();
                    crate::ui::gtk::common::dialog::show_error(
                        &t!("No G-Code to Send"),
                        &t!("Please load or type G-Code into the editor first."),
                        parent.as_ref(),
                    );

                    return;
                }
                let content = match view_clone.prepare_job_content(content) {
                    Ok(content) => content,
                    Err(reason) => {
                        let parent = widget_for_dialog.root().and_downcast::<gtk4::Window>();
                        crate::ui::gtk::common::dialog::show_error(
                            &t!("Cannot Send G-Code"),
                            &format!(
                                "{reason}\n\n{}",
                                t!("The limit is set in Preferences > File Processing > Max Line Length.")
                            ),
                            parent.as_ref(),
                        );
                        return;
                    }
                };

                // Send is disabled while the job runs; Pause/Stop follow the job state.
                view_clone.send_btn.set_sensitive(false);

                *view_clone.is_paused.lock() = false;

                if Self::is_flow_control_protocol() {
                    view_clone.start_flow_control_job(&content);
                    return;
                }

                let (sender, receiver) = DirectSender::new(
                    communicator_clone.clone(),
                    view_clone.is_streaming.clone(),
                );

                // Compartir la línea en vuelo del sender con el panel ANTES de
                // clonar view_timeout: el clon hereda el valor actualizado.
                *view_clone.last_sender_line.borrow_mut() =
                    Some(sender.last_sent.clone());

                // Keep the sender for pause/stop/E-stop.
                *view_clone.active_sender.borrow_mut() = Some(Rc::new(sender.clone()));

                let view_timeout = view_clone.clone();
                glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
                    while let Ok(event) = receiver.try_recv() {
                        match event {
                            SenderEvent::Log(msg) => view_timeout.log(&msg),
                            SenderEvent::Response(line) => {
                                view_timeout.log(&Self::decode_response_line(&line));
                            }
                            SenderEvent::Status(line) => view_timeout.apply_status_report(&line),
                            SenderEvent::Sent(lines) => {
                                if let Some(vis) = view_timeout.visualizer.as_ref() {
                                    vis.set_job_progress(lines);
                                }
                            }
                            SenderEvent::Progress(percent) => {
                                Self::update_progress(
                                    &view_timeout.status_bar,
                                    &view_timeout.job_start_time,
                                    f64::from(percent),
                                    None,
                                    None,
                                    None,
                                );
                            }
                            SenderEvent::Finished(outcome) => {
                                view_timeout.finish_direct_job(&outcome);
                                // The worker has finished: stop polling, otherwise every
                                // Send adds another 100 ms timer that runs forever.
                                return glib::ControlFlow::Break;
                            }
                        }
                    }
                    glib::ControlFlow::Continue
                });

                *view_clone.job_start_time.lock() = Some(std::time::Instant::now());
                view_clone.update_job_controls();
                if let Some(vis) = view_clone.visualizer.as_ref() {
                    vis.begin_job(&content);
                }
                sender.send_gcode(&content);
            });
        }
    }

    /// Connects the panel's handlers: home, unlock, reset, work coordinate systems and zeroing.
    fn wire_machine_state_controls(view: &Self) {
        // Machine State Controls
        {
            let communicator = view.communicator.clone();
            let console = view.device_console.clone();
            let is_streaming = view.is_streaming.clone();
            view.home_btn.connect_clicked(move |_| {
                if Self::job_running(&is_streaming, &console) {
                    return;
                }
                if let Some(c) = console.as_ref() {
                    c.append_log("> $H\n");
                }
                {
                    let mut comm = communicator.lock();
                    let _ = comm.send_command("$H");
                }
            });
        }
        {
            let communicator = view.communicator.clone();
            let console = view.device_console.clone();
            let view_unlock = view.clone();

            view.unlock_btn.connect_clicked(move |_| {
                let sender = view_unlock.active_sender.borrow().clone();
                match sender.as_ref() {
                    // The sender sends its protocol's unlock (GRBL `$X`; Repetier: none).
                    Some(sender) => sender.unlock(),
                    None => {
                        if let Some(c) = console.as_ref() {
                            c.append_log("> $X\n");
                        }
                        let mut comm = communicator.lock();
                        let _ = comm.send_command("$X");
                    }
                }
                view_unlock.update_job_controls();
            });
        }

        // WCS Controls
        for (i, btn) in view.wcs_btns.iter().enumerate() {
            let view_wcs = view.clone();
            let cmd = format!("G{}", 54 + i);
            btn.connect_toggled(move |b| {
                if !b.is_active() || view_wcs.wcs_reverting.get() {
                    return;
                }
                if *view_wcs.is_streaming.lock() {
                    // Changing the WCS mid-job would shift every following move: put the
                    // toggle back on the WCS that is really active and send nothing.
                    let previous = view_wcs.active_wcs.get();
                    if let Some(prev_btn) = view_wcs.wcs_btns.get(previous) {
                        view_wcs.wcs_reverting.set(true);
                        prev_btn.set_active(true);
                        view_wcs.wcs_reverting.set(false);
                    }
                    tracing::info!(requested = %cmd, "WCS change ignored while a job is running");
                    view_wcs.log(&format!(
                        "{} ({cmd})",
                        t!("Work coordinate change ignored: a job is running.")
                    ));
                    return;
                }
                view_wcs.log(&format!("> {cmd}"));
                let result = view_wcs.communicator.lock().send_command(&cmd);
                match result {
                    Ok(()) => view_wcs.active_wcs.set(i),
                    Err(e) => {
                        tracing::warn!(command = %cmd, error = %e, "Failed to select WCS");
                        view_wcs.log(&format!("{}: {e}", t!("Error sending")));
                    }
                }
            });
        }

        // Zero Controls
        {
            let communicator = view.communicator.clone();
            let wcs_btns = view.wcs_btns.clone();
            let console = view.device_console.clone();
            let is_streaming = view.is_streaming.clone();
            view.x_zero_btn.connect_clicked(move |_| {
                if Self::job_running(&is_streaming, &console) {
                    return;
                }
                let p = wcs_btns
                    .iter()
                    .position(|b| b.is_active())
                    .map(|i| i + 1)
                    .unwrap_or(1);
                let cmd = format!("G10 L20 P{p} X0");
                if let Some(c) = console.as_ref() {
                    c.append_log(&format!("> {}\n", cmd));
                }
                {
                    let mut comm = communicator.lock();
                    let _ = comm.send_command(&cmd);
                }
            });
        }
        {
            let communicator = view.communicator.clone();
            let wcs_btns = view.wcs_btns.clone();
            let console = view.device_console.clone();
            let is_streaming = view.is_streaming.clone();
            view.y_zero_btn.connect_clicked(move |_| {
                if Self::job_running(&is_streaming, &console) {
                    return;
                }
                let p = wcs_btns
                    .iter()
                    .position(|b| b.is_active())
                    .map(|i| i + 1)
                    .unwrap_or(1);
                let cmd = format!("G10 L20 P{p} Y0");
                if let Some(c) = console.as_ref() {
                    c.append_log(&format!("> {}\n", cmd));
                }
                {
                    let mut comm = communicator.lock();
                    let _ = comm.send_command(&cmd);
                }
            });
        }
        {
            let communicator = view.communicator.clone();
            let wcs_btns = view.wcs_btns.clone();
            let console = view.device_console.clone();
            let is_streaming = view.is_streaming.clone();
            view.z_zero_btn.connect_clicked(move |_| {
                if Self::job_running(&is_streaming, &console) {
                    return;
                }
                let p = wcs_btns
                    .iter()
                    .position(|b| b.is_active())
                    .map(|i| i + 1)
                    .unwrap_or(1);
                let cmd = format!("G10 L20 P{p} Z0");
                if let Some(c) = console.as_ref() {
                    c.append_log(&format!("> {}\n", cmd));
                }
                {
                    let mut comm = communicator.lock();
                    let _ = comm.send_command(&cmd);
                }
            });
        }
        // Rotary axis zero buttons (shown when the machine has A/B/C axes)
        for (btn, axis) in [
            (view.a_zero_btn.as_ref(), 'A'),
            (view.b_zero_btn.as_ref(), 'B'),
            (view.c_zero_btn.as_ref(), 'C'),
        ] {
            let Some(btn) = btn else {
                continue;
            };
            let communicator = view.communicator.clone();
            let wcs_btns = view.wcs_btns.clone();
            let console = view.device_console.clone();
            let is_streaming = view.is_streaming.clone();
            let settings = view.settings_controller.clone();
            btn.connect_clicked(move |_| {
                if Self::job_running(&is_streaming, &console) {
                    return;
                }
                let p = wcs_btns
                    .iter()
                    .position(|b| b.is_active())
                    .map(|i| i + 1)
                    .unwrap_or(1);
                // Preferences > Machine > Calibration: the current position
                // becomes the axis's calibration offset instead of exactly 0.
                let calibration = settings
                    .as_ref()
                    .and_then(|c| {
                        c.persistence
                            .borrow()
                            .config()
                            .machine
                            .rotary_calibration
                            .get(&axis.to_string())
                            .copied()
                    })
                    .unwrap_or(0.0);
                let cmd = format!("G10 L20 P{p} {axis}{calibration}");
                if let Some(c) = console.as_ref() {
                    c.append_log(&format!("> {}\n", cmd));
                }
                let mut comm = communicator.lock();
                let _ = comm.send_command(&cmd);
            });
        }
        {
            let communicator = view.communicator.clone();
            let wcs_btns = view.wcs_btns.clone();
            let widget_for_dialog = view.widget.clone();
            let console = view.device_console.clone();
            let is_streaming = view.is_streaming.clone();
            let axis_count = view.axis_count.clone();
            view.zero_all_btn.connect_clicked(move |_| {
                if Self::job_running(&is_streaming, &console) {
                    return;
                }
                let communicator = communicator.clone();
                let wcs_btns = wcs_btns.clone();
                let console = console.clone();
                let has_z = axis_count.get() >= 3;
                let parent = widget_for_dialog.root().and_downcast::<gtk4::Window>();
                crate::ui::gtk::common::dialog::show_question(
                    &t!("Zero all work axes?"),
                    &t!(
                        "This sets the active work coordinate system so the current axes become 0."
                    ),
                    parent.as_ref(),
                    move |resp| {
                        if resp == gtk4::ResponseType::Yes {
                            let p = wcs_btns
                                .iter()
                                .position(|b| b.is_active())
                                .map(|i| i + 1)
                                .unwrap_or(1);
                            let cmd = if has_z {
                                format!("G10 L20 P{p} X0 Y0 Z0")
                            } else {
                                format!("G10 L20 P{p} X0 Y0")
                            };
                            if let Some(c) = console.as_ref() {
                                c.append_log(&format!("> {}\n", cmd));
                            }
                            let mut comm = communicator.lock();
                            let _ = comm.send_command(&cmd);
                        }
                    },
                );
            });
        }

        {
            let communicator = view.communicator.clone();
            let console = view.device_console.clone();
            let is_streaming = view.is_streaming.clone();
            let include_z_check = view.goto_zero_include_z.clone();
            view.goto_zero_btn.connect_clicked(move |_| {
                if Self::job_running(&is_streaming, &console) {
                    return;
                }
                // Explicit G90: in G91 (e.g. left over from a console command) "G0 X0 Y0"
                // would be a zero-length relative move instead of going to work zero.
                let cmd = if include_z_check.is_active() {
                    "G90 G0 X0 Y0 Z0"
                } else {
                    "G90 G0 X0 Y0"
                };
                if let Some(c) = console.as_ref() {
                    c.append_log(&format!("> {}\n", cmd));
                }
                {
                    let mut comm = communicator.lock();
                    let _ = comm.send_command(cmd);
                }
            });
        }
    }

    /// Connects the panel's handlers: e-stop, quick probes, the console and the connect button.
    fn wire_estop_probe_console(view: &Self) {
        // E-Stop
        {
            let view_clone = view.clone();
            view.estop_btn.connect_clicked(move |_| {
                view_clone.emergency_stop();
            });
        }

        // Console Command Send
        if let Some(console) = view.device_console.as_ref() {
            let communicator = view.communicator.clone();
            let console_clone = console.clone();
            let entry_clone = console.command_entry.clone();
            // Helper function to send command from console
            let send_console_command = move || {
                let cmd = entry_clone.text().to_string().trim().to_string();
                if cmd.is_empty() {
                    return;
                }

                // Add to history
                console_clone.add_to_history(cmd.clone());
                console_clone.reset_history_navigation();

                // Realtime commands (feed hold, resume, status) are safe during a
                // job; any other line would corrupt the job's ack accounting.
                let realtime = matches!(cmd.as_str(), "!" | "~" | "?");
                if !realtime && let Some(reason) = device_status::manual_command_blocked() {
                    console_clone.append_log(&format!("{} {}\n", t!("Command not sent:"), reason));
                    return;
                }

                // Send command (only log it as sent if it actually went out)
                {
                    let mut comm = communicator.lock();
                    if !comm.is_connected() {
                        console_clone.append_log(&format!("{}\n", t!("Not connected")));
                        return;
                    }
                    // Realtime characters go out bare: with a newline GRBL would
                    // answer an extra `ok` that a running job would miscount.
                    // A `$n=v` is tagged so the settings cache takes it only on `ok`.
                    let setting_id = if realtime {
                        None
                    } else {
                        device_status::begin_setting_change(&cmd)
                    };
                    let sent = match (realtime, setting_id) {
                        (true, _) => comm.send(cmd.as_bytes()).map(|_| ()),
                        (false, Some(id)) => comm.send_tagged_command(&cmd, id),
                        (false, None) => comm.send_command(&cmd),
                    };
                    match sent {
                        Ok(_) => {
                            console_clone.append_log(&format!("> {}\n", cmd));
                            // Report a rejected or unanswered setting; this also
                            // releases the request once it is answered.
                            if let Some(id) = setting_id {
                                let console = console_clone.clone();
                                let cmd = cmd.clone();
                                crate::ui::gtk::config_settings::await_setting_reply(
                                    id,
                                    move |outcome| {
                                        use crate::ui::gtk::config_settings::SettingOutcome;
                                        let failure = match outcome {
                                            SettingOutcome::Accepted => return,
                                            SettingOutcome::Rejected(code) => format!(
                                                "{} error:{code}",
                                                t!("the controller replied")
                                            ),
                                            SettingOutcome::NoReply => {
                                                t!("no reply from the controller").to_string()
                                            }
                                        };
                                        console.append_log(&format!(
                                            "{}: {cmd}: {failure}\n",
                                            t!("Setting not changed")
                                        ));
                                    },
                                );
                            }
                        }
                        Err(e) => {
                            if let Some(id) = setting_id {
                                device_status::cancel_setting_change(id);
                            }
                            console_clone.append_log(&format!("{}: {}\n", t!("Error sending"), e))
                        }
                    }
                }

                // Clear entry
                entry_clone.set_text("");
            };

            // Connect send button
            let send_fn = send_console_command.clone();
            console.send_btn.connect_clicked(move |_| {
                send_fn();
            });

            // Connect Enter key on entry
            console.command_entry.connect_activate(move |_| {
                send_console_command();
            });
        }

        let view_clone = view.clone();
        view.connect_btn
            .connect_clicked(move |_| view_clone.on_connect_clicked());
    }

    // Update progress
    fn update_progress(
        status_bar: &Option<StatusBar>,
        job_start_time: &ThreadSafeOption<std::time::Instant>,
        percentage: f64,
        sent_lines: Option<usize>,
        total_lines: Option<usize>,
        remaining_lines: Option<usize>,
    ) {
        let Some(sb) = status_bar.as_ref() else {
            return;
        };
        let start_opt = *job_start_time.lock();
        let Some(start) = start_opt else {
            sb.set_progress(percentage, "", "");
            return;
        };

        let elapsed = start.elapsed().as_secs_f64();

        let remaining = if let (Some(sent), Some(total)) = (sent_lines, total_lines) {
            if sent > 0 && elapsed > 0.0 {
                let avg_per_line = elapsed / sent as f64;
                let remaining_lines = total - sent;
                remaining_lines as f64 * avg_per_line
            } else {
                0.0
            }
        } else if let Some(_rem_lines) = remaining_lines {
            if percentage > 0.0 && percentage < 100.0 {
                (elapsed / percentage) * (100.0 - percentage)
            } else {
                0.0
            }
        } else if percentage > 0.0 && percentage < 100.0 {
            (elapsed / percentage) * (100.0 - percentage)
        } else {
            0.0
        };

        let format_time = |secs: f64| {
            let h = (secs / 3600.0).floor() as u32;
            let m = ((secs % 3600.0) / 60.0).floor() as u32;
            let s = (secs % 60.0).floor() as u32;
            format!("{:02}:{:02}:{:02}", h, m, s)
        };

        sb.set_progress(percentage, &format_time(elapsed), &format_time(remaining));
    }

    /// Update axis visibility based on device axis count
    /// Shows/hides rotary axis controls (A, B, C) based on the configured axis count
    pub fn update_axis_visibility(&self, count: u8) {
        let count = count.clamp(2, 6);
        self.axis_count.set(count);

        // Show/hide Z axis (3rd axis)
        let show_z = count >= 3;
        if let Some(ref container) = self.z_dro_container {
            container.set_visible(show_z);
        }

        if let Some(ref z_pad) = self.jog_z_box {
            z_pad.set_visible(show_z);
        }

        self.world_z.set_visible(show_z);
        self.jog_z_pos.set_visible(show_z);
        self.jog_z_neg.set_visible(show_z);
        self.goto_zero_include_z.set_visible(show_z);

        // Show/hide A axis (4th axis)
        let show_a = count >= 4;
        if let Some(ref container) = self.a_dro_container {
            container.set_visible(show_a);
        }

        if let Some(ref btn) = self.a_zero_btn {
            btn.set_visible(show_a);
        }

        // Show/hide B axis (5th axis)
        let show_b = count >= 5;
        if let Some(ref container) = self.b_dro_container {
            container.set_visible(show_b);
        }
        if let Some(ref btn) = self.b_zero_btn {
            btn.set_visible(show_b);
        }

        // Show/hide C axis (6th axis)
        let show_c = count >= 6;
        if let Some(ref container) = self.c_dro_container {
            container.set_visible(show_c);
        }
        if let Some(ref btn) = self.c_zero_btn {
            btn.set_visible(show_c);
        }

        // Show/hide machine coordinate labels
        if let Some(ref label) = self.world_a {
            label.set_visible(show_a);
        }
        if let Some(ref label) = self.world_b {
            label.set_visible(show_b);
        }
        if let Some(ref label) = self.world_c {
            label.set_visible(show_c);
        }

        // Show/hide the whole machine limits rows (axis label and value)
        for (row, show) in [
            (&self.limits_a_row, show_a),
            (&self.limits_b_row, show_b),
            (&self.limits_c_row, show_c),
        ] {
            if let Some(row) = row {
                row.set_visible(show);
            }
        }
        for (label, show) in [
            (&self.limits_a, show_a),
            (&self.limits_b, show_b),
            (&self.limits_c, show_c),
        ] {
            if let Some(label) = label {
                label.set_visible(show);
            }
        }
    }

    /// Fills the jog step combo with the presets for `units` and selects the one
    /// closest to `step_mm`.
    ///
    /// # Arguments
    /// * `combo` - The step combo box; its ids are step sizes in mm.
    /// * `units` - Display measurement system.
    /// * `step_mm` - The step to keep (or approximate).
    ///
    /// # Returns
    /// The selected step in mm.
    /// Fills the step list and selects `step_mm` exactly (adding it when it
    /// is not a preset). Used for the Preferences jog step, which must not be
    /// rounded to a neighbouring preset.
    fn populate_exact_step(combo: &DropDown, units: MeasurementSystem, step_mm: f32) -> f32 {
        let (choices, selected) = grbl_stream::jog_step_choices(units, step_mm);
        combo.remove_all();
        for choice in &choices {
            combo.append(Some(&format!("{}", choice.mm)), &choice.label);
        }
        combo.set_active_id(Some(&format!("{}", choices[selected].mm)));
        choices[selected].mm
    }

    fn populate_step_presets(combo: &DropDown, units: MeasurementSystem, step_mm: f32) -> f32 {
        let presets = jog_step_presets(units);
        combo.remove_all();
        for preset in &presets {
            combo.append(Some(&format!("{}", preset.mm)), &preset.label);
        }
        match nearest_jog_step_preset(&presets, step_mm).and_then(|i| presets.get(i)) {
            Some(preset) => {
                combo.set_active_id(Some(&format!("{}", preset.mm)));
                preset.mm
            }
            None => step_mm,
        }
    }

    /// Updates the quick probe tooltips with distances and feed in the display units.
    ///
    /// # Arguments
    /// * `buttons` - Probe Z, X-, X+, Y-, Y+ buttons.
    /// * `units` - Display length unit.
    /// * `feed_units` - Display feed unit.
    fn update_probe_tooltips(
        buttons: &[Button; 5],
        units: MeasurementSystem,
        feed_units: FeedRateUnits,
    ) {
        let texts = [
            (
                t!("Quick Z-touch probe at current XY position"),
                PROBE_Z_MOVE,
            ),
            (t!("Probe X- edge"), ('X', -PROBE_EDGE_DISTANCE_MM)),
            (t!("Probe X+ edge"), ('X', PROBE_EDGE_DISTANCE_MM)),
            (t!("Probe Y- edge"), ('Y', -PROBE_EDGE_DISTANCE_MM)),
            (t!("Probe Y+ edge"), ('Y', PROBE_EDGE_DISTANCE_MM)),
        ];
        for (btn, (text, axis_move)) in buttons.iter().zip(texts) {
            let detail = format_probe_move(axis_move, PROBE_FEED_MM_PER_MIN, units, feed_units);
            btn.set_tooltip_text(Some(&format!("{text} ({detail})")));
        }
    }

    /// Starts a quick probe (G38.2) along one axis, relative to the current position.
    ///
    /// The command is always metric (G21); the log shows it in the display units. Only
    /// the probe line is sent: `G90` is restored once the result is known (see the
    /// status poller), so a failed probe no longer triggers a "G-code locked" error.
    ///
    /// # Arguments
    /// * `name` - Human-readable probe name for the log.
    /// * `axis_move` - Axis letter and signed distance in mm.
    pub(crate) fn start_quick_probe(&self, name: &str, axis_move: (char, f32)) {
        if *self.is_streaming.lock() {
            self.log(&t!("Command ignored: a job is running."));
            return;
        }
        if self.quick_probe.get() == QuickProbeState::AwaitingResult {
            self.log(&t!("A probe is already in progress."));
            return;
        }
        let units = *self.current_units.lock();
        let feed_units = *self.current_feed_units.lock();
        let detail = format_probe_move(axis_move, PROBE_FEED_MM_PER_MIN, units, feed_units);
        let (axis, distance) = axis_move;
        // G38.2 targets are absolute in G90: probe *relative* to the current position.
        let cmd = format!("G21 G91 G38.2 {axis}{distance} F{PROBE_FEED_MM_PER_MIN}");

        let mut comm = self.communicator.lock();
        if !comm.is_connected() {
            return;
        }
        self.log(&format!("> {name}: {detail}"));
        self.log(&format!("> {cmd}"));
        match comm.send_command(&cmd) {
            Ok(()) => self.quick_probe.set(QuickProbeState::AwaitingResult),
            Err(e) => {
                tracing::warn!(error = %e, "Failed to send quick probe");
                self.log(&format!("{}: {e}", t!("Error sending")));
            }
        }
    }

    /// Stops a GRBL machine without losing its position: sends feed hold
    /// (`!`), waits until the controller reports the hold complete (or that
    /// it is not moving), then sends the soft reset (0x18) that clears the
    /// planner. If the hold does not complete within
    /// [`STOP_HOLD_TIMEOUT`], the reset is sent anyway.
    fn feed_hold_then_reset(
        communicator: &ThreadSafe<SerialCommunicator>,
        console: &Option<Rc<DeviceConsoleView>>,
        on_done: impl Fn() + 'static,
    ) {
        // While this runs, jobs and manual commands are refused.
        let token = device_status::begin_stop();
        let log = |text: &str| {
            if let Some(c) = console.as_ref() {
                c.append_log(&format!("{text}\n"));
            }
        };
        log("> ! (Stop: feed hold)");
        // Ask for a status right after the hold, and only trust reports that
        // arrive after it: an older Idle/Hold:0 does not mean the machine stopped.
        let seq_at_hold = device_status::status_seq();
        {
            let mut comm = communicator.lock();
            if let Err(e) = comm.send(b"!") {
                tracing::warn!(error = %e, "Stop: feed hold not sent");
            }
            if let Err(e) = comm.send(b"?") {
                tracing::debug!(error = %e, "Stop: status request not sent");
            }
        }

        let communicator = communicator.clone();
        let console = console.clone();
        let started = std::time::Instant::now();
        glib::timeout_add_local(std::time::Duration::from_millis(50), move || {
            if !device_status::stop_is_current(token) {
                // The connection was replaced or closed: nothing to reset.
                on_done();
                return glib::ControlFlow::Break;
            }
            let state = device_status::get_status().state;
            let fresh = device_status::status_seq() > seq_at_hold;
            let stopped = fresh && device_status::machine_is_stopped(&state);
            let timed_out = started.elapsed() >= STOP_HOLD_TIMEOUT;
            if !stopped && !timed_out {
                return glib::ControlFlow::Continue;
            }
            if let Some(c) = console.as_ref() {
                if stopped {
                    c.append_log("> 0x18 (Stop: reset)\n");
                } else {
                    c.append_log(&format!(
                        "> 0x18 (Stop: reset; feed hold did not complete, state {state})\n"
                    ));
                }
            }
            if let Err(e) = communicator.lock().send(&[0x18]) {
                tracing::warn!(error = %e, "Stop: soft reset not sent");
            }
            device_status::end_stop(token);
            on_done();
            glib::ControlFlow::Break
        });
    }

    /// Whether the active machine's protocol uses a flow-control sender (Repetier).
    ///
    /// Such protocols have no GRBL realtime bytes (`!`, `~`, `0x18`, `?`), so the panel
    /// must not send them.
    pub(crate) fn is_flow_control_protocol() -> bool {
        let active_ct = device_status::get_active_controller_type();
        gcodekit5_communication::firmware::protocol_profile(active_ct.as_deref().unwrap_or(""))
            .sender
            == gcodekit5_communication::firmware::SenderKind::FlowControl
    }

    /// Streams `content` with the flow-control (Repetier) sender.
    ///
    /// The sender reports through text messages: lines starting with `>` are logged,
    /// `*NN%` updates the progress bar, and a "Completed" message ends the job.
    ///
    /// # Arguments
    /// * `content` - The prepared G-code program.
    fn start_flow_control_job(&self, content: &str) {
        let (sender, receiver) = RepetierSender::new(
            self.communicator.clone(),
            self.is_streaming.clone(),
            self.is_paused.clone(),
            self.waiting_for_ack.clone(),
        );
        sender.set_pen_mode(device_status::get_active_pen_mode());
        if let Some(vis) = self.visualizer.as_ref() {
            vis.begin_job(&sender.prepared_gcode(content));
        }
        let progress_sender = sender.clone();
        let sender: Rc<dyn Sender> = Rc::new(sender);
        *self.active_sender.borrow_mut() = Some(sender.clone());
        *self.job_start_time.lock() = Some(std::time::Instant::now());
        self.update_job_controls();
        sender.send_gcode(content);

        let view = self.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
            if let Some(vis) = view.visualizer.as_ref() {
                vis.set_job_progress(progress_sender.sent_lines());
            }
            while let Ok(message) = receiver.try_recv() {
                if message.starts_with('>') {
                    view.log(&message);
                    continue;
                }
                if let Some(percent) = message
                    .strip_prefix('*')
                    .and_then(|m| m.trim().trim_end_matches('%').parse::<f64>().ok())
                {
                    Self::update_progress(
                        &view.status_bar,
                        &view.job_start_time,
                        percent,
                        None,
                        None,
                        None,
                    );
                }
                if message.to_ascii_lowercase().contains("completed") {
                    if let Some(vis) = view.visualizer.as_ref() {
                        vis.set_job_progress(progress_sender.sent_lines());
                    }
                    view.finish_flow_control_job();
                    return glib::ControlFlow::Break;
                }
            }
            // Stopped (Stop/E-stop/disconnect): nothing more will arrive.
            if !*view.is_streaming.lock() && view.job_start_time.lock().is_none() {
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
    }

    /// Resets the panel after a flow-control job completes.
    fn finish_flow_control_job(&self) {
        *self.is_streaming.lock() = false;
        *self.is_paused.lock() = false;
        *self.job_start_time.lock() = None;
        if let Some(sb) = self.status_bar.as_ref() {
            sb.set_progress(0.0, "", "");
        }
        self.send_btn.set_sensitive(true);
        self.update_job_controls();
    }

    /// Updates the panel when a DirectSender job ends.
    ///
    /// # Arguments
    /// * `outcome` - How the job ended.
    fn finish_direct_job(&self, outcome: &JobOutcome) {
        *self.is_streaming.lock() = false;
        *self.is_paused.lock() = false;
        match outcome {
            JobOutcome::Completed => {
                // Buffered moves may still be executing; the job timer (and Stop/Pause)
                // end once the controller reports Idle.
                tracing::info!("Job completed");
                self.log(&t!("Job Completed"));
            }
            JobOutcome::Cancelled => {
                *self.job_start_time.lock() = None;
                self.log(&format!("{} {}", t!("Job stopped:"), t!("stopped by user")));
            }

            JobOutcome::Stopped(reason) => {
                self.log(&format!("[debug] Stopped reason crudo: {reason:?}"));
                if !reason.starts_with("error:") {
                    *self.job_start_time.lock() = None;
                }
                tracing::warn!(reason = %reason, "Job stopped");
                let mut text = format!(
                    "{} {}",
                    t!("Job stopped:"),
                    Self::decode_response_line(reason)
                );

                if let Some(line_ref) = self.last_sender_line.borrow().as_ref()
                    && let Ok(guard) = line_ref.lock()
                    && let Some((n, txt)) = guard.as_ref()
                {
                    text.push_str(&format!("\n  {} #{}: `{}`", t!("Failed line"), n, txt));
                }

                // 3) Detalle del decodificador GRBL: solo si `reason` contiene
                //    un número (error:33). Si el firmware manda texto, no aplica.
                let code = reason
                    .trim()
                    .strip_prefix("error:")
                    .or_else(|| reason.trim().strip_prefix("error: "))
                    .and_then(|rest| rest.split_whitespace().next())
                    .and_then(|s| s.parse::<u8>().ok());
                if let Some(code) = code {
                    text.push_str("\n\n");
                    text.push_str(&error_decoder::format_error_detailed(code));
                } else {
                    // Firmware manda texto, no código: al menos indica el tipo.
                    text.push_str(&format!(
                        "\n  (Sin código numérico GRBL; respuesta del firmware: `{}`)",
                        reason.trim()
                    ));
                }

                self.log(&text);
                self.show_controller_error(&text);
            }
        }
        if let Some(sb) = self.status_bar.as_ref() {
            sb.set_progress(0.0, "", "");
        }
        self.send_btn
            .set_sensitive(device_status::DEVICE_STATUS.read().is_connected);
        self.update_job_controls();
    }

    /// Returns the job content to stream after applying file-processing
    /// preferences, and prefixes `G90` if a failed quick probe left the
    /// controller in incremental mode.
    ///
    /// # Errors
    /// Returns a message when a prepared line is too long or an arc would
    /// exceed the segment limit.
    fn prepare_job_content(&self, content: String) -> Result<String, String> {
        let (preserve_comments, max_line_length, arc_segment_length) =
            match &self.settings_controller {
                Some(controller) => {
                    let p = controller.persistence.borrow();
                    let file = &p.config().file_processing;
                    (
                        file.preserve_comments,
                        file.max_line_length as usize,
                        file.arc_segment_length,
                    )
                }
                None => (true, 0, 0.5),
            };
        let content = prepare_program_with_arc_linearization(
            &content,
            preserve_comments,
            max_line_length,
            arc_segment_length > 0.0,
            f64::INFINITY,
            arc_segment_length,
        )?;
        Ok(
            if self.quick_probe.get() == QuickProbeState::NeedsAbsoluteRestore {
                self.quick_probe.set(QuickProbeState::Idle);
                self.log(&t!(
                    "Restoring absolute mode (G90) before the job (a probe failed)."
                ));
                format!("G90\n{content}")
            } else {
                content
            },
        )
    }
}
mod operations;
mod overrides;
