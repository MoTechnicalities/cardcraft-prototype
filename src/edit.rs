use thiserror::Error;

use crate::model::{CardObject, StackProject};

#[derive(Clone, Debug, PartialEq)]
pub enum StackEdit {
    InsertObject {
        card_id: String,
        index: usize,
        object: CardObject,
    },
    RemoveObject {
        card_id: String,
        index: usize,
        object: CardObject,
    },
    ReplaceObject {
        card_id: String,
        before: CardObject,
        after: CardObject,
    },
}

impl StackEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::InsertObject { .. } => "Add Object",
            Self::RemoveObject { .. } => "Delete Object",
            Self::ReplaceObject { .. } => "Edit Object",
        }
    }

    pub fn apply(&self, project: &mut StackProject) -> Result<(), EditError> {
        match self {
            Self::InsertObject {
                card_id,
                index,
                object,
            } => {
                let card = project
                    .card_mut(card_id)
                    .ok_or_else(|| EditError::CardNotFound(card_id.clone()))?;
                if card
                    .objects
                    .iter()
                    .any(|existing| existing.id() == object.id())
                {
                    return Err(EditError::DuplicateObject(object.id().to_owned()));
                }
                if *index > card.objects.len() {
                    return Err(EditError::IndexOutOfBounds {
                        card_id: card_id.clone(),
                        index: *index,
                    });
                }
                card.objects.insert(*index, object.clone());
            }
            Self::RemoveObject {
                card_id,
                index,
                object,
            } => {
                let card = project
                    .card_mut(card_id)
                    .ok_or_else(|| EditError::CardNotFound(card_id.clone()))?;
                let Some(current) = card.objects.get(*index) else {
                    return Err(EditError::IndexOutOfBounds {
                        card_id: card_id.clone(),
                        index: *index,
                    });
                };
                if current != object {
                    return Err(EditError::ObjectChanged(object.id().to_owned()));
                }
                card.objects.remove(*index);
            }
            Self::ReplaceObject {
                card_id,
                before,
                after,
            } => {
                if before.id() != after.id() {
                    return Err(EditError::ObjectIdChanged {
                        before: before.id().to_owned(),
                        after: after.id().to_owned(),
                    });
                }
                let card = project
                    .card_mut(card_id)
                    .ok_or_else(|| EditError::CardNotFound(card_id.clone()))?;
                let current = card
                    .objects
                    .iter_mut()
                    .find(|object| object.id() == before.id())
                    .ok_or_else(|| EditError::ObjectNotFound(before.id().to_owned()))?;
                if current != before {
                    return Err(EditError::ObjectChanged(before.id().to_owned()));
                }
                *current = after.clone();
            }
        }
        Ok(())
    }

    pub fn reversed(&self) -> Self {
        match self {
            Self::InsertObject {
                card_id,
                index,
                object,
            } => Self::RemoveObject {
                card_id: card_id.clone(),
                index: *index,
                object: object.clone(),
            },
            Self::RemoveObject {
                card_id,
                index,
                object,
            } => Self::InsertObject {
                card_id: card_id.clone(),
                index: *index,
                object: object.clone(),
            },
            Self::ReplaceObject {
                card_id,
                before,
                after,
            } => Self::ReplaceObject {
                card_id: card_id.clone(),
                before: after.clone(),
                after: before.clone(),
            },
        }
    }
}

#[derive(Debug, Error, PartialEq)]
pub enum EditError {
    #[error("card not found: {0}")]
    CardNotFound(String),
    #[error("object not found: {0}")]
    ObjectNotFound(String),
    #[error("object ID already exists: {0}")]
    DuplicateObject(String),
    #[error("object changed before the edit could be applied: {0}")]
    ObjectChanged(String),
    #[error("object ID cannot change from {before} to {after}")]
    ObjectIdChanged { before: String, after: String },
    #[error("object index {index} is outside card {card_id}")]
    IndexOutOfBounds { card_id: String, index: usize },
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::model::{CanvasSize, Card, CardObject, FileEntry, StackManifest, StackProject};

    use super::StackEdit;

    #[test]
    fn insert_and_reverse_restore_the_project() {
        let mut project = project();
        let original = project.clone();
        let edit = StackEdit::InsertObject {
            card_id: "home".to_owned(),
            index: 0,
            object: text("title", 10.0),
        };

        edit.apply(&mut project).expect("insert should apply");
        edit.reversed()
            .apply(&mut project)
            .expect("reverse should apply");

        assert_eq!(project, original);
    }

    #[test]
    fn replace_refuses_stale_object_state() {
        let mut project = project();
        project.cards[0].objects.push(text("title", 20.0));
        let edit = StackEdit::ReplaceObject {
            card_id: "home".to_owned(),
            before: text("title", 10.0),
            after: text("title", 30.0),
        };

        let error = edit
            .apply(&mut project)
            .expect_err("stale edit should fail");

        assert_eq!(
            error.to_string(),
            "object changed before the edit could be applied: title"
        );
    }

    fn text(id: &str, x: f32) -> CardObject {
        CardObject::Text {
            id: id.to_owned(),
            x,
            y: 10.0,
            width: 100.0,
            height: 40.0,
            text: "Text".to_owned(),
            size: 20.0,
            color: "#000000".to_owned(),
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
