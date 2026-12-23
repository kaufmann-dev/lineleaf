# LineLeaf

[Install](#install) · [Open files](#open-files) · [Markdown](#markdown) · [Tables](#tables) ·
[Development](#development)

A small, fast Markdown and JSONL table editor and reader for Windows, macOS and Linux. It reads and changes files the
same way as the web terminal's Markdown reader and JSONL table, so a file looks the same in both and every byte you did
not change stays as it was. Everything stays on your computer: LineLeaf never uses the network.

## Install

The installers are not signed with a paid certificate, so Windows and macOS warn about files downloaded with a browser.
Downloading them with the commands below avoids that warning.

**Windows** (PowerShell):

```powershell
curl.exe -fLO https://github.com/kaufmann-dev/lineleaf/releases/latest/download/lineleaf-windows-x64-setup.exe
.\lineleaf-windows-x64-setup.exe
```

**macOS** 11 or newer, Apple Silicon and Intel (then drag LineLeaf into Applications):

```sh
curl -fLO https://github.com/kaufmann-dev/lineleaf/releases/latest/download/lineleaf-macos-universal.dmg
open lineleaf-macos-universal.dmg
```

**Fedora:**

```sh
sudo dnf install https://github.com/kaufmann-dev/lineleaf/releases/latest/download/lineleaf-linux-x86_64.rpm
```

**Debian and Ubuntu:**

```sh
curl -fLO https://github.com/kaufmann-dev/lineleaf/releases/latest/download/lineleaf-linux-amd64.deb
sudo apt install ./lineleaf-linux-amd64.deb
```

**Other Linux:** download [`lineleaf-linux-x86_64.AppImage`][appimage], run `chmod +x` on it and start it.

If you used a browser and see the warning:

- **Windows:** choose **More info**, then **Run anyway**.
- **macOS:** open **System Settings**, **Privacy & Security**, and choose **Open Anyway**.

## Open files

Choose **Open file…** (Ctrl+O) or **Open folder…** on the start screen or in the ⋮ menu of the files panel, or drop a
file or folder onto the window. From a terminal, use `lineleaf <file or folder>`. The files panel lists the folder's
subfolders, Markdown files (`.md`, `.markdown`) and tables (`.jsonl`): ↑ opens the parent folder, **+** creates an empty
document or table, and the ⋮ menu shows hidden files or sorts the newest first. Files that cannot be changed are marked
**Read only**.

Changes are saved while you work. If another program changes the file in the meantime, LineLeaf does not overwrite it:
it shows **This file changed on disk** and offers **Load current version**. Files changed elsewhere while you are not
editing are reloaded on their own.

| Limit    | Value                                  |
| -------- | -------------------------------------- |
| Markdown | 512 KiB, UTF-8                         |
| Tables   | 5 MiB, UTF-8, one JSON object per line |

## Markdown

Switch between **Read**, **Edit** and **Split** (source and preview side by side) at the top right. The reader shows
YAML frontmatter as a table, `$…$` and `$$…$$` math, `mermaid` diagrams, tables and local images. Links to other
Markdown files, tables and folders open in LineLeaf, links to headings jump there, web links open in the browser, and
links to any other file show it in its folder. Raw HTML is shown as text. Ctrl+F finds text: Enter and Shift+Enter step
through the matches, Esc clears the search. The panel on the right lists the headings.

## Tables

Each line that is a JSON object is a row, and its keys are the columns. Lines that are not objects stay in the file and
are counted at the bottom.

| Action             | How                                                                                                  |
| ------------------ | ---------------------------------------------------------------------------------------------------- |
| Edit a cell        | Type, press Enter or F2, or click a selected cell; Enter saves, Shift+Enter adds a line, Esc cancels |
| Move               | Arrow keys, Tab, Home, End, Page Up, Page Down                                                       |
| Clear, copy, paste | Delete, Ctrl+C, Ctrl+X, Ctrl+V                                                                       |
| Undo, redo         | Ctrl+Z, Ctrl+Shift+Z                                                                                 |
| Search             | Ctrl+F or the search field shows the matching rows; Esc clears it                                    |
| Sort               | Click a column name: ascending, descending, off                                                      |
| Filter             | The funnel shows a filter row: text, or `=`, `!=`, `>`, `>=`, `<`, `<=`                              |
| Rows and columns   | The ⋮ menus, a right click, or **Add row** and **+**                                                 |

Columns show their values by kind: numbers align at the decimal point, dates are shown and entered as `DD.MM.YYYY` and
stored as `YYYY-MM-DD`, true and false are checkboxes, repeated short values are coloured chips, and lists of text are
chips that you edit as comma-separated text. The panel on the right shows the selected cell's column: how many cells are
filled, the sum and average of numbers, and how often each value occurs.

## Development

LineLeaf is written entirely in Rust. [rustup](https://rustup.rs) installs the toolchain pinned in
`rust-toolchain.toml` automatically.

```sh
cargo run --release -- tests/fixtures/sample.md
cargo test --locked
```

The UI tests need a graphics driver; a software one such as Mesa's Lavapipe is enough. Set `LINELEAF_PICTURES=<folder>`
to save what they show. `tests/fixtures/compat.json` holds what the web terminal's own code produces for a corpus of
tables, headings and frontmatter; regenerate it with `node tools/compat-fixtures.mjs <web-terminal checkout>`.

To release, set the version in `Cargo.toml`, commit, and push a matching tag such as `v0.1.0`. The workflow then builds
and publishes all installers. If GitHub has no free Mac runner, the release goes out without the `.dmg`; rerun the
failed jobs of that run later to add it.

[appimage]: https://github.com/kaufmann-dev/lineleaf/releases/latest/download/lineleaf-linux-x86_64.AppImage
