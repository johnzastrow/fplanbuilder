# Floor Plan Builder

A simple desktop editor for building floor plans: rooms, walls, doors with swings and windows, dropped in
from an editable gallery of objects with size settings.

## Features
- Gallery of drop-in objects (rooms, doors, windows, walls, furniture, notes). Edit, add, remove, import
  and export gallery items; each has size parameters.
- Doors and windows snap into the nearest wall and take its thickness. Rooms that share an edge share a wall.
- Units: millimetres, centimetres, metres, feet and inches, or inches. Type sizes in any unit (900mm, 8' 6").
- Plan assistant: describe a plan in words and an AI draws it (Claude Code on this computer, or an Anthropic
  API key in `ANTHROPIC_API_KEY`).
- PDF report: summary, whole plan, a zoomed page per room, and lists of every object with its properties.
  Choose paper, colour or black and white, and what the pictures show.
- SVG export at 1:50; undo and redo; plans saved as `.fplan` (JSON).

## Download
**Windows:** get `fplanbuilder-windows-x86_64-setup.exe` from the Releases page and run it. It installs
for your user only (no administrator needed) and adds Floor Plan Builder to the Start menu. Remove it
from Settings > Apps. To run without installing, use the `.zip` instead.

**Linux and macOS:** get the file for your system from the Releases page, unpack it and run
`fplanbuilder`.

The programs are not code-signed, so Windows SmartScreen and macOS Gatekeeper may warn the first time.

## Command line
- `fplanbuilder plan.fplan` opens a plan.
- `fplanbuilder --report out.pdf [plan.fplan] [--units ft-in]` writes the PDF report without the window.
- `fplanbuilder --ask "a 10 x 8 m flat with two bedrooms" --out plan.fplan` asks the assistant without the window.
- `fplanbuilder --screenshot shot.png` saves a picture of the window and exits.

On Windows, PowerShell and Command Prompt do not wait for a windowed program. To wait for it in a
script, use `Start-Process -Wait` (PowerShell) or `start /wait` (Command Prompt).

## Building
Install Rust (https://rustup.rs), then `cargo build --release`. On Linux, first install
`libgtk-3-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev`.

To build the Windows setup program, install Inno Setup 6, then run
`ISCC /DAppVersion=<version> installer\fplanbuilder.iss`.
