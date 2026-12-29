# Tables to Excel, CSV or the clipboard

Rent schedules, tenancy schedules and cost plans in a PDF can be copied, or saved as an Excel or CSV file, with the figures as numbers you can add up.

## Take one table

1. Open the PDF and choose **Extract tables** in the list of tools at the side.
2. Drag a box over the table, from one corner to the other. The table shows in the panel at once.
3. Check it against the page, then choose one of these, in the panel or under the box:
   - **Copy table** (or Ctrl+C), then paste it into Excel, Word or an email;
   - **Save as Excel…**;
   - **Save as CSV…**, for other programs.

Drag again to take another table: the new box takes the place of the old one. If two columns share a cell, open **Correct the columns** in the panel and move the lines ([more on this](#when-a-table-isnt-found-or-isnt-right)). Choose another tool, or go back to the list of tools, when you are done.

A CSV file has amounts as digits alone (1250000 for £1,250,000), and dates as the page writes them. Excel drops the leading zeros of codes such as 007 when it opens a CSV file, so use **Save as Excel…** or **Copy table** for those.

## Take every table in the document

1. Open the PDF and choose **File › Export › Export tables to Excel…**, **Export a PDF › Tables to Excel (.xlsx)**, or **Find all tables in the document…** in the Extract tables panel.
2. Choose the pages to look on. The app lists each table it finds, with its page and size.
3. Look at the preview against the page. Untick any table you don't want.
4. Choose **Export…** and say where to save the file.

Each table gets a worksheet of its own, named by its page. The PDF is not changed.

## Check before you rely on the figures

The app works out rows and columns from where the words and lines are on the page; a PDF does not say which cell a word belongs to. Check the preview against the page, scroll down to the totals, and check them again in Excel.

In the preview, numbers are set to the right. The window warns you, with the page, when:

- **a cell holds two or more figures**, because the columns or rows could not be told apart. They stay as text;
- **lines with figures close to a table were left out**. One may be a total;
- **a figure has a footnote mark, a word or a name in its cell**, such as 125¹, £50 pa, or a rent that could not be told from the tenant's name beside it. It stays as text, so Excel doesn't add it up. The same warning is given when a figure stands in the middle of a comment and may be another column's;
- **a page has one column of figures alone**. It may be a column of the table on the page before that had no room there, so that table may have a column missing;
- **a table may be the rest of the one before it**, because it has the same width or columns and no headings of its own. One sheet may then not hold every row. The same warning is given when a row of words alone at the top of a page was joined to the last row of the page before, and when a table at the top of a page may carry on the one before but was kept apart;
- **words close to a table were left out**. They may be its headings, or the rest of a long name in its last row;
- **a table may be two**, and adding up a column would then count both. Its headings stand again part of the way down; or it was joined to the page before though that page ends in a total, or has a title such as Building B alone at its foot, or though only the second page has a title;
- a page is a scan, is damaged, or has too much on it to read in full.

No warning is not a promise that all is well. Two columns of words that nearly touch can end up in one cell, a heading over three columns may be put over the middle one, two short headings close together, such as Variance £ and Variance %, can be put in one cell, and a line of small capitals close under a row can be read as part of it. Where a table has no line under each row, a long name can be left in two rows, with the figures beside one half of it, or the first lines of a comment in a row above its own.

## When a table isn't found, or isn't right

Choose **Draw a box round a table** and drag from one corner of the table to the other. All that is in the box becomes one table, in place of any table found there. The other tables stay in the list. You can draw more boxes, change a box by its numbers, or remove it. **Take this whole page as one table** does the same for a whole page.

When the figures are under the wrong headings, or two columns share a cell, choose **Correct the columns of this table**. The window shows the words of the table with a line between each two columns:

- drag a line to move it, or press Tab until it is marked and use the arrow keys (with Shift for bigger steps);
- press Delete to take a line away;
- choose **Add a column line** for one more, then move it into place;
- choose **Find the columns again** to go back to what the app found.

A box you have drawn shows the same lines.

## Tables over several pages

A table that carries on over the next page with the same columns becomes one worksheet, and the repeated headings are left out. A total alone at the top of the next page is added to its table when it lines up. A row whose words go on over the page becomes one row; figures are never moved to another row. Tables under different titles, such as Building A and Building B, stay apart even when their headings are the same. Two tables under the same headings on one page get a worksheet each. Two on pages that follow one another, with the same headings, are only kept apart for sure when each has a title of its own. When just one of them has a title, or neither has, they are joined, as they can't be told from one table that carries on. The window warns you when it sees a sign of a second table: a total at the end of the first page, or a title that only the second has. With no such sign there is no warning, so check where the second begins. The other way round, a table cut by the end of a page can now and then be left on two worksheets with no warning, most often when long names are cut too: check that the number of worksheets is what you expect. Untick **Join tables that carry on over pages** to keep each page apart.

## What becomes a number

- Amounts, percentages and negatives become numbers and keep their look: £1,250,000, 12.5%, (3,400), -20.
- Codes stay as they are written, and so do leading zeros: 007, 020 7946 0000. A column with codes like 007 in it stays text all the way down, and so does a column of item numbers such as 1.1, 1.2 to 1.10, or any under a heading such as Item, Ref or No. that go up. Rents and rates that go up, such as 1.05, 1.10, are numbers, except that a column going up by 0.01 at a time from 1.01 to 1.10, as an index may, is taken for item numbers.
- Nothing in brackets, such as (0.0%) or (0), stays text, as Excel has no minus nought. It does not change a total.
- Dates stay as they are written, unless you tick **UK dates (day/month/year)**. They then become Excel dates, with 3/4/2026 read as 3 April. Dates that can't be read for sure, such as one with a two-figure year, stay as text, and the window says how many.
- Anything unclear stays text, such as 1.250,00 or 12/3.
- Text that looks like a formula stays text.

Lines of text in one cell are put together with spaces. A heading over several columns goes in the first of them.

## Scans

A scan is a picture, with no text to take. The app says which pages have none. Use **Recognize text** first, then export; check those figures with more care, as recognition can misread them.

A file whose owner does not allow copying can't be exported.

## From the command line

`pdfcraft-cli` has the tools `doc_tables`, which lists the tables with their cells, and `doc_export_tables`, which writes the Excel file, or one table as CSV. Both take boxes and the places where columns part, and give the same warnings. See [the tool reference](../crates/automation/README.md#tables-to-excel-or-csv).
