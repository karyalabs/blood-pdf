# Plan

The product is Karya PDF, called Blood PDF until 0.0.7: one library and viewer over several engines ([`engines.md`](engines.md)). This plan began with the first engine.

Backend in Blood, two front ends: a standalone Blood viewer on `pkg/ui`, and the Rust crate
for GPUI apps. Each phase ends with a corpus score: the pdf.js and PDFBox test PDFs, rendered
by Poppler as reference, pixel difference and text match per file.

1. **Skeleton** (done). Workspace, `font` stub, `pdfrender`, Rust crate, document handles
   (open once, render many), tiles, ASCII85/LZW/RunLength filters, clipping paths, the corpus
   script, and a `pkg/ui` window that scrolls and zooms.
2. **Text** (done). Fonts, glyphs, and a text layer with a box for every character. Also form
   XObjects, dashed lines, Type 3 fonts drawn with paths, and the appearances of annotations and
   form fields. See "Text" below for what is left out. Still to look at by eye: an arXiv paper of
   each kind and the IRS W-4, which the machine this was built on could not download.
3. **Images** (done). Image XObjects, inline images, JPEG via `pkg/image`, one-bit masks, soft masks
   and color keys, and the Separation, DeviceN, Indexed, CMYK and Lab colors with the functions
   they use. Older TeX papers, whose glyphs are one-bit images, now show their text. See "Images"
   below for what is left out.
4. **Transparency and shading** (done). Groups, the 16 blend modes, soft masks and transfer functions
   (`/TR`) of the graphics state, pattern colors, shading types 1 to 7, and encrypted files (RC4 and
   AES) with or without a password. See "Transparency" and "Encryption" below for what is left out.
5. **Long tail.** JPX (done), JBIG2 (done), CCITT (done), damaged JPEGs (done), CJK encodings (done), right-to-left text order (done), hidden layers (done),
   annotations and form fields without an appearance (done), page labels and document details (done), repair of broken xref tables (done), the gamma and matrix of CalRGB (done).
   Gate: corpus pass rate at or above hayro's on the same files.
6. **Speed** (the gate below is met; being the fastest engine is not, see "Against the other engines" in `docs/evaluation.md`). `render/raster.blood` fills shapes and clips straight into coverage, with no layer in
   between, `render/letters.blood` keeps the coverage of each letter, `render/stroke.blood` outlines strokes with few edges, and `render/waiting.blood` gathers plain
   shapes on large pages to draw them strip by strip. The Rust crate draws a page on several threads, and `render/jpeg_scan.blood` reads JPEGs in one pass. Gate: dense vector
   page at 2x at or under hayro on the same machine: met with two threads, and about level with one (36 ms
   against 36 on the Linux VM; not yet timed again on a Mac). See "Speed" in `docs/evaluation.md`.

## Opening files

`pdf/` is a changed copy of the reading half of Blood's `pkg/pdf`. A part of the cross-reference table with 64 rows or more stays
where it is, and a row is read when its object is asked for (`pdf/xref.blood`). In a file with 64 objects or more, a page is found through the
`/Count`s of the tree, which are checked at the top when the file is opened; when they turn out wrong the whole tree is walked
(`pdf/pages.blood`). So a file with damage in a page nobody looks at opens, and the damage is mended when that page is asked for.
Links, the outline and form fields still walk the whole tree the first time.

The command line tool and `Source::file` in Rust map the file, so only what a page needs is read from the disk. Files may be larger than 512 MB; copies made to mend or
decrypt one may not. Once 64 MB of objects are held, the next page starts over with an empty store (`Document.slim`).

In a small file the time goes into touching fresh memory, not into reading. So `Document` holds what only drawing, scripts or compressed
streams need (`Renderer`, `Work`, the unpacker's tables) in lists that stay empty until then, and opening writes about half as much memory.

`tools/make_big_pdfs.py` writes the large files that the numbers in `docs/evaluation.md` come from.

## Text

`render/pdffont.blood` finds the glyph, width and text of each character code. Glyphs are paths,
built once for each font and filled by the same rasterizer as everything else. The result is kept for
each size, so a letter starts at a whole pixel down and a quarter of one across, as in Poppler: it can be
up to a pixel from its exact place, and in return a line of text looks the same all along.

A PDF may name a font without carrying it. `pdfrender` has no file access, so it stops and asks the
host for a stand-in by slot: sans, serif and fixed-width in four styles, Symbol, Dingbats, and one font each
for Japanese, simplified Chinese, traditional Chinese and Korean. The host
supplies a system font and draws again. The Rust crate does this by itself, and `hostfonts` does it
for the viewer and the command line tool.

The text layer keeps the order the page draws its text in. It adds spaces and line ends where the
page leaves room, and drops text drawn twice in one place. `rust/src/text.rs` has search, highlight
boxes and hit testing on top.

Text in a font that is not embedded is found through its characters. Glyph numbers of the common Windows
fonts have a table (`winglyphs.blood`), since producers write them without saying what they mean. The East
Asian encodings (Shift-JIS, EUC, GBK, Big5, UHC) have their character sets (`cjk_data.blood`, 75 KB, written by
`tools/cjk_tables.py`). CIDs are known for ASCII, half-width kana and JIS X 0208 only, so an embedded Chinese or
Korean font under one of these encodings still draws nothing. In vertical text, a stand-in's brackets and
dashes are swapped for their upright forms or turned.

Hebrew and Arabic are put in reading order when a page's text is done (`bidi.blood`): a line whose letters go
from left to right is turned around, except for numbers and Latin words. This is a rule of thumb, not the
Unicode algorithm, since a page has no paragraphs to apply that to. Presentation forms and ligatures are read
as their letters.

Left out for now: the other CIDs.

## Images

A JPEG the decoder turns down goes through `mend_jpeg.blood` once: it copies the scan code by code and puts
blocks without detail where the data is lost or wrong, so a file that was cut off shows its first part.
A progressive file loses its last scan instead.

`render/picture.blood` decodes an image and its mask, `render/place.blood` scales and paints it. A page
keeps up to 384 MB of decoded images, so one that repeats is decoded once. A JPEG is decoded at the
smallest size that still has enough pixels for the page.

Shrinking averages every source pixel. Enlarging blends up to 4 times and shows square pixels beyond
that, as Poppler does. An image grows to whole pixels so that strips of one picture leave no gaps
between them; a one-bit mask keeps its exact edges.

`render/color.blood` numbers the color spaces of a document. `render/icc.blood` turns
ICC profiles, CalRGB and CalGray into sRGB: relative to the white of the paper, with black kept black. A profile within two
levels of sRGB counts as sRGB. Profiles without color tables for the channels they name are left out, and the number of
channels then picks gray, RGB or CMYK. DefaultGray, DefaultRGB and DefaultCMYK are followed. CMYK without a profile blends the
16 full mixes of ink, measured from Poppler's output. `render/jpeg_scan.blood` reads baseline
JPEGs in one pass, at any of the four sizes and with all their channels, and turns each row of blocks into colors while it is
still in the cache. `jpeg_parts.blood` does the same for progressive files and those with a scan for each channel, whose coefficients it
has to keep. `jpeg_block.blood` has the transform and the colors, 8 and 16 values at a time. `pkg/image` gets the odd and the damaged
ones. It returns CMYK with the black already mixed in, so it has to decode those twice to get the four inks apart.

When most of a large JPEG or JPEG 2000 image is outside the tile, only the lines that show are decoded (`PictureSlice`). Whoever
comes back for a third slice gets the whole. With one strip of the page for each thread, that spreads the work on one image over them.

An image that cannot be decoded is left out, and `Stats.skipped_images` counts it.

## Scans

`render/fax.blood` reads CCITT fax pages, Group 3 and Group 4. Damaged lines keep what came before the
damage, and lines that are missing are white.

`render/jbig2.blood` walks the segments of a JBIG2 image, `jbig2_region.blood` decodes bitmaps, changes to bitmaps and
halftones, and `jbig2_symbol.blood` has the dictionaries and text. All 96 `bitmap-*` files of the pdf.js set,
which hold one picture coded in as many ways, come out the same to the pixel. Left out: the extended template with 12
free pixels, and colored text.

`render/jpx.blood` reads JPEG 2000: the boxes and headers there, tiles and packets in `jpx_tile.blood`, the bits of blocks in
`jpx_blocks.blood` and the wavelets in `jpx_wave.blood`. An image shown small is decoded at a half, a quarter or an eighth of
its size. Lossless files match OpenJPEG exactly, and lossy ones to within one level. Left out: packet headers kept apart from
their packets (`PPM`, `PPT`).

A black and white image stays packed, eight pixels to a byte, until it is scaled; `render/place.blood` then counts bits
instead of adding pixels. An A4 scan at 600 dpi draws in 0.07 s, where Poppler takes 0.47 s.

## Transparency

A group that needs it is drawn on a canvas of its own, as large as the part of the page its clip shows,
and then laid over the page as one picture (`render/group.blood`). Groups that would look the same drawn
straight onto the page are. `render/blend.blood` has the one routine that lays pixels down, with
opacity, blend mode, mask and transfer curves. A page keeps up to 1 GB of open groups and 256 MB of
soft masks; past that it is refused, or the mask is left out.

A page that is itself a group, and blends, is drawn on nothing and put on white at the end.

A pattern color is painted into a second canvas first, and shapes then take their pixels from there
(`render/pattern.blood`). A tile that is needed more than a few times is drawn once
for each eighth of a pixel it can start at, kept, and laid from there (`render/tiles.blood`). Where many tiles touch, one
period is drawn and copied instead, since slanted tiles would show their seams. Shadings are
in `render/shading.blood`, meshes in `render/mesh.blood`.

Where we differ from Poppler on purpose: knockout groups (Poppler ignores them), a soft mask's value
outside its group, and transfer functions.

Overprint shows in files made for print (PDF/X), as in Acrobat: ink that leaves others alone is multiplied with what is
below, which is exact where the two share no ink. In other files it is ignored, as other viewers do.

Left out for now: transfer functions on shadings, and text that knocks itself out (`/TK`).
Blending happens in RGB whatever color space the group names.

## Links and the outline

`render/navigate.blood` finds a page's links and the document's outline, and works out where they lead:
a page with the spot and size to show it at, an address, or another file. Places are in points on the
page as shown, like the text layer. `Document.links` and `Document.outline` (`links` and `outline` in
Rust) give them. Lists cross the C interface as bytes, laid out as `render/records.blood` says.

Links into files embedded in the PDF (`GoToE`) and scripts are left out. An address comes as the file
has it, so a host must check its scheme before opening it.

`render/about.blood` gives what the document calls its pages (`iv`, `A-3`) and its title, author, programs and dates:
`Document.page_labels` and `Document.info`, `page_labels` and `info` in Rust.

## Annotations and form fields

`render/annot.blood` draws the stream an annotation brings. When it brings none, one is written the first time the page is
drawn, because its text may need a font from the host. `markup.blood` writes highlights, underlines, lines with their ends,
shapes, ink, link borders, free text, stamps and note icons. `field.blood` writes text fields (one line, several, comb cells,
passwords), choices, check boxes, radio buttons and push buttons, and `typeset.blood` measures and breaks their text. A form that sets
`NeedAppearances` has its text fields and choices written again even if they bring streams.

A field's border, comb lines and check mark are drawn as Acrobat and PDFium do, where Poppler leaves some out. The outline of a link sits
inside its box, and shows only when the file asks for one.

`render/fields.blood` lists the fields of a page and fills them in: `Document.fields`, `set_field` and `save`, by the same names in
Rust. What is filled in stays beside the parsed file, so a page shows it at once. `render/save.blood` writes a copy: the original
byte for byte, then the fields that changed with their new drawings and a table that points to them, so signatures still cover what they
signed. The copy of an encrypted file is encrypted with the same key. A form's second copy in XML (XFA) is dropped from the saved file,
because programs that prefer it would show the old values. Text that only a stand-in font has makes the saved form ask for redrawing,
since no font is embedded.

### Forms that work things out

`script/` holds what forms compute, over a copy of the fields, so nothing in it can reach the document, a file or the network. `helpers.blood`
has Acrobat's standard functions (`AFNumber_Format`, `AFSimple_Calculate`, `AFDate_KeystrokeEx`, `AFRange_Validate` and so on) written in
Blood, with `number.blood` and `date.blood`. `plain.blood` runs scripts that only call those, which most forms do, without an interpreter.

`render/work.blood` connects them to the form. `set_field` runs a field's keystroke and validation scripts, keeps the value, works out the
fields in the form's calculation order, and sets the text each field shows. A refusal carries the reason the form gives. `Document.press` does what a
click on a button asks for: clear the form, hide or show fields, go to a page. Sending the form, printing and opening an address are only
requests (`take_requests`): the host asks the reader first. `take_changed` names the fields to draw again.

`render/submit.blood` makes the data of a form as HTML, FDF, XFDF or the whole PDF, for a host to send. The Blood viewer has no network: after
a yes from the reader it opens the address with short HTML data in the browser, and keeps anything else in a file next to the original.

Other scripts need the interpreter in `script/js*.blood`: a lexer, a parser and an evaluator over plain vectors, with its own patterns
(`js_regex.blood`) and the parts of Acrobat's objects that forms use (`js_acrobat.blood`). A host asks for it by handing `script.run_all`
instead of `script.run_plain` to `set_field_with`, `press_with` and `start_with`; a program that never names it does not link it, and it adds
about 0.3 MB to one that does. Scripts of the document run first, once. Fields run their scripts for typing, checking, entering and leaving;
boxes run theirs for the mouse going down before they change. What is worked out for a field passes its check too, since many forms show and
hide their totals there.

Scripts are untrusted. They see a copy of the fields and can only ask the host for anything else. Each may take 3 million steps, 48 MB and 240
levels, which fits in a stack of 512 KB, and after three that had to be stopped none run any more. Work that grows with a text, a
list or the number of fields counts by its size, so that no single step runs for long. `js_tests.blood` compares some 300
expressions with what Node gives. Left out: classes, spread, destructuring, generators, promises, getters, and characters outside the
basic plane count as one, not two. Of Acrobat's side: pictures set by scripts, colors on boxes and buttons (text fields and lists do take them), timers, templates, sounds and databases.

A typed number may have the marks and the currency its field shows, which Acrobat refuses. An empty field counts as 0 in a sum or an average.

From C it is `pdfr_start`, `pdfr_press`, `pdfr_reset`, `pdfr_requests` and `pdfr_submission` (`render/cabi_work.blood`), and from Rust
`Document::{start, press, reset, take_requests, submission}`. The GPUI view hands requests to its app as `PdfEvent::Asked`. The `scripts`
feature of the crate leaves the interpreter out.

Left out for now: rich text styles, cloudy borders, icons on push buttons, and signing.

### Tabs

`PdfTabs` in `rust/gpui/src/tabs.rs` holds several `PdfView`s, or what a host puts around each, and shows one. Hidden ones are not drawn, but keep their document, place, search and changes, and the
pictures of the pages last seen. Reading aloud stops when its document is hidden. A document with changes is not closed by the reader's button or key: the host hears `TabsEvent::CloseAsked` and decides.
Ctrl+Tab and Ctrl+W work within the tabs alone. Tabs cannot be dragged, and the window cannot be split. The example viewer shows it with `--tabs`.

## Changing annotations

`Document.annotations` lists the comments of a page, and `add_annotation`, `change_annotation`, `delete_annotation` and `undo_annotation`
change them, by the same names in Rust. `render/marks.blood` keeps a list for each page that changed, beside the parsed file: a changed
annotation is a new dictionary in memory, drawn like one that brings no stream, and undoing puts the page's old list back. `marks_save.blood`
writes them down. Moving keeps the drawing that a file brings, anything that shows gets a new one, and entries that this does not know
stay as they are. Answers (`IRT`) go when what they answer goes.

Every saved annotation has a drawing, so programs that make none show it too. Letters that only a font of the host's has are saved as
shapes, since no font is embedded. `rust/examples/annotate.rs` puts one of each kind on a page; PDFium, MuPDF and Poppler show that
page as we do. Its copies of the pdf.js and PDFBox test files open in qpdf and PDFium with all their annotations.

Handles number what is added in order, so the Rust crate brings each thread's handle up to date by making the same changes again. It keeps each
as a closure that the method for it makes. That way an app that never calls the method does not carry its code, which took 0.5 MB off one that only draws.

In the viewer, `viewer/marking.blood` has the tools, the picked annotation, the box for its text and the list of comments, and
`viewer/layout/marks.blood` the geometry, tested without a window. A drag only draws an outline; the document changes once, when the button
comes up, and the tiles under what changed are drawn again. Marking uses the text selection, so it follows words and lines. No author is
written, since the viewer does not ask for a name.

In the GPUI view, `rust/gpui/src/view/marks.rs` does the same, with a bar of tools that a host can replace by calling the view's methods.
Edits wait in one queue with those to form fields, and the job that puts them in also reads the changed pages' annotations again, so
saving never misses one. The sidebar lists the comments, and reads the pages a slice at a time once it does. The host sets the author.

Left out for now: attaching files, rich text, callouts, and cloudy borders.

`add_picture` puts pixels on a page as a stamp. `render/marks_picture.blood` keeps the image and the form that draws it beside the parsed
file, as streams in memory, and writes them as objects of their own when the file is saved.

### Comments as a file

`Document::export_comments` writes the comments as XFDF (ISO 19444-1), and `import_comments` adds those of such a file. Both are in Rust alone (`rust/src/xfdf.rs`), on top of the calls
for annotations, with a small reader of XML that knows no document types and so no entities of a file's own. Places go through the page's crop and turn into the PDF's own space.
In the GPUI view the list of comments has a button for each (`take_comments`, `ask_for_comments`, `add_comments`).

- Attached files, stamps that are pictures (signatures by hand among them) and shapes whose points the PDF lacks are left out, and counted. Rich text comes and goes as plain text.
- Comments come in beside those that are there; the same file twice gives them twice. Each is an undo step of its own. Review states ("Accepted") are left out.
- FDF, the older format with the same content in PDF syntax, is not read or written.

`tools/check_comments.py` compares the places in the file with the PDF's own objects, as MuPDF reads them, and puts the comments into a copy without any. On 2026-12-25, of the 1,134 pdf.js files 92 had
comments, 335 went out and 63 were left out. The places agree but for two in one file damaged on purpose. Of the 89 files that
could be emptied, 88 give the same comments again, but for boxes that follow from other points; in the last a note without a size gets one.
Acrobat, Foxit and other programs that read XFDF have not been tried.

### Signing by hand

`rust/src/handwritten.rs` makes a signature from strokes, a typed name or a picture. Strokes become ink. A name is written with a font of the
system that looks written by hand and becomes a picture, as does a photo, whose paper can be left out by how light it is around each spot.
With the feature `shaping`
(`rust/src/shaping.rs`, HarfRust) the letters of scripts such as Devanagari and Arabic join and change places as they should, and names go from
right to left or mix both directions. One font has to have all the letters. Few systems have a font for these scripts that looks written by
hand, so upright ones of South and Southeast Asia are made to lean. `rust/gpui/src/view/handwriting.rs` is the
box for all three. It keeps signatures for the next time only if the host says so, and leaves storing them to the host.

Such a signature proves nothing, so it must never pass for one that was checked. The box says so in words, the list of comments calls it a
handwritten signature, and the annotation's subject reads "Handwritten signature (a drawing, not a digital signature)" in every program.
`PdfSignatures` shows signatures made with a certificate only, and does not list these.

## Changing pages

`render/newfile.blood` writes a new file from pages of others, for reordering, deleting, turning, inserting, extracting, splitting and merging.
Unlike `Document.save`, which adds to the original, it starts from nothing: `assemble.blood` copies only what the taken pages reach, so a deleted
page is gone from the file. The first document gives the details, layers and settings; later ones add their outline, fields and attachments.
Fields of the same name get a new one. Streams that are the same are stored once, and small objects are packed together. Neither original changes.

`attach.blood` lists, reads, adds and leaves out attachments, `details.blood` sets the document's details and outline, and `relock.blood` its password
(AES, 256 bits). A file keeps the password it had unless told otherwise. `shrink.blood` makes a smaller copy by compressing again, and on request
brings color images down to a resolution, as JPEGs, but only when that is smaller. It also cuts fonts down to the letters that the pages use:
`used_letters.blood` reads all content the pages can reach, hidden or not, and `font/subset.blood` empties the other glyphs and compares the outlines
that stay with the original's. A font that a form is filled in with stays whole, as do all when some text has no known font. So do they when content was
taken out, since the letters left would tell of it. C has these as `pdfr_edit_*` (`edit_cabi.blood`), Rust as `NewFile`, and the command
line as `edit`. The random bytes a password needs come from the caller, since `render/` has no way to ask the system.

A signature can't hold in a file that is written anew, so its value is left out and the field stays. So is the XML copy of a form.
What was filled in or annotated has to be saved first; `NewFile` in Rust does that by itself.

`native/src/newfile.rs` is the same in Rust, with `cut.rs` and `letters.rs` for fonts and `pictures.rs` for images. It passes the same check.

`tools/check_edits.py` puts files through eight edits, compares pages with the original as PDFium and MuPDF draw them, and has Poppler read the result.

The Blood viewer changes pages from its list of them (`viewer/pages.blood`): the new file takes the place of the one shown, and "Save" writes it next
to the original as "NAME (edited).pdf". `ui` has no window to choose files with, so it runs the system's: `osascript`, PowerShell, `zenity` or `kdialog`.

A file that is both damaged and encrypted is read from a mended copy in the clear. `Document.save` can't add to the original then, so it writes the
whole file anew through `NewFile`, with the encryption the original had; without what that takes, both fail and nothing is written.

### Changing words on the page

`Document.text_lines` puts the letters of a page together to lines, and `change_line` has one say something else: `pdfr_lines` and
`pdfr_change_line` in C, `Document::lines` and `Document::change_line` in Rust. In the GPUI view it is a tool, `Tool::EditText`: a click on a line opens
a box with its text, in `rust/gpui/src/view/lines.rs`.

The page runs once with a recorder in place of the pen (`text_lines.blood`), which notes each operator that shows text and where its letters
land. The new text is compared with the old, and only what differs is replaced: the operators around it are written anew, letters come in the font,
size and color of those they replace, and the rest of the line moves along. A page that changed keeps its content in `Marks.texts` beside the parsed file, so
undo, redo and saving go the way of the annotations.

A font in a PDF often has only the letters that the document used. When one is lacking, another font of the same line may step in if it has
all of them. Otherwise nothing changes, and the call names the missing letters, which the view shows under the box. No other font is put in silently.

`flow_line` (`pdfr_flow_line`, `Document::flow_line`) also breaks the rest of the paragraph anew, in `text_flow.blood`; the GPUI view does so unless its switch "Wrap to next line" is off.
A PDF has no paragraphs, so they are inferred: lines of one size, spacing and left edge, of which each but the last ends where the next word would not have fit. The right edge is
that of the longest line of such text in the column. Words set to both edges are spread again. A hyphen at a line's end goes when its word comes together, if more than one
line of the page ends in one; with only one it stays, as it may belong to the word. New hyphens are not made.

A word that goes to another line stays in the operator that shows it, which sets it lower with `Ts`. So bold, color, tags and the order of the content stay as they were, and other programs
read the text in the right order. When the paragraph takes another line, the text below moves down up to a gap wide enough to take it. When something would then come to lie over
a picture, a drawing or other text, leave its frame, or get too near the edge of the page, nothing changes and the call says that there is no room. Lists and centered lines change as with `change_line`.
A line by itself is only broken when it would run into something and other lines of its column show where to break. When a paragraph gets shorter, what is below it stays.
Text never goes on to another column or page.

`tools/check_flow.py` puts three words more into a line in the middle of page 1. Of the 1,134 pdf.js files 188 have a line of six words there that can change. On 2026-12-25
166 were changed, 17 had no room and 5 lacked letters. In 65 other lines moved too, which on 39 took one line more. MuPDF read the original's text in the same order with the
new words in it on 144 of 149 pages and PDFium on 150 of 152. MuPDF's five are one line that runs past the page's edge, or that it reads several times; PDFium's two are the same letters in another order. On five pages letters came to lie
over others: labels and entries of a table of contents, single lines with nothing to show where to break. About ten pages were looked at. Acrobat and Preview have not been tried.

What it does not do:

- Centered lines are not centered again. Lines and boxes drawn under words, links and annotations stay where they are, also when `flow_line` moves the words.
- Text in a drawing that several places may use (a form object), text that does not show (behind a scan), text that the file does not
  say the letters of, and right-to-left text cannot change. New letters of scripts that join, such as Devanagari, are refused.
- Another way of saying the text that a tag outside the page's content holds is not brought up to date.

`tools/check_lines.py` changes up to three lines on the first page of each file and draws it in MuPDF and PDFium before and after. On the 1,134 pdf.js files it made
851 changes on 2026-12-25. Nothing outside the changed lines differed, except on one made-up page of labels lying over each other
(`perf_text_labels.pdf`, about 55 pixels), and in two files, one of them damaged on purpose, a line could not be found again after the first change. Seven changes were refused for lack of letters,
though these came from the page. MuPDF read the new text rightly on 433 pages. On 25 it reads the original differently from us too, and on 9 the line ran past the page's edge.
Acrobat and Preview have not been tried.

### Changing the pictures on a page

`Document.pictures` lists the pictures of a page, and `change_picture` moves, resizes, replaces or takes away one: `pdfr_pictures` and
`pdfr_change_picture` in C, `Document::pictures`, `place_picture`, `replace_picture` and `delete_picture` in Rust. In the GPUI view it is a tool, `Tool::EditPicture`, in
`rust/gpui/src/view/pictures.rs`: a click picks a picture, a drag moves it, its corners resize it (with Shift each side by itself), and buttons replace or
delete it. A drag only draws a frame, and the page changes once at its end.

As with words, the page runs once with a recorder (`page_pictures.blood`) that notes the operator of each picture and what cuts it. Only that operator is written
anew. A picture keeps its own cut, transparency and colors. When something else on the page would cut it where it goes, it is
drawn outside of that cut. The order on the page then changes a little: it may come to lie over or under its neighbors. A new picture is a JPEG file as it is, or pixels, and
belongs to `Marks.extras` until the file is saved, so undo, redo and saving go the way of the annotations.

What it does not do:

- Pictures inside a form object, which several places may use, stay as they are.
- A picture that the file cuts into strips moves strip by strip. Several cannot be picked at once.
- A deleted or replaced picture no longer shows, but its bytes can still be in the saved file. Redaction takes content out for good.
- A tag that describes the picture stays behind.

`tools/check_pictures.py` moves, replaces and deletes a picture on the first page of each file, and compares with the original in MuPDF and PDFium outside of the places it was
and is. In the 1,134 pdf.js files, 232 have pictures on page 1, 8,669 in all, 155 of them inside form objects. 79 pages have one that is free and smaller than half the page. On these all 79 moves, 79 replacements
and 79 deletions were made on 2026-12-25, and nothing outside differed. In 57 drawings the moved or new picture itself looks other than
expected. About two dozen of them were looked at, and overlapping content, blending or masks explain those. Acrobat and Preview have not been tried.

### Reading scans

A page is taken for a scan when it has fewer than 100 letters of its own and pictures fill more than half of it (`Document::is_scan`). `Document::read_scan` draws it at 300 dots per inch and
gives it to a `ScanReader`. The words that come back lie behind the page's own text in every clone of the document, with a place for each letter, so that `text`,
`search` and `structure`, and with them selecting, copying, highlighting, reading aloud, screen readers and marking for redaction, take them like any others. Words over text of the page's own are left out.
All of it is in Rust (`rust/src/scan.rs`), and costs an app that does not use it about 1 KB.

`SystemReader`, behind the Cargo feature `scans`, has the system do the reading, on the computer itself:

| System | Reader | Languages |
| --- | --- | --- |
| macOS, iOS | Vision | those of the system's version; it finds out which one a page is in |
| Windows 10 and 11 | `Windows.Media.Ocr` | those installed with text recognition, one for each page |
| Others | the program Tesseract, if installed; the picture goes to it through a pipe | those installed with it |

This was chosen over shipping a reader, which would add 10 MB or more to an engine of 2 to 3 MB. The price is that results differ between systems. An app can bring a `ScanReader` of its own.

In the GPUI view, scans are read when they come into view, one at a time on a thread of their own, after everything that shows is drawn. The search bar offers to read all others once a
search came by them (`PdfView::read_scans`). Without a reader the view says so only when asked.

What it does not do:

- Exporting and comparing leave the text out until it is put in the file. After pages are moved or deleted, scans are read again, unless it was.
- Handwriting, tables and columns are up to the reader. So is the order of the lines.
- Letters get their places from the word they are in, by about how wide each is, so half a word may be marked a little beside.

`NewFile::scanned_text` puts the text in a new file (`rust/src/scan/save.rs`), and so does a button in the search bar of the GPUI view, `PdfView::keep_scanned_text`, which can be undone. The
text lies over the picture and does not show. It has a font of its own with one code for each letter with its marks, and text for each code, so any script can be searched. The font's one
glyph covers nothing, but has a height: PDFium passes over text on its side that has none. On such pages the letters go up or down like the lines do. Lines that go from right to left are
written as they look, from the left.

What goes on pages is not only for scans (`render/put_on.blood`): `NewFile.put_on` lays content over or under a page, as a drawing of its own, counted from the corner of
the page as shown. The page's own content stays as it is, and is only closed off where it leaves a state open. It cannot go together with taking content out in one step.

`tools/check_scans.py` turns pages whose text is known into gray JPEG pictures and compares.
On 2026-12-25 with Tesseract 5.3.4 on Linux, on 12 English pages of the pdf.js files: 87.6% of 5,479 words
found, 98.6% of those in their place, 2 to 6 seconds for a page. Two pages account for most of what is missing: a festival's timetable with colored letters on colored boxes (26%), and one whose text partly
lies outside of the page (80%). The other ten have 98.4%, and 98.7% and 98.2% when the page lies on its side or is tilted by 1.5 degrees. These are clean pictures of
printed pages, not real scans. Of the words read on eight of such pages, MuPDF and Poppler find all in the saved file, at most 3 points from their place, and PDFium 98%: most of the others are
split by a hyphen at the end of a line, which it joins. The file grows by 4 to 16 KB for each page, and looks the same.
With Vision on macOS 27.3 (M4 Max), on five of these pages: 99.0% of 2,306 words found, 99.5% of those in their place; 99.5% lying on their side, 98.8% tilted. A page takes 0.3 to 0.4
seconds. Two drawn lines of Hindi came back whole. The first time a Mac uses Vision, reads failed until the system had its model ready, about 40 seconds later, so
`SystemReader` tries again for up to 70 seconds until its first success; that waiting has not been tried on a Mac. The code for Windows compiles but has not been run.

### Headers, watermarks and page numbers

`NewFile::line` puts a `PageLine` on pages of a new file (`rust/src/page_line.rs`): at one of six places at the edges, or large across the middle, with `{page}`, `{pages}` and numbers with
zeros in front. The GPUI view has a box for it with a look at the page, opened from the list of pages or by `PdfView::show_page_line`. It is one step to undo.

- Text in Latin letters shows in Helvetica, which files need not carry. Any other is set in a font of the system, joined and ordered by HarfRust, and the file gets only the letters it needs,
  with the text itself beside them for searching.
- Letters that are see-through are put together first, since those of Hindi and Arabic overlap.
- Screen readers are told to pass over them: they are marked as not being part of the document.
- They are not told apart later: there is no list of the headers in a file, and none to take out those that another program made.

`tools/check_page_lines.py` puts a header over and under the first page of each corpus file and has PDFium look. On 2026-12-25, of 1,126 files, 24 do not open in PDFium, and 1,090 look the same but for the
header, with its text found. In the other 12: PDFium crashes on one, takes over 20 seconds for two and shows four with other fonts, as it does a copy without the header; on four it does not find the text in one piece (writing from the right or
downward, a filter it does not know, a broken file); and one file is refused, since it cannot be read.

### Taking content out for good

`Document.redact` marks boxes on a page, and the new file is written without what lies under them: `pdfr_redact` in C, `NewFile::redact` in Rust,
`karya-pdf edit OUT.pdf redact=PAGE:L,T,R,B FILE.pdf` on the command line, and boxes, selected text or all search results in the GPUI view. The
document that is open keeps its content.

A marked page is drawn once with an eraser listening (`redact.blood`), which notes what each piece of the content stream puts under a box, and the
stream is then written anew without it:

- A letter goes when its box touches an area, seen or not. The rest of its line stays where it was.
- Drawings are cut at the edge (`redact_shapes.blood`), and fills with a repeated pattern are drawn cell by cell around it.
- What is one piece, such as a mesh of colors or letters painted with a pattern, leaves the file and becomes an image of what showed outside the box,
  at 216 dots to the inch (`redact_snap.blood`).
- Pixels turn white in the picture and in its mask, and the picture is packed again (`redact_image.blood`). Pixels wider than 3 points are split first.
- Forms, patterns, masks and letters that are drawings themselves are gone through the same way, as often as it takes.

Nothing else in the file may repeat it (`redact_file.blood`). Only what a page still names is copied, comments and fields under an area go with
their answers, and titles and details that have a removed word in them lose their text. Left out as a whole are earlier versions, attachments, scripts
of the document, tags, XML details, thumbnails, names of places, and whatever programs keep for themselves in a page or in the root. What lies outside the
visible part of a page goes too, since a page cut in two by cropping has all of its content in both halves.

`tools/check_redaction.py` puts a box over the middle of some text on the first page of each file. Then it asks MuPDF and PDFium for letters
in it, looks for the removed words in the unpacked file, and compares the drawing in and around the box. Of the 1,133 pdf.js files, 1,100 could be tried on
2026-12-25 (the others need a password, or MuPDF can't open them). Neither reader found a removed letter: one hit is a letter that only touches the edge. 27 files still have a removed word somewhere, all
looked at: they are PDF's own words ("Square", "MediaBox"), font names, the name of the program that made the file, or text elsewhere in the document.

Both readers also draw the rest of the page before and after. In 31 of the 1,100 files both see more than 400 pixels (at 108 dots to the inch) change outside the
box and the letters it touches. All were looked at: thin edges of shapes and small pattern cells that fall between pixels differently, letters larger than
their own box, and stand-in fonts or ink colors that we draw differently in the image of a pattern. Nothing goes missing.

What it does not do:

- The space a removed word took stays, so its length can be guessed, and the fonts keep the shapes of all letters they had.
- Letters go as a whole, also the large ones that a box only partly covers.
- What became an image is no longer sharp at any size.
- A smooth gradient that runs on behind an area may stay visible in the file's numbers.
- Text in a scan is only pixels here. Words that a reader found in it can be marked by search, but readers miss words, so look over the page.
- Pictures in CMYK or with a color profile become RGB when they are changed, and JPEGs are compressed once more.
- The same picture or words elsewhere in the document stay, as they were not marked.

## Encryption

An encrypted file is read where it is, and nothing is copied. `render/unlock.blood` makes the key from the password and gives it to
`pdf/` (`Doc.unlock`), which decrypts the strings of an object and whole object streams as they are read. Other streams stay encrypted
until something wants their data, which asks `unsealed` for it. The ciphers are in `pdf/cipher.blood`. A damaged file is mended first,
and that takes a decrypted copy of all of it (`unlock`), as does the copy for a printer. Revisions 2 to 6 of the standard method
work, with the user's or the owner's password, and streams may name a crypt filter of their own.

`Document.open_with`, `Document::open_with_password` in Rust and `KARYA_PDF_PASSWORD` for the tools take
the password. A missing or wrong one gives its own error, so a host can ask for it. Left out: files
locked to certificates, passwords that need Unicode normalization (type them as they normalize).

## Signatures

`sign/` checks signatures. It is a package of its own, which neither `render/` nor the static library needs, so a program that does not
use it does not grow. `render/signed.blood` finds the signatures and tells what each covers and what was done to the document later. It
compares the document as it was signed with the document as it is, object by object from the catalog on, and tells apart data for
checking, more signatures, filled-in fields, notes, and everything else.

`sign/check.blood` puts the result in plain words. A signature is valid only when each of these passed: the signed part is unchanged,
nothing but signatures and data for checking was added later (or what a certifying signature allows), the method is sound (no SHA-1, no
short RSA keys), someone trusted vouches for the signer, the time holds, and the certificate was not revoked. If one could not be made,
the result is "unsure" and says which. So a signature whose file does not bring proof about revocation is never shown as valid.

Trust and the time come from the host (`hosttrust/`): the system's certificates, and the files that `KARYA_PDF_TRUST` names. Nothing is
asked over the network. RSA is in `sign/rsa.blood`, because Blood's `pkg/tls` has it only as TLS allows it; it passes the 1,349 Wycheproof
vectors that `tools/wycheproof.py` runs. The elliptic curves P-256 and P-384 are Blood's own, and so are Ed25519 and the digests. None of
this has been audited.

Signing adds to the file, so signatures it already has stay valid. `sign/keys.blood` reads a key with its certificates from `.p12` or PEM,
also the old Triple DES and RC2 forms that a Mac's keychain writes. `render/sign_place.blood` writes the field, what it shows, and a
gap; `sign/make.blood` fills the gap with a PAdES baseline (B-B) signature, after it has checked that signature itself. Signing is refused with a certificate that ran out or
does not fit the key, and for a document that was certified as final. It puts no timestamp in, because that takes the network.

The viewer checks once the first pages are drawn, and shows the result under its toolbar with every check behind "Details"
(`viewer/signed.blood`). The document's line is that of its worst signature. The C interface for it is a package of its own, `signlib/`. Its name begins with that of the
other part, so `blood build pdfrender.cabi --emit staticlib` puts both in one library, and `blood build pdfrender` has none of it. The Rust
crate does the first with its feature `signatures`; a caller of C says whom it trusts and what time it is.
In the GPUI view it is an element of its own, `PdfSignatures`, which the host puts above the pages.

`tools/check_signatures.py` makes throwaway certificates and compares both directions with pyHanko and pdfsig: 28 files that pyHanko
signed, changed and tampered with, and 20 that karya-pdf signed, among them encrypted, turned, compressed and already signed ones. Poppler 24.02 cannot check
Ed25519, and pyHanko calls a note added later a forbidden change where we say "unsure".

6,000 randomly altered copies of signed files and key files crashed nothing, and no signature whose signed part had changed came out as
valid. Those still valid had changes only after the signed part, or in parts of the signature that nobody signs; pyHanko accepts these too
where it can read the file.

`native/src/sign/` is the same in Rust, with the arithmetic from the RustCrypto project's crates. It knows P-521 too, and tells what was changed in
encrypted files after signing.

Left out in Blood: other curves such as P-521 and Brainpool, limits on names in certificates, changes to encrypted files after signing (reported
as not known), and several signers in one signature.

## Viewer

`viewer/window.blood` holds the state and the loop, `draw.blood` what the window shows, `password.blood` the
prompt for encrypted files, `form.blood` filling in forms, `looks.blood` the layouts and the side list. `viewer/layout` has everything that needs no window, with its tests: where pages
sit, what a click takes, highlight boxes, and the search.

Each turn of the loop does one piece of work: a missing tile first, then the text of the pages in the window,
then one more page of the search. The search starts at the reader's page, stops at 10,000 matches, and
keeps each page's text so that the next one is quicker.

`looks.blood` has the ways to look at a document: one or two pages across, one row at a time, turned, dark or sepia paper, layers off, a
presentation, and the list beside the pages with small pictures of them. `viewer/layout` puts pages in rows for that. A file's own wish
for layout and side panel is followed when it opens. A presentation takes the whole screen. Changed colors, layers or turns drop every tile and draw them again.

`print.blood` is the print panel. It finds printers with `lpstat` and hands `Document.print_copy` to `lp`, each choice an argument of its own
(`viewer/layout/printing.blood`, the same rules as `printer.rs` in the GPUI view). A document that does not allow printing gets no button for
it, and one that asks to be printed only opens the panel. `details.blood` lists the document's properties. A search can match case and take
whole words only.

`last.blood` opens a file where it was last left. It keeps a fingerprint of the file, a page and a height for the last 500 files, never a
name, in the folder each system has for such things (`~/.local/state/karya-pdf-viewer` on Linux). It is written when the window closes.

A link in a file can name any program's address, so only `http`, `https` and `mailto` ones open. The address goes
to the system's opener as one argument, never through a shell.

Filling in a form: the open field gets a text box over the page. Blood's `ui` has only a simple text box of one line, so a
field of several lines gets it beside the field, with `↵` where a line ends, and the page shows the result while you type.
Lists open a list of rows. A value goes into the document when the reader leaves the field, and only the tiles under the
fields of that name are drawn again. Tab follows the order the fields have in the file. The copy goes next to the original under
a name that is free, because `ui` has no save dialog on Linux.

Tab goes to the next link or field on any page and Enter follows a link (`access.blood`). Copied text runs on within a paragraph. For screen
readers the parts of the pages in the window lie under them as unseen text, in reading order. `ui` has no roles for headings, table cells
or links on a page, so what a part is follows its text as a value, and a link is not told apart. `ui` passes this on on a Mac but not
on Linux, where it is left out; nobody has listened to it yet.

Left out for now: signing and links to other files. The text without its pages (`prose.blood`, Ctrl or Cmd with `T`) shows one page's
text at a time, with figures drawn from the page; its links, bold and italic words, and the marks of a search are still to come.

## Comparing two files

`karya_pdf::compare` (`rust/src/compare.rs`) says what is different between two files. It is Rust and only uses what every host can call, so
the engine is no larger for it, and C and the Blood viewer do not have it. `PdfCompare` in `rust/gpui/src/compare.rs` shows two `PdfView`s
side by side with a list of the differences; F8 and Shift+F8 go through them, and scrolling one version takes the other along, line by line.
`cargo run --release --example compare -- OLD.pdf NEW.pdf` prints them, `cargo run --release --example viewer -- OLD.pdf NEW.pdf` in
`rust/gpui` shows them.

- **Words** (`compare/words.rs`) are compared across all pages at once, so a passage put in at the front is one change however far it pushes
  the rest. Runs of six, three and then single words that are once in both files hold the texts together, and what is between them is
  compared exactly. Line ends, hyphens at them, ligatures and curly quotes do not count. Lines that come back at the edges of at least
  three pages are compared page by page, without numbers that are another one on each page; the same change on many pages is one.
- **Pages** belong together when they share the most words, in the order of both files; pages without words go by their place.
- **Looks** (`compare/look.rs`): both pages are drawn at 2 pixels a point. A word that both have looks different when its size, its ink, its
  color or what is behind it is. Everything else is compared in cells of 8 pixels, each also where the words around it moved to and where a
  drawing of the same size is on the other page, so that a picture pushed down by new text is no change.

What it does not see: a face that is as wide and as black as another, such as some italics; colors that are nearly the same on an even area
(under 10 of 255); drawings on pages that have no partner; what other pictures show under a changed word. A scan has no words, so there only the pixels
count, and one scanned anew is different all over. Annotations and fields count as drawings.

`tools/check_compare.py` compares each file of a folder with itself, with a smaller copy, with a box drawn on it and with a word taken out.
On the 1,134 files of pdf.js, 13 of which do not open, all 1,121 are the same as themselves and as the smaller copy; the box is found in all 1,090 that show one, as a
single difference in 1,060; and a missing word in 513 of 514, the last having its own text for copying that stays. Two texts of 667 pages
take 0.6 s on four threads, and 8 s with the looks.

## GPUI view

`rust/gpui` is a crate of its own, `karya-pdf-gpui`, so that `karya-pdf` stays free of GPUI. `PdfView` is a GPUI view that fills the
element it is put in: scrolling, zoom, selection and copy, search, links, Back, the password box, and filling in forms. `PdfSidebar` is a second view,
for beside it: small pictures of the pages, the outline, the layers, the attached files, and what a search found (`sidebar.rs`). Pages are chosen in the list, also with Shift and Command or Control, and
then deleted, turned, dragged to another place or taken out as a file, with undo (`view/pages.rs`). Files are put in or attached with buttons that
ask through the system's own window, or by letting go of them over the list. Each change writes a new file in memory that takes the place of the one shown; the host
stores it with `save`, as it does a filled-in form. The toolbar is up to the host; `examples/viewer.rs` has both. It uses GPUI 0.3 from crates.io and needs Rust 1.100.

The design follows the Blood viewer: `layout.rs`, `finder.rs` and `words.rs` need no window and have their tests, `view.rs` holds the state,
`paint.rs` paints and listens to the pointer. Pages are drawn and read on up to three threads of the view's own, with 8 MB of stack, since macOS
gives GPUI's 512 KB. The view hands out a few jobs at a time, what shows first, then three quarters of a screen above and below, then the search.
While a page is drawn at a new size, its old tiles are stretched into place. At most 160 tiles are kept, beyond those in the window.

In tests, jobs run at once on the test's thread, because GPUI's test scheduler refuses to be woken by another.

`form.rs` fills in forms: text in a box over the page (lines of a longer text are parted by `↵` there), boxes and buttons by a click or the space
bar, choices from a list of rows, Tab to the next field on any page. Edits queue up and go into the document in order; saving first puts in
what still waits. The view hands the host the bytes of the new file, and the host stores them.

Pages sit in rows of one or two, and `layout.rs` places the rows. Shown one at a time, each row gets a stretch of the scrolling column of
its own, at least as high as the view, so the same code scrolls, draws and hits both. Going on past the end of a page turns it.
`view/look.rs` has what changes the looks and not the file: rows, turned pages, paper colors, layers, presentation, and small pictures of pages for a
list. A file's own wish for a layout and a first page is followed, but not its zoom.

`view/host.rs` has what a host such as Matty sets or takes over. `set_words` puts the view's texts in another language. With
`set_host_controls` the host draws the search and password boxes with its own controls and feeds them through `search_for`, `search_summary`,
`unlock` and `notice`. `set_time_limit` gives up a file that keeps a thread busy for too long: a thread cannot be stopped, so the view leaves it
behind and drops the document, unless something was filled in. Memory has no such limit. `set_read_only` is for a host
that only shows files and has nowhere to store a changed one: fields, scripts, notes and page changes are off, everything for reading stays. `set_fill_in_only` lets the reader fill in fields and nothing else, for a host that saves a copy. Escape and Find go on to the host when the view has no use for them.

`stops.rs` reaches links with the keyboard: Tab goes to the next link or field on any page, Enter follows a link, Escape leaves it, and past
the last one the keyboard goes on to what follows the view. In a field, Tab stays with the fields.

`reading.rs` shows the text without its pages, in one column that fits the view (`PdfView::set_reading`, Ctrl or Cmd with `8`): headings, lists,
tables, code, links, and figures drawn from the page. Zooming changes the size of the text, search marks its hits, and the reader stays on the
page they were on. Not there yet: selecting text, scrolling to a hit within its page, a scroll bar, and paragraphs that go on past the end of a page.

`access.rs` lays a node over each part of the pages around the view for screen readers: headings with their level, paragraphs, lists, tables
with rows and columns, figures with their description, links and fields. They come from `Document::structure`, off the main thread, and only
once something has asked the window for them. Page numbers and other decoration are left out. The tree is tested; it has not been tried with
VoiceOver, NVDA or Orca.

`view/tool.rs` and `view/measure.rs` have what the pointer does besides selecting text: moving pages, zooming to a box, copying a box as a picture,
and measuring from click to click. `view/lens.rs` is the magnifier, which draws what is under the pointer anew at three times the size. `render/measure.blood` reads the scales a drawing states for parts of its pages (`Document.scales`); a page
without one is measured in millimeters of paper, and a host can set a scale of its own. Maps with coordinates are not read.
`view/motion.rs` scrolls the pages by themselves and times the slides of a presentation.

`view/aloud.rs` reads the document aloud (Ctrl or Cmd with Shift and `Y`), from the selection or the first sentence that shows, marks the
sentence on the page or in the reading view, and goes on from page to page. A bar pauses it, skips to other sentences, and sets speed and voice.
`sentences.rs` takes the sentences of a page from its structure: page numbers and other decoration are left out, figures are told by their
description, and hyphens at line ends are gone. `voices.rs` hands one sentence at a time to a program of the system: `say` on macOS, a fixed
PowerShell script around Windows' own speech, `spd-say` or else `espeak-ng` on Linux. The text goes through a pipe, never through a shell or
onto a command line, and nothing goes over the network by our doing: a voice of the system that asks a server would be the system's. Text is
read by a voice of its language, which the document tells or, for scripts such as Arabic or Devanagari, the letters do. A host can bring
voices of its own (`Speaker`). What an author forbids to copy is read aloud all the same, for readers who cannot see it. Short forms are
known for English only, symbols such as footnote signs are left to the voice, and single words are not marked. Neither `say` nor the script for Windows has been run yet.

Left out for now: what the Blood viewer leaves out of forms.

## Structure and reading order

`Document.page_text` gives a page in reading order and says what its parts are (`PageText.nodes`): headings, paragraphs, lists,
tables with rows and cells, figures with their description, code, and decoration such as page numbers. `PageText.breaks` says how
each space and line end splits the text, so that `copied` can put paragraphs and hyphenated words together again.

In a tagged document `render/tags.blood` reads the structure once and `render/arrange.blood` puts each piece of marked content
where the structure has it. When the tags cover less than 70% of a page's characters they are not believed. Without
tags, `render/order.blood` looks for columns: bands of the page that share a gutter and have running text on both sides of it are
read one column after the other. `render/blocks.blood` then tells headings by size and weight, lists by their bullets and numbers,
tables by pieces that stand under each other, and paragraphs by spacing, indents and short last lines.

`Document.export` writes pages as plain text, Markdown or HTML, also from C (`pdfr_export`), Rust (`Document::export`) and the command line
(`karya-pdf FILE 0 markdown`). Links keep only web, mail and phone addresses.

Left out for now: tables told by their ruling lines, headings that keep one level through a whole document without tags, images in
the exported files, and the header cells that a cell of a tagged table names.

`tools/compare_text.py` compares the words and their order with PDFium, MuPDF and pdftotext.

## Damaged files

`pkg/pdf` takes only files that follow the format to the letter. When it refuses one, `render/mend.blood` writes a
clean copy: it finds every `N G obj` in the file, unpacks the object streams, writes each object out again in clean
form with a new table, and gives the pages a new flat tree. The last object with a number counts. The old table is not
read at all. An encrypted file is mended, unlocked and mended again. The copy takes about the size of the file in memory.

Some damage only shows on the page. So the objects a page uses are looked over before it is first drawn, and if one cannot be
read the document goes over to a clean copy, once.

## Layers

`render/layers.blood` reads which layers (optional content) the document switches on, and skips marked content, forms, images and
annotations of the ones that are off, in the text layer too. Membership dictionaries and visibility expressions work.
`Document.layers` lists the layers and `Document.show_layer` switches one, by the same names in Rust.

## Benchmark

`bench/` compares speed, memory and size with the other engines. `bench/run.py` does all of it with one command. `bench/engines/driver.c`
times every native engine with the same code, in a new process for each sample, and keeps opening, the first draw, redraws and whole
documents apart. No engine is the reference for pictures: a page counts as right when two unrelated engines agree with it. Files are
drawn from pinned test suites by the hash of their path. Numbers from it, and from nowhere else, may be used in public, and only from a real machine.

## The engine in Rust

`native/` draws with this engine's methods written in Rust, on top of hayro's reader. The Rust crate and the GPUI view take it with the feature `rust-engine`, alone or beside the Blood engine
(`blood-engine`); see [`engines.md`](engines.md). What it measured and what it lacks is in
[`native/README.md`](../native/README.md).

## Ways to look at a document

`render/look.blood` holds what changes how pages look but not the file. `Document.turn_view` turns all pages by quarter turns; sizes,
text, links, fields and destinations follow, so a viewer only asks again and drops its tiles. `recolor` puts drawn pixels on paper
of another color; with dark paper, light and dark trade places and hues stay. `Document.opening` says how the file asks to be opened:
layout, side panel, full screen, reading direction, and where to start. In Rust these are `turn_view`, `Bitmap::recolor` and `opening`.

`render/print.blood` holds what printing needs. `Document.permissions` is what the author allows: everything once the owner's password
opened the file. `Document.print_copy` is the file as it is now without its encryption, since CUPS opens no encrypted PDF. In the GPUI view,
`printer.rs` hands that copy to `lp`, with each choice as an argument of its own and never through a shell. Windows has no `lp`, so printing
there is still to do. A file that allows printing only for drafts prints like any other.

What other viewers can do and we can't yet is listed in `docs/features.md`.

## Font engine

`font.Font.parse` takes the bytes of a TrueType, OpenType, CFF or Type1 font. A `Font` finds
glyphs by Unicode, name, built-in code or CID, and draws outlines in font units. The module also
has the PDF base encodings and glyph names to Unicode, which the text layer needs when a PDF has
no ToUnicode map.

`tools/check_fonts.py` compares it with FreeType, glyph by glyph. On 2026-12-24, over 1,154
fonts (the ones embedded in the pdf.js and PDFBox test PDFs, and a Linux machine's system
fonts), 2,615,064 of 2,615,065 glyph outlines matched. The other one differs because FreeType
rounds it to whole units. Its `--damage` mode feeds the engine broken fonts; none has trapped it.

Left out on purpose until a file needs it: hinting, `cmap` format 2, CFF2 and variable font
instances, bitmap and color glyphs, vertical metrics.

Upstream: Blood takes no outside pull requests. When `font` works, open an issue on
anomalyco/blood offering it, with tests and numbers.
