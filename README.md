# Floor Plan Builder

A simple desktop editor for building floor plans: rooms, walls, doors with swings and windows, dropped in
from an editable gallery of objects with size settings.

## Features
- Gallery of drop-in objects (rooms, doors, windows, walls, furniture, notes). Edit, add, remove, import
  and export gallery items; each has size parameters.
- Doors and windows snap into the nearest wall and take its thickness. Rooms that share an edge share a wall.
- Units: millimetres, centimetres, metres, feet and inches, or inches. Type sizes in any unit (900mm, 8' 6").
- Plan assistant: describe a plan in words and an AI draws it (Claude Code on this computer, or an Anthropic
  API key in `ANTHROPIC_API_KEY`). Your message, the current plan and your gallery are sent to Anthropic
  when you press Send; nothing is sent otherwise. Claude Code is started without tools, so it can only answer.
- PDF report: summary, whole plan, a dimensioned sheet per room (furniture sizes, door and window
  positions, open floor), side views of each wall, and lists of every object. All measurements are
  taken inside the walls. Choose paper, colour or black and white, and what the pictures show.
- Heights (ceiling, doors, windows, furniture) can be set in the Properties panel; typical ones are
  used, and starred in the report, until you do.
- Sloped ceilings: select a room and choose "Walls and ceiling..." to see each wall face on. Drag the
  corners and breakpoints of the ceiling line, or type their distances and heights. Mirror a breakpoint,
  or a wall's whole ceiling line, to any of the other walls.
- Low ceilings: floor with less than 6' 6" of headroom (2.0 m on metric plans, or your own limit) is shaded on
  screen, in the SVG and in the report, which also gives each such room's floor area with full standing height.
- Recovery copies: unsaved changes are copied every 30 seconds, and offered at the next start if the app
  or the computer stops unexpectedly. Your own file is only changed when you save. The copies are ordinary,
  unencrypted files in your user settings folder, deleted once you save, discard or close normally.
- SVG export at 1:50; undo and redo; plans saved as `.fplan` (JSON).

## Your own furniture
**Build an item...** at the top of the gallery makes a new item: rectangle, rounded (with your own
corner radius), oval or circle, with its height and distance off the floor, previewed from above and
from the front. To share one, right-click it and choose **Export this item...**; the other person adds
it with **Import**.

![The item builder](docs/tutorial/images/10-build-chair.png)

## The model home
The app opens with a furnished example: a living and dining room, a bath, and a bedroom whose ceiling
slopes down to a low wall. Every height is filled in, so you can try each feature before drawing your own.

![The editor with the model home](docs/images/editor.png)

Shaping the bedroom's sloped ceiling, one wall at a time:

![The Walls and ceiling window](docs/images/walls-and-ceiling.png)

## Example report
[Open the full 12-page example report (PDF)](docs/example-report.pdf), made from the model home.

| Summary and whole plan | A room, dimensioned |
|---|---|
| ![Report summary page](docs/images/report-overview.png) | ![Living and dining room page](docs/images/report-room.png) |
| **A bathroom up close** | **Walls seen face on, with the slope** |
| ![Bath page](docs/images/report-bath.png) | ![Bedroom wall views](docs/images/report-walls.png) |

To make the same report yourself: `fplanbuilder --report example-report.pdf`

## Tutorial
Build a study from scratch, using each feature once, with screenshots (version 0.6.0):
[PDF](docs/tutorial/tutorial.pdf), [Markdown](docs/tutorial/tutorial.md), or
[HTML](docs/tutorial/tutorial.html) (download it and open it in a browser). The finished plan is
[study.fplan](docs/tutorial/study.fplan).

Your version is shown in the title bar, the status bar and the Help window, or run `fplanbuilder --version`.

To rebuild the HTML and PDF after editing the Markdown: `python tools/make_tutorial.py` (needs pandoc
and Microsoft Edge).

## Download
**Windows:** get `fplanbuilder-windows-x86_64-setup.exe` from the Releases page and run it. It installs
for your user only (no administrator needed) and adds Floor Plan Builder to the Start menu and desktop. Remove it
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

Every push to `main` and every pull request is tested on Windows and Linux. To run the same checks:
`cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked`. A release tag must match the
version in `Cargo.toml`, or the release stops. To try a build without touching your own gallery and recovery
copies, set `FPLAN_CONFIG_DIR` to an empty folder.

To build the Windows setup program, install Inno Setup 6, then run
`ISCC /DAppVersion=<version> installer\fplanbuilder.iss`.

## Licence
Copyright (c) 2026 John Zastrow. Licensed under the [MIT License](LICENSE-MIT) or the
[Apache License 2.0](LICENSE-APACHE), at your choice.

Every download includes [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt), with the licences of the open-source
libraries and fonts inside the app. After changing dependencies, rebuild it with
`cargo about generate about.hbs -o THIRD-PARTY-NOTICES.txt` (needs `cargo install cargo-about --features cli`).

Some interaction rules and colours follow measurements of CADCraft (MIT OR Apache-2.0), as
[MECHANICS.md](MECHANICS.md) describes. This project's code was written from those measurements, not copied.
