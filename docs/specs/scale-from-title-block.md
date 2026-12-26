# Suggest scales from the title block

**Why:** a bundle can hold many sheets at different scales, and setting each by hand is slow and easy to get wrong.

1. For each chosen page, read the page text and find the stated scale: `1:100`, `1 : 100`, `1/100`, `SCALE 1:100 @ A1`, `1:50 @ A1 / 1:100 @ A3`.
2. When a sheet size is stated and the PDF page is a different size, adjust the scale and say so. When several size and scale pairs are given, use the one for this page's size.
3. Text next to "Scale" or in the title block beats other ratios on the sheet (gradients, mixes such as 1:2:4, details, times, dates).
4. "NTS", "Not to scale", "As shown", "Varies" and sheets with several competing scales give no suggestion, with the reason.
5. A dialog lists each page with the suggestion, the words it came from and any scale already set. The person ticks what to apply. Pages that already have a scale start unticked. Nothing is applied before they confirm, and applying is one undo step.
6. Pages with no text (scans) say that, and suggest running text recognition first.
7. The dialog reminds the person to check one printed dimension.
8. Existing measurements are not rescaled unless the person asks for it.
