use std::{
    env, io,
    path::{Path, PathBuf},
    process::ExitCode,
};

use cardcraft_prototype::{app::CardCraftApp, load_stack, render_card_to_png};
use eframe::egui;

#[derive(Debug, Eq, PartialEq)]
enum Command {
    Gui(PathBuf),
    Validate(PathBuf),
    Render {
        root: PathBuf,
        card: String,
        output: PathBuf,
    },
    Help,
}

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
    match parse_arguments(env::args().skip(1))? {
        Command::Help => print_help(),
        Command::Validate(root) => {
            let project = load_stack(&root)?;
            println!(
                "Valid stack \"{}\": {} cards, {} backgrounds, {} × {} canvas",
                project.manifest.title,
                project.cards.len(),
                project.backgrounds.len(),
                project.manifest.canvas.width,
                project.manifest.canvas.height
            );
        }
        Command::Render { root, card, output } => {
            let project = load_stack(&root)?;
            render_card_to_png(&project, &card, &output)?;
            println!("Rendered card \"{card}\" to {}", output.display());
        }
        Command::Gui(root) => run_gui(&root)?,
    }
    Ok(())
}

fn run_gui(root: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let project = load_stack(root)?;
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

fn parse_arguments(mut arguments: impl Iterator<Item = String>) -> Result<Command, io::Error> {
    let Some(first) = arguments.next() else {
        return Ok(Command::Gui(default_stack_path()));
    };
    match first.as_str() {
        "--help" | "-h" => Ok(Command::Help),
        "--validate" => {
            let root = arguments
                .next()
                .map(PathBuf::from)
                .unwrap_or_else(default_stack_path);
            reject_extra_argument(arguments)?;
            Ok(Command::Validate(root))
        }
        "--render" => {
            let root = arguments
                .next()
                .map(PathBuf::from)
                .ok_or_else(|| invalid_argument("--render requires a stack folder"))?;
            let mut card = None;
            let mut output = None;
            while let Some(flag) = arguments.next() {
                match flag.as_str() {
                    "--card" if card.is_none() => {
                        card = Some(required_value(&mut arguments, "--card")?);
                    }
                    "--output" if output.is_none() => {
                        output = Some(PathBuf::from(required_value(&mut arguments, "--output")?));
                    }
                    "--card" | "--output" => {
                        return Err(invalid_argument(format!(
                            "{flag} was supplied more than once"
                        )));
                    }
                    _ => {
                        return Err(invalid_argument(format!(
                            "unexpected render option: {flag}"
                        )));
                    }
                }
            }
            Ok(Command::Render {
                root,
                card: card.ok_or_else(|| invalid_argument("--render requires --card CARD_ID"))?,
                output: output
                    .ok_or_else(|| invalid_argument("--render requires --output FILE.png"))?,
            })
        }
        _ if first.starts_with('-') => Err(invalid_argument(format!("unknown option: {first}"))),
        _ => {
            reject_extra_argument(arguments)?;
            Ok(Command::Gui(PathBuf::from(first)))
        }
    }
}

fn required_value(
    arguments: &mut impl Iterator<Item = String>,
    flag: &str,
) -> Result<String, io::Error> {
    arguments
        .next()
        .filter(|value| !value.starts_with("--"))
        .ok_or_else(|| invalid_argument(format!("{flag} requires a value")))
}

fn reject_extra_argument(mut arguments: impl Iterator<Item = String>) -> Result<(), io::Error> {
    if let Some(extra) = arguments.next() {
        return Err(invalid_argument(format!("unexpected argument: {extra}")));
    }
    Ok(())
}

fn invalid_argument(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}

fn default_stack_path() -> PathBuf {
    if let Ok(executable) = env::current_exe()
        && let Some(directory) = executable.parent()
    {
        let bundled_guide = directory.join("home-systems-stack");
        if bundled_guide.join("stack.toml").is_file() {
            return bundled_guide;
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/home-systems-stack")
}

fn print_help() {
    println!(
        "CardCraft prototype\n\nUsage:\n  cardcraft-prototype [STACK_FOLDER]\n  cardcraft-prototype --validate [STACK_FOLDER]\n  cardcraft-prototype --render STACK_FOLDER --card CARD_ID --output FILE.png"
    );
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{Command, parse_arguments};

    #[test]
    fn parses_render_command() {
        let command = parse_arguments(
            [
                "--render",
                "examples/demo-stack",
                "--card",
                "home",
                "--output",
                "home.png",
            ]
            .into_iter()
            .map(str::to_owned),
        )
        .expect("render command should parse");

        assert_eq!(
            command,
            Command::Render {
                root: PathBuf::from("examples/demo-stack"),
                card: "home".to_owned(),
                output: PathBuf::from("home.png"),
            }
        );
    }

    #[test]
    fn render_requires_output() {
        let error = parse_arguments(
            ["--render", "examples/demo-stack", "--card", "home"]
                .into_iter()
                .map(str::to_owned),
        )
        .expect_err("missing output should fail");

        assert_eq!(error.to_string(), "--render requires --output FILE.png");
    }
}
