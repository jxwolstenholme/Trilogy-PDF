# Suggest scales from the title block

**Why:** a bundle can hold many sheets at different scales, and setting each by hand is slow and easy to get wrong.

1. For each chosen page, read the page text and find the stated scale: `1:100`, `1 : 100`, `1/100`, `SCALE 1:100 @ A1`, `1:50 @ A1 / 1:100 @ A3`.
2. When a sheet size is stated and the PDF page is a different size, adjust the scale and say so. When several size and scale pairs are given, use the one for this page's size.
3. Text next to "Scale" or in the title block beats other ratios on the sheet (gradients, mixes such as 1:2:4, details, times, dates). If there is a "Scale" label whose value is blank or can't be read, the page gets no suggestion from anywhere else, and the reason says so. The scale of an inset ("Location plan 1:1250") is never taken for the sheet.
4. "NTS", "Not to scale", "As shown", "Varies" and sheets with several competing scales give no suggestion, with the reason.
5. A dialog lists each page with the suggestion, the words it came from and any scale already set. The person ticks what to apply. Pages that already have a scale start unticked. Nothing is applied before they confirm, and applying is one undo step.
   A wrong scale makes every length and area wrong, so a suggestion starts ticked only when it stands in the title block together with its paper size and nothing speaks against it. These start unticked, with a warning that says why:
   - no paper size is stated, because a reduced print would look the same;
   - it is not in a title block that can be made out, or stands with other words or under a title of its own, so it may be for one view;
   - views are titled at other usual scales without the word "Scale" (with it, the sheet states several scales and gets no suggestion);
   - its letters are too small to read, as in a drawing shown as a small figure;
   - the sheet says "unless noted otherwise", or another "Scale" label can't be read.

   Scales stated with paper sizes in different places must come to the same scale on this page, even if one is for this page's own size; otherwise there is no suggestion. One statement may give two prints two scales ("1:50 @ A1 / 1:200 @ A3").

   A paper size in a cell of its own counts only when "@", brackets or a heading such as "Sheet size" ties it to the scale. "A1" to "A4" are status and revision codes too.
   `1/100` counts only after the word "Scale" on the same line or with a paper size; otherwise it can be sheet 1 of 100.
6. Pages with no text (scans) say that, and suggest running text recognition first.
7. The dialog reminds the person to check one printed dimension.
8. Existing measurements are not rescaled unless the person asks for it.
9. A page that is cropped to a part of its sheet, or that is no standard size and states no paper size, gets no suggestion, with the reason. Bleed and crop marks do not count as cropping.
10. A file that does not allow copying is refused, because the suggestions quote its text. The message says so and points to setting the scale by hand.
