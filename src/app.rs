use std::{collections::HashMap, path::PathBuf};

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind,
    TextureHandle, Vec2,
};

use crate::{
    model::{CardObject, ImageFit, SceneLayer, StackProject},
    storage::save_stack,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Mode {
    Author,
    Present,
}

pub struct CardCraftApp {
    project: StackProject,
    current_card: String,
    selected_object: Option<String>,
    mode: Mode,
    dirty: bool,
    status: String,
    next_object_number: u32,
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
        Self {
            project,
            current_card,
            selected_object: None,
            mode,
            dirty: false,
            status,
            next_object_number: 1,
            image_textures: HashMap::new(),
        }
    }

    fn save(&mut self) {
        match save_stack(&self.project) {
            Ok(()) => {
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
        if let Some(card) = self.project.card_mut(&self.current_card) {
            card.objects.push(CardObject::Text {
                id: id.clone(),
                x: 80.0,
                y: 80.0,
                width: 280.0,
                height: 80.0,
                text: "New text".to_owned(),
                size: 24.0,
                color: "#1f2937".to_owned(),
            });
            self.selected_object = Some(id);
            self.dirty = true;
        }
    }

    fn add_rectangle(&mut self) {
        let id = self.next_id("rectangle");
        if let Some(card) = self.project.card_mut(&self.current_card) {
            card.objects.push(CardObject::Rectangle {
                id: id.clone(),
                x: 100.0,
                y: 100.0,
                width: 220.0,
                height: 140.0,
                fill: "#e0f2fe".to_owned(),
                stroke: "#0284c7".to_owned(),
            });
            self.selected_object = Some(id);
            self.dirty = true;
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
        if let Some(card) = self.project.card_mut(&self.current_card) {
            card.objects.push(CardObject::Button {
                id: id.clone(),
                x: 100.0,
                y: 300.0,
                width: 180.0,
                height: 56.0,
                label: "Go to card".to_owned(),
                target,
            });
            self.selected_object = Some(id);
            self.dirty = true;
        }
    }

    fn delete_selected(&mut self) {
        let Some(selected) = self.selected_object.take() else {
            return;
        };
        if let Some(card) = self.project.card_mut(&self.current_card) {
            let original_len = card.objects.len();
            card.objects.retain(|object| object.id() != selected);
            self.dirty |= card.objects.len() != original_len;
        }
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

    fn toolbar(&mut self, root_ui: &mut egui::Ui) {
        egui::Panel::top("toolbar").show(root_ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("CardCraft");
                ui.separator();
                ui.selectable_value(&mut self.mode, Mode::Author, "Author");
                ui.selectable_value(&mut self.mode, Mode::Present, "Present");
                ui.separator();
                if ui.button("Save").clicked() {
                    self.save();
                }
                if self.mode == Mode::Author {
                    if ui.button("+ Text").clicked() {
                        self.add_text();
                    }
                    if ui.button("+ Rectangle").clicked() {
                        self.add_rectangle();
                    }
                    if ui.button("+ Button").clicked() {
                        self.add_button();
                    }
                    if ui
                        .add_enabled(self.selected_object.is_some(), egui::Button::new("Delete"))
                        .clicked()
                    {
                        self.delete_selected();
                    }
                }
                ui.separator();
                let dirty = if self.dirty { " • unsaved" } else { "" };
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
                        self.selected_object = None;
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
                let Some(selected) = self.selected_object.clone() else {
                    ui.label("Select an object on the card.");
                    return;
                };
                let card_ids = self
                    .project
                    .cards
                    .iter()
                    .map(|card| card.id.clone())
                    .collect::<Vec<_>>();
                let Some(card) = self.project.card_mut(&self.current_card) else {
                    return;
                };
                let Some(object) = card
                    .objects
                    .iter_mut()
                    .find(|object| object.id() == selected)
                else {
                    self.selected_object = None;
                    return;
                };

                ui.monospace(object.id());
                ui.separator();
                let changed = edit_common_geometry(ui, object);
                self.dirty |= changed;
                ui.separator();
                match object {
                    CardObject::Text {
                        text, size, color, ..
                    } => {
                        self.dirty |= ui.text_edit_multiline(text).changed();
                        self.dirty |= ui
                            .add(egui::Slider::new(size, 10.0..=72.0).text("Text size"))
                            .changed();
                        ui.label("Text color");
                        self.dirty |= ui.text_edit_singleline(color).changed();
                    }
                    CardObject::Rectangle { fill, stroke, .. } => {
                        ui.label("Fill");
                        self.dirty |= ui.text_edit_singleline(fill).changed();
                        ui.label("Stroke");
                        self.dirty |= ui.text_edit_singleline(stroke).changed();
                    }
                    CardObject::Button { label, target, .. } => {
                        ui.label("Label");
                        self.dirty |= ui.text_edit_singleline(label).changed();
                        egui::ComboBox::from_label("Target card")
                            .selected_text(target.as_str())
                            .show_ui(ui, |ui| {
                                for card_id in &card_ids {
                                    self.dirty |= ui
                                        .selectable_value(target, card_id.clone(), card_id)
                                        .changed();
                                }
                            });
                    }
                    CardObject::Image { asset, fit, .. } => {
                        ui.label("Stack-relative asset");
                        if ui.text_edit_singleline(asset).changed() {
                            self.image_textures.clear();
                            self.dirty = true;
                        }
                        egui::ComboBox::from_label("Fit")
                            .selected_text(fit.as_str())
                            .show_ui(ui, |ui| {
                                self.dirty |= ui
                                    .selectable_value(fit, ImageFit::Contain, "contain")
                                    .changed();
                                self.dirty |=
                                    ui.selectable_value(fit, ImageFit::Cover, "cover").changed();
                                self.dirty |= ui
                                    .selectable_value(fit, ImageFit::Stretch, "stretch")
                                    .changed();
                            });
                    }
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

            let Some(card_index) = self
                .project
                .cards
                .iter()
                .position(|card| card.id == self.current_card)
            else {
                ui.painter().text(
                    canvas_rect.center(),
                    Align2::CENTER_CENTER,
                    "Card not found",
                    FontId::proportional(24.0),
                    Color32::RED,
                );
                return;
            };
            let Some(scene) = self.project.scene(&self.current_card) else {
                return;
            };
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
                        self.selected_object = Some(object_id.clone());
                    }
                    if response.dragged() {
                        let delta = ui.input(|input| input.pointer.delta()) / scale;
                        if let Some(object) = self.project.cards[card_index]
                            .objects
                            .iter_mut()
                            .find(|object| object.id() == object_id)
                        {
                            object.move_by(delta.x, delta.y, canvas);
                            self.dirty = true;
                        }
                    }
                    if self.selected_object.as_deref() == Some(&object_id) {
                        ui.painter().rect_stroke(
                            object_rect(&object, origin, scale),
                            CornerRadius::same(5),
                            Stroke::new(2.0, Color32::from_rgb(37, 99, 235)),
                            StrokeKind::Outside,
                        );
                    }
                } else if self.mode == Mode::Present
                    && response.clicked()
                    && let CardObject::Button { target, .. } = &object
                {
                    self.current_card.clone_from(target);
                    self.selected_object = None;
                    break;
                }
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

impl eframe::App for CardCraftApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.toolbar(ui);
        self.card_list(ui);
        self.inspector(ui);
        self.canvas(ui);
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
                let (image_rect, uv) = image_layout(rect, texture.resolution_vec2(), *fit);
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
