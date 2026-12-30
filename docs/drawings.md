# Working with drawings

## Set the scale

Open **Measure objects** from the tools on the left. The top of the panel shows the scale of the page you are on.

- **Common scales**: pick 1:20, 1:50, 1:100 and so on.
- **Type it**: enter any scale, such as `1:75`, and press Enter or choose **Apply scale**. Until then the panel says that it is not applied yet, and you can still choose the sheet size and the pages it is for. `1:1,250` and `1:1 250` are read as 1:1250, and `1:2,5` as 1:2.5. Anything that could be a slip, such as `1:1,2500`, is refused. On a page with no scale the field is empty, and **Apply scale** does nothing until you enter one. For true size, enter `1:1`.
- **Sheet printed at**: if an A1 drawing was saved as an A3 PDF, choose the size the scale on the title block refers to. The scale is adjusted to match. Undo puts the size back too.
- **Calibrate from two points**: click both ends of a dimension you know, enter its real length (`5400 mm`, `5.4 m` or `17' 8"`) and set the scale from that line. A number without a unit is in the unit named under the field, which is the one in your preferences. Use this when you don't trust the printed scale, for example on a scan. **Apply scale** does the same while a line waits for its length. Escape, another tool or another page puts the line aside and leaves the scale as it was.

When you enter more than one of these, the last one counts.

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

The measuring tools are on their own toolbar, which appears above the drawing while you measure (**Measure** in the tools, or any measuring command). Rest the pointer on a button to read its name. The toolbar also turns **Snap to the drawing** on and off and shows the scale; click the scale to change it in the panel. The panel keeps the scale, the layer, the options of the tool in hand and the totals.

Choose a tool, then click on the drawing. **Select and edit**, first on the toolbar, picks up what is already drawn.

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

Points snap to the lines of the drawing when it was exported from CAD; a scan has no lines to snap to. Lines on a layer that is switched off are ignored. Hold Shift for 45° steps, Backspace removes the last point. Escape gives up what you have begun; press it again to put the tool away and go back to selecting.

### Change a measurement afterwards

Choose **Select and edit** and click a measurement. An area can be clicked anywhere inside it.

- **Distance, perimeter, angle**: drag an end or a corner. The value is worked out again.
- **Area, volume**: drag a corner (see below).
- **Count**: drag a dot to move it. **Carry on counting** in the panel adds to the same count: click new items, click a dot again to take it away, then press Enter.
- **Radius, diameter**: move or delete it, and measure again to change its size.
- Drag the line itself to move the whole measurement, and press Delete to remove it. **Selected on the page** in the panel changes its colour, opacity, thickness and fill, and the size and colour of its text.

A volume keeps the depth it was measured with, and **Deduct from the total** can't be changed later: draw it again for those.

### See the drawing through an area

The **Look of new measurements** button on the measuring toolbar sets how the next ones look; the same controls are under **New measurements** in the panel. **Fill opacity** is how strongly an area's tint covers the drawing (20% to start with), and **Line opacity** is for its outline and its figure. Lengths and counts have one **Opacity**.

**Text size** is how big the figure is written, in points on the page (10 to start with; an A1 sheet usually needs more). **Text colour** is the figure's own, or **Same as line**. Select several measurements to change them all at once. A count has no figure on the page.

**Move or turn the figure**: with **Select and edit**, drag the figure itself to where it reads best. Click it once and a round handle shows above it: drag that to turn it (it settles at level and upright, and holding Shift turns it in steps of 15°). **Text angle** under **Selected on the page** sets the angle exactly, and **Put the text back** returns it to its usual place. The figure keeps its place beside the measurement when you move that. New figures are level on turned sheets too; for one measured with an older version, use **Put the text back**.

For one that is already drawn, select it and use the same sliders under **Selected on the page**. With several selected, the change goes to all of them.

### Correct an area

Choose **Select and edit** and click an area or a volume. Drag a corner to where it belongs: the area is worked out again and the figure on the drawing changes. The corners of what is cut out of it can be dragged too, and a thin line joins them to the outline while it is selected. The scale, layer, description and colour stay as they are, and each drag is one step for **Undo**.

A corner can't be dragged to where the sides would cross, or where a cut-out would run over the edge or into another one. The shape goes back to what it was and a message says why.

A locked area can't be reshaped, nor can one in a file that doesn't allow comments: if you drag it, it stays and a message says why. An area on a layer that is switched off has no handles; switch the layer on to correct it.

On a sheet whose parts have different scales, an area you correct, move or paste keeps the scale it was measured with. The schedule and **Recalculate measurements** use that scale too, as long as one of its corners lies in the part that has it. With no corner left there, the schedule goes by the part the area is in and says that the drawing shows another figure. A pasted area takes the scale of the part it lands in straight away, and a message says so.

Volumes and lengths you move follow the same rule, but they are not in the schedule: with none of their points left in their own part, **Recalculate measurements** gives them the scale of the part they are in, and nothing warns you before that. Pasted ones take the new scale straight away, like areas.

If you change a part's scale without correcting its measurements, one you then move still belongs to that part while a corner or point of it lies there: **Recalculate measurements** gives it the part's new scale. One that has been wholly outside its part since you drew it or last recalculated it, whether the scale changed before or after that, goes by the part it is in now, also when you move it only halfway back. Lengths and volumes give no warning of this.

If you move a measurement to a part of the sheet that has no scale, it keeps its figure and the schedule does not warn you. **Recalculate measurements** then takes its scale away, so set a scale for that part first.

### Take columns and cores out of an area

1. Measure the area.
2. Choose **Cut out rectangle** or **Cut out shape** and draw each column, core or riser inside it. Keep going: each one comes off the area straight away, and the figure on the drawing is what is left.

The area you are cutting is outlined in green. If areas overlap, select the one you mean first; otherwise the one on the current layer is used. A cut-out that runs past the edge or over another one is only taken away once. **Cut-outs** in the panel lists them with the size before cutting, and the bin puts one back. Volumes work the same way.

**Deduct from the total** is different: it measures the void as an item of its own and takes it off the layer's total, not off one area. **Totals by layer** adds everything up, and **Export totals as CSV** and **Export measurements as CSV** open in a spreadsheet.

## Area schedule

Turn measured areas into a GIA and NIA table.

1. Select one or more areas on the page. **Area details** in the Measure panel takes a **Name**, **Floor**, **Use** and **Basis** (GIA, NIA, GEA or none). Each is saved when you press Enter or leave the field, and a change is made to every area selected. All are optional and can be changed later.
2. Choose **Area schedule…**. It lists each area with its page, m² and sq ft, then the totals by basis, floor and use, and net to gross (NIA divided by GIA). A long name is cut to its column: rest the pointer on it to read it all.
   - **Edit an area in its row**: click its name, floor, use or basis and type, or pick from the list. Tab goes on to the next field. Enter, or a click elsewhere, saves the change, and Escape puts back what was there. F2 goes to the name of the picked row.
   - **Change several areas at once**: pick their rows with Ctrl or Shift on the figures (Ctrl+A picks every area), then open **Details** above the table and fill in **Name**, **Floor**, **Use** or **Basis**. A row and its area are selected together, so an area picked on the drawing shows which row it is.
   - **Dock it**: the schedule opens in a window of its own. Drag it by the dots at its top onto the sidebar's icons, or to the left side of the window, or choose the button beside its title, **Dock in the sidebar**. The same button undocks it. It opens next time where you left it, also after a restart. In a narrow sidebar the name and the figures come first, and the rest is a scroll sideways away or in **Details** above the table.
3. **Export to Excel…** or **Export to CSV…** saves the same table. The workbook also has the name of the file and the date.

How the figures are made:

- Cut-outs are already off each area, and areas marked **Deduct from the total** subtract.
- GIA, NIA and GEA are totalled separately and never added together. Areas with no basis have a total of their own.
- Totals add the exact areas, so they can differ in the last decimal from the rounded figures above them. Sq ft is converted from the exact m² (1 m² = 10.7639 sq ft).
- Each area uses the scale its page has now. If the drawing shows a different figure, the schedule says so. Check which scale is right: **Recalculate measurements** makes the drawing follow the page's scale.
- An area that hangs over the edge of its page goes by the scale at its first corner on the page.
- On a sheet with a scale for only part of it, an area drawn from a first corner outside that part reads "No scale", even if it reaches in. An area pasted outside that part keeps the scale it was copied with and is counted, until you choose **Recalculate measurements** or correct the measurements on that page.
- Areas on a page with no scale are listed as "No scale" and left out of the totals, also after the page is resized. If another program or an earlier version resized the page, set the page's scale before you rely on the schedule: the change of size is not recorded there.
- Net to gross is blank when GIA or NIA is missing, when a GIA or NIA area had to be left out, or when an area in the file could not be read, because the percentage would be wrong. When some floors have only GIA or only NIA, a note beside the overall percentage says so.
- An area on a hidden layer still counts, with a note.
- Circles and rectangles measured in another program are not listed, and are in neither the totals nor the net to gross percentage. A note says which pages they are on.

Copied and pasted areas, and areas sent through a comment data file (XFDF), keep their scale, cut-outs, layer and details. An FDF file keeps all of these but the layer. An area pasted on a page with another scale takes that page's scale, and a message gives the old and the new figure. When a file has an area without a usable scale and the document has the same area with one, the document's is kept.

## Layers

Before you measure or mark up, type or choose a **Layer**, such as `GIA` or `Glazing`. New work goes on it. You can hide or show each layer. What is on a hidden layer can't be clicked or dragged on the page, and hiding a layer drops what is on it from the selection. You can also move what you have selected to another one.

Layers and measurements are saved in the PDF itself in the standard way, so they show in other PDF programs. Whether another program offers the layer switches or recalculates the measurements depends on that program.

## Mark up

**Mark up drawings** holds ready-made tools: revision clouds, note, callout, arrow, highlighter, "Demolition", "New work" and others. Ctrl+Shift+1 to 9 picks the first nine on Windows; on a Mac, click them.

**Draw a cloud** has three buttons. Drag out a **Rectangular cloud** or an **Oval cloud**, or click the corners of a **Cloud of any shape** and press Enter. They are under **Draw** in the comment tools too.

To change a markup later, choose the **Select** tool and click it. Drag it to move it, drag its handles to resize or reshape it, and use **Selected on the page** in the panel for its colour, opacity, thickness and fill. A text box or a callout also has its **Text size** and **Text colour** there. Delete removes it.

Change the colour, opacity, thickness, fill or text size of the tool in hand and use **Add to my tools** to keep it. **Save tool set…** writes your tools to a file; colleagues use **Load tool set…** so everyone marks up the same way.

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

## Overlay two pages

Lay any two pages on each other to see what changed. They can be in two PDFs or in the same one.

1. Open the PDF, or both. Then start in the way that suits you:
   - Right-click the page and choose **Overlay with another page…**.
   - Select two thumbnails in the Pages panel, right-click one and choose **Overlay pages…**.
   - Choose **Compare files › Overlay pages**.
2. Check the old and the new page. The preview shows the two on each other and changes as you pick. **Swap old and new** turns them round.
3. With two PDFs, choose **Every page, in order** to overlay whole files, page 1 on page 1 and so on.
4. Choose how they line up: by the sheet edges, from the top left corner at the size drawn, or by two points you click on each drawing. Use two points, such as grid crossings, when the sheets were plotted differently: you click them after choosing **Overlay**.
5. Choose **Overlay**.

The result is a new PDF. Lines on both pages turn dark; what stays in the old page's colour was removed, and what stays in the new one's was added. Each page is a layer you can hide. Comments, markups and measurements are not copied to the overlay. The originals are not changed.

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

To take a schedule off a drawing into Excel, see [Tables to Excel, CSV or the clipboard](tables.md).

## Merge everyone's markups

When several people have each marked up their own copy of a drawing, you can bring all of it into one.

1. Open the drawing that should receive the markups, then choose **Add comments › Merge marked-up copies**. It is also in the Comments panel's **More options** menu.
2. Tick the copies that are open, or choose **Add files…**. Under each copy you see how many comments each person made. A reply or a status counts as a comment; a group counts as one, as it does in the Comments panel.
3. Turn on **A colour for each person** if you want to tell people apart. The list shows who has which colour. It changes only what is being merged; highlights stay light enough to read through.
4. Choose **Merge**. One **Undo** takes all of it out again.

Everyone's name, dates, text, layers and measurements come along, and layers with the same name become one. A comment the drawing already has is skipped, so you can merge a copy again when someone has added to it. If someone changed a comment the drawing already has, both versions are kept and the window says so.

- A copy with another number of pages, or pages of another size, gets a warning and is left out until you tick **Merge … all the same**. Each comment goes to the page with the same number and to the same place on it, so check those pages afterwards.
- Some programs save comments without a name or the date they were made. If such a comment was changed in one copy, its reply can come in twice: once under each version. Two versions whose colour or opacity differs by half a percent or less count as the same.
- Some programs may remove the notes this app keeps about merged comments. If copies go round through such a program, leave **A colour for each person** off, or comments may come in again as changed versions.
- A copy with the same number and size of pages can still be the wrong one. If its pages look reordered, or their text is not the drawing's, the window says so and lists the pages. It checks the first 100 pages that have comments, and it can't tell for scans and pages with almost no text. Another sheet of the same project with the same title block may not be noticed either, as most of its text is the same: check the sheet number. The copy is merged unless you untick it.
- A damaged copy is repaired as far as it can be, and the window says that comments may be missing. Those the file still lists but no longer holds are counted as not brought in. Ask for the copy again if you can.
- Anything that can't be brought in is counted and listed with the reason.
- Form fields, links and signatures in the copies are ignored.
- Deleting a comment in a copy does not delete it from your drawing.
- A copy that needs a password has to be open first; then tick it in the list.
- You can merge up to 50 copies at a time, 1 GB together.

The same rules apply as when you add a comment yourself: a drawing whose security settings don't allow comments can't be merged into, and a drawing with an ordinary signature keeps it valid when you add comments. Some merges do make a signature invalid: a copy that brings a layer or a measurement group the drawing doesn't have, and any comment at all when the drawing is certified to allow no changes, or form filling only. The window then warns you beside the **Merge** button before you merge. It doesn't stop you, and **Undo** brings the signature back.

A copy whose security settings forbid copying text or pages can still be merged, as with **Import comments**.

## From the command line

`pdfcraft-cli` has the same features as tools: `measure_scale`, `measure_scale_suggest`, `measure_scale_apply`, `measure_distance`, `measure_area`, `measure_volume`, `measure_reshape`, `measure_cutout`, `measure_cutout_remove`, `measure_count`, `measure_totals`, `measure_rescale`, `measure_export`, `measure_details`, `measure_schedule`, `measure_schedule_export`, `layer_assign`, `doc_overlay`, `doc_overlay_sets` and `comments_merge`. For stamps: `comment_add` with `stamp_group` "trilogy", `stamp_words`, `stamp_set_save`, `stamp_set_list` and `stamp_set_place`. See [the tool reference](../crates/automation/README.md).
