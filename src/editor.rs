use crate::accessibility::key_step;
use crate::dsp::RANGE_MIN_DB;
use crate::presets::{current, KEPT, PRESETS};
use crate::update_check::{self, Notice, Updates};
use crate::user_presets::{Factory, PresetMenu};
use crate::{Column, GateParams, Mains, Mode, Shared, COLUMNS_PER_SECOND, HISTORY_COLUMNS};
use egui::{self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};
use nice_plug::{context::gui::GuiContext, editor::dpi::LogicalSize, prelude::*};
use nice_plug_egui::{
    create_egui_editor, resizable_window::ResizableWindow, EguiEditor, EguiEditorState,
    EguiNiceSettings, NiceEguiApp, RepaintNotifier,
};
use std::sync::atomic::Ordering;
use std::sync::Arc;

const BACKGROUND: Color32 = Color32::from_rgb(18, 22, 28);
const PANEL: Color32 = Color32::from_rgb(27, 34, 43);
const GRAPH: Color32 = Color32::from_rgb(13, 17, 23);
const GRID: Color32 = Color32::from_rgb(38, 46, 57);
const LABEL: Color32 = Color32::from_rgb(130, 142, 158);
const ACCENT: Color32 = Color32::from_rgb(72, 176, 235);
const INPUT: Color32 = Color32::from_rgb(92, 104, 120);
const ENVELOPE: Color32 = Color32::from_rgb(255, 196, 70);
const OPEN: Color32 = Color32::from_rgb(90, 200, 120);
const CLOSED: Color32 = Color32::from_rgb(232, 100, 88);
const THRESHOLD: Color32 = Color32::from_rgb(235, 120, 90);
/// The simple view's note about hidden controls that are changed.
const WARNING: Color32 = Color32::from_rgb(240, 130, 70);

/// The waveform's dB scale runs from this at the centre line to 0 dBFS at the edges.
const WAVE_FLOOR_DB: f32 = -60.0;
/// The gain envelope's scale runs from 0 dB at the top to this at the bottom.
const GAIN_FLOOR_DB: f32 = -60.0;
/// How many seconds the display shows across its width.
const SPAN_SECONDS: f32 = 5.0;
const SIDE_WIDTH: f32 = 150.0;

const WINDOW_SIZE: LogicalSize<f32> = LogicalSize::new(1000.0, 560.0);
const MIN_SIZE: LogicalSize<f32> = LogicalSize::new(800.0, 480.0);

pub type Editor = EguiEditor<GateEditor>;

pub fn default_state() -> Arc<EguiEditorState> {
    EguiEditorState::from_size(WINDOW_SIZE, 1.0)
}

pub fn create(
    editor_state: Arc<EguiEditorState>,
    params: Arc<GateParams>,
    shared: Arc<Shared>,
) -> Option<Editor> {
    create_egui_editor(
        editor_state,
        RepaintNotifier::new(),
        EguiNiceSettings::new().with_resize_hint(ResizeHint::resizable().with_min_logical_size(MIN_SIZE)),
        GateEditor {
            presets: PresetMenu::new(crate::GatePlugin::NAME, crate::GatePlugin::CLAP_ID, &KEPT, params.user_preset.clone()),
            params,
            shared,
            gui: None,
            columns: vec![Column::default(); HISTORY_COLUMNS],
            written: 0,
            paused: false,
            updates: Updates::new(),
        },
    )
}

pub struct GateEditor {
    params: Arc<GateParams>,
    shared: Arc<Shared>,
    /// Only set while the window is open.
    gui: Option<GuiContext>,
    /// A copy of the history, oldest first.
    columns: Vec<Column>,
    written: u64,
    paused: bool,
    /// The preset menu, with the user presets (ADR 0015).
    presets: PresetMenu,
    /// The opt-in update notice (ADR 0017).
    updates: Updates,
}

impl GateEditor {
    fn take_history(&mut self) {
        if self.paused {
            return;
        }
        let Ok(history) = self.shared.history.lock() else {
            return;
        };
        if history.written == self.written {
            return;
        }
        self.written = history.written;
        let (newer, older) = history.columns.split_at(history.next);
        self.columns[..older.len()].copy_from_slice(older);
        self.columns[older.len()..].copy_from_slice(newer);
    }
}

impl NiceEguiApp for GateEditor {
    fn build(
        &mut self,
        ctx: egui::Context,
        gui: GuiContext,
        _frame: &mut nice_plug_egui::Frame,
    ) -> Result<(), nice_plug_egui::baseview::HandlerError> {
        let mut style = (*ctx.global_style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = BACKGROUND;
        style.visuals.selection.bg_fill = ACCENT.gamma_multiply(0.6);
        ctx.set_global_style(style);
        self.gui = Some(gui);
        self.presets.refresh();
        self.updates.start();
        Ok(())
    }

    fn editor_closed(&mut self) {
        self.gui = None;
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut nice_plug_egui::Frame) {
        let Some(gui) = self.gui.clone() else {
            return;
        };
        let setter = &gui.param_setter();
        ui.ctx().request_repaint();
        self.take_history();
        let params = self.params.clone();
        let params = &*params;

        ResizableWindow::new("resize")
            .min_size(Vec2::new(MIN_SIZE.width, MIN_SIZE.height))
            .show(ui, |ui| {
                egui::Frame::default().inner_margin(10.0).show(ui, |ui| {
                    let advanced = params.advanced_view.load(Ordering::Relaxed);
                    if top_bar(ui, &gui, params, &mut self.paused, &mut self.presets, advanced) {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| switches(ui, setter, params));
                    }
                    ui.add_space(6.0);
                    let expander = params.mode.value() == Mode::Expander;
                    if advanced {
                        knob_row(
                            ui,
                            setter,
                            &[
                                (&params.threshold, "THRESHOLD", true),
                                (&params.hysteresis, "HYSTERESIS", !expander),
                                (&params.range, "RANGE", true),
                                (&params.ratio, "RATIO", expander),
                                (&params.lookahead, "LOOKAHEAD", true),
                            ],
                        );
                        ui.add_space(6.0);
                        knob_row(
                            ui,
                            setter,
                            &[
                                (&params.attack, "ATTACK", true),
                                (&params.hold, "HOLD", true),
                                (&params.release, "RELEASE", true),
                                (&params.sc_hpf, "SC HPF", true),
                                (&params.sc_lpf, "SC LPF", true),
                                (&params.link, "LINK", true),
                            ],
                        );
                    } else {
                        // One row of knobs, so the waveform gets the other row's height.
                        knob_row(
                            ui,
                            setter,
                            &[
                                (&params.threshold, "THRESHOLD", true),
                                (&params.range, "RANGE", true),
                                (&params.ratio, "RATIO", expander),
                                (&params.attack, "ATTACK", true),
                                (&params.release, "RELEASE", true),
                            ],
                        );
                    }
                    ui.add_space(8.0);

                    let full = ui.available_rect_before_wrap();
                    let side = Rect::from_min_max(Pos2::new(full.right() - SIDE_WIDTH, full.top()), full.max);
                    let graph = Rect::from_min_max(full.min, Pos2::new(side.left() - 10.0, full.bottom()));
                    if ui.allocate_rect(graph, Sense::click()).clicked_by(egui::PointerButton::Middle) {
                        self.paused = !self.paused;
                    }
                    waveform(ui, graph, params, &self.columns);
                    status(ui, side, params, &self.shared);
                    // The update menu (ADR 0017) sits at the foot of the side panel, where
                    // there is room for it at every window size.
                    let foot = Rect::from_min_max(Pos2::new(side.left(), side.bottom() - 28.0), side.max);
                    let layout = egui::Layout::centered_and_justified(egui::Direction::LeftToRight);
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(foot.shrink2(Vec2::new(20.0, 3.0))).layout(layout));
                    update_menu(&mut child, &mut self.updates);
                });
            });
    }
}

fn set<P: Param>(setter: &ParamSetter, param: &P, value: P::Plain) {
    setter.begin_set_parameter(param);
    setter.set_parameter(param, value);
    setter.end_set_parameter(param);
}

fn toggle(ui: &mut egui::Ui, setter: &ParamSetter, param: &BoolParam, label: &str, hover: &str) {
    let on = param.value();
    if ui.selectable_label(on, label).on_hover_text(hover).clicked() {
        set(setter, param, !on);
    }
}

/// Roughly how wide [`switches`] is, in points.
const SWITCHES_WIDTH: f32 = 450.0;

/// Draws the header, and returns whether the advanced view's switches didn't fit on it and
/// need a row of their own.
fn top_bar(
    ui: &mut egui::Ui,
    gui: &GuiContext,
    params: &GateParams,
    paused: &mut bool,
    presets: &mut PresetMenu,
    advanced: bool,
) -> bool {
    let setter = &gui.param_setter();
    let mut wrapped = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new("OPEN GATE").size(17.0).strong().color(Color32::from_gray(225)));
        ui.add_space(16.0);
        for (text, value, hover) in [
            ("SIMPLE", false, "The main controls only. The hidden ones keep working as set"),
            ("ADVANCED", true, "Every control: hysteresis, hold, lookahead, flip, stereo link and the sidechain"),
        ] {
            if ui
                .add_sized([84.0, 22.0], egui::Button::selectable(advanced == value, text))
                .on_hover_text(hover)
                .clicked()
            {
                params.advanced_view.store(value, Ordering::Relaxed);
            }
        }
        ui.separator();
        ui.label(RichText::new("PRESET").color(LABEL));
        let factory: Vec<Factory> =
            PRESETS.iter().map(|p| Factory { name: p.name, description: p.description }).collect();
        let selected = current(params).and_then(|c| PRESETS.iter().position(|p| p.name == c.name));
        if let Some(preset) = presets.ui(ui, params, gui, &factory, selected).and_then(|i| PRESETS.get(i)) {
            preset.apply(params, gui);
        }
        ui.separator();
        let mode = params.mode.value();
        for option in [Mode::Gate, Mode::Expander] {
            let name = Mode::variants()[option.to_index()];
            if ui.selectable_label(mode == option, name).clicked() {
                set(setter, &params.mode, option);
            }
        }
        // The advanced view's switches stay on this row when there's room for them.
        let inline = advanced && ui.available_width() >= SWITCHES_WIDTH + 80.0;
        if inline {
            ui.separator();
            switches(ui, setter, params);
        }
        wrapped = advanced && !inline;
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .selectable_label(*paused, if *paused { "▶ Resume" } else { "⏸ Pause" })
                .on_hover_text("Freezes the display. Middle-click the graph to do the same.")
                .clicked()
            {
                *paused = !*paused;
            }
            // In the simple view, name the hidden controls that are shaping the sound.
            let hidden = if advanced { Vec::new() } else { params.hidden_changes() };
            if !hidden.is_empty() {
                ui.add_space(8.0);
                let text = format!("Also set in Advanced: {}", hidden.join(", "));
                let label = egui::Label::new(RichText::new(text).size(12.0).color(WARNING)).truncate().sense(Sense::click());
                if ui
                    .add(label)
                    .on_hover_text("These controls are hidden here but still shape the sound. Click to show them")
                    .clicked()
                {
                    params.advanced_view.store(true, Ordering::Relaxed);
                }
            }
        });
    });
    wrapped
}

/// The advanced view's switches: Flip, and the sidechain's External and Listen.
fn switches(ui: &mut egui::Ui, setter: &ParamSetter, params: &GateParams) {
    toggle(
        ui,
        setter,
        &params.flip,
        "Flip",
        "Ducks instead: turns the signal down by the range while the key is above the threshold",
    );
    ui.separator();
    ui.label(RichText::new("Sidechain").color(LABEL));
    toggle(
        ui,
        setter,
        &params.external,
        "External",
        "Listens to the sidechain input instead of the track itself. Route a signal to the \
         plugin's sidechain input in the host.",
    );
    toggle(
        ui,
        setter,
        &params.listen,
        "🎧 Listen",
        "Plays the filtered key signal, to set the sidechain filters by ear",
    );
    ui.separator();
    ui.label(RichText::new("Hum").color(LABEL));
    let mains = params.sc_mains.value();
    for (value, label) in [(Mains::Off, "Off"), (Mains::Fifty, "50 Hz"), (Mains::Sixty, "60 Hz")] {
        let response = ui
            .selectable_label(mains == value, label)
            .on_hover_text("Keeps mains hum from holding the gate open. Filters only what the gate hears");
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, mains == value, format!("Mains hum filter {label}"))
        });
        if response.clicked() {
            set(setter, &params.sc_mains, value);
        }
    }
}

/// The update menu (ADR 0017): the notice when a newer release is out, and the opt-in
/// setting. The text says exactly what is sent. Nothing is downloaded or installed.
fn update_menu(ui: &mut egui::Ui, updates: &mut Updates) {
    let notice: Option<Notice> = updates.visible();
    // A new release changes the menu's words, not just its colour.
    let label = match &notice {
        Some(_) => RichText::new("New version").color(ENVELOPE).strong(),
        None => RichText::new("Updates"),
    };
    ui.menu_button(label, |ui| {
        ui.set_max_width(260.0);
        if let Some(n) = &notice {
            ui.label(format!("{} is out.", n.tag));
            if ui.button("Open release page").clicked() {
                update_check::open_release_page(&n.url);
            }
            if ui.button("Skip this version").clicked() {
                updates.skip(&n.tag);
            }
            if ui.button("Dismiss").clicked() {
                updates.dismiss();
            }
            ui.separator();
        }
        let mut on = updates.state.enabled;
        if ui.checkbox(&mut on, "Check for updates").changed() {
            updates.set_enabled(on);
        }
        ui.label(
            RichText::new(
                "Off by default. When on, at most once a day, it asks GitHub for the latest release. Sent: your \
                 IP address and this plugin's version. Nothing is downloaded or installed.",
            )
            .small(),
        );
    });
}

fn knob_row(ui: &mut egui::Ui, setter: &ParamSetter, knobs: &[(&FloatParam, &str, bool)]) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 58.0), Sense::hover());
    ui.painter().rect_filled(rect, 6.0, PANEL);
    let cell = rect.width() / knobs.len() as f32;
    for (i, &(param, label, enabled)) in knobs.iter().enumerate() {
        let area = Rect::from_min_size(
            Pos2::new(rect.left() + cell * i as f32 + 10.0, rect.top() + 7.0),
            Vec2::new(cell - 20.0, 44.0),
        );
        knob(ui, setter, param, label, area, enabled);
    }
}

/// A knob with its name and value beside it. Drag up and down to turn it (hold Shift for fine
/// steps), double-click to reset it. A disabled knob still turns, but is drawn dim.
fn knob(ui: &mut egui::Ui, setter: &ParamSetter, param: &FloatParam, label: &str, area: Rect, enabled: bool) {
    let knob_rect = Rect::from_min_size(area.min, Vec2::splat(area.height()));
    let id = ui.scope_id().with(label);
    let response = ui.interact(knob_rect, id, Sense::click_and_drag());

    let value_text = param.to_string();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, true, format!("{label}: {value_text}")));
    if response.clicked() || response.drag_started() {
        response.request_focus();
    }
    if response.has_focus() {
        // The arrows turn the knob, so they must not move the focus. Tab still does.
        ui.memory_mut(|m| {
            let filter = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
            m.set_focus_lock_filter(response.id, filter);
        });
        // Delete goes back to the default, as a double-click does.
        if ui.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace)) {
            set(setter, param, param.default_plain_value());
        }
        let step = key_step(ui);
        if step != 0.0 {
            // A stepped parameter would swallow a step smaller than its own, so take at
            // least one.
            let normalized = param.unmodulated_normalized_value();
            let mut next = (normalized + step).clamp(0.0, 1.0);
            if param.preview_plain(next) == param.unmodulated_plain_value() {
                next = if step > 0.0 { param.next_normalized_step(normalized, false) } else { param.previous_normalized_step(normalized, false) };
            }
            setter.begin_set_parameter(param);
            setter.set_parameter_normalized(param, next);
            setter.end_set_parameter(param);
        }
    }

    if response.double_clicked() {
        set(setter, param, param.default_plain_value());
    } else if response.drag_started() {
        setter.begin_set_parameter(param);
        let start = param.unmodulated_normalized_value();
        ui.data_mut(|d| d.insert_temp(id, start));
    } else if response.dragged() {
        // Accumulate the drag separately, since the parameter rounds to its step size.
        let fine = ui.input(|i| i.modifiers.shift);
        let delta = -response.drag_delta().y / if fine { 1000.0 } else { 200.0 };
        let normalized = ui.data_mut(|d| {
            let value = d.get_temp_mut_or(id, param.unmodulated_normalized_value());
            *value = (*value + delta).clamp(0.0, 1.0);
            *value
        });
        setter.set_parameter_normalized(param, normalized);
    }
    if response.drag_stopped() {
        setter.end_set_parameter(param);
    }

    let dim = |c: Color32| if enabled { c } else { c.gamma_multiply(0.35) };
    let painter = ui.painter();
    let center = knob_rect.center();
    let radius = knob_rect.width() / 2.0 - 3.0;
    let (start, sweep) = (0.75 * std::f32::consts::PI, 1.5 * std::f32::consts::PI);
    let arc = |from: f32, to: f32| -> Vec<Pos2> {
        (0..=32)
            .map(|i| {
                let a = start + sweep * (from + (to - from) * i as f32 / 32.0);
                center + Vec2::angled(a) * radius
            })
            .collect()
    };
    let value = param.unmodulated_normalized_value();
    painter.add(Shape::line(arc(0.0, 1.0), Stroke::new(4.0_f32, GRID)));
    painter.add(Shape::line(arc(0.0, value), Stroke::new(4.0_f32, dim(ACCENT))));
    let hovered = response.hovered() || response.dragged();
    painter.circle_filled(center, radius - 6.0, dim(Color32::from_gray(if hovered { 70 } else { 55 })));
    if response.has_focus() {
        painter.circle_stroke(center, radius + 2.5, Stroke::new(1.5, Color32::WHITE));
    }
    let angle = start + sweep * value;
    painter.line_segment(
        [center + Vec2::angled(angle) * (radius - 14.0), center + Vec2::angled(angle) * (radius - 7.0)],
        Stroke::new(3.0_f32, dim(Color32::WHITE)),
    );

    let text_x = knob_rect.right() + 8.0;
    painter.text(
        Pos2::new(text_x, area.center().y - 2.0),
        Align2::LEFT_BOTTOM,
        label,
        FontId::proportional(13.0),
        dim(Color32::from_gray(225)),
    );
    painter.text(
        Pos2::new(text_x, area.center().y + 2.0),
        Align2::LEFT_TOP,
        param.to_string(),
        FontId::proportional(13.0),
        dim(LABEL),
    );
}

/// How far from the centre line a level sits, from 0 at the floor to 1 at 0 dBFS.
fn wave_height(db: f32) -> f32 {
    ((db - WAVE_FLOOR_DB) / -WAVE_FLOOR_DB).clamp(0.0, 1.0)
}

fn db(gain: f32) -> f32 {
    if gain <= 0.0 {
        -200.0
    } else {
        20.0 * gain.log10()
    }
}

/// The scrolling waveform: input in grey, output over it, both on a dB scale mirrored about the
/// centre, with the thresholds across it and the gain envelope on its own scale.
fn waveform(ui: &mut egui::Ui, rect: Rect, params: &GateParams, columns: &[Column]) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, GRAPH);
    let plot = rect.shrink2(Vec2::new(38.0, 8.0));
    let mid = plot.center().y;
    let half = plot.height() / 2.0;

    // The level grid, mirrored.
    for level in [-48.0, -36.0, -24.0, -12.0, 0.0] {
        let h = wave_height(level) * half;
        for y in [mid - h, mid + h] {
            painter.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(1.0, GRID));
        }
        painter.text(
            Pos2::new(rect.left() + 4.0, mid - h),
            Align2::LEFT_CENTER,
            format!("{level:.0}"),
            FontId::proportional(11.0),
            LABEL,
        );
    }
    painter.line_segment([Pos2::new(plot.left(), mid), Pos2::new(plot.right(), mid)], Stroke::new(1.0, GRID));
    // The gain envelope's scale, on the right.
    for gain in [0.0, -20.0, -40.0, -60.0] {
        let y = plot.top() + gain / GAIN_FLOOR_DB * plot.height();
        painter.text(
            Pos2::new(rect.right() - 4.0, y),
            Align2::RIGHT_CENTER,
            format!("{gain:.0}"),
            FontId::proportional(11.0),
            ENVELOPE.gamma_multiply(0.7),
        );
    }

    let shown = ((SPAN_SECONDS * COLUMNS_PER_SECOND) as usize).min(columns.len());
    let recent = &columns[columns.len() - shown..];
    let dx = plot.width() / shown as f32;
    let x_of = |i: usize| plot.left() + (i as f32 + 0.5) * dx;

    // Where the gate was open, as a faint band along the bottom.
    for (i, column) in recent.iter().enumerate() {
        if column.open {
            let x = x_of(i);
            painter.line_segment(
                [Pos2::new(x, plot.bottom() + 2.0), Pos2::new(x, plot.bottom() + 6.0)],
                Stroke::new(dx.max(1.0), OPEN.gamma_multiply(0.6)),
            );
        }
    }

    let bar = |level: f32| wave_height(db(level)) * half;
    let width = dx.max(1.0);
    for (i, column) in recent.iter().enumerate() {
        let x = x_of(i);
        let h = bar(column.input);
        if h > 0.0 {
            painter.line_segment([Pos2::new(x, mid - h), Pos2::new(x, mid + h)], Stroke::new(width, INPUT));
        }
        let h = bar(column.output);
        if h > 0.0 {
            painter.line_segment([Pos2::new(x, mid - h), Pos2::new(x, mid + h)], Stroke::new(width, ACCENT));
        }
    }

    // The thresholds: open solid, close dashed (Gate mode only).
    let threshold = params.threshold.value();
    let mut lines = vec![(threshold, false)];
    if params.mode.value() == Mode::Gate && params.hysteresis.value() > 0.0 {
        lines.push((threshold - params.hysteresis.value(), true));
    }
    for (level, dashed) in lines {
        let h = wave_height(level) * half;
        for y in [mid - h, mid + h] {
            let a = Pos2::new(plot.left(), y);
            let b = Pos2::new(plot.right(), y);
            if dashed {
                painter.extend(Shape::dashed_line(&[a, b], Stroke::new(1.0, THRESHOLD), 6.0, 4.0));
            } else {
                painter.line_segment([a, b], Stroke::new(1.5, THRESHOLD));
            }
        }
        // The open label sits above its line and the close label below, so they don't collide.
        let (y, align) = if dashed { (mid - h + 2.0, Align2::LEFT_TOP) } else { (mid - h - 2.0, Align2::LEFT_BOTTOM) };
        let text = if dashed { format!("close {level:.1} dB") } else { format!("open {level:.1} dB") };
        let galley = painter.layout_no_wrap(text, FontId::proportional(11.0), THRESHOLD);
        let label = align.anchor_size(Pos2::new(plot.left() + 4.0, y), galley.size());
        painter.rect_filled(label.expand(2.0), 2.0, GRAPH.gamma_multiply(0.85));
        painter.galley(label.min, galley, THRESHOLD);
    }

    // The gain envelope.
    let points: Vec<Pos2> = recent
        .iter()
        .enumerate()
        .map(|(i, column)| {
            let g = column.gain_db.clamp(GAIN_FLOOR_DB, 0.0);
            Pos2::new(x_of(i), plot.top() + g / GAIN_FLOOR_DB * plot.height())
        })
        .collect();
    painter.add(Shape::line(points, Stroke::new(1.5, ENVELOPE)));
}

/// The open/closed light, the gain now, and the latency.
fn status(ui: &mut egui::Ui, rect: Rect, params: &GateParams, shared: &Shared) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, PANEL);
    let open = shared.open.load(Ordering::Relaxed);
    let gain = shared.gain_db.load(Ordering::Relaxed);
    let center = Pos2::new(rect.center().x, rect.top() + 56.0);
    let closed = if params.mode.value() == Mode::Expander { "EXPANDING" } else { "CLOSED" };
    let (color, text) = if open { (OPEN, "OPEN") } else { (CLOSED, closed) };
    ui.interact(rect, ui.scope_id().with("status"), Sense::hover()).widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Label, true, format!("Gate {}, gain {gain:.0} dB", text.to_lowercase()))
    });
    painter.circle_filled(center, 34.0, color.gamma_multiply(0.25));
    painter.circle_filled(center, 26.0, color);
    painter.text(
        Pos2::new(center.x, center.y + 44.0),
        Align2::CENTER_TOP,
        text,
        FontId::proportional(18.0),
        color,
    );

    // The gain as a bar going down from 0 dB.
    let meter = Rect::from_min_max(
        Pos2::new(rect.center().x - 10.0, rect.top() + 140.0),
        Pos2::new(rect.center().x + 10.0, rect.bottom() - 96.0),
    );
    if meter.height() > 20.0 {
        painter.rect_filled(meter, 2.0, GRAPH);
        let depth = (gain.clamp(GAIN_FLOOR_DB, 0.0) / GAIN_FLOOR_DB) * meter.height();
        painter.rect_filled(
            Rect::from_min_max(meter.min, Pos2::new(meter.right(), meter.top() + depth)),
            2.0,
            ENVELOPE,
        );
        painter.text(
            Pos2::new(meter.right() + 6.0, meter.top()),
            Align2::LEFT_TOP,
            "0",
            FontId::proportional(11.0),
            LABEL,
        );
        painter.text(
            Pos2::new(meter.right() + 6.0, meter.bottom()),
            Align2::LEFT_BOTTOM,
            format!("{GAIN_FLOOR_DB:.0}"),
            FontId::proportional(11.0),
            LABEL,
        );
    }
    let gain_text = if gain <= RANGE_MIN_DB { "-inf dB".to_owned() } else { format!("{gain:.1} dB") };
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 78.0),
        Align2::CENTER_CENTER,
        format!("Gain {gain_text}"),
        FontId::proportional(13.0),
        Color32::from_gray(225),
    );
    let latency = shared.latency.load(Ordering::Relaxed);
    let ms = latency as f32 / shared.sample_rate.load(Ordering::Relaxed) * 1000.0;
    let source = if params.external.value() { "Key: sidechain" } else { "Key: input" };
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 58.0),
        Align2::CENTER_CENTER,
        source,
        FontId::proportional(12.0),
        LABEL,
    );
    painter.text(
        Pos2::new(rect.center().x, rect.bottom() - 40.0),
        Align2::CENTER_CENTER,
        format!("Latency {ms:.1} ms ({latency} smp)"),
        FontId::proportional(12.0),
        LABEL,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accessibility::{contrast, delta_e, simulate};

    fn rgb(c: Color32) -> [u8; 3] {
        [c.r(), c.g(), c.b()]
    }

    /// WCAG AA for text (ADR 0021).
    #[test]
    fn text_colours_reach_4_5_to_1() {
        for bg in [BACKGROUND, PANEL, GRAPH] {
            for text in [LABEL, ACCENT, ENVELOPE, OPEN, CLOSED, THRESHOLD, WARNING] {
                let ratio = contrast(rgb(text), rgb(bg));
                assert!(ratio >= 4.5, "{text:?} on {bg:?} is {ratio:.2}");
            }
        }
    }

    /// WCAG AA for graphics.
    #[test]
    fn the_waveform_reaches_3_to_1_against_the_graph() {
        for mark in [INPUT, ACCENT, ENVELOPE, THRESHOLD] {
            let ratio = contrast(rgb(mark), rgb(GRAPH));
            assert!(ratio >= 3.0, "{mark:?} is {ratio:.2}");
        }
    }

    /// The pairs that share the graph or swap in one place stay apart with every kind of
    /// colour vision.
    #[test]
    fn colour_pairs_stay_apart_for_colour_blind_users() {
        for kind in ["protan", "deutan", "tritan"] {
            for (a, b) in [(OPEN, CLOSED), (INPUT, ACCENT), (ENVELOPE, ACCENT), (ENVELOPE, THRESHOLD)] {
                let difference = delta_e(simulate(rgb(a), kind), simulate(rgb(b), kind));
                assert!(difference > 10.0, "{kind}: {a:?} and {b:?} are {difference:.1} apart");
            }
        }
    }
}
