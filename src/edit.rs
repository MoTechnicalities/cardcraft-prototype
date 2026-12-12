use thiserror::Error;

use crate::model::{Card, CardObject, FileEntry, StackProject};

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
    ReorderObjects {
        card_id: String,
        before: Vec<String>,
        after: Vec<String>,
    },
    InsertCard {
        index: usize,
        entry: FileEntry,
        card: Card,
    },
    RemoveCard {
        index: usize,
        entry: FileEntry,
        card: Card,
    },
    MoveCard {
        card_id: String,
        from: usize,
        to: usize,
    },
    RenameCard {
        card_id: String,
        before: String,
        after: String,
    },
    SetStartCard {
        before: String,
        after: String,
    },
}

impl StackEdit {
    pub fn label(&self) -> &'static str {
        match self {
            Self::InsertObject { .. } => "Add Object",
            Self::RemoveObject { .. } => "Delete Object",
            Self::ReplaceObject { .. } => "Edit Object",
            Self::ReorderObjects { .. } => "Reorder Objects",
            Self::InsertCard { .. } => "Add Card",
            Self::RemoveCard { .. } => "Delete Card",
            Self::MoveCard { .. } => "Move Card",
            Self::RenameCard { .. } => "Rename Card",
            Self::SetStartCard { .. } => "Set Start Card",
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
            Self::ReorderObjects {
                card_id,
                before,
                after,
            } => {
                let card = project
                    .card_mut(card_id)
                    .ok_or_else(|| EditError::CardNotFound(card_id.clone()))?;
                let current = card
                    .objects
                    .iter()
                    .map(|object| object.id().to_owned())
                    .collect::<Vec<_>>();
                if current != *before || !same_ids(before, after) {
                    return Err(EditError::ObjectOrderChanged(card_id.clone()));
                }
                let reordered = after
                    .iter()
                    .map(|id| {
                        card.objects
                            .iter()
                            .find(|object| object.id() == id)
                            .cloned()
                            .ok_or_else(|| EditError::ObjectNotFound(id.clone()))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                card.objects = reordered;
            }
            Self::InsertCard { index, entry, card } => {
                if entry.id != card.id {
                    return Err(EditError::CardEntryMismatch {
                        entry: entry.id.clone(),
                        card: card.id.clone(),
                    });
                }
                if project
                    .manifest
                    .cards
                    .iter()
                    .any(|existing| existing.id == entry.id || existing.file == entry.file)
                    || project.cards.iter().any(|existing| existing.id == card.id)
                {
                    return Err(EditError::DuplicateCard(card.id.clone()));
                }
                if *index > project.cards.len() || *index > project.manifest.cards.len() {
                    return Err(EditError::CardIndexOutOfBounds(*index));
                }
                project.manifest.cards.insert(*index, entry.clone());
                project.cards.insert(*index, card.clone());
            }
            Self::RemoveCard { index, entry, card } => {
                if project.cards.len() <= 1 {
                    return Err(EditError::CannotRemoveFinalCard);
                }
                if project.manifest.start_card == card.id {
                    return Err(EditError::CannotRemoveStartCard(card.id.clone()));
                }
                let Some(current_entry) = project.manifest.cards.get(*index) else {
                    return Err(EditError::CardIndexOutOfBounds(*index));
                };
                let Some(current_card) = project.cards.get(*index) else {
                    return Err(EditError::CardIndexOutOfBounds(*index));
                };
                if current_entry != entry || current_card != card {
                    return Err(EditError::CardChanged(card.id.clone()));
                }
                project.manifest.cards.remove(*index);
                project.cards.remove(*index);
            }
            Self::MoveCard { card_id, from, to } => {
                if *from >= project.cards.len() || *to >= project.cards.len() {
                    return Err(EditError::CardIndexOutOfBounds((*from).max(*to)));
                }
                if project.cards[*from].id != *card_id
                    || project.manifest.cards[*from].id != *card_id
                {
                    return Err(EditError::CardChanged(card_id.clone()));
                }
                let card = project.cards.remove(*from);
                let entry = project.manifest.cards.remove(*from);
                project.cards.insert(*to, card);
                project.manifest.cards.insert(*to, entry);
            }
            Self::RenameCard {
                card_id,
                before,
                after,
            } => {
                if after.trim().is_empty() {
                    return Err(EditError::EmptyCardTitle);
                }
                let card = project
                    .card_mut(card_id)
                    .ok_or_else(|| EditError::CardNotFound(card_id.clone()))?;
                if card.title != *before {
                    return Err(EditError::CardChanged(card_id.clone()));
                }
                card.title.clone_from(after);
            }
            Self::SetStartCard { before, after } => {
                if project.manifest.start_card != *before {
                    return Err(EditError::StartCardChanged);
                }
                if project.card(after).is_none() {
                    return Err(EditError::CardNotFound(after.clone()));
                }
                project.manifest.start_card.clone_from(after);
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
            Self::ReorderObjects {
                card_id,
                before,
                after,
            } => Self::ReorderObjects {
                card_id: card_id.clone(),
                before: after.clone(),
                after: before.clone(),
            },
            Self::InsertCard { index, entry, card } => Self::RemoveCard {
                index: *index,
                entry: entry.clone(),
                card: card.clone(),
            },
            Self::RemoveCard { index, entry, card } => Self::InsertCard {
                index: *index,
                entry: entry.clone(),
                card: card.clone(),
            },
            Self::MoveCard { card_id, from, to } => Self::MoveCard {
                card_id: card_id.clone(),
                from: *to,
                to: *from,
            },
            Self::RenameCard {
                card_id,
                before,
                after,
            } => Self::RenameCard {
                card_id: card_id.clone(),
                before: after.clone(),
                after: before.clone(),
            },
            Self::SetStartCard { before, after } => Self::SetStartCard {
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
    #[error("object order changed before the edit could be applied on card: {0}")]
    ObjectOrderChanged(String),
    #[error("object ID cannot change from {before} to {after}")]
    ObjectIdChanged { before: String, after: String },
    #[error("object index {index} is outside card {card_id}")]
    IndexOutOfBounds { card_id: String, index: usize },
    #[error("card ID already exists or its file path is already used: {0}")]
    DuplicateCard(String),
    #[error("card entry ID {entry} does not match card ID {card}")]
    CardEntryMismatch { entry: String, card: String },
    #[error("card changed before the edit could be applied: {0}")]
    CardChanged(String),
    #[error("card index is outside the stack: {0}")]
    CardIndexOutOfBounds(usize),
    #[error("the final card cannot be deleted")]
    CannotRemoveFinalCard,
    #[error("start card must be changed before deleting card: {0}")]
    CannotRemoveStartCard(String),
    #[error("card title must not be empty")]
    EmptyCardTitle,
    #[error("start card changed before the edit could be applied")]
    StartCardChanged,
}

fn same_ids(left: &[String], right: &[String]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut left = left.to_vec();
    let mut right = right.to_vec();
    left.sort_unstable();
    right.sort_unstable();
    left == right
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

    #[test]
    fn card_insert_move_and_reverse_keep_manifest_in_sync() {
        let mut project = project();
        let original = project.clone();
        let entry = FileEntry {
            id: "detail".to_owned(),
            file: "cards/002_detail.toml".to_owned(),
        };
        let card = Card {
            id: "detail".to_owned(),
            title: "Detail".to_owned(),
            background: None,
            objects: Vec::new(),
        };
        let insert = StackEdit::InsertCard {
            index: 1,
            entry,
            card,
        };

        insert.apply(&mut project).expect("card should insert");
        StackEdit::MoveCard {
            card_id: "detail".to_owned(),
            from: 1,
            to: 0,
        }
        .apply(&mut project)
        .expect("card should move");

        assert_eq!(project.manifest.cards[0].id, "detail");
        assert_eq!(project.cards[0].id, "detail");

        StackEdit::MoveCard {
            card_id: "detail".to_owned(),
            from: 0,
            to: 1,
        }
        .apply(&mut project)
        .expect("card should move back");
        insert
            .reversed()
            .apply(&mut project)
            .expect("insert should reverse");
        assert_eq!(project, original);
    }

    #[test]
    fn start_card_must_change_before_removal() {
        let mut project = project();
        let entry = project.manifest.cards[0].clone();
        let card = project.cards[0].clone();
        StackEdit::InsertCard {
            index: 1,
            entry: FileEntry {
                id: "detail".to_owned(),
                file: "cards/002_detail.toml".to_owned(),
            },
            card: Card {
                id: "detail".to_owned(),
                title: "Detail".to_owned(),
                background: None,
                objects: Vec::new(),
            },
        }
        .apply(&mut project)
        .expect("second card should insert");

        let error = StackEdit::RemoveCard {
            index: 0,
            entry,
            card,
        }
        .apply(&mut project)
        .expect_err("start card removal should fail");

        assert_eq!(
            error.to_string(),
            "start card must be changed before deleting card: home"
        );
    }

    fn text(id: &str, x: f32) -> CardObject {
        CardObject::Text {
            id: id.to_owned(),
            group: None,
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
