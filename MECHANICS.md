# Floor Plan Builder - mechanics sheet

The target is CADCraft, a Rust/egui CAD application (MIT OR Apache-2.0). Its installed program,
/Applications/CADCraft.app/Contents/MacOS/CADCraft (version 0.20.1, sha256 bdf0063f...), was opened and
decompiled for the interaction rules; drawing sizes come from its sample apartment drawing. The built-in
decompiler was used (Ghidra's decompiler is not built on this Mac), and its register-level output was
read against the matching open source to name the constants. Our code is written from this sheet, not copied.

## Interaction rules from the compiled program
| Rule | Value / formula | Where (arm64 slice) |
|---|---|---|
| Wheel zoom | factor = exp(clamp(wheel_points / 300 * ZOOMFACTOR / 60, -40, 40)) | `cadcraft_ui_egui::canvas::show` 0x101486cc0, code at 0x101487660-0x1014876a0: constants 60.0 (0x404e...), 300.0 (0x4072c...), 40.0 (0x4044...), then exp |
| Wheel amount | sum of the frame's wheel events in points (line = line_scroll_speed, page = view height) | `canvas::pick::wheel_zoom_points` 0x10134e1fc (event tag 0x19, per-unit multipliers, 1.0 for points) |
| ZOOMFACTOR default | 60 (about 18% per wheel step) | name string 0x1025533f9 used by `Settings::serialize` 0x100db6f38; default in settings source |
| Grid spacing | start at the grid unit, multiply by 5 until at least 8 px apart (at most 40 times) | `canvas::grid::draw_grid` 0x101494bc0: 20 unrolled pairs of `fmov #8.0` / `fmov #5.0` |
| Major grid lines | every 5 minor lines (GRIDMAJOR 5) | draw_grid 0x101494bc0 (`fmov d1,#5.0`) |
| Pick tolerance | PICKBOX 3 px x 1.5 = 4.5 px | `pickbox` string 0x1025534b5 (Settings::serialize 0x100db7238); 1.5 rule in canvas hover pick |
| Snap aperture | 10 px | `aperture` string 0x102538cc8 (used by `cmd::edit::run_select` 0x100a729d4) |
| Grip square | 2 x GRIPSIZE (5) = 10 px; hover area 2 px larger | `gripsize` string 0x102554540 (Settings::serialize 0x100db7338) |
| Ortho / snap / grid defaults | ortho off, snap off, grid on | `orthomode` 0x1025533d4, `snapunit` 0x102544070, `gridunit` 0x102544078 |

Deliberate departures for ease of use: snap to grid and straight walls start ON (the original starts them
off), and the grid unit is 50 mm (the original's 0.5 is unitless).

Sources:
- `examples/apartment.dxf` - the floor plan the original shows in its README screenshot
  (layers A-WALL, A-GLAZ, A-DOOR, A-ANNO, A-DIMS; entity coordinates in millimetres).
- `crates/ui-egui/src/theme.rs` lines 131-170 - dark theme colour tokens.
- `docs/images/ui-apartment.png` - the look (grey walls, blue windows, green door swings,
  yellow room names with areas, cyan dimensions with architectural ticks).

## Units
| Value | Rule | Source |
|---|---|---|
| Drawing unit | millimetres | apartment.dxf coordinates (12000 x 8000 shell) |
| Room area | m², one decimal | README screenshot ("34.6 m²") |

## Walls
| Value | Number | Source |
|---|---|---|
| Exterior wall thickness | 200 mm | A-WALL outer/inner polylines 0..12000 and 200..11800 |
| Interior wall thickness | 100 mm | A-WALL polyline x 7000..7100 |
| Wall look | filled grey band | A-HATC (colour 8) over A-WALL |
| Rooms | rectangles; walls centred on the outline so neighbours share one wall | our design (simplification of the original's separate wall polylines) |

## Doors (layer A-DOOR, colour 3 green)
| Value | Number | Source |
|---|---|---|
| Door width (bedroom) | 900 mm | ARC radius 900 at (7100,1500) |
| Door width (bath) | 800 mm | ARC radius 800 at (9000,5000) |
| Swing sweep | 90° | ARC 0..90 and 270..0 |
| Symbol | leaf line from hinge + arc of radius = width | LINE + ARC pairs |
| Opening gap in wall | yes | A-WALL broken at 1500..2400 |

## Windows (layer A-GLAZ, colour 5 blue)
| Value | Number | Source |
|---|---|---|
| Window width | 2000 mm (three on the front, one on the side) | LWPOLYLINE 1500..3500, 4200..6200, 8600..10600, 4300..6300 |
| Small window | 1400 mm | LWPOLYLINE 5800..7200 on the right wall |
| Symbol | frame rectangle through the wall + glass line on the centre line | LWPOLYLINE + LINE at wall mid |

## Colours (screen palette)
| Token | Value | Source |
|---|---|---|
| Canvas | #22282f | theme.rs `canvas` |
| Panels | #3c4452 | theme.rs `panel` |
| Toolbar | #3b4453 | theme.rs `chrome` |
| Grid minor / major | #29303a / #313945 | theme.rs `grid_minor`/`grid_major` |
| Selection | #4a8fff | theme.rs `selection` |
| Grips | #2f6bff, hot #ff3b3b | theme.rs `grip`/`grip_hot` |
| Snap marker / door green | #2fd062 | theme.rs `snap` |
| Dimension cyan | #26c6e8 | theme.rs `grip_dyn` (closest cyan token; ACI 4 in the DXF) |
| Window blue | #4f7dff | estimated from ACI 5 on dark canvas |
| Room label yellow | #f2e33a | estimated from ACI 2 (A-ANNO) |

## Our own rules (not in the original; estimated)
- Doors and windows snap into the nearest wall within max(250 mm, 20 px) and take its thickness and direction.
- Grid snap step 50 mm; corner snap within 12-14 px.
- Gallery defaults beyond the sourced 900/800 doors and 2000/1400 windows (1000/1600/1800 doors,
  1000/3000 windows, furniture sizes) are common building sizes, estimated.
- SVG export at 1:50 on white paper.

## Plan assistant (added at the person's request; not in the original)
- Chat panel under the drawing; also `--ask "description" [plan.fplan] --out result.fplan` without the window.
- AI choice: Automatic (Claude Code on this computer first, then an Anthropic API key from ANTHROPIC_API_KEY), or either one fixed.
- Claude Code is run as `claude -p` with the instructions on standard input, in the temporary folder; time limit 240 s.
- API model: claude-sonnet-5-5 unless FPLAN_MODEL is set.
- The reply must be one JSON object {message, mode: replace|add, objects}. Objects are read as typed plan data only,
  every value is clamped, at most 5000 objects; doors and windows are snapped into the nearest wall. One undo step.
- Measured once: a 10 x 8 m two-bedroom flat request took about 2.5 minutes through Claude Code and returned 22 objects.

## Units and report (added at the person's request; not in the original)
- Units: mm, cm, m, feet-and-inches (to the nearest 1/8"), inches. Values stay in millimetres; 1 in = 25.4 mm,
  1 ft² = 92,903.04 mm². Areas show as m² (one decimal) or ft² (whole). Any field accepts 900mm, 2.4m, 8' 6", 34".
  The plan file remembers its units.
- Show/hide: dimensions, room names, areas, doors, door swings, windows, furniture, furniture names, notes, on screen
  and (separately) in the report.
- PDF report (built-in writer, Helvetica, no embedded fonts): summary + whole plan, one zoomed page per chosen room
  (room tinted, its own dimensions, properties and contents), and schedules of every room, door, window, furniture
  item, wall and note. Paper A4/A3/Letter/Tabloid, portrait or landscape, colour or black and white.
- Views use the largest standard scale that fits (1:10 ... 1:5000), printed on each view. Report line width: 0.55 pt
  per screen pixel. Command line: `--report out.pdf [plan.fplan] [--units ft-in]`.
