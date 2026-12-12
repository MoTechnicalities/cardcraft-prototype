use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub const FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct StackManifest {
    pub format_version: u32,
    pub title: String,
    pub start_card: String,
    pub canvas: CanvasSize,
    #[serde(default)]
    pub backgrounds: Vec<FileEntry>,
    pub cards: Vec<FileEntry>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct CanvasSize {
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct FileEntry {
    pub id: String,
    pub file: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Card {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(default)]
    pub objects: Vec<CardObject>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Background {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub objects: Vec<CardObject>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CardObject {
    Text {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        group: Option<String>,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        text: String,
        #[serde(default = "default_text_size")]
        size: f32,
        #[serde(default = "default_text_color")]
        color: String,
    },
    Rectangle {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        group: Option<String>,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        #[serde(default = "default_fill_color")]
        fill: String,
        #[serde(default = "default_stroke_color")]
        stroke: String,
    },
    Button {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        group: Option<String>,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        label: String,
        target: String,
        #[serde(default = "default_button_fill")]
        fill: String,
        #[serde(default = "default_button_stroke")]
        stroke: String,
        #[serde(default = "default_button_text_color")]
        text_color: String,
    },
    Image {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        group: Option<String>,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        asset: String,
        #[serde(default)]
        fit: ImageFit,
    },
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageFit {
    Contain,
    #[default]
    Cover,
    Stretch,
}

impl ImageFit {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Contain => "contain",
            Self::Cover => "cover",
            Self::Stretch => "stretch",
        }
    }
}

impl CardObject {
    pub fn id(&self) -> &str {
        match self {
            Self::Text { id, .. }
            | Self::Rectangle { id, .. }
            | Self::Button { id, .. }
            | Self::Image { id, .. } => id,
        }
    }

    pub fn set_id(&mut self, value: String) {
        match self {
            Self::Text { id, .. }
            | Self::Rectangle { id, .. }
            | Self::Button { id, .. }
            | Self::Image { id, .. } => *id = value,
        }
    }

    pub fn group(&self) -> Option<&str> {
        match self {
            Self::Text { group, .. }
            | Self::Rectangle { group, .. }
            | Self::Button { group, .. }
            | Self::Image { group, .. } => group.as_deref(),
        }
    }

    pub fn set_group(&mut self, value: Option<String>) {
        match self {
            Self::Text { group, .. }
            | Self::Rectangle { group, .. }
            | Self::Button { group, .. }
            | Self::Image { group, .. } => *group = value,
        }
    }

    pub fn position(&self) -> (f32, f32) {
        match self {
            Self::Text { x, y, .. }
            | Self::Rectangle { x, y, .. }
            | Self::Button { x, y, .. }
            | Self::Image { x, y, .. } => (*x, *y),
        }
    }

    pub fn size(&self) -> (f32, f32) {
        match self {
            Self::Text { width, height, .. }
            | Self::Rectangle { width, height, .. }
            | Self::Button { width, height, .. }
            | Self::Image { width, height, .. } => (*width, *height),
        }
    }

    pub fn move_by(&mut self, dx: f32, dy: f32, canvas: CanvasSize) {
        let (width, height) = self.size();
        let max_x = (canvas.width - width).max(0.0);
        let max_y = (canvas.height - height).max(0.0);
        match self {
            Self::Text { x, y, .. }
            | Self::Rectangle { x, y, .. }
            | Self::Button { x, y, .. }
            | Self::Image { x, y, .. } => {
                *x = (*x + dx).clamp(0.0, max_x);
                *y = (*y + dy).clamp(0.0, max_y);
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StackProject {
    pub root: PathBuf,
    pub manifest: StackManifest,
    pub backgrounds: Vec<Background>,
    pub cards: Vec<Card>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SceneLayer {
    Background,
    Card,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SceneObject {
    pub layer: SceneLayer,
    pub object: CardObject,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CardScene {
    pub root: PathBuf,
    pub card_id: String,
    pub title: String,
    pub canvas: CanvasSize,
    pub objects: Vec<SceneObject>,
}

impl StackProject {
    pub fn is_blank(&self) -> bool {
        self.cards.iter().all(|card| card.objects.is_empty())
            && self
                .backgrounds
                .iter()
                .all(|background| background.objects.is_empty())
    }

    pub fn card(&self, id: &str) -> Option<&Card> {
        self.cards.iter().find(|card| card.id == id)
    }

    pub fn card_mut(&mut self, id: &str) -> Option<&mut Card> {
        self.cards.iter_mut().find(|card| card.id == id)
    }

    pub fn background(&self, id: &str) -> Option<&Background> {
        self.backgrounds
            .iter()
            .find(|background| background.id == id)
    }

    pub fn scene(&self, card_id: &str) -> Option<CardScene> {
        let card = self.card(card_id)?;
        let mut objects = Vec::new();
        if let Some(background_id) = &card.background
            && let Some(background) = self.background(background_id)
        {
            objects.extend(
                background
                    .objects
                    .iter()
                    .cloned()
                    .map(|object| SceneObject {
                        layer: SceneLayer::Background,
                        object,
                    }),
            );
        }
        objects.extend(card.objects.iter().cloned().map(|object| SceneObject {
            layer: SceneLayer::Card,
            object,
        }));
        Some(CardScene {
            root: self.root.clone(),
            card_id: card.id.clone(),
            title: card.title.clone(),
            canvas: self.manifest.canvas,
            objects,
        })
    }
}

fn default_text_size() -> f32 {
    24.0
}

fn default_text_color() -> String {
    "#1f2937".to_owned()
}

fn default_fill_color() -> String {
    "#e0f2fe".to_owned()
}

fn default_stroke_color() -> String {
    "#0284c7".to_owned()
}

fn default_button_fill() -> String {
    "#0891b2".to_owned()
}

fn default_button_stroke() -> String {
    "#0e7490".to_owned()
}

fn default_button_text_color() -> String {
    "#ffffff".to_owned()
}
