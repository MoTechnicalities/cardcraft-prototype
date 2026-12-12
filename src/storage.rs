use std::{
    collections::HashSet,
    fs,
    io::Write,
    path::{Component, Path},
};

use serde::{Serialize, de::DeserializeOwned};
use thiserror::Error;

use crate::model::{
    Background, Card, CardObject, FORMAT_VERSION, FileEntry, StackManifest, StackProject,
};

const MANIFEST_FILE: &str = "stack.toml";

#[derive(Debug, Error)]
pub enum StackError {
    #[error("could not read {path}: {source}")]
    Read {
        path: String,
        source: std::io::Error,
    },
    #[error("could not parse {path}: {source}")]
    Parse {
        path: String,
        source: toml::de::Error,
    },
    #[error("could not serialize {path}: {source}")]
    Serialize {
        path: String,
        source: toml::ser::Error,
    },
    #[error("could not write {path}: {source}")]
    Write {
        path: String,
        source: std::io::Error,
    },
    #[error("stack validation failed:\n- {0}")]
    Validation(String),
}

pub fn load_stack(root: impl AsRef<Path>) -> Result<StackProject, StackError> {
    let root = root.as_ref();
    let manifest_path = root.join(MANIFEST_FILE);
    let manifest: StackManifest = read_toml(&manifest_path)?;

    let backgrounds = manifest
        .backgrounds
        .iter()
        .map(|entry| read_entry(root, entry))
        .collect::<Result<Vec<Background>, StackError>>()?;
    let cards = manifest
        .cards
        .iter()
        .map(|entry| read_entry(root, entry))
        .collect::<Result<Vec<Card>, StackError>>()?;

    let project = StackProject {
        root: root.to_path_buf(),
        manifest,
        backgrounds,
        cards,
    };
    validate_stack(&project)?;
    Ok(project)
}

pub fn save_stack(project: &StackProject) -> Result<(), StackError> {
    validate_stack(project)?;
    let manifest_path = project.root.join(MANIFEST_FILE);
    let previous_manifest = manifest_path
        .is_file()
        .then(|| read_toml::<StackManifest>(&manifest_path))
        .transpose()?;

    for entry in &project.manifest.backgrounds {
        let background = project
            .backgrounds
            .iter()
            .find(|background| background.id == entry.id)
            .ok_or_else(|| validation_error(format!("missing background '{}'", entry.id)))?;
        write_toml_atomic(&project.root.join(&entry.file), background)?;
    }

    for entry in &project.manifest.cards {
        let card = project
            .cards
            .iter()
            .find(|card| card.id == entry.id)
            .ok_or_else(|| validation_error(format!("missing card '{}'", entry.id)))?;
        write_toml_atomic(&project.root.join(&entry.file), card)?;
    }

    write_toml_atomic(&manifest_path, &project.manifest)?;
    if let Some(previous_manifest) = previous_manifest {
        remove_stale_card_files(project, &previous_manifest)?;
    }

    Ok(())
}

fn remove_stale_card_files(
    project: &StackProject,
    previous_manifest: &StackManifest,
) -> Result<(), StackError> {
    let live_paths = project
        .manifest
        .cards
        .iter()
        .chain(&project.manifest.backgrounds)
        .map(|entry| entry.file.as_str())
        .collect::<HashSet<_>>();
    for entry in &previous_manifest.cards {
        if live_paths.contains(entry.file.as_str()) {
            continue;
        }
        let relative = Path::new(&entry.file);
        if !is_safe_relative_path(relative) {
            return Err(validation_error(format!(
                "refusing to remove unsafe former card path '{}'",
                entry.file
            )));
        }
        let path = project.root.join(relative);
        if path.exists() {
            fs::remove_file(&path).map_err(|source| StackError::Write {
                path: path.display().to_string(),
                source,
            })?;
        }
    }
    Ok(())
}

pub fn validate_stack(project: &StackProject) -> Result<(), StackError> {
    let mut errors = Vec::new();
    if project.manifest.format_version != FORMAT_VERSION {
        errors.push(format!(
            "unsupported format_version {}; expected {FORMAT_VERSION}",
            project.manifest.format_version
        ));
    }
    if project.manifest.title.trim().is_empty() {
        errors.push("stack title must not be empty".to_owned());
    }
    if !project.manifest.canvas.width.is_finite()
        || !project.manifest.canvas.height.is_finite()
        || project.manifest.canvas.width <= 0.0
        || project.manifest.canvas.height <= 0.0
    {
        errors.push("canvas width and height must be positive finite numbers".to_owned());
    }

    validate_entries("card", &project.manifest.cards, &mut errors);
    validate_entries("background", &project.manifest.backgrounds, &mut errors);

    let card_ids = project
        .cards
        .iter()
        .map(|card| card.id.as_str())
        .collect::<HashSet<_>>();
    let background_ids = project
        .backgrounds
        .iter()
        .map(|background| background.id.as_str())
        .collect::<HashSet<_>>();

    if !card_ids.contains(project.manifest.start_card.as_str()) {
        errors.push(format!(
            "start_card '{}' does not exist",
            project.manifest.start_card
        ));
    }

    validate_loaded_ids(
        "card",
        &project.manifest.cards,
        project.cards.iter().map(|card| card.id.as_str()),
        &mut errors,
    );
    validate_loaded_ids(
        "background",
        &project.manifest.backgrounds,
        project
            .backgrounds
            .iter()
            .map(|background| background.id.as_str()),
        &mut errors,
    );

    for card in &project.cards {
        if card.title.trim().is_empty() {
            errors.push(format!("card '{}' has an empty title", card.id));
        }
        if let Some(background) = &card.background
            && !background_ids.contains(background.as_str())
        {
            errors.push(format!(
                "card '{}' references missing background '{background}'",
                card.id
            ));
        }
        validate_objects(
            &format!("card '{}'", card.id),
            &card.objects,
            &card_ids,
            &project.root,
            project.manifest.canvas,
            &mut errors,
        );
    }

    for background in &project.backgrounds {
        if background.title.trim().is_empty() {
            errors.push(format!("background '{}' has an empty title", background.id));
        }
        validate_objects(
            &format!("background '{}'", background.id),
            &background.objects,
            &card_ids,
            &project.root,
            project.manifest.canvas,
            &mut errors,
        );
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(StackError::Validation(errors.join("\n- ")))
    }
}

fn validate_entries(kind: &str, entries: &[FileEntry], errors: &mut Vec<String>) {
    let mut ids = HashSet::new();
    let mut files = HashSet::new();
    for entry in entries {
        if entry.id.trim().is_empty() {
            errors.push(format!("{kind} id must not be empty"));
        } else if !ids.insert(entry.id.as_str()) {
            errors.push(format!("duplicate {kind} id '{}'", entry.id));
        }
        if !is_safe_relative_path(Path::new(&entry.file)) {
            errors.push(format!(
                "{kind} '{}' has unsafe file path '{}'",
                entry.id, entry.file
            ));
        } else if !files.insert(entry.file.as_str()) {
            errors.push(format!("duplicate {kind} file '{}'", entry.file));
        }
    }
}

fn validate_loaded_ids<'a>(
    kind: &str,
    entries: &[FileEntry],
    loaded_ids: impl Iterator<Item = &'a str>,
    errors: &mut Vec<String>,
) {
    let declared = entries
        .iter()
        .map(|entry| entry.id.as_str())
        .collect::<HashSet<_>>();
    let loaded = loaded_ids.collect::<HashSet<_>>();
    for id in &loaded {
        if !declared.contains(id) {
            errors.push(format!(
                "loaded {kind} '{id}' is not declared in stack.toml"
            ));
        }
    }
    for entry in entries {
        if !loaded.contains(entry.id.as_str()) {
            errors.push(format!("declared {kind} '{}' was not loaded", entry.id));
        }
    }
}

fn validate_objects(
    owner: &str,
    objects: &[CardObject],
    card_ids: &HashSet<&str>,
    root: &Path,
    canvas: crate::model::CanvasSize,
    errors: &mut Vec<String>,
) {
    let mut object_ids = HashSet::new();
    for object in objects {
        if object.id().trim().is_empty() {
            errors.push(format!("{owner} has an object with an empty id"));
        } else if !object_ids.insert(object.id()) {
            errors.push(format!("{owner} has duplicate object id '{}'", object.id()));
        }
        if object.group().is_some_and(|group| group.trim().is_empty()) {
            errors.push(format!(
                "{owner} object '{}' has an empty group id",
                object.id()
            ));
        }

        let (x, y) = object.position();
        let (width, height) = object.size();
        if ![x, y, width, height].iter().all(|value| value.is_finite())
            || x < 0.0
            || y < 0.0
            || width <= 0.0
            || height <= 0.0
            || x + width > canvas.width
            || y + height > canvas.height
        {
            errors.push(format!(
                "{owner} object '{}' must fit within the canvas using positive finite dimensions",
                object.id()
            ));
        }

        if let CardObject::Button { target, .. } = object
            && !card_ids.contains(target.as_str())
        {
            errors.push(format!(
                "{owner} button '{}' targets missing card '{target}'",
                object.id()
            ));
        }

        if let CardObject::Image { asset, .. } = object {
            validate_image_asset(owner, object.id(), root, asset, errors);
        }
    }
}

fn validate_image_asset(
    owner: &str,
    object_id: &str,
    root: &Path,
    asset: &str,
    errors: &mut Vec<String>,
) {
    let relative = Path::new(asset);
    if !is_safe_relative_path(relative) {
        errors.push(format!(
            "{owner} image '{object_id}' has unsafe asset path '{asset}'"
        ));
        return;
    }
    let path = root.join(relative);
    let canonical_root = match fs::canonicalize(root) {
        Ok(path) => path,
        Err(error) => {
            errors.push(format!(
                "{owner} image '{object_id}' could not resolve stack root '{}': {error}",
                root.display()
            ));
            return;
        }
    };
    let canonical_asset = match fs::canonicalize(&path) {
        Ok(path) => path,
        Err(error) => {
            errors.push(format!(
                "{owner} image '{object_id}' could not read asset '{asset}': {error}"
            ));
            return;
        }
    };
    if !canonical_asset.starts_with(&canonical_root) {
        errors.push(format!(
            "{owner} image '{object_id}' asset '{asset}' resolves outside the stack"
        ));
        return;
    }
    if let Err(error) = image::ImageReader::open(&canonical_asset)
        .and_then(image::ImageReader::with_guessed_format)
        .map_err(image::ImageError::IoError)
        .and_then(image::ImageReader::decode)
    {
        errors.push(format!(
            "{owner} image '{object_id}' asset '{asset}' is not a supported PNG or JPEG: {error}"
        ));
    }
}

fn read_entry<T: DeserializeOwned>(root: &Path, entry: &FileEntry) -> Result<T, StackError> {
    if !is_safe_relative_path(Path::new(&entry.file)) {
        return Err(validation_error(format!(
            "entry '{}' has unsafe file path '{}'",
            entry.id, entry.file
        )));
    }
    read_toml(&root.join(&entry.file))
}

fn read_toml<T: DeserializeOwned>(path: &Path) -> Result<T, StackError> {
    let content = fs::read_to_string(path).map_err(|source| StackError::Read {
        path: path.display().to_string(),
        source,
    })?;
    toml::from_str(&content).map_err(|source| StackError::Parse {
        path: path.display().to_string(),
        source,
    })
}

fn write_toml_atomic(path: &Path, value: &impl Serialize) -> Result<(), StackError> {
    let mut content = toml::to_string_pretty(value).map_err(|source| StackError::Serialize {
        path: path.display().to_string(),
        source,
    })?;
    content.push('\n');

    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|source| StackError::Write {
        path: parent.display().to_string(),
        source,
    })?;
    let temporary = path.with_extension("toml.tmp");
    let mut file = fs::File::create(&temporary).map_err(|source| StackError::Write {
        path: temporary.display().to_string(),
        source,
    })?;
    file.write_all(content.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|source| StackError::Write {
            path: temporary.display().to_string(),
            source,
        })?;
    fs::rename(&temporary, path).map_err(|source| StackError::Write {
        path: path.display().to_string(),
        source,
    })
}

fn is_safe_relative_path(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && !path.is_absolute()
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

fn validation_error(message: String) -> StackError {
    StackError::Validation(message)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::{StackError, load_stack, save_stack};

    const MANIFEST: &str = r#"
format_version = 1
title = "Test Stack"
start_card = "home"

[canvas]
width = 800.0
height = 500.0

[[backgrounds]]
id = "standard"
file = "backgrounds/standard.toml"

[[cards]]
id = "home"
file = "cards/home.toml"

[[cards]]
id = "detail"
file = "cards/detail.toml"
"#;

    const BACKGROUND: &str = r##"
id = "standard"
title = "Standard"

[[objects]]
type = "rectangle"
id = "frame"
x = 10.0
y = 10.0
width = 780.0
height = 480.0
fill = "#ffffff"
stroke = "#0284c7"
"##;

    const HOME: &str = r#"
id = "home"
title = "Home"
background = "standard"

[[objects]]
type = "button"
id = "next"
x = 600.0
y = 400.0
width = 140.0
height = 50.0
label = "Details"
target = "detail"
"#;

    const DETAIL: &str = r#"
id = "detail"
title = "Detail"
background = "standard"
"#;

    #[test]
    fn load_save_reload_preserves_stack() {
        let directory = fixture();
        let project = load_stack(directory.path()).expect("fixture should load");
        save_stack(&project).expect("fixture should save");
        let reloaded = load_stack(directory.path()).expect("saved fixture should reload");

        assert_eq!(project.manifest, reloaded.manifest);
        assert_eq!(project.cards, reloaded.cards);
        assert_eq!(project.backgrounds, reloaded.backgrounds);
    }

    #[test]
    fn object_groups_survive_save_and_reload() {
        let directory = fixture();
        let mut project = load_stack(directory.path()).expect("fixture should load");
        project.cards[0].objects[0].set_group(Some("group-1".to_owned()));

        save_stack(&project).expect("grouped fixture should save");
        let reloaded = load_stack(directory.path()).expect("saved fixture should reload");

        assert_eq!(reloaded.cards[0].objects[0].group(), Some("group-1"));
    }

    #[test]
    fn save_removes_only_deleted_card_files() {
        let directory = fixture();
        let mut project = load_stack(directory.path()).expect("fixture should load");
        project.cards[0].objects.clear();
        project.cards.remove(1);
        project.manifest.cards.remove(1);

        save_stack(&project).expect("card deletion should save");

        assert!(!directory.path().join("cards/detail.toml").exists());
        assert!(directory.path().join("cards/home.toml").exists());
        let reloaded = load_stack(directory.path()).expect("saved stack should reload");
        assert_eq!(reloaded.cards.len(), 1);
        assert_eq!(reloaded.cards[0].id, "home");
    }

    #[test]
    fn missing_button_target_is_rejected() {
        let directory = fixture();
        let home_path = directory.path().join("cards/home.toml");
        fs::write(
            home_path,
            HOME.replace("target = \"detail\"", "target = \"missing\""),
        )
        .expect("fixture should update");

        let error = load_stack(directory.path()).expect_err("missing target should fail");
        assert!(
            matches!(error, StackError::Validation(message) if message.contains("targets missing card 'missing'"))
        );
    }

    #[test]
    fn empty_object_group_is_rejected() {
        let directory = fixture();
        let home_path = directory.path().join("cards/home.toml");
        fs::write(
            &home_path,
            HOME.replace("id = \"next\"", "id = \"next\"\ngroup = \"\""),
        )
        .expect("fixture should update");

        let error = load_stack(directory.path()).expect_err("empty group should fail");
        assert!(
            matches!(error, StackError::Validation(message) if message.contains("empty group id"))
        );
    }

    #[test]
    fn parent_path_escape_is_rejected() {
        let directory = fixture();
        let manifest_path = directory.path().join("stack.toml");
        fs::write(
            manifest_path,
            MANIFEST.replace("cards/home.toml", "../outside.toml"),
        )
        .expect("fixture should update");

        let error = load_stack(directory.path()).expect_err("parent path should fail");
        assert!(
            matches!(error, StackError::Validation(message) if message.contains("unsafe file path"))
        );
    }

    #[test]
    fn unsafe_image_asset_is_rejected() {
        let directory = fixture();
        let home_path = directory.path().join("cards/home.toml");
        fs::write(
            home_path,
            format!(
                "{HOME}\n{}",
                r#"
[[objects]]
type = "image"
id = "unsafe-image"
x = 40.0
y = 40.0
width = 200.0
height = 120.0
asset = "../outside.png"
"#
            ),
        )
        .expect("fixture should update");

        let error = load_stack(directory.path()).expect_err("unsafe image path should fail");
        assert!(
            matches!(error, StackError::Validation(message) if message.contains("unsafe asset path"))
        );
    }

    #[test]
    fn valid_png_asset_loads() {
        let directory = fixture();
        fs::create_dir_all(directory.path().join("assets")).expect("assets should exist");
        image::RgbaImage::from_pixel(2, 2, image::Rgba([20, 120, 200, 255]))
            .save(directory.path().join("assets/sample.png"))
            .expect("image should write");
        let home_path = directory.path().join("cards/home.toml");
        fs::write(
            home_path,
            format!(
                "{HOME}\n{}",
                r#"
[[objects]]
type = "image"
id = "sample-image"
x = 40.0
y = 40.0
width = 200.0
height = 120.0
asset = "assets/sample.png"
fit = "contain"
"#
            ),
        )
        .expect("fixture should update");

        load_stack(directory.path()).expect("valid PNG asset should load");
    }

    fn fixture() -> tempfile::TempDir {
        let directory = tempdir().expect("temporary directory should exist");
        fs::create_dir_all(directory.path().join("cards")).expect("cards should exist");
        fs::create_dir_all(directory.path().join("backgrounds")).expect("backgrounds should exist");
        fs::write(directory.path().join("stack.toml"), MANIFEST).expect("manifest should write");
        fs::write(
            directory.path().join("backgrounds/standard.toml"),
            BACKGROUND,
        )
        .expect("background should write");
        fs::write(directory.path().join("cards/home.toml"), HOME).expect("home should write");
        fs::write(directory.path().join("cards/detail.toml"), DETAIL).expect("detail should write");
        directory
    }
}
