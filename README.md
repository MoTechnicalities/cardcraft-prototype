# CardCraft prototype

A small, pure-Rust proof of concept for
[ArtCraft issue #3082](https://github.com/storytold/artcraft/issues/3082):
a transparent, folder-backed card stack with a native spatial canvas.

This repository intentionally proves only two things:

1. a stack can be represented as deterministic, reviewable TOML files; and
2. those files can drive a useful native card canvas without a browser runtime.

It is a community prototype, not an official ArtCraft application.

## Alpha release

The latest public alpha is **`v0.1.0-alpha.2`**. It is an intentionally small,
experimental vertical slice for contributors and curious testers—not a stable
application or stack format commitment.

The current development build is **`0.2.0-alpha.9`** and begins the
Craft-aligned editing milestone described below. It has not yet been published
as a GitHub release.

Prebuilt archives for 64-bit Linux, 64-bit Windows, and Apple Silicon macOS are
available from [GitHub Releases](https://github.com/MoTechnicalities/cardcraft-prototype/releases).
Each archive contains the executable, this README, the license, the featured
Home Systems Guide, and the smaller relay troubleshooting stack. Extract the
archive and run `cardcraft-prototype` (or `cardcraft-prototype.exe` on Windows).
The executable finds the featured stack beside itself, even when launched from
another working directory.

The binaries are not code-signed. Windows SmartScreen or macOS Gatekeeper may
therefore ask for confirmation. Linux users need a graphical desktop with
standard X11 or Wayland runtime libraries to open the interactive canvas;
`--validate` and `--render` remain headless.

Expect missing features, format changes, and rough edges. Please report
reproducible findings through
[GitHub Issues](https://github.com/MoTechnicalities/cardcraft-prototype/issues).

## Why cards?

Apple's HyperCard introduced many people to a radically approachable idea: a
computer application could be a collection of visual cards that ordinary users
could arrange, link, search, and make interactive. A card could be a record, a
page, a diagram, a form, or a scene. Shared backgrounds provided consistent
structure, while buttons and scripts turned static information into something
people could explore and use.

That combination produced much more than electronic index cards. People built
custom databases, educational lessons, museum exhibits, visual reference works,
interactive fiction, troubleshooting guides, inventories, simulations, and
small applications shaped around their own work. The enduring idea was not the
classic Macintosh appearance; it was giving people control over both their data
and the interface surrounding it.

CardCraft explores how that idea could work today:

- **Visual knowledge maps** with full-color diagrams and clickable detail areas.
- **Interactive manuals and field guides** that connect equipment images,
  procedures, reference material, and troubleshooting paths.
- **Local records and collections** with purpose-built cards instead of rigid
  forms imposed by a hosted service.
- **Guided workflows** for maintenance, training, checklists, and branching
  decision paths.
- **Educational stacks and simulations** that invite exploration rather than
  presenting another linear document.
- **Interactive stories and exhibits** assembled from scenes, maps, text,
  images, sound, and links.
- **Personal and household systems** such as home-system maps, appliance
  records, project dashboards, and maintenance histories.

The modern opportunity goes further. A future local agent could generate a
stack from notes, manuals, photographs, or structured data; place objects and
connect cards through MCP; validate the result; and render every card for human
review. The finished stack would still be transparent files under the user's
control, suitable for Git, backups, search, hand editing, and long-term
ownership.

This prototype is deliberately small, but it is intended as a buildable seed
for that larger open-source possibility.

## Featured application: Home Systems Guide

The packaged default is a six-card household guide designed to feel like a
small, useful application rather than a format demonstration. It combines
shared navigation, original full-color artwork, visual system summaries,
emergency guidance, maintenance planning, and links between:

- the whole-home overview;
- climate and comfort;
- water and shutoffs;
- electrical power and energy;
- household safety; and
- a recurring care plan.

![Home Systems Guide overview](examples/rendered/home-systems-overview.png)

The content is illustrative rather than a substitute for professional or
emergency guidance. Its purpose is to show how a family, technician, educator,
or local agent could shape a stack around a real place and progressively add
records, diagrams, procedures, live data, and approved actions.

The original two-card relay troubleshooting stack remains in
[`examples/demo-stack`](examples/demo-stack) as a compact technical example.

## What works

- Load and validate a stack folder.
- Parse stack metadata, cards, shared backgrounds, and objects.
- Render text, rectangles, images, and link buttons on an `egui` canvas.
- Switch between **Author** and **Present** modes.
- Open stacks containing objects in **Present** mode and reserve **Author** mode for blank stacks.
- Select one object or Shift-select several card-layer objects.
- Drag and keyboard-nudge selections, and resize a single object with its corner handle.
- Undo or redo additions, deletions, inspector changes, moves, and resizes.
- Group every continuous move or resize gesture into one undo step.
- Use the Craft File, Edit, Tools, and Objects menus for saving, mode changes,
  undo/redo, deletion, and object creation.
- Create, duplicate, rename, delete, and reorder cards through undoable typed edits.
- Refuse card deletion while another card or background still links to it.
- Set the start card and navigate through a Craft **Go** menu with Home, Back,
  Previous, Next, First, and Last commands.
- Keep Go Back navigation history separate from document undo history.
- Remove a deleted card file safely when the updated stack is saved.
- Add and delete text, rectangle, and button objects.
- Cut, copy, paste, duplicate, and select all card-layer objects with
  collision-safe copied IDs.
- Bring objects forward or backward, send them to the front or back, and align
  selected edges or centers through undoable typed edits.
- Distribute three or more selected objects with equal horizontal or vertical
  gaps in one undoable operation.
- Group and ungroup objects with Ctrl/Cmd+G and Ctrl/Cmd+Shift+G. Selecting a
  grouped member selects the group so move, delete, copy, order, align, and
  distribute operations treat it as one unit.
- Preserve groups through transparent TOML IDs and assign fresh group IDs to
  duplicated or pasted groups so copies remain independent.
- Choose text, rectangle, and button colors visually or enter exact hexadecimal
  values; buttons now persist independent fill, outline, and label colors.
- Navigate between cards through button targets.
- Save deterministic, human-readable TOML.
- Reject duplicate IDs, unsafe paths, invalid geometry, missing backgrounds, and broken card links.
- Validate stack-relative PNG and JPEG assets without permitting path traversal.
- Validate a stack without starting the GUI.
- Render any card to a deterministic PNG without starting the GUI.

Scripting, MCP, rich text, card creation, and background editing are deliberately outside this prototype.

## Run it

The default command opens the included Home Systems Guide:

```bash
cargo run
```

Open another stack folder:

```bash
cargo run -- /path/to/my-stack
```

## Install from source on Linux

The local installer builds the optimized binary and installs a versioned,
per-user bundle without `sudo`:

```bash
bash scripts/install-local.sh
```

It installs:

- the binary and both example stacks under
  `~/.local/lib/cardcraft-prototype/VERSION/`;
- a stable `~/.local/bin/cardcraft-prototype` command;
- a desktop launcher under `~/.local/share/applications/`; and
- the CardCraft application icon under the user icon theme.

The launcher and command open the Home Systems Guide by default. Set `PREFIX`
or `XDG_DATA_HOME` before running the script to override the standard per-user
locations.

Validate without opening a window:

```bash
cargo run -- --validate examples/home-systems-stack
```

Render a card to PNG without opening a window:

```bash
cargo run -- --render examples/home-systems-stack --card overview --output home.png
```

The renderer uses the same resolved scene as the interactive canvas: shared-background
objects first, followed by card objects in file order. It uses an embedded Ubuntu font,
with an embedded Hack fallback for symbols, so text rendering does not depend on fonts
installed on the workstation or CI runner. The logical canvas size is currently used
as the PNG pixel size.

![Headless render of the relay demo home card](examples/rendered/home.png)

## Stack-as-a-folder format

```text
demo-stack/
├── stack.toml
├── backgrounds/
│   └── standard.toml
└── cards/
    ├── 001_home.toml
    └── 002_relay.toml
```

`stack.toml` is the index and owns the stable order of cards:

```toml
format_version = 1
title = "Relay Troubleshooting"
start_card = "home"

[canvas]
width = 960.0
height = 600.0

[[backgrounds]]
id = "standard"
file = "backgrounds/standard.toml"

[[cards]]
id = "home"
file = "cards/001_home.toml"
```

A card references a shared background and contains spatial objects:

```toml
id = "home"
title = "System overview"
background = "standard"

[[objects]]
type = "text"
id = "title"
x = 64.0
y = 56.0
width = 600.0
height = 60.0
text = "Relay Control — Troubleshooting Map"
size = 34.0
color = "#164e63"

[[objects]]
type = "button"
id = "relay-hotspot"
x = 630.0
y = 307.0
width = 180.0
height = 58.0
label = "Inspect relay →"
target = "relay"
```

Images use stack-relative asset paths and an explicit fit mode:

```toml
[[objects]]
type = "image"
id = "home-cutaway"
x = 548.0
y = 96.0
width = 612.0
height = 530.0
asset = "assets/home-systems.png"
fit = "contain"
```

Supported fit modes are `contain`, `cover`, and `stretch`. Asset paths receive
the same traversal protection as card and background files, and must resolve
inside the stack directory to a decodable PNG or JPEG.

See [`examples/demo-stack`](examples/demo-stack) for the complete format.

## Format invariants

- `format_version` is currently `1`.
- Card, background, and object IDs are stable and unique within their scopes.
- Files referenced by `stack.toml` must be relative normal paths. Absolute paths and `..` traversal are rejected.
- Every object must use positive finite dimensions and remain inside the logical canvas.
- Every background and button target must resolve.
- Every image must use a safe stack-relative path and decode as PNG or JPEG.
- Serialization follows the Rust model's stable field order.
- Saves use a temporary file in the destination directory before replacement.

These constraints make the format safe to inspect and practical for Git, `ripgrep`, backup tools, and future MCP clients.

## Architecture

```text
src/model.rs    Typed stack, card, background, and object model
src/edit.rs     Typed, reversible CardCraft document edits
src/storage.rs  TOML loading, validation, deterministic saving, tests
src/app.rs      Craft-hosted authoring and presentation canvas
src/render.rs   Deterministic tiny-skia PNG renderer with embedded fonts
src/main.rs     GUI launcher, validator, and headless render command
```

CardCraft pins an exact `craft-libs` revision and its matching Storytold egui/winit
forks. The Craft shell installs the shared runtime, `craft-menu` supplies the first
command menu, and `craft-behavior` supplies gesture-aware edit history. CardCraft
continues to own its document model, typed edits, validation, and rendering.

The parser and resolved scene are intentionally independent from either renderer.
A future MCP server should apply the same typed edits used by the UI, then call the
model, storage, and renderer directly instead of automating mouse input. Agents can
render a changed card, inspect the PNG, and compare the result in CI without launching
`egui`.

## Next useful contributions

1. Add reusable style presets, line objects, and drawing tools.
2. Move canvas navigation, snapping, guides, and tool gestures onto
   `craft-ui-canvas`.
3. Add shared-background creation, assignment, editing, and reordering through
   typed edits.
4. Expose the same edits through `craft-mcp-server` and the CLI.
5. Add a sandboxed event model only after the object and permission models stabilize.

The high-value MCP milestone is an agent creating a third card, placing objects, linking it into the demo, validating the result, and rendering a preview—all without touching UI internals.

## Development

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
cargo run -- --validate examples/demo-stack
cargo run -- --validate examples/home-systems-stack
cargo run -- --render examples/home-systems-stack --card overview --output target/home-systems-overview.png
```

## License

Licensed under the MIT License.
