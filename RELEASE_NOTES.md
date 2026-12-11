# CardCraft Prototype v0.1.0-alpha.1

This is the first public alpha of the CardCraft prototype: a small, pure-Rust
vertical slice exploring transparent folder-backed card stacks, a native
spatial canvas, and deterministic headless rendering.

## Included

- Typed TOML model for stacks, cards, shared backgrounds, and objects.
- Defensive validation for IDs, paths, geometry, references, and button links.
- Native `egui` Author and Present modes.
- Text, rectangle, and linked-button objects.
- Deterministic stack saving.
- Headless stack validation.
- Deterministic PNG rendering with bundled fonts.
- A two-card relay troubleshooting demonstration.

## Quick start

Extract the archive and launch `cardcraft-prototype` or
`cardcraft-prototype.exe`. The included demo stack opens automatically.

```text
cardcraft-prototype --validate demo-stack
cardcraft-prototype --render demo-stack --card home --output home.png
```

## Alpha limitations

- The stack format may change before a stable release.
- Images, scripting, MCP, undo/redo, card creation, and background editing are
  not implemented.
- Release binaries are not code-signed.
- Tablet and Home Assistant ideas are future directions, not alpha features.
- This is a community prototype and not an official ArtCraft application.

Please include the operating system, command, stack, and complete error output
when reporting a problem.
