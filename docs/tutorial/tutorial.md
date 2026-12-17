---
title: "Floor Plan Builder Tutorial"
subtitle: "Building a study, using each feature once. For version 0.6.0."
lang: en
---

## Before you start: which version do you have?

This tutorial is for **Floor Plan Builder 0.6.0**. You can find your version in the app in three places:

- the **title bar** of the window: "Floor Plan Builder 0.6.0 - ..."
- the **status bar** along the bottom: "Version 0.6.0"
- the top of the **Help** window (press **Help** in the toolbar, as below)

It is also printed at the foot of every PDF report, and `fplanbuilder --version` prints it in a terminal.
If none of these show a version number, you have 0.3.0 or older. On Windows you can check under
**Settings > Apps > Installed apps**. Get the newest version from the project's **Releases** page.

![The Help window shows the version; so does the status bar at the bottom.](images/01-version.png)

## The window, and setting up

![A new, empty plan.](images/02-new.png)

The **toolbar** is along the top, the **gallery** of things to add is on the left, the plan is in the
middle and **Properties** is on the right. The **status bar** at the bottom shows the pointer position.

1. Press **New** in the toolbar. If the current plan has unsaved changes, you are asked what to do.
2. In the status bar, set the units to **Feet and inches**. You can type sizes in any unit at any time,
   such as `900mm`, `2.4m` or `8' 6"`.
3. Press **Hide** on the Plan assistant panel to make more room. The **Assistant** button brings it back.
4. With nothing selected, Properties holds the drawing aids. Leave **grid**, **snap** and **straight
   walls** on (F7, F9, F8). **Grid step** sets how far things snap.

## Add the room

![The study, selected. Its sizes are on the right.](images/03-room.png)

1. In the gallery under **Rooms**, click **Square room 4 x 4 m**, then click on the plan. Press **Esc**.
2. Click the room to select it. In Properties set:

| Setting | Value |
|---|---|
| Name | Study |
| Width | 12' 4 1/2" |
| Depth | 10' 4 1/2" |
| Wall thickness | 4 1/2" |
| Left (X) and Top (Y) | 0 |

Width and depth are measured to the middle of the walls, so these give **12' x 10' inside**. The report
measures inside the walls.

**Also try:** drag the room to move it, or drag a **blue square** at a corner to resize it. Then press
**Ctrl+Z** (or **Undo**) to put it back, and **Ctrl+Shift+Z** (or **Redo**) to repeat the change.

## Draw a wall for a closet

![A short wall drawn down from the top wall.](images/04-wall.png)

1. Set **Wall thickness** in the toolbar to **4 1/2"**.
2. Press **Draw walls** (or **W**). Click on the top wall about 9' from the left, move down about 3',
   click again, then press **Esc**.
3. Press **Select** (or **V**) and click the new wall. In Properties set Start X and End X to **9' 2"**,
   Start Y to **0** and End Y to **3'**.

## Add a door

![After clicking Door 800: set its sizes before placing it.](images/05-pick-door.png)

In the gallery click **Door 800**, then move over the bottom wall. The door snaps into the wall and takes
its thickness. Click to place it, then press **Esc**.

![The door in place, with its settings.](images/06-door.png)

Select the door and set **Width** to 2' 8". The **Style** list also offers double, sliding and open
doorways. **Swing angle**, **Hinge** and **Opens** control how it is drawn.

**Also try:** press **F** (or **Flip**) to open it the other way, and **H** (or **Swap hinge**) to move
the hinge. Press each again to restore it.

## Add a window

![A window in the top wall.](images/07-window.png)

Click **Window 1400** in the gallery and place it on the top wall, left of the closet wall. Set **Width**
4', **Height** 4' and **Sill height** 3' (the sill is the floor to the bottom of the window). **Panes**
and **Double glazing** change its description in the report. Heights marked *typical* are assumed until
you enter them; **Reset** goes back to the typical value.

## Add furniture

![The furnished study. The desk is selected.](images/08-furniture.png)

Place each piece from the gallery, press **Esc**, then select it and set its name and sizes.

| Piece | Start from | Width x depth | Height |
|---|---|---|---|
| Desk | Table | 5' x 2' 4" | 2' 6" |
| Chair | **Build an item...** (next section) | 1' 6" x 1' 6" | 2' 10" |
| Daybed | Single bed | 3' x 6' 3" | 1' 8" |
| Bookcase | Table | 3' x 1', then press **R** | 6' |
| Closet shelves | **Duplicate** the bookcase | 2' 6" x 1' 2" | 4' |

- **Turn** (or **R**) rotates a quarter turn. **Duplicate** (or **Ctrl+D**) copies the selection.
- Drag each piece into place, using the picture as a guide. The **arrow keys** nudge it one grid step.
- Drag the blue square on a piece to resize it.
- **Delete** (button or key) removes the selection. Try it on a spare copy.
- **Off the floor** is for things that hang on the wall, such as a mirror. **Shape** can be a
  rectangle, rounded or oval.

## Add a note

![A text label.](images/09-label.png)

In the gallery under **Notes**, click **Text label** and place it. Set **Text** to "Reading corner" and
**Text height** to 5".

## Build your own items

![Building the chair: rounded, with its own corner radius.](images/10-build-chair.png)

Press **Build an item...** at the top of the gallery. Make the chair:

1. **Name** Chair, **Group** Furniture, **Kind** Furniture, and **Name on plan** Chair.
2. **Shape** Rounded, **Width** and **Depth** 1' 6", **Corner radius** 4".
3. **Height** 2' 10", **Off the floor** 0.

The pictures on the right show it from above and from the front as you type. Press
**Save and add another**: the chair is saved, and the window stays open for the next item.

![A round side table: choose Circle and give one diameter.](images/11-build-circle.png)

Change both names to Side table, choose **Shape > Circle**, set **Diameter** 1' 6" and **Height** 2', then
press **Save to gallery**. Now click the chair in the gallery and place it at the desk.

- **Add selected** saves a piece already on the plan, with its sizes, as a gallery item.
- **Export...** in this window saves just this item to a file, to share it.
- Walls, rooms, doors, windows and text labels can be built too: change **Kind**.

## Find, share and tidy the gallery

![Searching the gallery for "door".](images/12-search.png)

- Type in **Search the gallery** to filter it.
- **Right-click** a gallery item to edit, duplicate, remove or **export** that one item.
- **Export** below the gallery saves the whole gallery. **Import** adds the items from either kind of
  file, and skips any you already have.
- **Reset** returns to the standard gallery. It removes your own items, so export them first.

## The ceiling: start flat

![The top wall seen face on. The ceiling is flat at 8 feet.](images/14-walls-flat.png)

Select the room. **Ceiling height** in Properties sets the flat height (8'). Then press
**Walls and ceiling...**. Each tab shows one wall as you see it when you stand facing it, with its
openings and the furniture within 12 inches of it.

## Slope the ceiling

![The top wall with its right corner at 5 feet and a breakpoint at 9 feet.](images/15-walls-slope.png)

1. On the **Top wall** tab, drag the **right corner** point down to 5' (or type 5' in its Height box).
2. Press **Add breakpoint**. In its row set **From left corner** to 9' and **Height** to 8'.

A **breakpoint** is where the ceiling changes direction. The points are joined with straight lines.

- You can also **double-click** the ceiling line to add one, **drag** it in any direction, and
  **right-click** it (or press **Remove**) to delete it.
- Corners are shared: the right wall now starts at 5' too.
- Anything that runs into the ceiling turns **red**.
- **Make the whole ceiling flat** removes every slope.

## Mirror it to the opposite wall

![The bottom wall after mirroring.](images/16-walls-mirrored.png)

Stay on the **Top wall** tab. Under **Mirror to**, leave **Bottom (opposite)** ticked and press
**Mirror the whole line**. Then open the **Bottom wall** tab to see it. The slope is on the left there,
because you are facing the other way.

You can tick several walls at once. **Mirror** beside a breakpoint copies just that one point.
Close the window when you are done.

## See where the ceiling is low

![The shaded floor has less than 6' 6" of headroom.](images/21-low-ceiling.png)

Floor under a low ceiling is **shaded**, with a line where the ceiling reaches the limit. In the study it
is a strip 1' 6" wide along the right wall. Select the room to read how much floor has full headroom:
105 of 120 square feet.

- With nothing selected, **Low means under** in Properties sets the limit. It starts at 6' 6" (2.0 m on
  metric plans) and is saved with the plan. **Reset** goes back to that.
- **Low ceilings** under **Show on the plan** switches the shading on or off. The report has its own switch.
- Heights are known along the walls only. Simple slopes and ridges come out exactly; for other shapes
  the middle of the room is an estimate, and the report says so.

## Look around

- **Zoom** with the mouse wheel; drag with the right or middle button to **pan**.
- **Fit view** (or **Z**) shows the whole plan.
- With nothing selected, **Show on the plan** switches dimensions, names, areas, doors, windows,
  furniture, notes and low ceilings on or off. **Show overall dimensions** controls the outer measurements.
- The room schedule in Properties lists each room; click a name to select it.

## Ask the plan assistant

![A request typed into the assistant.](images/17-assistant.png)

Press **Assistant**, type a request such as "Add a small rug in front of the daybed" and press **Send**.
The answer is added to the plan; **Ctrl+Z** takes it back. It needs Claude Code installed on your
computer, or an Anthropic API key in the `ANTHROPIC_API_KEY` environment variable.

**Privacy:** your request and your plan are sent to the AI service. Do not press Send if the plan must
stay on your computer. Everything else in this tutorial works offline.

## Save and export

- **Save** (Ctrl+S) stores the plan as a `.fplan` file. **Open** (Ctrl+O) loads one.
- **Export SVG** saves a 1:50 drawing of the plan for printing or other drawing programs.

The finished study from this tutorial, `study.fplan`, is attached to the
[v0.6.0 release](https://github.com/johnzastrow/fplanbuilder/releases/tag/v0.6.0).

## If the app closes unexpectedly

![The next start offers the unsaved work.](images/22-recover.png)

While a plan has unsaved changes, the app keeps a **recovery copy** of it, updated every 30 seconds. Your
own file is not touched until you save. After a crash or a power cut, the next start offers the copy:

- **Recover** opens it as a plan with unsaved changes. Save it to keep it. If your file was changed in the
  meantime, Save asks for a new name, so that nothing is overwritten.
- **Delete** removes the copy for good. **Decide later** asks again at the next start.

The copy is deleted when you save, discard your changes or close the app normally. It is an ordinary,
unencrypted file in your user settings folder (on Windows, `%APPDATA%\fplanbuilder\recovery`).

## Make the PDF report

![The report options.](images/18-report.png)

Press **Report (PDF)**. Choose a title, **Paper**, **Landscape**, **Units** and **Black and white**;
which **pages** to include; which **rooms** to zoom into; and what to **show in the pictures**. Then press
**Save PDF...**.

## Read the report

![The room page: sizes, positions and open floor.](images/19-report-room.png)

![A wall page, with the slope on the top and bottom walls.](images/20-report-walls.png)

The report has a summary with the whole plan, a page for each room (with its shaded
low floor and standing area), the walls seen face on, and lists
of every object. Measurements are taken inside the walls.

## Shortcuts and command line

| Key | Action |
|---|---|
| V / W | Select / draw walls |
| R / F / H | Turn / flip opening side / swap door hinge |
| Ctrl+D / Delete | Duplicate / delete |
| Arrow keys | Nudge by one grid step |
| Ctrl+Z / Ctrl+Shift+Z | Undo / redo |
| Ctrl+N / Ctrl+O / Ctrl+S | New / open / save |
| Z | Fit view |
| F7 / F8 / F9 | Grid / straight walls / snap |
| Esc | Stop drawing or placing |

| Command | What it does |
|---|---|
| `fplanbuilder study.fplan` | Open a plan |
| `fplanbuilder --version` | Show the version |
| `fplanbuilder --report study.pdf study.fplan` | Make the report without opening the window |
| `fplanbuilder --units m --report study.pdf study.fplan` | The same, in chosen units (mm, cm, m, in, ft-in) |
| `fplanbuilder --ask "a 3 x 4 m bedroom" --out room.fplan` | Have the assistant draw a plan |

*Figures show Floor Plan Builder 0.6.0 on Windows.*
