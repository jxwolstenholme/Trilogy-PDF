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
| Rectangle | click two opposite corners |
| Cut out rectangle | click two opposite corners of each column or core inside an area |
| Cut out shape | click round each part; click the first corner or press Enter to finish it |
| Volume | enter the depth, then click the area |
| Count | click each item; Enter finishes |
| Angle, Radius, Diameter | follow the hint in the panel |

Points snap to the lines of the drawing when it was exported from CAD; a scan has no lines to snap to. Hold Shift for 45° steps, Backspace removes the last point, Escape starts again.

### Take columns and cores out of an area

1. Measure the area.
2. Choose **Cut out rectangle** or **Cut out shape** and draw each column, core or riser inside it. Keep going: each one comes off the area straight away, and the figure on the drawing is what is left.

The area you are cutting is outlined in green. If areas overlap, select the one you mean first; otherwise the one on the current layer is used. A cut-out that runs past the edge or over another one is only taken away once. **Cut-outs** in the panel lists them with the size before cutting, and the bin puts one back. Volumes work the same way.

**Deduct from the total** is different: it measures the void as an item of its own and takes it off the layer's total, not off one area. **Totals by layer** adds everything up, and **Export totals as CSV** and **Export measurements as CSV** open in a spreadsheet.

## Area schedule

Turn measured areas into a GIA and NIA table.

1. Select one or more areas on the page. **Area details** in the Measure panel takes a **Name**, **Floor**, **Use** and **Basis** (GIA, NIA, GEA or none). Each is saved when you press Enter or leave the field, and a change is made to every area selected. All are optional and can be changed later.
2. Choose **Area schedule…**. It lists each area with its page, m² and sq ft, then the totals by basis, floor and use, and net to gross (NIA divided by GIA). To change several areas at once, pick their rows and choose **Edit details of selected**; Ctrl+A picks every area. A long name is cut to its column: rest the pointer on it to read it all.
3. **Export to Excel…** or **Export to CSV…** saves the same table. The workbook also has the name of the file and the date.

How the figures are made:

- Cut-outs are already off each area, and areas marked **Deduct from the total** subtract.
- GIA, NIA and GEA are totalled separately and never added together. Areas with no basis have a total of their own.
- Totals add the exact areas, so they can differ in the last decimal from the rounded figures above them. Sq ft is converted from the exact m² (1 m² = 10.7639 sq ft).
- Each area uses the scale its page has now. If the drawing shows a different figure, the schedule says so. Check which scale is right: **Recalculate measurements** makes the drawing follow the page's scale.
- An area that hangs over the edge of its page goes by the scale at its first corner on the page.
- Areas on a page with no scale are listed as "No scale" and left out of the totals, also after the page is resized. If another program or an earlier version resized the page, set the page's scale before you rely on the schedule: the change of size is not recorded there.
- Net to gross is blank when GIA or NIA is missing, when a GIA or NIA area had to be left out, or when an area in the file could not be read, because the percentage would be wrong. When some floors have only GIA or only NIA, a note beside the overall percentage says so.
- An area on a hidden layer still counts, with a note.
- Circles and rectangles measured in another program are not listed, and are in neither the totals nor the net to gross percentage. A note says which pages they are on.

Copied and pasted areas, and areas sent through a comment data file (XFDF), keep their scale, cut-outs, layer and details. An FDF file keeps all of these but the layer. An area pasted on a page with another scale takes that page's scale, and a message gives the old and the new figure. When a file has an area without a usable scale and the document has the same area with one, the document's is kept.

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

`pdfcraft-cli` has the same features as tools: `measure_scale`, `measure_distance`, `measure_area`, `measure_volume`, `measure_cutout`, `measure_cutout_remove`, `measure_count`, `measure_totals`, `measure_rescale`, `measure_export`, `measure_details`, `measure_schedule`, `measure_schedule_export`, `layer_assign` and `doc_overlay`. See [the tool reference](../crates/automation/README.md).
