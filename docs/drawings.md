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

### Read the scales from the title blocks

**Suggest scales from title blocks…** reads the scale each sheet states and lists it for you to check. Nothing is set until you choose **Set scales**.

- **Pages**: leave it blank for all pages, or type some, such as `1-4, 7`.
- **What the sheet says** shows the words the scale came from. If the sheet says `1:100 @ A1` and the page is A3, the list offers 1:200 and says why.
- A page starts ticked only when its scale is in the title block together with its paper size, such as `1:100 @ A1`. All others start unticked with a warning sign, and so does a page whose title block is too small to read. A page with a view clearly titled at another scale, such as `Section A-A 1:20`, usually starts unticked too, but not every such view is noticed. If places on the sheet give paper sizes and scales that disagree, such as `1:100 @ A1` in the title block and `1:1250 @ A3` under a site plan, the page gets no suggestion and both scales are named. Read the reason, check a printed dimension, then tick the page if the scale is right.
- **Set now** shows the scales a page already has, and says if one covers only part of the page. Such a page starts unticked. Ticking it sets the new scale over the whole page, including that part.
- Existing measurements keep their values unless you tick **Correct existing measurements too**.
- All the pages are set as one step, so one **Undo** takes them all back.

Some sheets get no suggestion, with the reason: "NTS" anywhere on the sheet, "As shown", "Varies", several scales, a "Scale" box that is blank or can't be read, a page cropped to part of its sheet, or a paper size that does not match the page. Set those by hand. A scan has no text to read, so choose **Recognize text…** first.

It reads scales written as a ratio, such as `1:100` or `1/100`, and A sizes from A0 to A6. It does not read imperial scales (`1/4" = 1'-0"`) or scale bars. If the sheet gives no paper size, the scale is offered unticked with a warning, because it is wrong on a reduced print.

**Prints that were shrunk to fit the paper are not noticed.** "Fit to page" often prints an A1 sheet on A3 at about 94% of the right size. The page still looks like an ordinary A3 print, so the scale is offered, ticked, and every length comes out about 6% short. Only checking a printed dimension shows this.

**Look for views at other scales yourself.** A detail named only by a word such as ramp, fall, drain or concrete, with a scale like 1:10, is taken for a slope or a mix and gives no warning. If the sheet's main scale can't be read, the scale of a location plan can be offered in its place, even ticked.

**Two sheets side by side on one page can't be told from one larger sheet.** Two A2 drawings on an A1 page look like an A1 page whose title block says `1:100 @ A2`. The scale is then adjusted as if one A2 sheet had been enlarged, and is offered, ticked, at 1:71 in place of 1:100. Do not use the suggestion for such a page: set its scale by hand or from a known dimension.

A file that does not allow its text to be copied can't be read. Set its scales by hand in the Measure panel.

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

`pdfcraft-cli` has the same features as tools: `measure_scale`, `measure_scale_suggest`, `measure_scale_apply`, `measure_distance`, `measure_area`, `measure_volume`, `measure_cutout`, `measure_cutout_remove`, `measure_count`, `measure_totals`, `measure_rescale`, `measure_export`, `layer_assign` and `doc_overlay`. See [the tool reference](../crates/automation/README.md).
