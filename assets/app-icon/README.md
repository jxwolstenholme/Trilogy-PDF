# Trilogy PDF app icon

<img src="pdfcraft-small.svg" alt="Trilogy PDF app icon: a smiling pink worm on three stacked sheets" width="128">

A pink worm on three drawing sheets stacked as layers; the PDF file icon has the same worm on a page
marked PDF. Drawn for this repository; the
licence is [LICENSE.txt](LICENSE.txt). The files keep PdfCraft's names so changes from there merge
easily.

| File | What it is |
|---|---|
| `pdfcraft.svg`, `pdfcraft-small.svg` | the master vector; every PNG, `.ico` and `.icns` is rendered from it |
| `pdfcraft-1024.png`, `pdfcraft.icns` | macOS, on Apple's grid |
| `pdfcraft.ico` | Windows, 16 to 256 px, embedded in the program |
| `pdfcraft-document.svg`, `.ico` | the icon Windows shows for PDF files opened with Trilogy PDF |
| `hicolor/` | Linux, and the window icon on Windows and Linux |
| `pdfcraft-nightly*` | PdfCraft's nightly icons; no Trilogy PDF build uses them |

`packaging/icons.sh` renders them again (it needs resvg, python3 and, for the `.icns`, macOS). Then
update the `sha256` values in `ATTRIBUTION.toml` and run `cargo xtask assets --write`.
