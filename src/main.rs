use std::{env, path::PathBuf, process::ExitCode};

use cardcraft_prototype::{app::CardCraftApp, load_stack};
use eframe::egui;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("cardcraft: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = env::args().skip(1);
    let first = arguments.next();
    if first.as_deref() == Some("--help") || first.as_deref() == Some("-h") {
        print_help();
        return Ok(());
    }

    let (validate_only, root) = if first.as_deref() == Some("--validate") {
        let root = arguments
            .next()
            .map(PathBuf::from)
            .unwrap_or_else(default_stack_path);
        (true, root)
    } else {
        (
            false,
            first.map(PathBuf::from).unwrap_or_else(default_stack_path),
        )
    };

    let project = load_stack(&root)?;
    if validate_only {
        println!(
            "Valid stack \"{}\": {} cards, {} backgrounds, {} × {} canvas",
            project.manifest.title,
            project.cards.len(),
            project.backgrounds.len(),
            project.manifest.canvas.width,
            project.manifest.canvas.height
        );
        return Ok(());
    }

    let title = format!("CardCraft — {}", project.manifest.title);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "CardCraft",
        options,
        Box::new(move |_creation_context| Ok(Box::new(CardCraftApp::new(project)))),
    )?;
    Ok(())
}

fn default_stack_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/demo-stack")
}

fn print_help() {
    println!(
        "CardCraft prototype\n\nUsage:\n  cardcraft-prototype [STACK_FOLDER]\n  cardcraft-prototype --validate [STACK_FOLDER]"
    );
}
