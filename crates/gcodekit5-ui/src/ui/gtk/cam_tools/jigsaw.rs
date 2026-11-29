//! Jigsaw Puzzle Generator Tool

use crate::ui::gtk::file_dialog::FileDialogHelpers;
use gtk4::prelude::*;
use gtk4::{Align, Box, Button, Entry, Label, Orientation, ScrolledWindow, Stack};
use libadwaita::prelude::*;
use libadwaita::{ActionRow, PreferencesGroup};
use std::cell::Cell;
use std::fs;
use std::rc::Rc;

use super::CamToolsView;
use super::common::{create_dimension_row, write_preset_file};
use crate::t;
use crate::ui::gtk::help_browser;
use gcodekit5_camtools::jigsaw_puzzle::{JigsawPuzzleMaker, PuzzleParameters};
use gcodekit5_core::units;
use gcodekit5_settings::SettingsController;

struct JigsawWidgets {
    width: Entry,
    height: Entry,
    pieces_across: Entry,
    pieces_down: Entry,
    seed: Entry,
    tab_size: Entry,
    jitter: Entry,
    corner_radius: Entry,
}

pub struct JigsawTool {
    content: Box,
}

impl JigsawTool {
    pub fn new(
        _stack: &Stack,
        settings: Rc<SettingsController>,
        designer_view: Option<Rc<crate::ui::gtk::designer::DesignerView>>,
    ) -> Self {
        let content_box = Box::new(Orientation::Vertical, 0);
        content_box.set_margin_start(12);
        content_box.set_margin_end(12);

        let header = Box::new(Orientation::Horizontal, 12);
        header.set_margin_top(12);
        header.set_margin_bottom(12);

        let title = Label::builder()
            .label(t!("Jigsaw Puzzle Generator"))
            .css_classes(vec!["title-2"])
            .hexpand(true)
            .halign(Align::Start)
            .build();

        header.append(&title);
        header.append(&help_browser::make_help_button("jigsaw_puzzle"));
        content_box.append(&header);

        // Área de scroll con los parámetros
        let scroll_content = Box::new(Orientation::Vertical, 12);
        let scrolled = ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vexpand(true)
            .child(&scroll_content)
            .build();

        // Widgets
        let (width_row, width, width_unit) = create_dimension_row(&t!("Width:"), 200.0, &settings);
        let (height_row, height, height_unit) =
            create_dimension_row(&t!("Height:"), 150.0, &settings);
        let pieces_across = Entry::builder()
            .text("4")
            .valign(Align::Center)
            .width_chars(6) // Ancho mínimo compacto (6 caracteres)
            .max_width_chars(10)
            .build();
        let pieces_down = Entry::builder().text("3").valign(Align::Center).build();

        let seed = Entry::builder().text("42").valign(Align::Center).build();
        let tab_size = Entry::builder().text("20").valign(Align::Center).build();
        let jitter = Entry::builder().text("4").valign(Align::Center).build();
        let (corner_radius_row, corner_radius, corner_radius_unit) =
            create_dimension_row(&t!("Corner Radius:"), 2.0, &settings);

        // Groups
        let dim_group = PreferencesGroup::builder()
            .title(t!("Puzzle Dimensions"))
            .build();
        dim_group.add(&width_row);
        dim_group.add(&height_row);
        dim_group.add(&corner_radius_row);
        scroll_content.append(&dim_group);

        let grid_group = PreferencesGroup::builder()
            .title(t!("Grid Configuration"))
            .build();
        grid_group.add(&Self::create_row(&t!("Pieces Across:"), &pieces_across));
        grid_group.add(&Self::create_row(&t!("Pieces Down:"), &pieces_down));
        scroll_content.append(&grid_group);

        let param_group = PreferencesGroup::builder()
            .title(t!("Puzzle Parameters"))
            .build();
        param_group.add(&Self::create_row(&t!("Tab Size (%):"), &tab_size));
        param_group.add(&Self::create_row(&t!("Jitter (%):"), &jitter));

        let seed_row = ActionRow::builder().title(t!("Random Seed:")).build();
        let seed_box = Box::new(Orientation::Horizontal, 6);
        seed_box.append(&seed);
        let rand_btn = Button::builder()
            .icon_name("media-playlist-shuffle-symbolic")
            .build();
        seed_box.append(&rand_btn);
        seed_row.add_suffix(&seed_box);
        param_group.add(&seed_row);

        scroll_content.append(&param_group);
        content_box.append(&scrolled);

        // Actions (sin botón Cancel porque ya no hay navegación atrás)
        let action_box = Box::new(Orientation::Horizontal, 12);
        action_box.set_margin_top(12);
        action_box.set_margin_bottom(12);
        action_box.set_halign(Align::End);

        let load_btn = Button::with_label(&t!("Load"));
        let save_btn = Button::with_label(&t!("Save"));
        let generate_btn = Button::with_label(&t!("Generate"));
        generate_btn.add_css_class("suggested-action");
        action_box.append(&load_btn);
        action_box.append(&save_btn);
        action_box.append(&generate_btn);

        content_box.append(&action_box);

        let widgets = Rc::new(JigsawWidgets {
            width,
            height,
            pieces_across,
            pieces_down,
            seed,
            tab_size,
            jitter,
            corner_radius,
        });

        // Unit update listener
        {
            let w = widgets.clone();
            let width_unit = width_unit.clone();
            let height_unit = height_unit.clone();
            let corner_radius_unit = corner_radius_unit.clone();

            let last_system = Rc::new(Cell::new(
                settings.persistence.borrow().config().ui.measurement_system,
            ));

            settings.on_setting_changed(move |key, value| {
                if key == "measurement_system" {
                    let Ok(new_system) = value.parse::<units::MeasurementSystem>() else {
                        return;
                    };
                    let old_system = last_system.get();

                    if new_system != old_system {
                        let unit_label = units::get_unit_label(new_system);

                        let update_entry = |entry: &Entry, label: &Label| {
                            if let Ok(val_mm) = units::parse_length(&entry.text(), old_system) {
                                entry.set_text(&units::format_length(val_mm, new_system));
                            }
                            label.set_text(unit_label);
                        };

                        update_entry(&w.width, &width_unit);
                        update_entry(&w.height, &height_unit);
                        update_entry(&w.corner_radius, &corner_radius_unit);

                        last_system.set(new_system);
                    }
                }
            });
        }

        // Connect Generate
        let w_gen = widgets.clone();
        let designer_view_clone_for_new = designer_view.clone();
        let settings_gen = settings.clone();
        generate_btn.connect_clicked(move |_| {
            let params = Self::collect_params(&w_gen, &settings_gen);

            let progress_window = gtk4::Window::builder()
            .title(t!("Generating Puzzle"))
            .modal(true)
            .default_width(400)
            .default_height(150)
            .resizable(false)
            .build();

            let vbox = Box::new(Orientation::Vertical, 12);
            vbox.set_margin_top(24);
            vbox.set_margin_bottom(24);
            vbox.set_margin_start(24);
            vbox.set_margin_end(24);

            let status_label = Label::new(Some(&t!("Generating puzzle pieces...")));
            vbox.append(&status_label);

            let progress_bar = gtk4::ProgressBar::new();
            progress_bar.set_show_text(true);
            progress_bar.set_fraction(0.0);
            vbox.append(&progress_bar);

            let button_box = Box::new(Orientation::Horizontal, 6);
            button_box.set_halign(Align::End);
            let cancel_button = Button::with_label(&t!("Cancel"));
            button_box.append(&cancel_button);
            vbox.append(&button_box);

            progress_window.set_child(Some(&vbox));
            progress_window.present();

            let progress_window_clone = progress_window.clone();
            let progress_bar_clone = progress_bar.clone();

            let (result_tx, result_rx) =
            std::sync::mpsc::channel::<Result<Vec<Vec<(f64, f64)>>, String>>();
            let (cancel_tx, cancel_rx) = std::sync::mpsc::channel();

            let cancel_tx_clone = cancel_tx.clone();
            let cancelled = Rc::new(Cell::new(false));
            {
                let cancelled = cancelled.clone();
                progress_window.connect_close_request(move |_| {
                    cancelled.set(true);
                    glib::Propagation::Proceed
                });
            }
            {
                let progress_window = progress_window.clone();
                cancel_button.connect_clicked(move |_| {
                    let _ = cancel_tx_clone.send(());
                    progress_window.close();
                });
            }

            let _designer_view_thread = designer_view_clone_for_new.clone();

            std::thread::spawn(move || {
                let result = (|| -> Result<Vec<Vec<(f64, f64)>>, String> {
                    if cancel_rx.try_recv().is_ok() {
                        return Err(t!("Cancelled by user"));
                    }
                    let mut maker = JigsawPuzzleMaker::new(params)?;
                    maker.generate()?;
                    let paths = maker.paths_as_f64();
                    Ok(paths)
                })();

                let _ = result_tx.send(result);
            });

            let mut progress = 0.0;
            let designer_view_clone = designer_view_clone_for_new.clone();
            let cancelled_poll = cancelled.clone();

            glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
                if cancelled_poll.get() {
                    return glib::ControlFlow::Break;
                }
                if let Ok(result) = result_rx.try_recv() {
                    progress_window_clone.close();

                    match result {
                        Ok(paths) => {
                            if let Some(designer_rc) = designer_view_clone.as_ref() {
                                if let Ok(mut state) = designer_rc.canvas.state.try_borrow_mut() {
                                    let total = paths.len();
                                    let mut added_ids: Vec<u64> = Vec::new();
                                    for (i, p) in paths.iter().enumerate() {
                                        let vertices: Vec<gcodekit5_designer::model::Point> = p
                                        .iter()
                                        .map(|(x, y)| {
                                            gcodekit5_designer::model::Point::new(*x, *y)
                                        })
                                        .collect();
                                        let closed = i + 1 == total;
                                        let path_shape =
                                        gcodekit5_designer::model::DesignPath::from_points(
                                            &vertices, closed,
                                        );
                                        let id = state.add_shape_with_undo(
                                            gcodekit5_designer::model::Shape::Path(path_shape),
                                        );
                                        added_ids.push(id);
                                    }
                                    if added_ids.len() > 1 {
                                        let group_id = state.canvas.generate_id();
                                        let group_cmd =
                                        gcodekit5_designer::commands::DesignerCommand::GroupShapes(
                                            gcodekit5_designer::commands::GroupShapes {
                                                ids: added_ids.clone(),                                                                                                   group_id,
                                            },
                                        );
                                        state.push_command(group_cmd);
                                    }
                                }
                                designer_rc.canvas.notify_model_changed();
                                if let Some(parent) = designer_rc.widget.parent()
                                    && let Ok(parent_stack) = parent.downcast::<gtk4::Stack>()
                                    {
                                        parent_stack.set_visible_child_name("designer");
                                    }

                            }
                        }
                        Err(e) => {
                            CamToolsView::show_error_dialog(
                                &t!("Puzzle Generation Failed"),
                                &format!("{}: {}", t!("Failed to generate puzzle"), e),
                            );
                        }
                    }
                    glib::ControlFlow::Break
                } else {
                    progress += 0.05;
                    if progress > 0.95 {
                        progress = 0.95;
                    }
                    progress_bar_clone.set_fraction(progress);
                    progress_bar_clone.set_text(Some(&format!("{:.0}%", progress * 100.0)));
                    glib::ControlFlow::Continue
                }
            });
        });

        // Seed Randomizer
        let s_gen = widgets.clone();
        rand_btn.connect_clicked(move |_| {
            let now = std::time::SystemTime::now();
            let seed = now
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .subsec_nanos();
            let new_seed = seed % 100000;
            s_gen.seed.set_text(&new_seed.to_string());
        });

        // Save
        let w_save = widgets.clone();
        let settings_save = settings.clone();
        save_btn.connect_clicked(move |_| {
            let params = Self::collect_params(&w_save, &settings_save);
            Self::save_params(&params);
        });

        // Load
        let w_load = widgets.clone();
        let settings_load = settings.clone();
        load_btn.connect_clicked(move |_| {
            Self::load_params(&w_load, &settings_load);
        });
        Self {
            content: content_box,
        }
    }

    pub fn widget(&self) -> &Box {
        &self.content
    }

    fn create_row(title: &str, widget: &impl IsA<gtk4::Widget>) -> ActionRow {
        let row = ActionRow::builder().title(title).build();
        row.add_suffix(widget);
        row
    }

    fn collect_params(w: &JigsawWidgets, settings: &Rc<SettingsController>) -> PuzzleParameters {
        let system = settings.persistence.borrow().config().ui.measurement_system;
        PuzzleParameters {
            width: units::parse_length(&w.width.text(), system).unwrap_or(200.0),
            height: units::parse_length(&w.height.text(), system).unwrap_or(150.0),
            pieces_across: w.pieces_across.text().parse().unwrap_or(4),
            pieces_down: w.pieces_down.text().parse().unwrap_or(3),
            seed: w.seed.text().parse::<u32>().unwrap_or(42), // Handles empty or invalid
            tab_size_percent: w.tab_size.text().parse().unwrap_or(20.0),
            jitter_percent: w.jitter.text().parse().unwrap_or(4.0),
            corner_radius: units::parse_length(&w.corner_radius.text(), system).unwrap_or(2.0),
        }
    }

    fn save_params(params: &PuzzleParameters) {
        let dialog = crate::ui::gtk::file_dialog::new_file_dialog("Save Puzzle Parameters");

        dialog.set_initial_name(Some("puzzle_params.json"));

        let params_clone = params.clone();
        dialog.pick_save(None::<&gtk4::Window>, move |file| {
            if let Some(path) = file.path() {
                match serde_json::to_string_pretty(&params_clone) {
                    Ok(json) => write_preset_file(&path, &json),
                    Err(e) => CamToolsView::show_error_dialog(&t!("Save Error"), &format!("{}", e)),
                }
            }
        });
    }

    fn load_params(w: &Rc<JigsawWidgets>, settings: &Rc<SettingsController>) {
        let dialog = crate::ui::gtk::file_dialog::new_file_dialog("Load Puzzle Parameters");

        let w_clone = w.clone();
        let settings_clone = settings.clone();
        dialog.pick_open(None::<&gtk4::Window>, move |file| {
            if let Some(path) = file.path() {
                let loaded = fs::read_to_string(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|content| {
                        serde_json::from_str::<PuzzleParameters>(&content)
                            .map_err(|e| e.to_string())
                    });
                match loaded {
                    Ok(params) => Self::apply_params(&w_clone, &params, &settings_clone),
                    Err(e) => {
                        tracing::warn!(
                           path = %path.display(),
                           error = %e,
                           "Failed to load parameters"
                        );
                        CamToolsView::show_error_dialog(
                            &t!("Load Error"),
                            &format!("{}: {}", path.display(), e),
                        );
                    }
                }
            }
        });
    }

    fn apply_params(w: &JigsawWidgets, p: &PuzzleParameters, settings: &Rc<SettingsController>) {
        let system = settings.persistence.borrow().config().ui.measurement_system;
        w.width.set_text(&units::format_length(p.width, system));
        w.height.set_text(&units::format_length(p.height, system));
        w.pieces_across.set_text(&p.pieces_across.to_string());
        w.pieces_down.set_text(&p.pieces_down.to_string());
        w.seed.set_text(&p.seed.to_string());
        w.tab_size.set_text(&p.tab_size_percent.to_string());
        w.jitter.set_text(&p.jitter_percent.to_string());
        w.corner_radius
            .set_text(&units::format_length(p.corner_radius, system));
    }
}

// Bitmap Engraving Tool
