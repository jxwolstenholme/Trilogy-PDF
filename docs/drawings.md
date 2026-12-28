# Working with drawings

## Set the scale

Open **Measure objects** from the tools on the left. The top of the panel shows the scale of the page you are on.

- **Common scales**: pick 1:20, 1:50, 1:100 and so on.
- **Type it**: enter any scale, such as `1:75`, and choose **Apply scale**.
- **Sheet printed at**: if an A1 drawing was saved as an A3 PDF, choose the size the scale on the title block refers to. The scale is adjusted to match.
- **Calibrate from two points**: click both ends of a dimension you know, enter its real length (`5400 mm`, `5.4 m` or `17' 8"`) and set the scale from that line. Use this when you don't trust the printed scale, for example on a scan.

### Pages at different scales

Every page keeps its own scale. In a bundled set, go to a page and set its scale, or choose **Set scale on › Some pages** and type the pages, such as `1-4, 7`, before you pick the scale. **All pages** sets every page at once. After each change it goes back to **This page**, so you don't overwrite the others by accident.

**Scales in this file** lists the pages at each scale and any with none set. Click a line to go to those pages. Each measurement uses the scale of its own page, and **Totals by layer** adds them up at their real size.

A single sheet with details at different scales can have a scale for each part: see **More scale options**. If you correct a scale after measuring, tick **Correct existing measurements too**.

Always check one printed dimension before you rely on the results.

## Measure

Choose a tool, then click on the drawing.

| Tool | How |
|---|---|
| Distance | two clicks |
| Perimeter | click along a route; Enter or a double click finishes |
| Area | click each corner; click the first one again, or press Enter, to finish |
| Room area | click inside a room, check the outline, click in it again to add it |
| Rectangle | click two opposite corners |
| Cut out rectangle | click two opposite corners of each column or core inside an area |
| Cut out shape | click round each part; click the first corner or press Enter to finish it |
| Volume | enter the depth, then click the area |
| Count | click each item; Enter finishes |
| Angle, Radius, Diameter | follow the hint in the panel |

Points snap to the lines of the drawing when it was exported from CAD; a scan has no lines to snap to. Hold Shift for 45° steps, Backspace removes the last point, Escape starts again.

### Measure a room with one click

On a drawing exported from CAD, set the scale, choose **Room area** and click inside a room. The outline follows the inside faces of the walls. Nothing is added yet: check it, then click in it again, press Enter or choose **Add room area**. Click somewhere else to try another room; Escape or **Discard outline** drops it. Once added it is an ordinary area, and you can drag its corners: see **Correct an area** below.

- **Widest opening to close**: doors and other openings up to this width are closed with a straight line, shown in green. It starts at 1.2 m; raise it for double doors.
- **Take off columns and closed shapes**: takes closed shapes standing free in the room off the area. A square table looks just like a column on a drawing, so check what is marked. A column against a wall is one of the shaded parts below.
- **Single lines are walls**: by default a line with no second line beside it, such as a grid or dimension line, isn't taken for a wall unless nothing else closes the room, or it carries on from a wall, as round a chimney breast. Tick this if the outline runs through a wall that is drawn as one line.

If the room is open, or you click on a wall, on a column or outside the building, the panel says so and nothing is added. A scan has no lines to follow. Where a sheet is too crowded to be sure, or has more than 300,000 lines round the room, the tool stops and says so: use **Area** there.

#### Shaded parts: floor or wall?

On a drawing a wall and a cupboard can be the same two lines. Where something beside the walls could be either, it is shaded and numbered, with its size: **1. Counted as floor: 1.80 m²** or **2. Left out: 0.19 m²**. Click a shaded part to switch it, or use its tick box in the panel (Tab to it, then Space; while the pointer is over the page Space moves the page instead, so rest it on the panel). The outline and the area change at once; nothing is added until you say so.

- **Counted as floor to begin with**: things that stand in the room, such as a sofa, kitchen units, a wardrobe, a bath or a bed. Leave out any that is really a duct, a pier or a chimney breast.
- **Left out to begin with**: thin layers along a wall (a skirting, a lining, a radiator), the end of a wall that comes out into the room, something square and plain against a wall, as a column is, and a recess filled flush with the wall. Count in any that is furniture.

Some parts are not in doubt for you but are on paper, so most furnished rooms show a few. If they are furniture, there is nothing to do.

#### When the panel says the area may be wrong

Where the area could be out by more than the parts explain, the panel says **This area may be wrong** and why:

- **Check this edge**: part of the outline follows no wall and closes no doorway. That part is marked with a thick line and the words **Check this edge**. If it cuts something off or takes too much in, switch a shaded part or drag the corners once the area is added.
- **Lines inside the outline could be walls**: a partition drawn as one line, or a core with rooms of its own standing in the room.
- **Two lines close together across the room were taken for a wall**: they may be pipes, a screen or the front of a row of cubicles.
- **Something that stands on its own was taken for a wall**: a short partition with a door at each end, or a screen.
- **The outline runs on through a wide opening**: often double doors. Raise **Widest opening to close** if the room ends there.
- **Single lines were taken for walls**: nothing else closed the room.
- **Small enough to be a cupboard, a shaft or a piece of furniture**: check that you clicked where you meant to.

**Always compare the outline with the drawing before you use the figure.** The tool shows the doubts it can find, but it can't find all of them: no warning and no shaded part doesn't mean that the area is right. Look most carefully where:

- there are double doors or other openings wider than the widest one closed;
- partitions are drawn thin, as one line, or as two lines very close together;
- pipes, trays or ducts run across the room, as in a plant room;
- the room is a bathroom, a WC or an en suite: its fittings are drawn in many ways, and one of them can be taken for wall with nothing said, so check that the outline runs behind every one;
- walls are thicker than 0.7 m, or a bay or a wide opening has no wall ends facing each other;
- a view on the sheet is cut off along a slanted or curved edge: lines just past such an edge may be followed though you can't see them. Those cut off along straight upright edges are left out.

Lines on layers that are switched off are ignored. If you switch layers on or off, click in the room again.

### Correct an area

Choose the **Select** tool and click the edge of an area or a volume. Drag a corner to where it belongs: the area is worked out again and the figure on the drawing changes. The corners of what is cut out of it can be dragged too, and a thin line joins them to the outline while it is selected. The scale, layer, description and colour stay as they are, and each drag is one step for **Undo**.

A corner can't be dragged to where the sides would cross, or where a cut-out would run over the edge or into another one. The shape goes back to what it was and a message says why.

### Take columns and cores out of an area

1. Measure the area.
2. Choose **Cut out rectangle** or **Cut out shape** and draw each column, core or riser inside it. Keep going: each one comes off the area straight away, and the figure on the drawing is what is left.

The area you are cutting is outlined in green. If areas overlap, select the one you mean first; otherwise the one on the current layer is used. A cut-out that runs past the edge or over another one is only taken away once. **Cut-outs** in the panel lists them with the size before cutting, and the bin puts one back. Volumes work the same way.

**Deduct from the total** is different: it measures the void as an item of its own and takes it off the layer's total, not off one area. **Totals by layer** adds everything up, and **Export totals as CSV** and **Export measurements as CSV** open in a spreadsheet.

## Layers

Before you measure or mark up, type or choose a **Layer**, such as `GIA` or `Glazing`. New work goes on it. You can hide or show each layer, and move what you have selected to another one.

Layers and measurements are saved in the PDF itself in the standard way, so they show in other PDF programs. Whether another program offers the layer switches or recalculates the measurements depends on that program.

## Mark up

**Mark up drawings** holds ready-made tools: revision cloud, note, callout, arrow, highlighter, "Demolition", "New work" and others. Ctrl+Shift+1 to 9 picks the first nine on Windows; on a Mac, click them.

Change the colour, thickness or fill of the tool in hand and use **Add to my tools** to keep it. **Save tool set…** writes your tools to a file; colleagues use **Load tool set…** so everyone marks up the same way.

## Overlay two drawings

1. Open both PDFs, then choose **Compare files › Overlay drawings**.
2. Pick the old and the new drawing.
3. Choose how they line up: by the sheet edges, from the top left corner at the size drawn, or by two points you click on each drawing. Use two points, such as grid crossings, when the sheets were plotted differently.
4. Choose **Overlay**.

The result is a new PDF. Lines on both drawings turn dark; what stays in the old drawing's colour was removed, and what stays in the new one's was added. Each drawing is a layer you can hide. The originals are not changed.

To compare the words in two documents instead, use **Compare files › Select files to compare**.

## From the command line

`pdfcraft-cli` has the same features as tools: `measure_scale`, `measure_distance`, `measure_area`, `measure_room`, `measure_volume`, `measure_reshape`, `measure_cutout`, `measure_cutout_remove`, `measure_count`, `measure_totals`, `measure_rescale`, `measure_export`, `layer_assign` and `doc_overlay`. See [the tool reference](../crates/automation/README.md).
