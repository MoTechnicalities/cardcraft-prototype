use std::{collections::HashMap, path::PathBuf};

use craft::behavior::{
    CancelReason, EditEvent, EditHistory, GestureId, Mixed, edit_history::Step as HistoryStep,
};
use craft::{
    menu::{ItemKind, LayoutOptions, MenuBarUi, MenuRole, Row, Target, from_items, layout},
    theme::ModeChoice,
    ui::{
        contract::Tracked,
        runtime::{
            env::RootEnv,
            frame::{FrameInput, FrameOutput},
        },
        shell::app::ShellApp,
    },
};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind,
    TextureHandle, Vec2,
};

use crate::{
    edit::StackEdit,
    model::{CardObject, ImageFit, SceneLayer, StackProject},
    storage::save_stack,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Mode {
    Author,
    Present,
}

struct ActiveGesture {
    id: GestureId,
    before: StackProject,
}

pub struct CardCraftApp {
    project: StackProject,
    saved_project: StackProject,
    history: EditHistory<StackProject>,
    current_card: String,
    selected_objects: Vec<String>,
    mode: Mode,
    dirty: bool,
    status: String,
    next_object_number: u32,
    next_gesture_id: GestureId,
    active_gesture: Option<ActiveGesture>,
    image_textures: HashMap<PathBuf, TextureHandle>,
}

impl CardCraftApp {
    pub fn new(project: StackProject) -> Self {
        let current_card = project.manifest.start_card.clone();
        let mode = if project.is_blank() {
            Mode::Author
        } else {
            Mode::Present
        };
        let status = match mode {
            Mode::Author => "Blank stack: authoring mode".to_owned(),
            Mode::Present => "Present mode: click a button to follow its link".to_owned(),
        };
        let history = EditHistory::new(&project);
        Self {
            saved_project: project.clone(),
            history,
            project,
            current_card,
            selected_objects: Vec::new(),
            mode,
            dirty: false,
            status,
            next_object_number: 1,
            next_gesture_id: GestureId::new(1),
            active_gesture: None,
            image_textures: HashMap::new(),
        }
    }

    fn save(&mut self) {
        match save_stack(&self.project) {
            Ok(()) => {
                self.saved_project = self.project.clone();
                self.dirty = false;
                self.status = "Saved deterministic TOML".to_owned();
            }
            Err(error) => {
                self.status = format!("Save failed: {error}");
            }
        }
    }

    fn add_text(&mut self) {
        let id = self.next_id("text");
        let index = self
            .project
            .card(&self.current_card)
            .map_or(0, |card| card.objects.len());
        let edit = StackEdit::InsertObject {
            card_id: self.current_card.clone(),
            index,
            object: CardObject::Text {
                id: id.clone(),
                x: 80.0,
                y: 80.0,
                width: 280.0,
                height: 80.0,
                text: "New text".to_owned(),
                size: 24.0,
                color: "#1f2937".to_owned(),
            },
        };
        if self.apply_edits(edit.label(), [edit]) {
            self.selected_objects = vec![id];
        }
    }

    fn add_rectangle(&mut self) {
        let id = self.next_id("rectangle");
        let index = self
            .project
            .card(&self.current_card)
            .map_or(0, |card| card.objects.len());
        let edit = StackEdit::InsertObject {
            card_id: self.current_card.clone(),
            index,
            object: CardObject::Rectangle {
                id: id.clone(),
                x: 100.0,
                y: 100.0,
                width: 220.0,
                height: 140.0,
                fill: "#e0f2fe".to_owned(),
                stroke: "#0284c7".to_owned(),
            },
        };
        if self.apply_edits(edit.label(), [edit]) {
            self.selected_objects = vec![id];
        }
    }

    fn add_button(&mut self) {
        let id = self.next_id("button");
        let target = self
            .project
            .manifest
            .cards
            .iter()
            .find(|entry| entry.id != self.current_card)
            .map_or_else(|| self.current_card.clone(), |entry| entry.id.clone());
        let index = self
            .project
            .card(&self.current_card)
            .map_or(0, |card| card.objects.len());
        let edit = StackEdit::InsertObject {
            card_id: self.current_card.clone(),
            index,
            object: CardObject::Button {
                id: id.clone(),
                x: 100.0,
                y: 300.0,
                width: 180.0,
                height: 56.0,
                label: "Go to card".to_owned(),
                target,
            },
        };
        if self.apply_edits(edit.label(), [edit]) {
            self.selected_objects = vec![id];
        }
    }

    fn delete_selected(&mut self) {
        if self.selected_objects.is_empty() {
            return;
        }
        let Some(card) = self.project.card(&self.current_card) else {
            return;
        };
        let mut edits = card
            .objects
            .iter()
            .enumerate()
            .filter(|(_, object)| self.is_selected(object.id()))
            .map(|(index, object)| StackEdit::RemoveObject {
                card_id: self.current_card.clone(),
                index,
                object: object.clone(),
            })
            .collect::<Vec<_>>();
        edits.reverse();
        if self.apply_edits("Delete Objects", edits) {
            self.selected_objects.clear();
        }
    }

    fn apply_edits(
        &mut self,
        label: &'static str,
        edits: impl IntoIterator<Item = StackEdit>,
    ) -> bool {
        let before = self.project.clone();
        let mut after = before.clone();
        for edit in edits {
            if let Err(error) = edit.apply(&mut after) {
                self.status = format!("Edit failed: {error}");
                return false;
            }
        }
        if before == after {
            return false;
        }
        self.history.record(&EditEvent::set(
            Mixed::Same(before),
            after.clone(),
            label.into(),
            None,
        ));
        self.project = after;
        self.update_dirty();
        self.status = label.to_owned();
        true
    }

    fn apply_gesture_edits(&mut self, edits: impl IntoIterator<Item = StackEdit>) -> bool {
        let mut candidate = self.project.clone();
        for edit in edits {
            if let Err(error) = edit.apply(&mut candidate) {
                self.cancel_gesture(CancelReason::Refused);
                self.status = format!("Edit failed: {error}");
                return false;
            }
        }
        let changed = candidate != self.project;
        self.project = candidate;
        self.update_dirty();
        changed
    }

    fn begin_gesture(&mut self, label: &'static str) {
        if self.active_gesture.is_some() {
            return;
        }
        let id = self.next_gesture_id;
        self.next_gesture_id = self.next_gesture_id.next();
        let before = self.project.clone();
        self.history.record(&EditEvent::begin(
            id,
            Mixed::Same(before.clone()),
            label.into(),
            None,
        ));
        self.active_gesture = Some(ActiveGesture { id, before });
    }

    fn commit_gesture(&mut self) {
        let Some(gesture) = self.active_gesture.take() else {
            return;
        };
        self.history.record(&EditEvent::commit(
            gesture.id,
            Mixed::Same(gesture.before),
            self.project.clone(),
        ));
        self.update_dirty();
    }

    fn cancel_gesture(&mut self, reason: CancelReason) {
        let Some(gesture) = self.active_gesture.take() else {
            return;
        };
        self.project = gesture.before.clone();
        self.history.record(&EditEvent::cancel(
            gesture.id,
            reason,
            Some(Mixed::Same(gesture.before)),
        ));
        self.update_dirty();
    }

    fn history_step(&mut self, step: HistoryStep) {
        if self.active_gesture.is_some() {
            self.cancel_gesture(CancelReason::UndoDuringGesture);
        }
        if self.history.step(&mut self.project, step) {
            self.selected_objects.retain(|id| {
                self.project
                    .card(&self.current_card)
                    .is_some_and(|card| card.objects.iter().any(|object| object.id() == id))
            });
            self.update_dirty();
            self.status = match step {
                HistoryStep::Undo => "Undid last edit",
                HistoryStep::Redo => "Redid last edit",
                _ => "Changed edit history",
            }
            .to_owned();
        }
    }

    fn update_dirty(&mut self) {
        self.dirty = self.project != self.saved_project;
    }

    fn is_selected(&self, id: &str) -> bool {
        self.selected_objects.iter().any(|selected| selected == id)
    }

    fn select_object(&mut self, id: &str, extend: bool) {
        if extend {
            if let Some(index) = self
                .selected_objects
                .iter()
                .position(|selected| selected == id)
            {
                self.selected_objects.remove(index);
            } else {
                self.selected_objects.push(id.to_owned());
            }
        } else if !self.is_selected(id) {
            self.selected_objects = vec![id.to_owned()];
        }
    }

    fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        if mode == Mode::Present {
            self.selected_objects.clear();
            self.status = "Present mode: click a button to follow its link".to_owned();
        } else {
            self.status = "Author mode: select and edit card objects".to_owned();
        }
    }

    fn move_selected(&mut self, delta: Vec2, gesture: bool) {
        let Some(card) = self.project.card(&self.current_card) else {
            return;
        };
        let canvas = self.project.manifest.canvas;
        let edits = card
            .objects
            .iter()
            .filter(|object| self.is_selected(object.id()))
            .filter_map(|before| {
                let mut after = before.clone();
                after.move_by(delta.x, delta.y, canvas);
                (after != *before).then(|| StackEdit::ReplaceObject {
                    card_id: self.current_card.clone(),
                    before: before.clone(),
                    after,
                })
            })
            .collect::<Vec<_>>();
        if gesture {
            self.apply_gesture_edits(edits);
        } else {
            self.apply_edits("Move Objects", edits);
        }
    }

    fn resize_object(&mut self, object_id: &str, delta: Vec2) {
        let Some(before) = self
            .project
            .card(&self.current_card)
            .and_then(|card| card.objects.iter().find(|object| object.id() == object_id))
            .cloned()
        else {
            return;
        };
        let mut after = before.clone();
        resize_by(&mut after, delta, self.project.manifest.canvas);
        self.apply_gesture_edits([StackEdit::ReplaceObject {
            card_id: self.current_card.clone(),
            before,
            after,
        }]);
    }

    fn handle_shortcuts(&mut self, context: &egui::Context) {
        if self.mode != Mode::Author || context.egui_wants_keyboard_input() {
            return;
        }
        let input = context.input(|input| input.clone());
        if input.key_pressed(egui::Key::Escape) && self.active_gesture.is_some() {
            self.cancel_gesture(CancelReason::Escape);
            return;
        }
        if input.modifiers.command && input.key_pressed(egui::Key::Z) {
            if input.modifiers.shift {
                self.history_step(HistoryStep::Redo);
            } else {
                self.history_step(HistoryStep::Undo);
            }
            return;
        }
        if input.modifiers.command && input.key_pressed(egui::Key::Y) {
            self.history_step(HistoryStep::Redo);
            return;
        }
        if input.modifiers.command && input.key_pressed(egui::Key::S) {
            self.save();
            return;
        }
        if input.key_pressed(egui::Key::Delete) || input.key_pressed(egui::Key::Backspace) {
            self.delete_selected();
            return;
        }
        let amount = if input.modifiers.shift { 10.0 } else { 1.0 };
        let delta = if input.key_pressed(egui::Key::ArrowLeft) {
            Vec2::new(-amount, 0.0)
        } else if input.key_pressed(egui::Key::ArrowRight) {
            Vec2::new(amount, 0.0)
        } else if input.key_pressed(egui::Key::ArrowUp) {
            Vec2::new(0.0, -amount)
        } else if input.key_pressed(egui::Key::ArrowDown) {
            Vec2::new(0.0, amount)
        } else {
            return;
        };
        self.move_selected(delta, false);
    }

    fn next_id(&mut self, prefix: &str) -> String {
        loop {
            let candidate = format!("{prefix}-{}", self.next_object_number);
            self.next_object_number += 1;
            let exists = self
                .project
                .cards
                .iter()
                .flat_map(|card| &card.objects)
                .any(|object| object.id() == candidate);
            if !exists {
                return candidate;
            }
        }
    }

    fn menu_bar(&mut self, root_ui: &mut egui::Ui) {
        let rows = [
            Row::new(&["File"], "file.save", "Save").enabled(self.dirty),
            Row::new(&["Edit"], "edit.undo", "Undo").enabled(self.history.can_undo()),
            Row::new(&["Edit"], "edit.redo", "Redo").enabled(self.history.can_redo()),
            Row::new(&["Edit"], "edit.delete", "Delete").enabled(!self.selected_objects.is_empty()),
            Row::new(&["Tools"], "mode.author", "Author Mode")
                .kind(ItemKind::Radio(self.mode == Mode::Author)),
            Row::new(&["Tools"], "mode.present", "Present Mode")
                .kind(ItemKind::Radio(self.mode == Mode::Present)),
            Row::new(&["Objects"], "object.add_text", "New Text")
                .enabled(self.mode == Mode::Author),
            Row::new(&["Objects"], "object.add_rectangle", "New Rectangle")
                .enabled(self.mode == Mode::Author),
            Row::new(&["Objects"], "object.add_button", "New Button")
                .enabled(self.mode == Mode::Author),
        ];
        let mut model = from_items(&["File", "Edit", "Tools", "Objects"], &rows);
        model.tag_menu("File", MenuRole::File);
        model.tag_menu("Edit", MenuRole::Edit);
        let laid_out = layout(&model, Target::current(), &LayoutOptions::new("CardCraft")).bar;
        let tracked = Tracked::new(laid_out);
        egui::Panel::top("menu-bar").show(root_ui, |ui| {
            MenuBarUi::new(&tracked).compact(true).show(ui);
        });
    }

    fn run_command(&mut self, command: &str) {
        match command {
            "file.save" => self.save(),
            "edit.undo" => self.history_step(HistoryStep::Undo),
            "edit.redo" => self.history_step(HistoryStep::Redo),
            "edit.delete" => self.delete_selected(),
            "mode.author" => self.set_mode(Mode::Author),
            "mode.present" => self.set_mode(Mode::Present),
            "object.add_text" => self.add_text(),
            "object.add_rectangle" => self.add_rectangle(),
            "object.add_button" => self.add_button(),
            _ => {}
        }
    }

    fn status_bar(&mut self, root_ui: &mut egui::Ui) {
        egui::Panel::bottom("status-bar").show(root_ui, |ui| {
            let mode = match self.mode {
                Mode::Author => "Author",
                Mode::Present => "Present",
            };
            let dirty = if self.dirty { " • unsaved" } else { "" };
            ui.horizontal(|ui| {
                ui.strong(mode);
                ui.separator();
                ui.label(format!("{}{}", self.status, dirty));
            });
        });
    }

    fn card_list(&mut self, root_ui: &mut egui::Ui) {
        egui::Panel::left("cards")
            .resizable(false)
            .default_size(190.0)
            .show(root_ui, |ui| {
                ui.heading(&self.project.manifest.title);
                ui.label("Cards");
                ui.separator();
                for card in &self.project.cards {
                    if ui
                        .selectable_label(self.current_card == card.id, &card.title)
                        .clicked()
                    {
                        self.current_card.clone_from(&card.id);
                        self.selected_objects.clear();
                    }
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.small(format!(
                        "{} × {} logical pixels",
                        self.project.manifest.canvas.width, self.project.manifest.canvas.height
                    ));
                    ui.small(self.project.root.display().to_string());
                });
            });
    }

    fn inspector(&mut self, root_ui: &mut egui::Ui) {
        if self.mode != Mode::Author {
            return;
        }
        egui::Panel::right("inspector")
            .resizable(false)
            .default_size(260.0)
            .show(root_ui, |ui| {
                ui.heading("Inspector");
                let [selected] = self.selected_objects.as_slice() else {
                    if self.selected_objects.is_empty() {
                        ui.label("Select an object on the card.");
                    } else {
                        ui.label(format!("{} objects selected", self.selected_objects.len()));
                    }
                    return;
                };
                let selected = selected.clone();
                let Some(before) = self
                    .project
                    .card(&self.current_card)
                    .and_then(|card| card.objects.iter().find(|object| object.id() == selected))
                    .cloned()
                else {
                    self.selected_objects.clear();
                    return;
                };
                let mut after = before.clone();
                let object = &mut after;
                let card_ids = self
                    .project
                    .cards
                    .iter()
                    .map(|card| card.id.clone())
                    .collect::<Vec<_>>();

                ui.monospace(object.id());
                ui.separator();
                let mut changed = edit_common_geometry(ui, object);
                ui.separator();
                match object {
                    CardObject::Text {
                        text, size, color, ..
                    } => {
                        changed |= ui.text_edit_multiline(text).changed();
                        changed |= ui
                            .add(egui::Slider::new(size, 10.0..=72.0).text("Text size"))
                            .changed();
                        ui.label("Text color");
                        changed |= ui.text_edit_singleline(color).changed();
                    }
                    CardObject::Rectangle { fill, stroke, .. } => {
                        ui.label("Fill");
                        changed |= ui.text_edit_singleline(fill).changed();
                        ui.label("Stroke");
                        changed |= ui.text_edit_singleline(stroke).changed();
                    }
                    CardObject::Button { label, target, .. } => {
                        ui.label("Label");
                        changed |= ui.text_edit_singleline(label).changed();
                        egui::ComboBox::from_label("Target card")
                            .selected_text(target.as_str())
                            .show_ui(ui, |ui| {
                                for card_id in &card_ids {
                                    changed |= ui
                                        .selectable_value(target, card_id.clone(), card_id)
                                        .changed();
                                }
                            });
                    }
                    CardObject::Image { asset, fit, .. } => {
                        ui.label("Stack-relative asset");
                        if ui.text_edit_singleline(asset).changed() {
                            self.image_textures.clear();
                            changed = true;
                        }
                        egui::ComboBox::from_label("Fit")
                            .selected_text(fit.as_str())
                            .show_ui(ui, |ui| {
                                changed |= ui
                                    .selectable_value(fit, ImageFit::Contain, "contain")
                                    .changed();
                                changed |=
                                    ui.selectable_value(fit, ImageFit::Cover, "cover").changed();
                                changed |= ui
                                    .selectable_value(fit, ImageFit::Stretch, "stretch")
                                    .changed();
                            });
                    }
                }
                if changed {
                    self.apply_edits(
                        "Edit Object",
                        [StackEdit::ReplaceObject {
                            card_id: self.current_card.clone(),
                            before,
                            after,
                        }],
                    );
                }
            });
    }

    fn canvas(&mut self, root_ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(root_ui, |ui| {
            let available = ui.available_rect_before_wrap();
            let canvas = self.project.manifest.canvas;
            let scale = (available.width() / canvas.width)
                .min(available.height() / canvas.height)
                .max(0.1);
            let size = Vec2::new(canvas.width * scale, canvas.height * scale);
            let origin = Pos2::new(
                available.center().x - size.x / 2.0,
                available.center().y - size.y / 2.0,
            );
            let canvas_rect = Rect::from_min_size(origin, size);
            ui.painter()
                .rect_filled(canvas_rect, CornerRadius::same(8), Color32::WHITE);
            ui.painter().rect_stroke(
                canvas_rect,
                CornerRadius::same(8),
                Stroke::new(1.0, Color32::from_gray(150)),
                StrokeKind::Outside,
            );

            if self.project.card(&self.current_card).is_none() {
                ui.painter().text(
                    canvas_rect.center(),
                    Align2::CENTER_CENTER,
                    "Card not found",
                    FontId::proportional(24.0),
                    Color32::RED,
                );
                return;
            }
            let Some(scene) = self.project.scene(&self.current_card) else {
                return;
            };
            let canvas_response = ui.interact(
                canvas_rect,
                ui.scope_id().with("card-canvas"),
                Sense::click(),
            );
            let mut object_clicked = false;
            for scene_object in scene.objects {
                let object = scene_object.object;
                let editable = self.mode == Mode::Author && scene_object.layer == SceneLayer::Card;
                let texture = if let CardObject::Image { asset, .. } = &object {
                    self.image_texture(ui.ctx(), asset)
                } else {
                    None
                };
                let response = paint_object(ui, &object, origin, scale, editable, texture.as_ref());
                let object_id = object.id().to_owned();

                if editable {
                    if response.clicked() {
                        object_clicked = true;
                        let extend = ui.input(|input| input.modifiers.shift);
                        self.select_object(&object_id, extend);
                    }
                    if response.drag_started() {
                        object_clicked = true;
                        let extend = ui.input(|input| input.modifiers.shift);
                        self.select_object(&object_id, extend);
                        self.begin_gesture("Move Objects");
                    }
                    if response.dragged() {
                        let delta = ui.input(|input| input.pointer.delta()) / scale;
                        self.move_selected(delta, true);
                    }
                    if response.drag_stopped() {
                        self.commit_gesture();
                    }
                    if self.is_selected(&object_id) {
                        let selection_rect = object_rect(&object, origin, scale);
                        ui.painter().rect_stroke(
                            selection_rect,
                            CornerRadius::same(5),
                            Stroke::new(2.0, Color32::from_rgb(37, 99, 235)),
                            StrokeKind::Outside,
                        );
                        if self.selected_objects.len() == 1 {
                            let handle_rect = Rect::from_center_size(
                                selection_rect.right_bottom(),
                                Vec2::splat(12.0),
                            );
                            ui.painter().rect_filled(
                                handle_rect,
                                CornerRadius::same(2),
                                Color32::from_rgb(37, 99, 235),
                            );
                            let resize_response = ui.interact(
                                handle_rect,
                                ui.scope_id().with(("resize", &object_id)),
                                Sense::drag(),
                            );
                            if resize_response.drag_started() {
                                self.begin_gesture("Resize Object");
                            }
                            if resize_response.dragged() {
                                let delta = ui.input(|input| input.pointer.delta()) / scale;
                                self.resize_object(&object_id, delta);
                            }
                            if resize_response.drag_stopped() {
                                self.commit_gesture();
                            }
                        }
                    }
                } else if self.mode == Mode::Present
                    && response.clicked()
                    && let CardObject::Button { target, .. } = &object
                {
                    self.current_card.clone_from(target);
                    self.selected_objects.clear();
                    break;
                }
            }
            if canvas_response.clicked() && !object_clicked {
                self.selected_objects.clear();
            }
        });
    }

    fn image_texture(&mut self, context: &egui::Context, asset: &str) -> Option<TextureHandle> {
        let path = self.project.root.join(asset);
        if let Some(texture) = self.image_textures.get(&path) {
            return Some(texture.clone());
        }
        let decoded = match image::open(&path) {
            Ok(decoded) => decoded.to_rgba8(),
            Err(error) => {
                self.status = format!("Image load failed for {asset}: {error}");
                return None;
            }
        };
        let size = [decoded.width() as usize, decoded.height() as usize];
        let color_image = egui::ColorImage::from_rgba_unmultiplied(size, decoded.as_raw());
        let texture = context.load_texture(
            path.display().to_string(),
            color_image,
            egui::TextureOptions::LINEAR,
        );
        self.image_textures.insert(path, texture.clone());
        Some(texture)
    }
}

impl ShellApp for CardCraftApp {
    fn frame_input(&mut self) -> FrameInput {
        FrameInput::new(RootEnv::new().mode(ModeChoice::Dark))
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        self.menu_bar(ui);
        self.status_bar(ui);
        self.card_list(ui);
        self.inspector(ui);
        self.canvas(ui);
        self.handle_shortcuts(ui.ctx());
    }

    fn output(&mut self, output: FrameOutput) {
        for fired in output.fired {
            self.run_command(&fired.command.id);
        }
    }
}

fn paint_object(
    ui: &mut egui::Ui,
    object: &CardObject,
    origin: Pos2,
    scale: f32,
    interactive: bool,
    texture: Option<&TextureHandle>,
) -> egui::Response {
    let rect = object_rect(object, origin, scale);
    let sense = if interactive || matches!(object, CardObject::Button { .. }) {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let response = ui.allocate_rect(rect, sense);

    match object {
        CardObject::Text {
            text, size, color, ..
        } => {
            ui.painter().text(
                rect.left_top(),
                Align2::LEFT_TOP,
                text,
                FontId::proportional(size * scale),
                parse_color(color, Color32::from_rgb(31, 41, 55)),
            );
        }
        CardObject::Rectangle { fill, stroke, .. } => {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(6),
                parse_color(fill, Color32::from_rgb(224, 242, 254)),
            );
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(6),
                Stroke::new(2.0, parse_color(stroke, Color32::from_rgb(2, 132, 199))),
                StrokeKind::Inside,
            );
        }
        CardObject::Button { label, .. } => {
            let fill = if response.hovered() {
                Color32::from_rgb(14, 116, 144)
            } else {
                Color32::from_rgb(8, 145, 178)
            };
            ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(18.0 * scale),
                Color32::WHITE,
            );
        }
        CardObject::Image { fit, .. } => {
            if let Some(texture) = texture {
                let (image_rect, uv) = image_layout(rect, texture.size_vec2(), *fit);
                ui.painter()
                    .image(texture.id(), image_rect, uv, Color32::WHITE);
            } else {
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::same(6),
                    Color32::from_rgb(254, 226, 226),
                );
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "Image unavailable",
                    FontId::proportional(16.0 * scale),
                    Color32::from_rgb(153, 27, 27),
                );
            }
        }
    }
    response
}

fn image_layout(rect: Rect, source_size: Vec2, fit: ImageFit) -> (Rect, Rect) {
    let full_uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    if source_size.x <= 0.0 || source_size.y <= 0.0 || fit == ImageFit::Stretch {
        return (rect, full_uv);
    }
    let source_aspect = source_size.x / source_size.y;
    let destination_aspect = rect.width() / rect.height();
    match fit {
        ImageFit::Contain => {
            let size = if source_aspect > destination_aspect {
                Vec2::new(rect.width(), rect.width() / source_aspect)
            } else {
                Vec2::new(rect.height() * source_aspect, rect.height())
            };
            (Rect::from_center_size(rect.center(), size), full_uv)
        }
        ImageFit::Cover if source_aspect > destination_aspect => {
            let visible = destination_aspect / source_aspect;
            let margin = (1.0 - visible) / 2.0;
            (
                rect,
                Rect::from_min_max(Pos2::new(margin, 0.0), Pos2::new(1.0 - margin, 1.0)),
            )
        }
        ImageFit::Cover => {
            let visible = source_aspect / destination_aspect;
            let margin = (1.0 - visible) / 2.0;
            (
                rect,
                Rect::from_min_max(Pos2::new(0.0, margin), Pos2::new(1.0, 1.0 - margin)),
            )
        }
        ImageFit::Stretch => (rect, full_uv),
    }
}

fn object_rect(object: &CardObject, origin: Pos2, scale: f32) -> Rect {
    let (x, y) = object.position();
    let (width, height) = object.size();
    Rect::from_min_size(
        origin + Vec2::new(x * scale, y * scale),
        Vec2::new(width * scale, height * scale),
    )
}

fn resize_by(object: &mut CardObject, delta: Vec2, canvas: crate::model::CanvasSize) {
    let (x, y) = object.position();
    let (width, height) = object.size();
    let width = (width + delta.x).clamp(1.0, (canvas.width - x).max(1.0));
    let height = (height + delta.y).clamp(1.0, (canvas.height - y).max(1.0));
    match object {
        CardObject::Text {
            width: object_width,
            height: object_height,
            ..
        }
        | CardObject::Rectangle {
            width: object_width,
            height: object_height,
            ..
        }
        | CardObject::Button {
            width: object_width,
            height: object_height,
            ..
        }
        | CardObject::Image {
            width: object_width,
            height: object_height,
            ..
        } => {
            *object_width = width;
            *object_height = height;
        }
    }
}

fn edit_common_geometry(ui: &mut egui::Ui, object: &mut CardObject) -> bool {
    let mut changed = false;
    let (x, y, width, height) = match object {
        CardObject::Text {
            x,
            y,
            width,
            height,
            ..
        }
        | CardObject::Rectangle {
            x,
            y,
            width,
            height,
            ..
        }
        | CardObject::Button {
            x,
            y,
            width,
            height,
            ..
        }
        | CardObject::Image {
            x,
            y,
            width,
            height,
            ..
        } => (x, y, width, height),
    };
    egui::Grid::new("geometry").num_columns(2).show(ui, |ui| {
        ui.label("X");
        changed |= ui.add(egui::DragValue::new(x).speed(1.0)).changed();
        ui.end_row();
        ui.label("Y");
        changed |= ui.add(egui::DragValue::new(y).speed(1.0)).changed();
        ui.end_row();
        ui.label("Width");
        changed |= ui
            .add(egui::DragValue::new(width).range(1.0..=4000.0))
            .changed();
        ui.end_row();
        ui.label("Height");
        changed |= ui
            .add(egui::DragValue::new(height).range(1.0..=4000.0))
            .changed();
        ui.end_row();
    });
    changed
}

fn parse_color(value: &str, fallback: Color32) -> Color32 {
    let value = value.strip_prefix('#').unwrap_or(value);
    if value.len() != 6 {
        return fallback;
    }
    let Ok(red) = u8::from_str_radix(&value[0..2], 16) else {
        return fallback;
    };
    let Ok(green) = u8::from_str_radix(&value[2..4], 16) else {
        return fallback;
    };
    let Ok(blue) = u8::from_str_radix(&value[4..6], 16) else {
        return fallback;
    };
    Color32::from_rgb(red, green, blue)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use craft::{
        behavior::edit_history::Step as HistoryStep, theme::ModeChoice, ui::shell::app::ShellApp,
    };
    use eframe::egui::Vec2;

    use crate::model::{CanvasSize, Card, CardObject, FileEntry, StackManifest, StackProject};

    use super::{CardCraftApp, Mode};

    #[test]
    fn nonblank_stack_opens_in_present_mode() {
        let mut project = project();
        project.cards[0].objects.push(CardObject::Text {
            id: "title".to_owned(),
            x: 10.0,
            y: 10.0,
            width: 100.0,
            height: 40.0,
            text: "Existing content".to_owned(),
            size: 20.0,
            color: "#000000".to_owned(),
        });

        assert_eq!(CardCraftApp::new(project).mode, Mode::Present);
    }

    #[test]
    fn blank_stack_opens_in_author_mode() {
        assert_eq!(CardCraftApp::new(project()).mode, Mode::Author);
    }

    #[test]
    fn craft_theme_matches_the_dark_application_chrome() {
        let mut app = CardCraftApp::new(project());

        assert_eq!(app.frame_input().root.mode, ModeChoice::Dark);
    }

    #[test]
    fn menu_commands_control_mode_and_object_creation() {
        let mut app = CardCraftApp::new(project());
        app.selected_objects.push("selection".to_owned());

        app.run_command("mode.present");
        assert_eq!(app.mode, Mode::Present);
        assert!(app.selected_objects.is_empty());

        app.run_command("mode.author");
        app.run_command("object.add_text");
        assert_eq!(app.mode, Mode::Author);
        assert_eq!(app.project.cards[0].objects.len(), 1);
        assert!(app.history.can_undo());
    }

    #[test]
    fn added_object_can_be_undone_and_redone() {
        let mut app = CardCraftApp::new(project());

        app.add_text();
        assert_eq!(app.project.cards[0].objects.len(), 1);
        assert!(app.history.can_undo());

        app.history_step(HistoryStep::Undo);
        assert!(app.project.cards[0].objects.is_empty());
        assert!(app.history.can_redo());

        app.history_step(HistoryStep::Redo);
        assert_eq!(app.project.cards[0].objects.len(), 1);
    }

    #[test]
    fn drag_updates_form_one_undo_step() {
        let mut app = CardCraftApp::new(project());
        app.project.cards[0].objects.push(CardObject::Text {
            id: "title".to_owned(),
            x: 10.0,
            y: 10.0,
            width: 100.0,
            height: 40.0,
            text: "Existing content".to_owned(),
            size: 20.0,
            color: "#000000".to_owned(),
        });
        app.saved_project = app.project.clone();
        app.history = craft::behavior::EditHistory::new(&app.project);
        app.selected_objects.push("title".to_owned());

        app.begin_gesture("Move Objects");
        app.move_selected(Vec2::new(5.0, 0.0), true);
        app.move_selected(Vec2::new(7.0, 0.0), true);
        app.commit_gesture();

        assert_eq!(app.project.cards[0].objects[0].position(), (22.0, 10.0));
        app.history_step(HistoryStep::Undo);
        assert_eq!(app.project.cards[0].objects[0].position(), (10.0, 10.0));
        assert!(!app.history.can_undo());
    }

    #[test]
    fn deleting_multiple_objects_is_atomic() {
        let mut app = CardCraftApp::new(project());
        app.project.cards[0].objects = vec![
            CardObject::Rectangle {
                id: "first".to_owned(),
                x: 10.0,
                y: 10.0,
                width: 40.0,
                height: 40.0,
                fill: "#ffffff".to_owned(),
                stroke: "#000000".to_owned(),
            },
            CardObject::Rectangle {
                id: "second".to_owned(),
                x: 60.0,
                y: 10.0,
                width: 40.0,
                height: 40.0,
                fill: "#ffffff".to_owned(),
                stroke: "#000000".to_owned(),
            },
        ];
        app.saved_project = app.project.clone();
        app.history = craft::behavior::EditHistory::new(&app.project);
        app.selected_objects = vec!["first".to_owned(), "second".to_owned()];

        app.delete_selected();
        assert!(app.project.cards[0].objects.is_empty());

        app.history_step(HistoryStep::Undo);
        assert_eq!(app.project.cards[0].objects.len(), 2);
        assert!(!app.history.can_undo());
    }

    fn project() -> StackProject {
        StackProject {
            root: PathBuf::from("demo"),
            manifest: StackManifest {
                format_version: 1,
                title: "Demo".to_owned(),
                start_card: "home".to_owned(),
                canvas: CanvasSize {
                    width: 960.0,
                    height: 600.0,
                },
                backgrounds: Vec::new(),
                cards: vec![FileEntry {
                    id: "home".to_owned(),
                    file: "cards/home.toml".to_owned(),
                }],
            },
            backgrounds: Vec::new(),
            cards: vec![Card {
                id: "home".to_owned(),
                title: "Home".to_owned(),
                background: None,
                objects: Vec::new(),
            }],
        }
    }
}
