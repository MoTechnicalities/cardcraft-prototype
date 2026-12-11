# CardCraft Prototype v0.1.0-alpha.2

This alpha turns the CardCraft prototype into a more imaginative, immediately
useful experience. It adds safe image assets and packages a polished six-card
Home Systems Guide as the default stack.

## Included

- Typed TOML model for stacks, cards, shared backgrounds, and objects.
- Defensive validation for IDs, paths, geometry, references, and button links.
- Native `egui` Author and Present modes.
- Text, rectangle, and linked-button objects.
- Stack-relative PNG and JPEG objects with contain, cover, and stretch modes.
- Deterministic stack saving.
- Headless stack validation.
- Deterministic PNG rendering with bundled fonts.
- A six-card Home Systems Guide with original full-color artwork.
- The original relay troubleshooting stack as a compact technical example.

## Quick start

Extract the archive and launch `cardcraft-prototype` or
`cardcraft-prototype.exe`. The Home Systems Guide opens automatically.

```text
cardcraft-prototype --validate home-systems-stack
cardcraft-prototype --render home-systems-stack --card overview --output home.png
```

## Alpha limitations

- The stack format may change before a stable release.
- Scripting, MCP, undo/redo, card creation, and background editing are not
  implemented.
- Release binaries are not code-signed.
- Tablet and Home Assistant ideas are future directions, not alpha features.
- This is a community prototype and not an official ArtCraft application.

Please include the operating system, command, stack, and complete error output
when reporting a problem.
