<p align="center">
  <img src="assets/app-icon/pdfcraft.svg" width="112" height="112" alt="Trilogy PDF icon: a worm with glasses and a mullet, wrapped round three red PDF sheets">
</p>

<h1 align="center">Trilogy PDF</h1>

<p align="center">Mark up, measure and compare construction drawings, and do everyday PDF work, in one desktop app for Windows and macOS.</p>

- **Markup tools**: revision clouds, callouts, text, arrows, lines, boxes, ovals, highlighter, pen and stamps. Keep the ones you use as a tool set and share the set with the team as a file.
- **Measuring**: length, route, area, rectangle, volume, count, angle, radius and diameter, with openings deducted from areas and totals by layer. Export to CSV.
- **Scale**: pick a common scale, type any scale (such as `1:75`), or calibrate from two points whose real distance you know. Set it for one page, every page or part of a sheet.
- **Layers**: each kind of markup or measurement can sit on its own named layer, stored in the PDF, so other PDF programs that support layers can show and hide it too.
- **Overlay drawings**: lay one revision over another in two colours, lined up by the sheet edges, at true size, or by two points you click on each.
- **Everything else**: read, search, organize, combine, split, compare text, fill and sign forms, edit, redact, protect and print.

Files stay on your computer: there is no account and no telemetry.

**How to use the drawing tools: [docs/drawings.md](docs/drawings.md).**

**How to save tables in a PDF as an Excel file: [docs/tables.md](docs/tables.md).**

## Install

Get the installer from the [Releases page](https://github.com/jxwolstenholme/Trilogy-PDF/releases), or from the newest *Trilogy PDF* run on the [Actions page](https://github.com/jxwolstenholme/Trilogy-PDF/actions/workflows/trilogy-pdf.yml) (you must be signed in to GitHub).

| Computer | File |
|---|---|
| Windows | `trilogy-pdf-<version>-windows-x64.msi`; it installs for you alone without administrator rights, or for everyone |
| Windows, nothing installed | `trilogy-pdf-<version>-windows-x64-portable.zip`; unpack it and run `trilogy-pdf.exe` |
| Mac | `trilogy-pdf-<version>-macos-universal.dmg` |

The builds are not code-signed yet. Windows shows "Windows protected your PC": choose **More info**, then **Run anyway**. On a Mac, try to open the app once, then allow it in **System Settings › Privacy & Security**. A signing certificate removes both warnings; `packaging/windows/sign.ps1` and `packaging/macos/package.sh` say which settings they read.

To roll it out without prompts: `msiexec /i "trilogy-pdf-<version>-windows-x64.msi" /qn /norestart`, with `ALLUSERS=1` from an administrator account to install for everyone. `INSTALLDESKTOPSHORTCUT=0`, `INSTALLPDFCONTEXTMENU=0` and `INSTALLIMAGECONTEXTMENU=0` leave out the desktop shortcut and the right-click menus.

## Release a new version

1. Run `cargo xtask version set 1.0.1` (with the new number) and commit the result to `main`.
2. On GitHub, choose **Releases › Draft a new release**, create a tag with the same number, such as `v1.0.1`, on `main`, and publish. Pushing the tag with git works too.

The *Trilogy PDF* workflow checks the code, builds the installers and adds them to the release, which takes about an hour and a half. **Help › Check for updates** in the app looks there.

The app also looks by itself, once a day, when it starts or while it stays open. When there is a newer version and its installer is ready, it shows **Update available**: **Download** fetches the installer in the browser, and opening it with Trilogy PDF closed updates the copy in place. **Later** asks again the next day. The app asks only this repository's releases and sends nothing about you or your files. Turn it off in **Preferences** if you prefer. The check needs this repository to stay public.

Once the Windows builds are code-signed, the same prompt offers **Update and Restart**, which installs the new version without the browser. Unsigned copies never install anything by themselves.

## Build it yourself

You need Rust 1.95 or later. [docs/development.md](docs/development.md) lists the system packages for Linux.

```sh
cargo run --release -p pdfcraft
```

The code keeps PdfCraft's crate and program names (`pdfcraft`, `pdfcraft-cli`), so later improvements there can be merged. Every feature is also a command: `cargo run -p pdfcraft-cli -- --help`. Notes under `docs/` that say PdfCraft, and the roadmap, come from that project.

## Credits and licence

Trilogy PDF is based on [PdfCraft](https://github.com/storytold/pdfcraft) by the ArtCraft team and its contributors. It is a separate, modified version, not an ArtCraft product.

Licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. Fonts, icons and other bundled material keep their own licences: see [NOTICE](NOTICE) and [ATTRIBUTION.md](ATTRIBUTION.md).
