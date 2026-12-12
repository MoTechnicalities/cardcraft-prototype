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
    model::{Card, CardObject, FileEntry, ImageFit, SceneLayer, StackProject},
    storage::save_stack,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Mode {
    Author,
    Present,
}

#[derive(Clone, Copy)]
enum ObjectOrder {
    BringToFront,
    BringForward,
    SendBackward,
    SendToBack,
}

#[derive(Clone, Copy)]
enum ObjectAlignment {
    Left,
    HorizontalCenter,
    Right,
    Top,
    VerticalCenter,
    Bottom,
}

#[derive(Clone, Copy)]
enum ObjectDistribution {
    Horizontal,
    Vertical,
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
    navigation_back: Vec<String>,
    selected_objects: Vec<String>,
    object_clipboard: Vec<CardObject>,
    paste_count: u32,
    mode: Mode,
    dirty: bool,
    status: String,
    next_object_number: u32,
    next_group_number: u32,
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
            navigation_back: Vec::new(),
            selected_objects: Vec::new(),
            object_clipboard: Vec::new(),
            paste_count: 0,
            mode,
            dirty: false,
            status,
            next_object_number: 1,
            next_group_number: 1,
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
                group: None,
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
                group: None,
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
                group: None,
                x: 100.0,
                y: 300.0,
                width: 180.0,
                height: 56.0,
                label: "Go to card".to_owned(),
                target,
                fill: "#0891b2".to_owned(),
                stroke: "#0e7490".to_owned(),
                text_color: "#ffffff".to_owned(),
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
        let current_index = self.current_card_index().unwrap_or(0);
        if self.history.step(&mut self.project, step) {
            if self.project.card(&self.current_card).is_none() {
                let fallback = current_index.min(self.project.cards.len().saturating_sub(1));
                self.current_card
                    .clone_from(&self.project.cards[fallback].id);
            }
            self.navigation_back
                .retain(|card_id| self.project.card(card_id).is_some());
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
        let selection = self
            .project
            .card(&self.current_card)
            .and_then(|card| card.objects.iter().find(|object| object.id() == id))
            .and_then(CardObject::group)
            .and_then(|group| {
                self.project.card(&self.current_card).map(|card| {
                    card.objects
                        .iter()
                        .filter(|object| object.group() == Some(group))
                        .map(|object| object.id().to_owned())
                        .collect::<Vec<_>>()
                })
            })
            .unwrap_or_else(|| vec![id.to_owned()]);
        if extend {
            if selection.iter().all(|id| self.is_selected(id)) {
                self.selected_objects
                    .retain(|selected| !selection.contains(selected));
            } else {
                for id in selection {
                    if !self.is_selected(&id) {
                        self.selected_objects.push(id);
                    }
                }
            }
        } else if !selection.iter().all(|id| self.is_selected(id)) {
            self.selected_objects = selection;
        }
    }

    fn select_all_objects(&mut self) {
        self.selected_objects = self
            .project
            .card(&self.current_card)
            .map(|card| {
                card.objects
                    .iter()
                    .map(|object| object.id().to_owned())
                    .collect()
            })
            .unwrap_or_default();
        self.status = format!("{} object(s) selected", self.selected_objects.len());
    }

    fn copy_selected(&mut self) {
        self.object_clipboard = self
            .project
            .card(&self.current_card)
            .map(|card| {
                card.objects
                    .iter()
                    .filter(|object| self.is_selected(object.id()))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        self.paste_count = 0;
        self.status = format!("Copied {} object(s)", self.object_clipboard.len());
    }

    fn cut_selected(&mut self) {
        self.copy_selected();
        if !self.object_clipboard.is_empty() {
            self.delete_selected();
            self.status = format!("Cut {} object(s)", self.object_clipboard.len());
        }
    }

    fn paste_clipboard(&mut self) {
        if self.object_clipboard.is_empty() {
            return;
        }
        self.paste_count = self.paste_count.saturating_add(1);
        self.insert_object_copies(self.object_clipboard.clone(), "Paste Objects");
    }

    fn duplicate_selected(&mut self) {
        let objects = self
            .project
            .card(&self.current_card)
            .map(|card| {
                card.objects
                    .iter()
                    .filter(|object| self.is_selected(object.id()))
                    .cloned()
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if objects.is_empty() {
            return;
        }
        self.paste_count = self.paste_count.saturating_add(1);
        self.insert_object_copies(objects, "Duplicate Objects");
    }

    fn insert_object_copies(&mut self, objects: Vec<CardObject>, label: &'static str) {
        let Some((mut used, first_index)) = self.project.card(&self.current_card).map(|card| {
            (
                card.objects
                    .iter()
                    .map(|object| object.id().to_owned())
                    .collect::<std::collections::HashSet<_>>(),
                card.objects.len(),
            )
        }) else {
            return;
        };
        let mut edits = Vec::with_capacity(objects.len());
        let mut selection = Vec::with_capacity(objects.len());
        let mut copied_groups: HashMap<String, String> = HashMap::new();
        let offset = 20.0 * self.paste_count as f32;
        for (offset_index, mut object) in objects.into_iter().enumerate() {
            let id = unique_copy_id(object.id(), &used);
            used.insert(id.clone());
            object.set_id(id.clone());
            if let Some(group) = object.group().map(str::to_owned) {
                let copied_group = if let Some(group) = copied_groups.get(&group) {
                    group.clone()
                } else {
                    let copied_group = self.next_group_id();
                    copied_groups.insert(group, copied_group.clone());
                    copied_group
                };
                object.set_group(Some(copied_group));
            }
            object.move_by(offset, offset, self.project.manifest.canvas);
            edits.push(StackEdit::InsertObject {
                card_id: self.current_card.clone(),
                index: first_index + offset_index,
                object,
            });
            selection.push(id);
        }
        if self.apply_edits(label, edits) {
            self.selected_objects = selection;
        }
    }

    fn group_selected(&mut self) {
        if self.selected_objects.len() < 2 {
            return;
        }
        let group = self.next_group_id();
        let Some(card) = self.project.card(&self.current_card) else {
            return;
        };
        let edits = card
            .objects
            .iter()
            .filter(|object| self.is_selected(object.id()))
            .filter_map(|before| {
                let mut after = before.clone();
                after.set_group(Some(group.clone()));
                (after != *before).then(|| StackEdit::ReplaceObject {
                    card_id: self.current_card.clone(),
                    before: before.clone(),
                    after,
                })
            })
            .collect::<Vec<_>>();
        if self.apply_edits("Group Objects", edits) {
            self.status = format!("Grouped {} objects", self.selected_objects.len());
        }
    }

    fn ungroup_selected(&mut self) {
        let Some(card) = self.project.card(&self.current_card) else {
            return;
        };
        let edits = card
            .objects
            .iter()
            .filter(|object| self.is_selected(object.id()) && object.group().is_some())
            .map(|before| {
                let mut after = before.clone();
                after.set_group(None);
                StackEdit::ReplaceObject {
                    card_id: self.current_card.clone(),
                    before: before.clone(),
                    after,
                }
            })
            .collect::<Vec<_>>();
        if self.apply_edits("Ungroup Objects", edits) {
            self.status = format!("Ungrouped {} objects", self.selected_objects.len());
        }
    }

    fn reorder_selected(&mut self, order: ObjectOrder) {
        let Some(card) = self.project.card(&self.current_card) else {
            return;
        };
        if self.selected_objects.is_empty() {
            return;
        }
        let before = card
            .objects
            .iter()
            .map(|object| object.id().to_owned())
            .collect::<Vec<_>>();
        let mut after = before.clone();
        match order {
            ObjectOrder::BringToFront => after.sort_by_key(|id| self.is_selected(id)),
            ObjectOrder::SendToBack => after.sort_by_key(|id| !self.is_selected(id)),
            ObjectOrder::BringForward => {
                for index in (0..after.len().saturating_sub(1)).rev() {
                    if self.is_selected(&after[index]) && !self.is_selected(&after[index + 1]) {
                        after.swap(index, index + 1);
                    }
                }
            }
            ObjectOrder::SendBackward => {
                for index in 1..after.len() {
                    if self.is_selected(&after[index]) && !self.is_selected(&after[index - 1]) {
                        after.swap(index, index - 1);
                    }
                }
            }
        }
        if before != after {
            self.apply_edits(
                "Reorder Objects",
                [StackEdit::ReorderObjects {
                    card_id: self.current_card.clone(),
                    before,
                    after,
                }],
            );
        }
    }

    fn align_selected(&mut self, alignment: ObjectAlignment) {
        let Some(card) = self.project.card(&self.current_card) else {
            return;
        };
        let selected = card
            .objects
            .iter()
            .filter(|object| self.is_selected(object.id()))
            .cloned()
            .collect::<Vec<_>>();
        if selected.len() < 2 {
            return;
        }
        let left = selected
            .iter()
            .map(|object| object.position().0)
            .fold(f32::INFINITY, f32::min);
        let top = selected
            .iter()
            .map(|object| object.position().1)
            .fold(f32::INFINITY, f32::min);
        let right = selected
            .iter()
            .map(|object| object.position().0 + object.size().0)
            .fold(f32::NEG_INFINITY, f32::max);
        let bottom = selected
            .iter()
            .map(|object| object.position().1 + object.size().1)
            .fold(f32::NEG_INFINITY, f32::max);
        let horizontal_center = (left + right) / 2.0;
        let vertical_center = (top + bottom) / 2.0;
        let canvas = self.project.manifest.canvas;
        let edits = selected.into_iter().filter_map(|before| {
            let (x, y) = before.position();
            let (width, height) = before.size();
            let (target_x, target_y) = match alignment {
                ObjectAlignment::Left => (left, y),
                ObjectAlignment::HorizontalCenter => (horizontal_center - width / 2.0, y),
                ObjectAlignment::Right => (right - width, y),
                ObjectAlignment::Top => (x, top),
                ObjectAlignment::VerticalCenter => (x, vertical_center - height / 2.0),
                ObjectAlignment::Bottom => (x, bottom - height),
            };
            let mut after = before.clone();
            after.move_by(target_x - x, target_y - y, canvas);
            (after != before).then(|| StackEdit::ReplaceObject {
                card_id: self.current_card.clone(),
                before,
                after,
            })
        });
        self.apply_edits("Align Objects", edits.collect::<Vec<_>>());
    }

    fn distribute_selected(&mut self, distribution: ObjectDistribution) {
        let Some(card) = self.project.card(&self.current_card) else {
            return;
        };
        let mut selected = card
            .objects
            .iter()
            .filter(|object| self.is_selected(object.id()))
            .cloned()
            .collect::<Vec<_>>();
        if selected.len() < 3 {
            return;
        }
        selected.sort_by(|left, right| {
            let left_position = left.position();
            let right_position = right.position();
            let order = match distribution {
                ObjectDistribution::Horizontal => left_position.0.total_cmp(&right_position.0),
                ObjectDistribution::Vertical => left_position.1.total_cmp(&right_position.1),
            };
            order.then_with(|| left.id().cmp(right.id()))
        });
        let total_size = selected
            .iter()
            .map(|object| match distribution {
                ObjectDistribution::Horizontal => object.size().0,
                ObjectDistribution::Vertical => object.size().1,
            })
            .sum::<f32>();
        let first_start = match distribution {
            ObjectDistribution::Horizontal => selected[0].position().0,
            ObjectDistribution::Vertical => selected[0].position().1,
        };
        let last = selected.last().expect("three selected objects");
        let last_end = match distribution {
            ObjectDistribution::Horizontal => last.position().0 + last.size().0,
            ObjectDistribution::Vertical => last.position().1 + last.size().1,
        };
        let gap = (last_end - first_start - total_size) / (selected.len() - 1) as f32;
        let canvas = self.project.manifest.canvas;
        let mut cursor = first_start;
        let edits = selected.into_iter().filter_map(|before| {
            let (x, y) = before.position();
            let (width, height) = before.size();
            let (target_x, target_y, size) = match distribution {
                ObjectDistribution::Horizontal => (cursor, y, width),
                ObjectDistribution::Vertical => (x, cursor, height),
            };
            cursor += size + gap;
            let mut after = before.clone();
            after.move_by(target_x - x, target_y - y, canvas);
            (after != before).then(|| StackEdit::ReplaceObject {
                card_id: self.current_card.clone(),
                before,
                after,
            })
        });
        self.apply_edits("Distribute Objects", edits.collect::<Vec<_>>());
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

    fn current_card_index(&self) -> Option<usize> {
        self.project
            .cards
            .iter()
            .position(|card| card.id == self.current_card)
    }

    fn navigate_to(&mut self, card_id: &str) {
        if card_id == self.current_card || self.project.card(card_id).is_none() {
            return;
        }
        self.navigation_back.push(self.current_card.clone());
        if self.navigation_back.len() > 100 {
            self.navigation_back.remove(0);
        }
        self.current_card = card_id.to_owned();
        self.selected_objects.clear();
        if let Some(card) = self.project.card(card_id) {
            self.status = format!("Card: {}", card.title);
        }
    }

    fn go_back(&mut self) {
        while let Some(card_id) = self.navigation_back.pop() {
            if self.project.card(&card_id).is_some() && card_id != self.current_card {
                self.current_card = card_id;
                self.selected_objects.clear();
                self.status = "Returned to previous card".to_owned();
                break;
            }
        }
    }

    fn navigate_to_index(&mut self, index: usize) {
        if let Some(card_id) = self.project.cards.get(index).map(|card| card.id.clone()) {
            self.navigate_to(&card_id);
        }
    }

    fn next_card_identity(&self) -> (String, String, String) {
        let mut number = 1_u64;
        loop {
            let id = format!("card-{number}");
            let file = format!("cards/{number:03}_{id}.toml");
            let unused = self
                .project
                .manifest
                .cards
                .iter()
                .all(|entry| entry.id != id && entry.file != file)
                && !self.project.root.join(&file).exists();
            if unused {
                return (id, file, format!("New Card {number}"));
            }
            number += 1;
        }
    }

    fn add_card(&mut self, duplicate: bool) {
        let (id, file, default_title) = self.next_card_identity();
        let index = self
            .current_card_index()
            .map_or(self.project.cards.len(), |index| index + 1);
        let current = self.project.card(&self.current_card).cloned();
        let card = if duplicate {
            let Some(mut source) = current else {
                return;
            };
            source.id.clone_from(&id);
            source.title = format!("{} Copy", source.title);
            source
        } else {
            Card {
                id: id.clone(),
                title: default_title,
                background: current.and_then(|card| card.background),
                objects: Vec::new(),
            }
        };
        let edit = StackEdit::InsertCard {
            index,
            entry: FileEntry {
                id: id.clone(),
                file,
            },
            card,
        };
        let label = if duplicate {
            "Duplicate Card"
        } else {
            "Add Card"
        };
        if self.apply_edits(label, [edit]) {
            self.navigation_back.push(self.current_card.clone());
            self.current_card = id;
            self.set_mode(Mode::Author);
        }
    }

    fn card_link_sources(&self, card_id: &str) -> Vec<String> {
        let card_sources = self
            .project
            .cards
            .iter()
            .filter(|card| card.id != card_id)
            .flat_map(|card| {
                card.objects.iter().filter_map(move |object| match object {
                    CardObject::Button { target, .. } if target == card_id => {
                        Some(format!("card '{}'", card.title))
                    }
                    _ => None,
                })
            });
        let background_sources = self.project.backgrounds.iter().flat_map(|background| {
            background
                .objects
                .iter()
                .filter_map(move |object| match object {
                    CardObject::Button { target, .. } if target == card_id => {
                        Some(format!("background '{}'", background.title))
                    }
                    _ => None,
                })
        });
        card_sources.chain(background_sources).collect()
    }

    fn delete_current_card(&mut self) {
        if self.project.cards.len() <= 1 {
            self.status = "Delete refused: a stack must keep one card".to_owned();
            return;
        }
        let sources = self.card_link_sources(&self.current_card);
        if !sources.is_empty() {
            self.status = format!(
                "Delete refused: {} link(s) still target this card from {}",
                sources.len(),
                sources.join(", ")
            );
            return;
        }
        let Some(index) = self.current_card_index() else {
            return;
        };
        let replacement_index = if index + 1 < self.project.cards.len() {
            index + 1
        } else {
            index - 1
        };
        let replacement = self.project.cards[replacement_index].id.clone();
        let entry = self.project.manifest.cards[index].clone();
        let card = self.project.cards[index].clone();
        let mut edits = Vec::new();
        if self.project.manifest.start_card == self.current_card {
            edits.push(StackEdit::SetStartCard {
                before: self.current_card.clone(),
                after: replacement.clone(),
            });
        }
        edits.push(StackEdit::RemoveCard { index, entry, card });
        if self.apply_edits("Delete Card", edits) {
            self.current_card = replacement;
            self.navigation_back
                .retain(|card_id| self.project.card(card_id).is_some());
            self.selected_objects.clear();
        }
    }

    fn move_current_card(&mut self, offset: isize) {
        let Some(from) = self.current_card_index() else {
            return;
        };
        let Some(to) = from.checked_add_signed(offset) else {
            return;
        };
        if to >= self.project.cards.len() {
            return;
        }
        self.apply_edits(
            "Move Card",
            [StackEdit::MoveCard {
                card_id: self.current_card.clone(),
                from,
                to,
            }],
        );
    }

    fn set_current_as_start(&mut self) {
        if self.project.manifest.start_card == self.current_card {
            return;
        }
        self.apply_edits(
            "Set Start Card",
            [StackEdit::SetStartCard {
                before: self.project.manifest.start_card.clone(),
                after: self.current_card.clone(),
            }],
        );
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
        if context.egui_wants_keyboard_input() {
            return;
        }
        let input = context.input(|input| input.clone());
        if input.modifiers.command && input.key_pressed(egui::Key::S) {
            self.save();
            return;
        }
        if self.mode != Mode::Author {
            return;
        }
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
        if input.modifiers.command && input.key_pressed(egui::Key::A) {
            self.select_all_objects();
            return;
        }
        if input.modifiers.command && input.key_pressed(egui::Key::C) {
            self.copy_selected();
            return;
        }
        if input.modifiers.command && input.key_pressed(egui::Key::X) {
            self.cut_selected();
            return;
        }
        if input.modifiers.command && input.key_pressed(egui::Key::V) {
            self.paste_clipboard();
            return;
        }
        if input.modifiers.command && input.key_pressed(egui::Key::D) {
            self.duplicate_selected();
            return;
        }
        if input.modifiers.command && input.key_pressed(egui::Key::G) {
            if input.modifiers.shift {
                self.ungroup_selected();
            } else {
                self.group_selected();
            }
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

    fn next_group_id(&mut self) -> String {
        loop {
            let candidate = format!("group-{}", self.next_group_number);
            self.next_group_number += 1;
            let exists = self
                .project
                .cards
                .iter()
                .flat_map(|card| &card.objects)
                .any(|object| object.group() == Some(candidate.as_str()));
            if !exists {
                return candidate;
            }
        }
    }

    fn menu_bar(&mut self, root_ui: &mut egui::Ui) {
        let current_index = self.current_card_index().unwrap_or(0);
        let can_delete_card =
            self.project.cards.len() > 1 && self.card_link_sources(&self.current_card).is_empty();
        let selection_count = self.selected_objects.len();
        let has_selection = selection_count > 0;
        let can_align = selection_count > 1;
        let can_distribute = selection_count > 2;
        let can_ungroup = self.project.card(&self.current_card).is_some_and(|card| {
            card.objects
                .iter()
                .any(|object| self.is_selected(object.id()) && object.group().is_some())
        });
        let rows = [
            Row::new(&["File"], "card.new", "New Card"),
            Row::new(&["File"], "card.duplicate", "Duplicate Card"),
            Row::new(&["File"], "file.save", "Save").enabled(self.dirty),
            Row::new(&["Edit"], "edit.undo", "Undo").enabled(self.history.can_undo()),
            Row::new(&["Edit"], "edit.redo", "Redo").enabled(self.history.can_redo()),
            Row::new(&["Edit"], "edit.cut", "Cut").enabled(has_selection),
            Row::new(&["Edit"], "edit.copy", "Copy").enabled(has_selection),
            Row::new(&["Edit"], "edit.paste", "Paste")
                .enabled(self.mode == Mode::Author && !self.object_clipboard.is_empty()),
            Row::new(&["Edit"], "edit.duplicate", "Duplicate").enabled(has_selection),
            Row::new(&["Edit"], "edit.delete", "Delete Selected Object").enabled(has_selection),
            Row::new(&["Edit"], "edit.select_all", "Select All").enabled(
                self.project
                    .card(&self.current_card)
                    .is_some_and(|card| !card.objects.is_empty()),
            ),
            Row::new(&["Edit"], "card.delete", "Delete Card").enabled(can_delete_card),
            Row::new(&["Edit"], "card.move_earlier", "Move Card Earlier")
                .enabled(current_index > 0),
            Row::new(&["Edit"], "card.move_later", "Move Card Later")
                .enabled(current_index + 1 < self.project.cards.len()),
            Row::new(&["Go"], "go.back", "Back").enabled(!self.navigation_back.is_empty()),
            Row::new(&["Go"], "go.home", "Home Card")
                .enabled(self.current_card != self.project.manifest.start_card),
            Row::new(&["Go"], "go.previous", "Previous Card").enabled(current_index > 0),
            Row::new(&["Go"], "go.next", "Next Card")
                .enabled(current_index + 1 < self.project.cards.len()),
            Row::new(&["Go"], "go.first", "First Card").enabled(current_index > 0),
            Row::new(&["Go"], "go.last", "Last Card")
                .enabled(current_index + 1 < self.project.cards.len()),
            Row::new(&["Go"], "card.set_start", "Set as Start Card").kind(ItemKind::Check(
                self.current_card == self.project.manifest.start_card,
            )),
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
            Row::new(&["Objects"], "object.group", "Group").enabled(selection_count > 1),
            Row::new(&["Objects"], "object.ungroup", "Ungroup").enabled(can_ungroup),
            Row::new(
                &["Objects", "Order"],
                "object.bring_to_front",
                "Bring to Front",
            )
            .enabled(has_selection),
            Row::new(
                &["Objects", "Order"],
                "object.bring_forward",
                "Bring Forward",
            )
            .enabled(has_selection),
            Row::new(
                &["Objects", "Order"],
                "object.send_backward",
                "Send Backward",
            )
            .enabled(has_selection),
            Row::new(&["Objects", "Order"], "object.send_to_back", "Send to Back")
                .enabled(has_selection),
            Row::new(&["Objects", "Align"], "object.align_left", "Left").enabled(can_align),
            Row::new(
                &["Objects", "Align"],
                "object.align_horizontal_center",
                "Horizontal Centers",
            )
            .enabled(can_align),
            Row::new(&["Objects", "Align"], "object.align_right", "Right").enabled(can_align),
            Row::new(&["Objects", "Align"], "object.align_top", "Top").enabled(can_align),
            Row::new(
                &["Objects", "Align"],
                "object.align_vertical_center",
                "Vertical Centers",
            )
            .enabled(can_align),
            Row::new(&["Objects", "Align"], "object.align_bottom", "Bottom").enabled(can_align),
            Row::new(
                &["Objects", "Distribute"],
                "object.distribute_horizontal",
                "Horizontal Gaps",
            )
            .enabled(can_distribute),
            Row::new(
                &["Objects", "Distribute"],
                "object.distribute_vertical",
                "Vertical Gaps",
            )
            .enabled(can_distribute),
        ];
        let mut model = from_items(&["File", "Edit", "Go", "Tools", "Objects"], &rows);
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
            "card.new" => self.add_card(false),
            "card.duplicate" => self.add_card(true),
            "card.delete" => self.delete_current_card(),
            "card.move_earlier" => self.move_current_card(-1),
            "card.move_later" => self.move_current_card(1),
            "card.set_start" => self.set_current_as_start(),
            "edit.undo" => self.history_step(HistoryStep::Undo),
            "edit.redo" => self.history_step(HistoryStep::Redo),
            "edit.cut" => self.cut_selected(),
            "edit.copy" => self.copy_selected(),
            "edit.paste" => self.paste_clipboard(),
            "edit.duplicate" => self.duplicate_selected(),
            "edit.delete" => self.delete_selected(),
            "edit.select_all" => self.select_all_objects(),
            "go.back" => self.go_back(),
            "go.home" => {
                let target = self.project.manifest.start_card.clone();
                self.navigate_to(&target);
            }
            "go.previous" => {
                if let Some(index) = self
                    .current_card_index()
                    .and_then(|index| index.checked_sub(1))
                {
                    self.navigate_to_index(index);
                }
            }
            "go.next" => {
                if let Some(index) = self.current_card_index() {
                    self.navigate_to_index(index + 1);
                }
            }
            "go.first" => self.navigate_to_index(0),
            "go.last" => self.navigate_to_index(self.project.cards.len().saturating_sub(1)),
            "mode.author" => self.set_mode(Mode::Author),
            "mode.present" => self.set_mode(Mode::Present),
            "object.add_text" => self.add_text(),
            "object.add_rectangle" => self.add_rectangle(),
            "object.add_button" => self.add_button(),
            "object.group" => self.group_selected(),
            "object.ungroup" => self.ungroup_selected(),
            "object.bring_to_front" => self.reorder_selected(ObjectOrder::BringToFront),
            "object.bring_forward" => self.reorder_selected(ObjectOrder::BringForward),
            "object.send_backward" => self.reorder_selected(ObjectOrder::SendBackward),
            "object.send_to_back" => self.reorder_selected(ObjectOrder::SendToBack),
            "object.align_left" => self.align_selected(ObjectAlignment::Left),
            "object.align_horizontal_center" => {
                self.align_selected(ObjectAlignment::HorizontalCenter);
            }
            "object.align_right" => self.align_selected(ObjectAlignment::Right),
            "object.align_top" => self.align_selected(ObjectAlignment::Top),
            "object.align_vertical_center" => {
                self.align_selected(ObjectAlignment::VerticalCenter);
            }
            "object.align_bottom" => self.align_selected(ObjectAlignment::Bottom),
            "object.distribute_horizontal" => {
                self.distribute_selected(ObjectDistribution::Horizontal);
            }
            "object.distribute_vertical" => {
                self.distribute_selected(ObjectDistribution::Vertical);
            }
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
                let mut navigate_to = None;
                for card in &self.project.cards {
                    if ui
                        .selectable_label(self.current_card == card.id, &card.title)
                        .clicked()
                    {
                        navigate_to = Some(card.id.clone());
                    }
                }
                if let Some(card_id) = navigate_to {
                    self.navigate_to(&card_id);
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
                if let Some(card) = self.project.card(&self.current_card) {
                    let before = card.title.clone();
                    let mut after = before.clone();
                    ui.label("Card title");
                    if ui.text_edit_singleline(&mut after).changed() && !after.trim().is_empty() {
                        self.apply_edits(
                            "Rename Card",
                            [StackEdit::RenameCard {
                                card_id: self.current_card.clone(),
                                before,
                                after,
                            }],
                        );
                    }
                    if self.project.manifest.start_card == self.current_card {
                        ui.small("Start card");
                    }
                    ui.separator();
                }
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
                        changed |= edit_hex_color(ui, "Text color", color, "#1f2937");
                    }
                    CardObject::Rectangle { fill, stroke, .. } => {
                        changed |= edit_hex_color(ui, "Fill", fill, "#e0f2fe");
                        changed |= edit_hex_color(ui, "Stroke", stroke, "#0284c7");
                    }
                    CardObject::Button {
                        label,
                        target,
                        fill,
                        stroke,
                        text_color,
                        ..
                    } => {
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
                        changed |= edit_hex_color(ui, "Fill", fill, "#0891b2");
                        changed |= edit_hex_color(ui, "Stroke", stroke, "#0e7490");
                        changed |= edit_hex_color(ui, "Text color", text_color, "#ffffff");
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
                    self.navigate_to(target);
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
        CardObject::Button {
            label,
            fill,
            stroke,
            text_color,
            ..
        } => {
            let fill = parse_color(fill, Color32::from_rgb(8, 145, 178));
            let fill = if response.hovered() {
                darken_color(fill)
            } else {
                fill
            };
            ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(8),
                Stroke::new(2.0, parse_color(stroke, Color32::from_rgb(14, 116, 144))),
                StrokeKind::Inside,
            );
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(18.0 * scale),
                parse_color(text_color, Color32::WHITE),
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

fn unique_copy_id(source: &str, used: &std::collections::HashSet<String>) -> String {
    let first = format!("{source}-copy");
    if !used.contains(&first) {
        return first;
    }
    let mut number = 2_u64;
    loop {
        let candidate = format!("{source}-copy-{number}");
        if !used.contains(&candidate) {
            return candidate;
        }
        number += 1;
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

fn edit_hex_color(ui: &mut egui::Ui, label: &str, value: &mut String, fallback: &str) -> bool {
    let fallback_color = parse_color(fallback, Color32::BLACK);
    let mut color = parse_color(value, fallback_color);
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        if ui.color_edit_button_srgba(&mut color).changed() {
            *value = format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b());
            changed = true;
        }
        changed |= ui.text_edit_singleline(value).changed();
    });
    changed
}

fn darken_color(color: Color32) -> Color32 {
    Color32::from_rgba_premultiplied(
        (f32::from(color.r()) * 0.82).round() as u8,
        (f32::from(color.g()) * 0.82).round() as u8,
        (f32::from(color.b()) * 0.82).round() as u8,
        color.a(),
    )
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use craft::{
        behavior::edit_history::Step as HistoryStep, theme::ModeChoice, ui::shell::app::ShellApp,
    };
    use eframe::egui::Vec2;
    use tempfile::tempdir;

    use crate::model::{CanvasSize, Card, CardObject, FileEntry, StackManifest, StackProject};

    use super::{CardCraftApp, Mode, ObjectAlignment, ObjectDistribution, ObjectOrder};

    #[test]
    fn nonblank_stack_opens_in_present_mode() {
        let mut project = project();
        project.cards[0].objects.push(CardObject::Text {
            id: "title".to_owned(),
            group: None,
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
    fn card_creation_uses_deterministic_identity_and_is_undoable() {
        let mut app = CardCraftApp::new(project());

        app.run_command("card.new");

        assert_eq!(app.current_card, "card-1");
        assert_eq!(app.project.cards[1].title, "New Card 1");
        assert_eq!(app.project.manifest.cards[1].file, "cards/001_card-1.toml");
        assert_eq!(app.mode, Mode::Author);

        app.history_step(HistoryStep::Undo);
        assert_eq!(app.current_card, "home");
        assert_eq!(app.project.cards.len(), 1);
    }

    #[test]
    fn card_creation_does_not_overwrite_an_orphan_file() {
        let directory = tempdir().expect("temporary directory should exist");
        fs::create_dir(directory.path().join("cards")).expect("cards directory should exist");
        fs::write(
            directory.path().join("cards/001_card-1.toml"),
            "orphan content",
        )
        .expect("orphan should write");
        let mut project = project();
        project.root = directory.path().to_path_buf();
        let mut app = CardCraftApp::new(project);

        app.run_command("card.new");

        assert_eq!(app.current_card, "card-2");
        assert_eq!(app.project.manifest.cards[1].file, "cards/002_card-2.toml");
        assert_eq!(
            fs::read_to_string(directory.path().join("cards/001_card-1.toml"))
                .expect("orphan should remain"),
            "orphan content"
        );
    }

    #[test]
    fn deleting_start_card_updates_start_and_undo_restores_both() {
        let mut app = CardCraftApp::new(project());
        app.run_command("card.new");
        app.current_card = "home".to_owned();

        app.delete_current_card();

        assert_eq!(app.current_card, "card-1");
        assert_eq!(app.project.manifest.start_card, "card-1");
        assert_eq!(app.project.cards.len(), 1);

        app.history_step(HistoryStep::Undo);
        assert_eq!(app.project.manifest.start_card, "home");
        assert_eq!(app.project.cards.len(), 2);
    }

    #[test]
    fn card_with_incoming_link_cannot_be_deleted() {
        let mut app = CardCraftApp::new(project());
        app.run_command("card.new");
        app.project.cards[0].objects.push(CardObject::Button {
            id: "open-new".to_owned(),
            group: None,
            x: 10.0,
            y: 10.0,
            width: 100.0,
            height: 40.0,
            label: "Open".to_owned(),
            target: "card-1".to_owned(),
            fill: "#0891b2".to_owned(),
            stroke: "#0e7490".to_owned(),
            text_color: "#ffffff".to_owned(),
        });

        app.delete_current_card();

        assert_eq!(app.project.cards.len(), 2);
        assert!(app.status.contains("Delete refused"));
        assert!(app.status.contains("card 'Home'"));
    }

    #[test]
    fn go_back_uses_navigation_history_not_document_history() {
        let mut app = CardCraftApp::new(project());
        app.run_command("card.new");
        let undo_steps_before = app.history.can_undo();

        app.navigate_to("home");
        app.go_back();

        assert_eq!(app.current_card, "card-1");
        assert_eq!(app.history.can_undo(), undo_steps_before);
    }

    #[test]
    fn clipboard_paste_generates_unique_ids_and_undoes_atomically() {
        let mut app = CardCraftApp::new(project());
        app.project.cards[0].objects = vec![rectangle("first", 10.0, 10.0)];
        app.saved_project = app.project.clone();
        app.history = craft::behavior::EditHistory::new(&app.project);
        app.selected_objects = vec!["first".to_owned()];

        app.copy_selected();
        app.paste_clipboard();
        app.paste_clipboard();

        let ids = app.project.cards[0]
            .objects
            .iter()
            .map(|object| object.id())
            .collect::<Vec<_>>();
        assert_eq!(ids, ["first", "first-copy", "first-copy-2"]);
        assert_eq!(app.project.cards[0].objects[1].position(), (30.0, 30.0));
        assert_eq!(app.project.cards[0].objects[2].position(), (50.0, 50.0));

        app.history_step(HistoryStep::Undo);
        assert_eq!(app.project.cards[0].objects.len(), 2);
        app.history_step(HistoryStep::Undo);
        assert_eq!(app.project.cards[0].objects.len(), 1);
    }

    #[test]
    fn layer_order_and_alignment_are_undoable() {
        let mut app = CardCraftApp::new(project());
        app.project.cards[0].objects = vec![
            rectangle("first", 10.0, 10.0),
            rectangle("second", 50.0, 30.0),
            rectangle("third", 90.0, 50.0),
        ];
        app.saved_project = app.project.clone();
        app.history = craft::behavior::EditHistory::new(&app.project);
        app.selected_objects = vec!["first".to_owned(), "second".to_owned()];

        app.reorder_selected(ObjectOrder::BringToFront);
        let ids = app.project.cards[0]
            .objects
            .iter()
            .map(|object| object.id())
            .collect::<Vec<_>>();
        assert_eq!(ids, ["third", "first", "second"]);

        app.align_selected(ObjectAlignment::Left);
        assert_eq!(app.project.cards[0].objects[1].position().0, 10.0);
        assert_eq!(app.project.cards[0].objects[2].position().0, 10.0);

        app.history_step(HistoryStep::Undo);
        assert_eq!(app.project.cards[0].objects[2].position().0, 50.0);
        app.history_step(HistoryStep::Undo);
        let ids = app.project.cards[0]
            .objects
            .iter()
            .map(|object| object.id())
            .collect::<Vec<_>>();
        assert_eq!(ids, ["first", "second", "third"]);
    }

    #[test]
    fn horizontal_and_vertical_distribution_are_atomic() {
        let mut app = CardCraftApp::new(project());
        app.project.cards[0].objects = vec![
            rectangle("first", 10.0, 10.0),
            rectangle("second", 30.0, 30.0),
            rectangle("third", 110.0, 110.0),
        ];
        app.saved_project = app.project.clone();
        app.history = craft::behavior::EditHistory::new(&app.project);
        app.selected_objects = vec!["first".to_owned(), "second".to_owned(), "third".to_owned()];

        app.distribute_selected(ObjectDistribution::Horizontal);
        assert_eq!(app.project.cards[0].objects[1].position(), (60.0, 30.0));
        app.history_step(HistoryStep::Undo);
        assert_eq!(app.project.cards[0].objects[1].position(), (30.0, 30.0));

        app.distribute_selected(ObjectDistribution::Vertical);
        assert_eq!(app.project.cards[0].objects[1].position(), (30.0, 60.0));
        app.history_step(HistoryStep::Undo);
        assert_eq!(app.project.cards[0].objects[1].position(), (30.0, 30.0));
        assert!(!app.history.can_undo());
    }

    #[test]
    fn groups_select_move_copy_and_undo_as_one_unit() {
        let mut app = CardCraftApp::new(project());
        app.project.cards[0].objects = vec![
            rectangle("first", 10.0, 10.0),
            rectangle("second", 40.0, 10.0),
            rectangle("third", 90.0, 10.0),
        ];
        app.saved_project = app.project.clone();
        app.history = craft::behavior::EditHistory::new(&app.project);
        app.selected_objects = vec!["first".to_owned(), "second".to_owned()];

        app.group_selected();
        let group = app.project.cards[0].objects[0]
            .group()
            .expect("first object should be grouped")
            .to_owned();
        assert_eq!(
            app.project.cards[0].objects[1].group(),
            Some(group.as_str())
        );
        assert_eq!(app.project.cards[0].objects[2].group(), None);

        app.selected_objects.clear();
        app.select_object("first", false);
        assert_eq!(app.selected_objects, ["first", "second"]);
        app.move_selected(Vec2::new(5.0, 0.0), false);
        assert_eq!(app.project.cards[0].objects[0].position().0, 15.0);
        assert_eq!(app.project.cards[0].objects[1].position().0, 45.0);

        app.duplicate_selected();
        let copied_group = app.project.cards[0].objects[3]
            .group()
            .expect("copied objects should remain grouped")
            .to_owned();
        assert_ne!(copied_group, group);
        assert_eq!(
            app.project.cards[0].objects[4].group(),
            Some(copied_group.as_str())
        );

        app.ungroup_selected();
        assert_eq!(app.project.cards[0].objects[3].group(), None);
        assert_eq!(app.project.cards[0].objects[4].group(), None);
        app.history_step(HistoryStep::Undo);
        assert_eq!(
            app.project.cards[0].objects[3].group(),
            Some(copied_group.as_str())
        );
    }

    #[test]
    fn drag_updates_form_one_undo_step() {
        let mut app = CardCraftApp::new(project());
        app.project.cards[0].objects.push(CardObject::Text {
            id: "title".to_owned(),
            group: None,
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
                group: None,
                x: 10.0,
                y: 10.0,
                width: 40.0,
                height: 40.0,
                fill: "#ffffff".to_owned(),
                stroke: "#000000".to_owned(),
            },
            CardObject::Rectangle {
                id: "second".to_owned(),
                group: None,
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

    fn rectangle(id: &str, x: f32, y: f32) -> CardObject {
        CardObject::Rectangle {
            id: id.to_owned(),
            group: None,
            x,
            y,
            width: 20.0,
            height: 20.0,
            fill: "#ffffff".to_owned(),
            stroke: "#000000".to_owned(),
        }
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
