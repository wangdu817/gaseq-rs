#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
#[path = "../../shared/model.rs"]
mod model;
mod sweep;

use eframe::egui::{self, Align, Color32, FontFamily, Key, Layout, RichText, TextEdit};
use egui_extras::{Column, TableBuilder};
use model::{Case, IDS, LABELS, PROPS, ResultTp, Species};
use serde_json::json;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Equilibrium,
    Sweep,
    Species,
}
type Solution = Option<(u64, Receiver<Result<ResultTp, String>>)>;
type FrameRounds = Vec<Vec<f64>>;

struct Bench {
    start: Instant,
    last: Instant,
    next_solve: Instant,
    rounds: FrameRounds,
    complete: bool,
}

struct App {
    page: Page,
    filter: String,
    temp: String,
    pressure: String,
    amounts: [String; 4],
    previous: Option<[String; 4]>,
    status: String,
    result: Option<ResultTp>,
    revision: u64,
    pending: Solution,
    details: bool,
    light: bool,
    log: bool,
    composing: bool,
    paste: bool,
    paste_text: String,
    staged: Option<[f64; 4]>,
    paste_status: String,
    species: Vec<Species>,
    sweep: Vec<[f64; 3]>,
    evidence: bool,
    ready: bool,
    started: Instant,
    bench: Option<Bench>,
    edit_snapshot: Option<(egui::Id, String)>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, started: Instant) -> Self {
        let args = std::env::args().collect::<Vec<_>>();
        let bench = args.iter().any(|a| a == "--bench");
        let light = args.iter().any(|a| a == "--light");
        set_theme(&cc.egui_ctx, light);
        let mut fonts = egui::FontDefinitions::default();
        if let Some(windows) = std::env::var_os("WINDIR") {
            let system_fonts = std::path::PathBuf::from(windows).join("Fonts");
            for (family_name, file) in [("Symbols", "seguisym.ttf"), ("YaHei", "msyh.ttc")] {
                if let Ok(data) = std::fs::read(system_fonts.join(file)) {
                    fonts
                        .font_data
                        .insert(family_name.into(), egui::FontData::from_owned(data).into());
                    for family in [FontFamily::Proportional, FontFamily::Monospace] {
                        fonts
                            .families
                            .entry(family)
                            .or_default()
                            .push(family_name.into());
                    }
                }
            }
        }
        cc.egui_ctx.set_fonts(fonts);
        let case = Case::default();
        let now = Instant::now();
        let page = if args.iter().any(|a| a == "--sweep") {
            Page::Sweep
        } else if args.iter().any(|a| a == "--species") {
            Page::Species
        } else {
            Page::Equilibrium
        };
        Self {
            page,
            filter: String::new(),
            temp: case.temperature.to_string(),
            pressure: case.pressure.to_string(),
            amounts: case.amounts.map(|v| v.to_string()),
            previous: None,
            status: "Ready".into(),
            result: None,
            revision: 0,
            pending: None,
            details: false,
            light,
            log: page == Page::Sweep,
            composing: false,
            paste: false,
            paste_text: String::new(),
            staged: None,
            paste_status: String::new(),
            species: model::species(),
            sweep: model::sweep(),
            evidence: args.iter().any(|a| a == "--evidence"),
            ready: false,
            started,
            bench: bench.then(|| Bench {
                start: now,
                last: now,
                next_solve: now,
                rounds: vec![vec![]],
                complete: false,
            }),
            edit_snapshot: None,
        }
    }

    fn case(&self) -> Result<Case, String> {
        let mut amounts = [0.; 4];
        for (i, field) in self.amounts.iter().enumerate() {
            amounts[i] = model::number(field)?;
        }
        let temperature = model::number(&self.temp)?;
        let pressure = model::number(&self.pressure)?;
        let total = amounts.iter().sum::<f64>();
        if !(200.0..=6000.0).contains(&temperature)
            || pressure <= 0.0
            || amounts.iter().any(|v| *v < 0.)
            || !total.is_finite()
            || total <= 0.0
        {
            return Err(
                "Require 200–6000 K, positive pressure and finite positive feed total".into(),
            );
        }
        Ok(Case {
            temperature,
            pressure,
            amounts,
        })
    }

    fn invalidate(&mut self) {
        self.revision += 1;
        self.result = None;
        self.status = "Edited".into();
    }

    fn compute(&mut self, ctx: &egui::Context) {
        if self.pending.is_some() || self.composing || self.paste {
            return;
        }
        match self.case() {
            Err(error) => self.status = error,
            Ok(case) => {
                let (sender, receiver) = mpsc::channel();
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    let _ = sender.send(model::solve(case));
                    ctx.request_repaint();
                });
                self.pending = Some((self.revision, receiver));
                self.status = "Solving TP…".into();
            }
        }
    }

    fn poll(&mut self) {
        let Some((revision, receiver)) = &self.pending else {
            return;
        };
        let revision = *revision;
        let result = match receiver.try_recv() {
            Ok(answer) => answer,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("TP worker disconnected".into()),
        };
        self.pending = None;
        if revision != self.revision {
            return;
        }
        match result {
            Ok(answer) => {
                self.status = format!("Solved · Cantera {}", answer.version);
                self.result = Some(answer);
            }
            Err(error) => self.status = error,
        }
    }

    fn top(&mut self, ctx: &egui::Context) {
        let mut edited = false;
        egui::TopBottomPanel::top("toolbars").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Gaseq");
                ui.add_space(14.);
                ui.label("Filter species");
                let response = ui.add(
                    TextEdit::singleline(&mut self.filter)
                        .desired_width(230.)
                        .hint_text("Raw ID or chemical label"),
                );
                if response.changed() && !self.filter.is_empty() && !self.composing {
                    self.page = Page::Species;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .button(if self.light {
                            "Dark theme"
                        } else {
                            "Light theme"
                        })
                        .clicked()
                    {
                        self.light = !self.light;
                        set_theme(ctx, self.light);
                    }
                    if ui.button("Details").clicked() {
                        self.details = !self.details;
                    }
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                for (page, label) in [
                    (Page::Equilibrium, "Equilibrium"),
                    (Page::Sweep, "Sweep"),
                    (Page::Species, "Species"),
                ] {
                    ui.selectable_value(&mut self.page, page, label);
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.strong("TP · Equilibrium");
                let phi = self
                    .case()
                    .ok()
                    .filter(|c| c.amounts[0] > 0. && c.amounts[1] > 0.)
                    .map(|c| format!("Φ auto {:.3}", c.amounts[0] / (2. * c.amounts[1])))
                    .unwrap_or_else(|| "Φ —".into());
                ui.label(phi);
                ui.label("Temperature (K)");
                edited |= edit(
                    ui,
                    &mut self.temp,
                    &mut self.edit_snapshot,
                    80.,
                    self.composing,
                );
                ui.label("Pressure (Pa)");
                edited |= edit(
                    ui,
                    &mut self.pressure,
                    &mut self.edit_snapshot,
                    88.,
                    self.composing,
                );
                ui.label(&self.status);
            });
        });
        if edited {
            self.invalidate();
        }
    }

    fn equilibrium(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut edited = false;
        let table_width = ((ui.available_width() - 148.) / 2.).max(145.);
        let top = (ui.available_height() - 337.).max(154.);
        ui.horizontal_top(|ui| {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(table_width);
                    ui.set_height(top);
                    ui.heading("Reactants");
                    ui.label("Amount (kmol)");
                    for (i, label) in LABELS.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add_sized([112., 24.], egui::Label::new(*label));
                            edited |= edit(
                                ui,
                                &mut self.amounts[i],
                                &mut self.edit_snapshot,
                                110.,
                                self.composing,
                            );
                        });
                    }
                });
            });
            ui.vertical(|ui| {
                ui.set_width(98.);
                ui.add_space(27.);
                if ui
                    .add_enabled(self.pending.is_none(), egui::Button::new("Compute  F10"))
                    .clicked()
                {
                    self.compute(ctx);
                }
                if ui.button("Paste TSV").clicked() {
                    self.paste = true;
                    self.paste_text.clear();
                    self.paste_status.clear();
                    self.staged = None;
                }
                if ui
                    .add_enabled(self.previous.is_some(), egui::Button::new("Undo"))
                    .clicked()
                {
                    if let Some(old) = self.previous.take() {
                        self.amounts = old;
                        edited = true;
                    }
                }
                if ui.button("Copy TSV").clicked() {
                    match self.case() {
                        Ok(case) => {
                            ctx.copy_text(model::encode(
                                IDS.into_iter().map(str::to_owned).zip(case.amounts),
                            ));
                            self.status = "TSV copied".into();
                        }
                        Err(error) => self.status = error,
                    }
                }
            });
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(table_width);
                    ui.set_height(top);
                    ui.heading("Products");
                    ui.label("Amount (kmol)");
                    for (i, label) in LABELS.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add_sized([112., 24.], egui::Label::new(*label));
                            show_num(ui, self.result.as_ref().map(|p| p.product_amounts[i]));
                        });
                    }
                });
            });
        });
        if edited {
            self.invalidate();
        }
        ui.add_space(4.);
        let width = (ui.available_width() - 22.) / 3.;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            TableBuilder::new(ui)
                .id_salt("properties")
                .striped(true)
                .vscroll(false)
                .columns(Column::exact(width), 3)
                .header(25., |mut row| {
                    for label in ["Reactants", "Property", "Products"] {
                        row.col(|ui| {
                            ui.strong(label);
                        });
                    }
                })
                .body(|mut body| {
                    for (i, prop) in PROPS.iter().enumerate() {
                        body.row(23., |mut row| {
                            row.col(|ui| {
                                show_num(ui, self.result.as_ref().map(|p| p.reactants[i]))
                            });
                            row.col(|ui| {
                                ui.label(*prop);
                            });
                            row.col(|ui| show_num(ui, self.result.as_ref().map(|p| p.products[i])));
                        });
                    }
                });
        });
    }

    fn species_ui(&self, ui: &mut egui::Ui, offset: Option<f32>) {
        let filter = self.filter.to_lowercase();
        let selected: Vec<_> = self
            .species
            .iter()
            .filter(|row| {
                row.raw_name.to_lowercase().contains(&filter)
                    || row.label.to_lowercase().contains(&filter)
            })
            .collect();
        ui.horizontal(|ui| {
            ui.heading("Species");
            ui.strong("SAMPLE");
            ui.label(format!("{} / 500 rows", selected.len()));
        });
        let height = ui_height(ui);
        let mut table = TableBuilder::new(ui)
            .id_salt("species")
            .striped(true)
            .column(Column::remainder())
            .column(Column::remainder())
            .max_scroll_height(height);
        if let Some(offset) = offset {
            table = table.vertical_scroll_offset(offset);
        }
        table
            .header(26., |mut row| {
                row.col(|ui| {
                    ui.strong("Chemical label");
                });
                row.col(|ui| {
                    ui.strong("Raw ID");
                });
            })
            .body(|body| {
                body.rows(24., selected.len(), |mut row| {
                    let item = selected[row.index()];
                    row.col(|ui| {
                        ui.label(&item.label);
                    });
                    row.col(|ui| {
                        ui.monospace(&item.raw_name);
                    });
                });
            });
    }

    fn sweep_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Sweep");
            ui.strong("SAMPLE");
            ui.checkbox(&mut self.log, "Log Y axes");
            for (label, png) in [("Export SVG", false), ("Export PNG", true)] {
                if ui.button(label).clicked() {
                    self.status = match sweep::export(&self.sweep, self.log, &model::output(), png)
                    {
                        Ok(()) => format!("Exported to {}", model::output().display()),
                        Err(error) => error.to_string(),
                    };
                }
            }
            if self.log {
                ui.label(format!(
                    "{} nonpositive points omitted",
                    self.sweep
                        .iter()
                        .map(|p| p[1..].iter().filter(|&&v| v <= 0.).count())
                        .sum::<usize>()
                ));
            }
        });
        if let Some(i) = sweep::show(ui, &self.sweep, self.log) {
            let point = self.sweep[i];
            ui.monospace(format!(
                "Point {i}  |  T {:.8} K  |  X_OH {:.8e}",
                point[1], point[2]
            ));
        } else {
            ui.label("Move the pointer over the plot to inspect raw values.");
        }
    }

    fn paste_ui(&mut self, ctx: &egui::Context) {
        if !self.paste {
            return;
        }
        let modal = egui::Modal::new(egui::Id::new("paste-dialog")).show(ctx, |ui| {
            ui.heading("Paste reactants");
            if ui
                .add(
                    TextEdit::multiline(&mut self.paste_text)
                        .hint_text("raw_name [TAB] amount_kmol")
                        .desired_rows(6)
                        .desired_width(370.),
                )
                .changed()
            {
                self.staged = None;
                self.paste_status.clear();
            }
            ui.label(&self.paste_status);
            ui.horizontal(|ui| {
                if ui.button("Preview").clicked() {
                    let preview = self
                        .case()
                        .and_then(|case| model::preview(&self.paste_text, case.amounts));
                    match preview {
                        Ok(values) => {
                            self.staged = Some(values);
                            self.paste_status = IDS
                                .into_iter()
                                .zip(values)
                                .map(|(k, v)| format!("{k}  {v} kmol"))
                                .collect::<Vec<_>>()
                                .join("\n");
                        }
                        Err(error) => {
                            self.staged = None;
                            self.paste_status = error;
                        }
                    }
                }
                if ui
                    .add_enabled(self.staged.is_some(), egui::Button::new("Apply"))
                    .clicked()
                {
                    if let Some(values) = self.staged.take() {
                        self.previous = Some(self.amounts.clone());
                        self.amounts = values.map(|v| v.to_string());
                        self.invalidate();
                        self.paste = false;
                    }
                }
                if ui.button("Cancel").clicked() {
                    self.paste = false;
                }
            });
        });
        if modal.should_close() && !self.composing {
            self.paste = false;
        }
    }

    fn benchmark(&mut self, ctx: &egui::Context) -> Option<f32> {
        let Some(bench) = self.bench.as_mut().filter(|b| !b.complete) else {
            return None;
        };
        let now = Instant::now();
        let elapsed = (now - bench.start).as_secs_f32();
        let offset = 11_600. - (11_600. - (elapsed * 1100.) % 23_200.).abs();
        if elapsed < 30.0 {
            bench
                .rounds
                .last_mut()
                .unwrap()
                .push((now - bench.last).as_secs_f64() * 1000.);
            bench.last = now;
        } else if bench.rounds.len() < 3 {
            bench.rounds.push(vec![]);
            bench.start = now;
            bench.last = now;
        } else {
            bench.complete = true;
            let view = ctx.input(|i| i.screen_rect().size());
            let record = json!({"rounds":bench.rounds,"viewport":[view.x,view.y],
                "dpr":ctx.pixels_per_point(),"method":"egui update interval; scripted scroll; TP every 250 ms"});
            if let Err(error) =
                std::fs::write(model::output().join("egui_frames.json"), record.to_string())
            {
                self.status = error.to_string();
            }
        }
        if now >= bench.next_solve {
            bench.next_solve = now + Duration::from_millis(250);
            self.compute(ctx);
        }
        self.page = Page::Species;
        ctx.request_repaint();
        Some(offset)
    }
}

fn ui_height(ui: &egui::Ui) -> f32 {
    (ui.available_height() - 5.).max(80.)
}

fn edit(
    ui: &mut egui::Ui,
    text: &mut String,
    snapshot: &mut Option<(egui::Id, String)>,
    width: f32,
    composing: bool,
) -> bool {
    let previous = text.clone();
    let response = ui.add(
        TextEdit::singleline(text)
            .font(egui::TextStyle::Monospace)
            .horizontal_align(Align::RIGHT)
            .desired_width(width),
    );
    if response.gained_focus() {
        *snapshot = Some((response.id, previous));
    }
    if !composing
        && (response.has_focus() || response.lost_focus())
        && ui.input(|i| i.key_pressed(Key::Escape))
    {
        if let Some((id, old)) = snapshot.as_ref().filter(|(id, _)| *id == response.id) {
            *text = old.clone();
            ui.memory_mut(|mem| mem.surrender_focus(*id));
            return true;
        }
    }
    response.changed()
}

fn show_num(ui: &mut egui::Ui, value: Option<f64>) {
    match value {
        Some(value) => {
            let s = format!("{value:.4e}");
            let (whole, rest) = s.split_once('.').unwrap_or((s.as_str(), ""));
            ui.label(RichText::new(format!("{whole:>2}.{rest:<8}")).monospace());
        }
        None => {
            ui.label("—");
        }
    }
}

fn set_theme(ctx: &egui::Context, light: bool) {
    let mut visuals = if light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    };
    visuals.panel_fill = if light {
        Color32::from_rgb(234, 240, 247)
    } else {
        Color32::from_rgb(23, 27, 35)
    };
    visuals.extreme_bg_color = if light {
        Color32::from_rgb(252, 253, 255)
    } else {
        Color32::from_rgb(32, 38, 49)
    };
    visuals.override_text_color = Some(if light {
        Color32::from_rgb(26, 38, 54)
    } else {
        Color32::from_rgb(229, 236, 246)
    });
    let theme = if light {
        egui::Theme::Light
    } else {
        egui::Theme::Dark
    };
    ctx.set_theme(theme);
    ctx.set_visuals_of(theme, visuals);
    ctx.style_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8., 4.);
        style.spacing.interact_size.y = 25.;
    });
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.input(|i| {
            for event in &i.events {
                if let egui::Event::Ime(event) = event {
                    self.composing =
                        matches!(event, egui::ImeEvent::Enabled | egui::ImeEvent::Preedit(_));
                }
            }
        });
        self.poll();
        if self.evidence && !self.ready && self.pending.is_none() && self.result.is_none() {
            self.compute(ctx);
        }
        if self.evidence && !self.ready {
            if let Some(result) = &self.result {
                self.ready = true;
                let dir = model::output();
                let view = ctx.input(|i| i.screen_rect().size());
                let exports = [false, true].map(|png| {
                    sweep::export(&self.sweep, true, &dir, png)
                        .map_err(|err| err.to_string())
                        .err()
                });
                let entry = json!({"ready_ms":self.started.elapsed().as_secs_f64()*1000.,
                    "viewport":[view.x,view.y],"dpr":ctx.pixels_per_point(),
                    "result":result,"export_errors":exports});
                if let Err(error) = std::fs::write(dir.join("egui_gui.json"), entry.to_string()) {
                    self.status = error.to_string();
                }
            }
        }
        let scroll = self.benchmark(ctx);
        self.top(ctx);
        if self.details {
            egui::SidePanel::right("detail")
                .default_width(205.)
                .show(ctx, |ui| {
                    ui.heading("Case details");
                    ui.label("Cantera 3.2.0 · smoke-gas");
                    ui.label("Ideal gas · equilibrium · transport disabled");
                    ui.label("Available feed IDs: H2, O2, H2O, AR.");
                    if let Some(result) = &self.result {
                        ui.label(format!("Δn elements {:.3e} kmol", result.residual_kmol));
                        ui.label(format!("Catalog {}", result.catalog_hash));
                    }
                    ui.label("TSV uses UTF-8, CRLF and reversible name escapes.");
                });
        }
        egui::CentralPanel::default().show(ctx, |ui| match self.page {
            Page::Equilibrium => self.equilibrium(ui, ctx),
            Page::Species => self.species_ui(ui, scroll),
            Page::Sweep => self.sweep_ui(ui),
        });
        self.paste_ui(ctx);
        if !self.composing
            && !self.paste
            && ctx.input(|i| {
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Key {
                            key: Key::F10,
                            pressed: true,
                            repeat: false,
                            ..
                        }
                    )
                })
            })
        {
            self.compute(ctx);
        }
    }
}

fn main() {
    let started = Instant::now();
    let window = egui::ViewportBuilder::default()
        .with_inner_size([1280., 800.])
        .with_min_inner_size([780., 670.]);
    let config = eframe::NativeOptions {
        viewport: window,
        ..Default::default()
    };
    if let Err(error) = eframe::run_native(
        "Gaseq W2 • egui",
        config,
        Box::new(|cc| Ok(Box::new(App::new(cc, started)))),
    ) {
        let _ = std::fs::write(
            model::output().join("egui_start_error.log"),
            error.to_string(),
        );
        std::process::exit(1);
    }
}
