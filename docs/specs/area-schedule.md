# Area schedule

**Why:** turn measured areas into the GIA and NIA table used in appraisals and reports.

1. A measured area can carry a name, a floor, a use and a basis (GIA, NIA, GEA or none). All are optional and editable later, one area or several at once.
2. The details are saved with the measurement, survive save and reopen, and follow the area when it is moved, resized or cut.
3. The schedule lists every measured area with its page, details, m² and sq ft. Cut-outs are already taken off, and it uses each page's own scale. Areas measured in any length unit convert correctly.
4. Totals are given by floor, by use and by basis. Net to gross is NIA divided by GIA, overall and per floor, and is left blank when either is missing.
5. A GIA area and the NIA areas inside it are never added together. Areas with no basis are listed and totalled apart. "Deduct from the total" areas subtract.
6. Export to Excel (one worksheet, numbers stored as numbers, totals below) and to CSV. Text that looks like a formula stays text.
7. Areas on a page with no scale are listed as "no scale" and left out of totals, and the schedule says how many. Resizing the page does not give them one.
8. Net to gross is also blank while an area in the file can't be read. The note names the page.
9. The schedule is a panel: it floats until it is docked in the sidebar, by dragging or by its button, and it stays where it was put. The name, floor, use and basis of an area are edited in its row, and those of several picked rows above the table. Rows and areas on the drawing are selected together.
10. Copy and paste, and XFDF export and import, keep a measurement's scale, cut-outs, layer and details. FDF keeps all of them but the layer. A paste goes by the scale of the page it lands on and says when the figure changes. An import never replaces a readable measurement with an unreadable one.
