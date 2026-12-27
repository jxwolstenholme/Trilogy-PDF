# Tables to Excel

Rent schedules, tenancy schedules and cost plans in a PDF can be saved as an Excel file, with the figures as numbers you can add up.

1. Open the PDF and choose **File › Export › Export tables to Excel…**, or **Export a PDF › Tables to Excel (.xlsx)**.
2. Choose the pages to look on. The app lists each table it finds, with its page and size.
3. Look at the preview against the page. Untick any table you don't want.
4. Choose **Export…** and say where to save the file.

Each table gets a worksheet of its own, named by its page. The PDF is not changed.

## When a table isn't found, or isn't right

Choose **Draw a box round a table** and drag from one corner of the table to the other. Only what is in the box is taken, and all of it. You can draw more boxes, change a box by its numbers, or remove it. **Take this whole page as one table** does the same for a whole page.

The app works out rows and columns from where the words and lines are on the page; a PDF does not say which cell a word belongs to. Check the preview, and check totals in Excel, before you rely on the figures.

## Tables over several pages

A table that carries on over the next page with the same columns becomes one worksheet, and the repeated headings are left out. Untick **Join tables that carry on over pages** to keep each page apart.

## What becomes a number

- Amounts, percentages and negatives become numbers and keep their look: £1,250,000, 12.5%, (3,400), -20.
- Dates and codes stay as they are written, and so do leading zeros: 007, 020 7946 0000. A column with codes like 007 in it stays text all the way down.
- Anything unclear stays text, such as 1.250,00 or 12/3.
- Text that looks like a formula stays text.

Lines of text in one cell are put together with spaces. A heading over several columns goes in the first of them.

## Scans

A scan is a picture, with no text to take. The app says which pages have none. Use **Recognize text** first, then export; check those figures with more care, as recognition can misread them.

A file whose owner does not allow copying can't be exported.

## From the command line

`pdfcraft-cli` has the tools `doc_tables`, which lists the tables with their cells, and `doc_export_tables`, which writes the Excel file. See [the tool reference](../crates/automation/README.md#tables-to-excel).
