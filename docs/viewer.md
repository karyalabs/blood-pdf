# The viewer

A window of its own, written in Blood on `pkg/ui`, without Rust or GPUI.

## Build it

```sh
blood pkg fetch
blood build viewer.main --strip-blame -o blood-pdf-viewer
./blood-pdf-viewer /tmp/pdfs/vector.pdf
```

On Linux, Blood 0.0.22 can't build `pkg/ui` as a dependency of another project, so use
`tools/linux-viewer.sh BLOOD_CHECKOUT blood-pdf-viewer`. It needs Clang 19 (`BLOOD_CC=clang-19`),
wgpu-native v29 in `/usr/local`, a Vulkan driver, and the packages
[`pkg/ui` lists](https://github.com/anomalyco/blood/blob/v0.0.22/pkg/ui/README.md).

## Keys and mouse

| Keys (Cmd on a Mac, Ctrl elsewhere) | |
| --- | --- |
| Wheel, arrows up and down, Page Up and Down, Space | Scroll |
| Ctrl with the wheel, `+` or `-` | Zoom |
| Ctrl with `0` / `9` / `8` | Actual size / fit width / fit page |
| Left, Right, Home, End | Previous, next, first, last page |
| Drag, double click, triple click, Shift with a click | Select letters, words, lines, or up to here |
| Ctrl with `A` / `C` | Select all / copy |
| Ctrl with `F`, then Enter or Shift Enter | Find, next match, previous match |
| "Match case" and "Whole words" beside the search | Find only what is written the same way, or not inside longer words |
| Ctrl with `P` | Print: choose the printer, pages, copies and sides |
| Ctrl with `I` | Show or hide the document's properties |
| Ctrl with `B` | Show or hide the document's outline |
| Click a link; Ctrl with `[` | Follow it; go back |
| Ctrl with `T` | Show the text alone, in one column that fits the window, or the pages again; zooming changes its size |
| Tab, Shift Tab, Enter | Go to the next link or field, the one before; follow the link |
| Click a field, Tab, Shift Tab | Fill in a form: open a field, the next one, the one before |
| Enter, Space, arrows up and down in a field | End a line or finish the field; change a check box; pick from a list |
| Ctrl with `E` | Show or hide the annotation tools |
| Click an annotation; Delete | Pick it, then drag, resize, recolor or answer it; delete it |
| Ctrl with `Z` / Shift and `Z` | Undo, redo a change to an annotation |
| Ctrl with `S` | Save a copy with what was filled in and annotated |
| Escape | Leave a link, leave a field as it was, leave the search, or drop the selection |

Web and mail links open in the system's own programs, and the window shows an address before you click it.
What you fill in is saved to a new file next to the original, such as `form (filled).pdf`; the original is never changed.
Closing the window with its own button saves that copy too, if there is something new in it. Closing with Ctrl and `W` warns first.
A file opens where you last left it. The viewer keeps a fingerprint of the file for that, not its name.
Click the page number to type another, or a label such as `iv` when the document has its own. An encrypted file asks for its password; `BLOOD_PDF_PASSWORD` in
the environment answers for you.
