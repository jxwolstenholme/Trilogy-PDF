# Tables to Excel

**Why:** rent schedules, tenancy schedules and cost plans arrive as PDFs and get retyped.

1. Find tables on the chosen pages: ones with ruled lines, and ones lined up by white space only.
2. The person can also draw a box round a table to say exactly what to take.
3. A preview shows each table found, with a tick box, before export.
4. The `.xlsx` has one worksheet per table, named by page. A table that carries on over pages with the same columns can be joined into one, and the repeated heading row is dropped.
5. Numbers become numbers: `£1,250,000`, `12.5%`, `(3,400)`, `-20`. Dates and codes stay as written, and leading zeros are kept (`007`, phone numbers). When it is not clear, keep the text.
6. Wrapped lines inside a cell stay in one cell. Merged headings keep their text, in the first cell they cover. Columns stay in order.
7. No text is lost or made up: every word inside the table area appears once in the sheet.
8. A scan with no text says so and points to text recognition. A page with no table says so.
9. Text that looks like a formula stays text. A file that doesn't allow copying is refused.

## One table by hand

1. **Extract tables** is a tool of its own in the sidebar. Choosing it is all that is needed before dragging.
2. A box dragged over a table on the page shows that table in the panel at once, with no window in the way. Dragging again replaces it.
3. The table can be copied, saved as Excel or saved as CSV, from the panel or from a bar under the box. Ctrl+C copies it too.
4. A copy pastes as cells in Excel and as a table in Word or an email. Codes such as `007` stay text in Excel.
5. A CSV file has plain digits for amounts, opens in Excel with `£` and accents whole, and no text in it becomes a formula.
6. The warnings and the column lines of the export window are in the panel as well.
