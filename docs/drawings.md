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

## Layers

Before you measure or mark up, type or choose a **Layer**, such as `GIA` or `Glazing`. New work goes on it. You can hide or show each layer, and move what you have selected to another one.

Layers and measurements are saved in the PDF itself in the standard way, so they show in other PDF programs. Whether another program offers the layer switches or recalculates the measurements depends on that program.

## Mark up

**Mark up drawings** holds ready-made tools: revision cloud, note, callout, arrow, highlighter, "Demolition", "New work" and others. Ctrl+Shift+1 to 9 picks the first nine on Windows; on a Mac, click them.

Change the colour, thickness or fill of the tool in hand and use **Add to my tools** to keep it. **Save tool set…** writes your tools to a file; colleagues use **Load tool set…** so everyone marks up the same way.

## Company stamps

**Add a stamp** starts with the **Trilogy** stamps. Choose one, then click on the page. Each adds your name, the time and the date under its words, such as "By Ada at 2:14 pm, 2 Oct 2026".

| Stamp | Colour | Means |
| --- | --- | --- |
| Approved, Paid | Green | Agreed or settled |
| Approved with comments | Amber | Agreed, with points to deal with |
| Revise and resubmit | Red | Not agreed: change it and send it again |
| For information | Blue | To read; no answer needed |
| Superseded | Grey | Replaced by something newer |
| Draft | Purple | Not finished |
| Received | Teal | Arrived and logged |

The words always say what the colour does, so a black and white print loses nothing.

The name is the one in **Preferences › Comment › Name on new comments**. The stamp list shows it, and tells you if none is set. A very long name is shortened on the stamp so the date and time still fit. Stamps print Western, Central and Eastern European letters, Greek and Cyrillic. Letters they can't print, such as Chinese or Arabic ones, show as "?"; the stamp list names any in your name before you place a stamp.

To make your own, choose **Create stamp from words…**: type the words, pick a colour, and tick whether it adds your name, the date and the time. **Create custom stamp…** makes one from a picture or a PDF page instead. Right-click a stamp of your own to delete it.

To share them, choose **Save stamp set…** and send the file to your team. They choose **Load stamp set…**, which adds your stamps to theirs. If one of your stamps can't go in the file, the rest are saved, the app names the one left out, and you keep it. Loading the same file again adds nothing twice. A file that is damaged, too large or not a stamp set is refused with the reason, and the stamps already there stay as they were. Your own stamps are kept with your preferences and can take up 10 MB there, about 7 MB of picture files. A stamp or a set that would take you past that is refused with the sizes; delete some stamps or use smaller pictures. A set holds up to 200 stamps and the same 10 MB, so every set the app saves can be loaded. A picture can be up to 4 MB, and can have up to 80 million pixels, more than an A3 sheet scanned at 600 dpi.

Placed stamps are ordinary PDF stamps, so they show and print in other PDF programs.

## Overlay two drawings

1. Open both PDFs, then choose **Compare files › Overlay drawings**.
2. Pick the old and the new drawing.
3. Choose how they line up: by the sheet edges, from the top left corner at the size drawn, or by two points you click on each drawing. Use two points, such as grid crossings, when the sheets were plotted differently.
4. Choose **Overlay**.

The result is a new PDF. Lines on both drawings turn dark; what stays in the old drawing's colour was removed, and what stays in the new one's was added. Each drawing is a layer you can hide. The originals are not changed.

To compare the words in two documents instead, use **Compare files › Select files to compare**.

## From the command line

`pdfcraft-cli` has the same features as tools: `measure_scale`, `measure_distance`, `measure_area`, `measure_volume`, `measure_cutout`, `measure_cutout_remove`, `measure_count`, `measure_totals`, `measure_rescale`, `measure_export`, `layer_assign` and `doc_overlay`. For stamps: `comment_add` with `stamp_group` "trilogy", `stamp_words`, `stamp_set_save`, `stamp_set_list` and `stamp_set_place`. See [the tool reference](../crates/automation/README.md).
