# Trilogy PDF app icon

<img src="pdfcraft.svg" alt="Trilogy PDF app icon: a worm with glasses and a mullet, wrapped round three red PDF sheets" width="128">
<img src="pdfcraft-document.svg" alt="PDF file icon: the same worm on a white page with a red PDF label" width="128">

A worm with glasses and a mullet, wrapped round three red PDF sheets; the PDF file icon has the same
worm on a white page with a red PDF label. Both were redrawn by hand as vectors from artwork supplied
by the project owner; the licence is [LICENSE.txt](LICENSE.txt). The files keep PdfCraft's names so
changes from there merge easily.

| File | What it is |
|---|---|
| `pdfcraft.svg` | the master vector; every PNG, `.ico` and `.icns` is rendered from it |
| `pdfcraft-small.svg`, `pdfcraft-document-small.svg` | the same drawings simplified, for the sizes from 16 to 32 px |
| `pdfcraft-1024.png`, `pdfcraft.icns` | macOS, on Apple's grid |
| `pdfcraft.ico` | Windows, 16 to 256 px, embedded in the program |
| `pdfcraft-document.svg`, `.ico` | the icon Windows shows for PDF files opened with Trilogy PDF |
| `hicolor/` | Linux, and the window icon on Windows and Linux |
| `pdfcraft-nightly*` | PdfCraft's nightly icons; no Trilogy PDF build uses them |

`packaging/icons.sh` renders them again (it needs resvg, python3 and, for the `.icns`, macOS). Then
update the `sha256` values in `ATTRIBUTION.toml` and run `cargo xtask assets --write`.
