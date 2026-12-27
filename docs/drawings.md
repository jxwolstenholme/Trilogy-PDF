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

## Overlay two drawings

1. Open both PDFs, then choose **Compare files › Overlay drawings**.
2. Pick the old and the new drawing.
3. Choose how they line up: by the sheet edges, from the top left corner at the size drawn, or by two points you click on each drawing. Use two points, such as grid crossings, when the sheets were plotted differently.
4. Choose **Overlay**.

The result is a new PDF. Lines on both drawings turn dark; what stays in the old drawing's colour was removed, and what stays in the new one's was added. Each drawing is a layer you can hide. The originals are not changed.

## Compare two drawing sets

Use this when a whole set has been reissued. You don't need to open the files first.

1. Choose **Compare files › Compare drawing sets**.
2. Choose the PDFs of the old set, then those of the new one. Each can be one file with many sheets, or many files.
3. Choose **Read Sheets**. Each sheet's drawing number is read from its title block. If none is found there, the page label, the bookmark and then the file name are used. The revision doesn't matter: `A-201 P01` and `A-201 P02` are the same sheet. Hyphens and underscores count as the same.
4. Check the matches. The list shows where each number was read, and the lines that need you come first. Select a row to choose another match for its sheet, to separate two sheets (**None**), or to leave it out. A number that is on two sheets of a set, or a sheet without a number, is marked for you to match: it is never guessed.
   A number is doubtful when it looks like only part of a number, when it could be a level, a revision or a project number, or when the title block and the file name disagree. The note says which. A short style such as `C01` isn't doubted when at least four sheets of the set count up in it. Those sheets are not compared until you match them or tick **These are the same sheet**, or **This sheet has no match** for a sheet on its own. **Confirm all doubtful matches** ticks every doubtful pair. The summary, the notes and the bookmarks keep a record of each number that was in doubt, and say whether it was confirmed on its own or with all the others.
5. Choose **Compare**. You can carry on working, or cancel it from its progress card.

The result is a new PDF. The first pages are a summary; each line leads to that sheet's overlay, and there is a bookmark for each drawing number. The originals are not changed.

What the summary says:

- **Changed**: something visible differs, however small. A new revision letter in the title block is a change too. Notes add what kind of change it is:
  - *The difference is tiny*: the whole sheet moved by less than 0.2 mm, as a new export can do, and nothing else on it changed. This is only said when it is certain. A new export that moves each line by a different amount doesn't get this note.
  - *Only colours differ*: the lines and words are the same.
  - *The text of comments or form fields has changed*: this is noted even when the comment is a sticky note that looks the same, or when two comments changed places.
  - *The review status of a comment has changed*: for example, it was accepted or rejected.
  - *These may be different drawings*: the numbers match, but the titles are those of different drawings, or hardly any of the text or lines is the same. The number may have been read wrongly. Look at these first: the summary says how many there are. A drawing whose title was completely reworded, or that was almost entirely redrawn, can get this note too.
- **Unchanged**: nothing visible differs, and the comments and stamps look and say the same.
- **Added** or **Removed**: the drawing number is only in the new or the old set. A letter joined to the number may be part of it, so `1234-A-101-C` and `1234-A-101-D` appear as one removed and one added sheet. A note points from one to the other: match them if the letter is the revision.
- **Not compared**: the reason is in the notes, for example a doubtful number that nobody confirmed, a file that couldn't be opened, or a picture on the sheet that couldn't be read. Look at these sheets yourself.
- **Left out**: you left it out.

Sheets of different sizes are lined up by their edges, unless you choose the size drawn, and the summary says so. The overlays don't show comments and stamps. A file that needs a password is listed as one that couldn't be opened: remove the password first, or use the command line, which takes one.

Check the matches yourself when numbers have changed:

- **Sheets renumbered within a set**: each number is matched with the same number in the other set, although it is now another drawing. The note *These may be different drawings* points out most of these. It can miss floors with the same text on them, when the title block has no **Title** caption to tell them apart.
- **A new numbering style**: when `A-101` has become `1234-ABC-ZZ-01-DR-A-1001`, every sheet appears as one removed and one added. Match them by hand.

Check the numbers themselves, in the same list, when a title block is one of these:

- **Captions printed below their values**: these are recognised when at least two rows of the block show it, and the captions are smaller than the values. In a smaller block the number can be missed or taken from the next row.
- **Two drawing numbers**, for example *Client Drawing No.* and *Consultant Drawing No.*: either can be the one that is read, or neither.
- **No ruled lines around the boxes**: a number in the middle of a wide box, under a row of other boxes, can be missed. One made only of figures, such as `2205-100`, is marked as doubtful.

A set can have at most 3,000 sheets. Large sets take time, because every sheet is drawn and checked closely.

## Compare the words

To compare the words in two documents instead, use **Compare files › Select files to compare**.

## From the command line

`pdfcraft-cli` has the same features as tools: `measure_scale`, `measure_distance`, `measure_area`, `measure_volume`, `measure_cutout`, `measure_cutout_remove`, `measure_count`, `measure_totals`, `measure_rescale`, `measure_export`, `layer_assign`, `doc_overlay` and `doc_overlay_sets`. See [the tool reference](../crates/automation/README.md).
