//! cargo run --release --example viewer -- FILE.pdf
//!
//! With a second file, the two are compared: OLD.pdf NEW.pdf. With `--tabs` in front, each file gets a tab.
//!
//! With both engines built in (`--features rust-engine`), `--engine rust` or `--engine blood` in front of the rest chooses.
//!
//! A window with a toolbar and a sidebar around a `PdfView`. What was changed is saved next to the file, as "FILE (edited).pdf".

use std::path::PathBuf;

use blood_pdf_gpui::{blood_pdf::{Engine, Request, Source}, actions, Across, Flow, Paper, CompareWords, PdfCompare, PdfEvent, PdfSidebar, PdfTabs, PdfTheme, PdfView, TabsEvent, Tool};
use gpui::{
    div, point, prelude::*, px, size, App, Bounds, Context, Entity, Focusable, KeyBinding, SharedString, Subscription, Task,
    TitlebarOptions, Window, WindowBounds, WindowOptions,
};

gpui::actions!(viewer, [Quit, Save]);

struct Viewer {
    pdf: Entity<PdfView>,
    sidebar: Entity<PdfSidebar>,
    #[cfg(feature = "signatures")]
    signatures: Entity<blood_pdf_gpui::PdfSignatures>,
    path: PathBuf,
    file: SharedString,
    /// How saving went.
    note: SharedString,
    /// Whether the sidebar shows.
    beside: bool,
    dark: bool,
    _events: Subscription,
}

impl Viewer {
    fn new(bytes: Source, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let pdf = cx.new(|cx| PdfView::new(bytes, window, cx));
        window.focus(&pdf.focus_handle(cx), cx);
        let events = cx.subscribe_in(&pdf, window, |viewer, pdf, event, window, cx| {
            match event {
                PdfEvent::Opened => {
                    let title = pdf.read(cx).info().title.trim().to_string();
                    // Some programs write "untitled" when nobody gave them a title.
                    if !title.is_empty() && !title.eq_ignore_ascii_case("untitled") { window.set_window_title(&title); }
                    viewer.beside = pdf.read(cx).outline().iter().any(|i| i.depth > 0);
                }
                PdfEvent::PictureCopied => viewer.note = "Copied as a picture".into(),
                PdfEvent::Printed => viewer.note = "Sent to the printer".into(),
                PdfEvent::PagesTaken(bytes) => viewer.keep(" (pages).pdf", bytes),
                PdfEvent::AttachmentTaken { name, bytes } => {
                    // Only the last part of the name, so that a document cannot choose the folder.
                    let last = name.rsplit(['/', '\\']).next().unwrap_or_default().replace(|c: char| c.is_control() || c == ':', "_");
                    viewer.keep(&format!(" - {}", if last.is_empty() { "attachment" } else { &last }), bytes);
                }
                PdfEvent::CommentsTaken { xfdf, left_out, .. } => {
                    viewer.keep(" (comments).xfdf", xfdf.as_bytes());
                    if *left_out > 0 { viewer.note = format!("{}, without {left_out} that are files or pictures", viewer.note).into(); }
                }
                PdfEvent::CommentsAdded { count, left_out: 0 } => viewer.note = format!("Comments added: {count}").into(),
                PdfEvent::CommentsAdded { count, left_out } => viewer.note = format!("Comments added: {count}, left out: {left_out}").into(),
                PdfEvent::PagesNotChanged(e) => viewer.note = format!("The pages did not change: {e}").into(),
                PdfEvent::AttachmentNotTaken(e) => viewer.note = format!("The attached file cannot be read: {e}").into(),
                PdfEvent::FilesNotAsked(e) => viewer.note = format!("No window to choose files with: {e}").into(),
                PdfEvent::PagesChanged => viewer.note = "".into(),
                PdfEvent::Edited => viewer.note = "".into(),
                PdfEvent::NotAnnotated(e) => viewer.note = format!("The annotation did not change: {e}").into(),
                PdfEvent::NotFilled(e) => viewer.note = format!("The field did not take that: {e}").into(),
                PdfEvent::Asked(Request::Alert(s)) => viewer.note = s.clone().into(),
                PdfEvent::Asked(Request::Open(url)) => viewer.note = format!("The form wants to open {url}").into(),
                PdfEvent::Asked(Request::Submit(s)) => viewer.note = format!("The form wants to send {} fields to {}", s.fields.len(), s.url).into(),
                PdfEvent::Asked(Request::Print) => viewer.note = "The form wants to be printed".into(),
                PdfEvent::Failed(e) => eprintln!("{}: {e}", viewer.file),
                PdfEvent::FileLink { path, .. } => eprintln!("a link leads to another file: {path}"),
                _ => {}
            }
            // The toolbar shows the page and the zoom.
            cx.notify();
        });
        let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned().into();
        // Kept while the window is open. An app would store them.
        pdf.update(cx, |pdf, cx| pdf.set_handwriting(Some(Vec::new()), cx));
        let sidebar = cx.new(|cx| PdfSidebar::new(pdf.clone(), cx));
        #[cfg(feature = "signatures")]
        let signatures = {
            // More to trust than this computer does: a certificate in DER.
            let more = std::env::var_os("BLOOD_PDF_TRUST").and_then(|path| std::fs::read(path).ok());
            cx.new(|cx| match more {
                Some(der) => {
                    let mut trust = blood_pdf_gpui::blood_pdf::Trust::system();
                    trust.add(&der);
                    blood_pdf_gpui::PdfSignatures::with_trust(pdf.clone(), trust, cx)
                }
                None => blood_pdf_gpui::PdfSignatures::new(pdf.clone(), cx),
            })
        };
        Self {
            #[cfg(feature = "signatures")]
            signatures,
            pdf, sidebar, path, file, note: "".into(), beside: false, dark: true, _events: events,
        }
    }

    /// What the signatures are worth, above the pages.
    fn signature_line(&self, presenting: bool) -> Option<gpui::AnyElement> {
        #[cfg(feature = "signatures")]
        if !presenting { return Some(self.signatures.clone().into_any_element()); }
        let _ = presenting;
        None
    }

    /// Stores a file next to the document, under its name with `end`, and never over one that is there.
    fn keep(&mut self, end: &str, bytes: &[u8]) {
        let stem = self.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let names = (1..).map(|n| if n == 1 { format!("{stem}{end}") } else { format!("{stem} {n}{end}") });
        let Some((name, path)) = names.map(|n| (n.clone(), self.path.with_file_name(n))).find(|n| !n.1.exists()) else { return };
        self.note = match std::fs::write(path, bytes) { Ok(()) => format!("Saved as {name}").into(), Err(e) => format!("Not saved: {e}").into() };
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let file = self.pdf.update(cx, |pdf, cx| pdf.save(window, cx));
        let stem = self.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let names = (1..).map(|n| if n == 1 { format!("{stem} (edited).pdf") } else { format!("{stem} (edited {n}).pdf") });
        // Never over a file that is there.
        let Some((name, path)) = names.map(|n| (n.clone(), self.path.with_file_name(n))).find(|n| !n.1.exists()) else { return };
        cx.spawn(async move |viewer, cx| {
            let saved = match file.await {
                Ok(bytes) => std::fs::write(&path, bytes).map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            let _ = viewer.update(cx, |viewer, cx| {
                match saved {
                    Ok(()) => {
                        viewer.note = format!("Saved as {name}").into();
                        viewer.pdf.update(cx, |pdf, cx| pdf.mark_saved(cx));
                    }
                    Err(e) => viewer.note = format!("Not saved: {e}").into(),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn button(&self, id: &'static str, label: &'static str, cx: &mut Context<Self>, act: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static) -> impl IntoElement {
        div()
            .id(id)
            .px_2()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .hover(|s| s.bg(gpui::hsla(0.0, 0.0, 0.5, 0.25)))
            .child(label)
            .on_click(cx.listener(move |viewer, _, window, cx| act(viewer, window, cx)))
    }
}

impl Render for Viewer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = if self.dark { PdfTheme::dark() } else { PdfTheme::light() };
        let pdf = self.pdf.read(cx);
        let (pages, edited, presenting) = (pdf.page_count(), pdf.is_edited(), pdf.presenting());
        let place = if pages == 0 { self.file.clone() } else { format!("Page {} ({} of {pages})", pdf.page_name(pdf.current_page()), pdf.current_page() + 1).into() };
        let tool = match pdf.tool() { Tool::Text => "Select", Tool::Hand => "Hand", Tool::Zoom => "Zoom to", Tool::Picture => "Picture", Tool::Measure => "Measure", Tool::Magnify => "Magnify", Tool::Redact => "Redact", Tool::EditText => "Edit text", Tool::EditPicture => "Edit pictures" };
        let zoom = format!("{:.0}%", pdf.zoom() * 100.0);
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.panel)
            .text_color(theme.text)
            .text_sm()
            .on_action(cx.listener(|v, _: &Save, window, cx| v.save(window, cx)))
            .when(!presenting, |d| d.child(
                div()
                    .flex()
                    .flex_none()
                    .flex_wrap()
                    .items_center()
                    .gap_1()
                    .p_1()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(self.button("sidebar", "Sidebar", cx, |v, _, cx| { v.beside = !v.beside; cx.notify(); }))
                    .child(self.button("back", "Back", cx, |v, _, cx| v.pdf.update(cx, |p, cx| p.go_back(cx))))
                    .child(div().flex_1().truncate().text_center().child(place))
                    .child(self.note.clone())
                    .when(edited, |d| d.child(self.button("save", "Save a copy", cx, |v, window, cx| v.save(window, cx))))
                    .child(self.button("out", "−", cx, |v, _, cx| v.pdf.update(cx, |p, cx| p.zoom_out(cx))))
                    .child(div().w(px(44.0)).text_center().child(zoom))
                    .child(self.button("in", "+", cx, |v, _, cx| v.pdf.update(cx, |p, cx| p.zoom_in(cx))))
                    .child(self.button("width", "Fit width", cx, |v, _, cx| v.pdf.update(cx, |p, cx| p.fit_width(cx))))
                    .child(self.button("page", "Fit page", cx, |v, _, cx| v.pdf.update(cx, |p, cx| p.fit_page(cx))))
                    .child(self.button("layout", "Layout", cx, |v, _, cx| {
                        v.pdf.update(cx, |p, cx| {
                            let next = match p.flow().across { Across::One => Across::Two, Across::Two => Across::Book, Across::Book => Across::One };
                            p.set_flow(Flow { across: next, ..p.flow() }, cx);
                        });
                    }))
                    .child(self.button("turn", "Turn", cx, |v, _, cx| v.pdf.update(cx, |p, cx| p.turn(1, cx))))
                    .child(self.button("paper", "Paper", cx, |v, _, cx| {
                        v.pdf.update(cx, |p, cx| {
                            let next = match p.paper() { Paper::White => Paper::Night, Paper::Night => Paper::Sepia, _ => Paper::White };
                            p.set_paper(next, cx);
                        });
                    }))
                    .child(self.button("text", "Text only", cx, |v, _, cx| v.pdf.update(cx, |p, cx| p.set_reading(!p.is_reading(), cx))))
                    .child(self.button("aloud", "Read aloud", cx, |v, _, cx| v.pdf.update(cx, |p, cx| if p.reading_aloud() { p.stop_aloud(cx) } else { p.read_aloud(cx) })))
                    .child(self.button("present", "Present", cx, |v, window, cx| v.pdf.update(cx, |p, cx| p.present(window, cx))))
                    .child(self.button("tool", tool, cx, |v, _, cx| {
                        v.pdf.update(cx, |p, cx| {
                            let next = match p.tool() { Tool::Text => Tool::Hand, Tool::Hand => Tool::Zoom, Tool::Zoom => Tool::Picture, Tool::Picture => Tool::Measure, Tool::Measure => Tool::Magnify, Tool::Magnify => Tool::Redact, Tool::Redact if p.can_edit_text() => Tool::EditText, Tool::EditText if p.can_edit_pictures() => Tool::EditPicture, Tool::Redact | Tool::EditText | Tool::EditPicture => Tool::Text };
                            p.set_tool(next, cx);
                        });
                    }))
                    .child(self.button("about", "About", cx, |v, _, cx| v.pdf.update(cx, |p, cx| p.show_properties(true, cx))))
                    .child(self.button("print", "Print", cx, |v, window, cx| v.pdf.update(cx, |p, cx| p.show_print(window, cx))))
                    .child(self.button("annotate", "Annotate", cx, |v, window, cx| v.pdf.update(cx, |p, cx| p.set_annotating(!p.annotating(), window, cx))))
                    .child(self.button("scans", "Read scans", cx, |v, _, cx| v.pdf.update(cx, |p, cx| if p.scans_read().is_some() { p.stop_reading_scans(cx) } else { p.read_scans(cx) })))
                    .child(self.button("find", "Find", cx, |v, window, cx| v.pdf.update(cx, |p, cx| p.show_search(window, cx))))
                    .child(self.button("theme", "Light or dark", cx, |v, _, cx| {
                        v.dark = !v.dark;
                        let theme = if v.dark { PdfTheme::dark() } else { PdfTheme::light() };
                        v.pdf.update(cx, |p, cx| p.set_theme(theme, cx));
                        cx.notify();
                    })),
            ))
            .children(self.signature_line(presenting))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .when(self.beside && !presenting, |d| {
                        d.child(div().w(px(230.0)).h_full().flex_none().border_r_1().border_color(theme.border).child(self.sidebar.clone()))
                    })
                    .child(div().flex_1().min_w_0().h_full().child(self.pdf.clone())),
            )
    }
}

/// A tab for each file, with a toolbar and a sidebar of its own.
fn tabbed(files: Vec<(Source, PathBuf)>, window: &mut Window, cx: &mut Context<PdfTabs>) -> PdfTabs {
    let mut tabs = PdfTabs::new(cx);
    for (bytes, path) in files {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let viewer = cx.new(|cx| Viewer::new(bytes, path, window, cx));
        let pdf = viewer.read(cx).pdf.clone();
        tabs.add_within(name, pdf, viewer.into(), window, cx);
    }
    let first = tabs.documents().next().map(|d| d.entity_id());
    if let Some(first) = first { tabs.show(first, window, cx); }
    cx.subscribe_in(&cx.entity(), window, |_, _, event, window, cx| {
        let &TabsEvent::CloseAsked(id) = event else { return };
        let answer = window.prompt(gpui::PromptLevel::Warning, "Close without saving the changes?", None, &["Close", "Keep open"], cx);
        cx.spawn_in(window, async move |tabs, cx| {
            if answer.await == Ok(0) { let _ = tabs.update_in(cx, |tabs, window, cx| tabs.close(id, window, cx)); }
        })
        .detach();
    })
    .detach();
    tabs
}

/// Two files side by side.
fn compared(old: (Source, SharedString), new: (Source, SharedString), window: &mut Window, cx: &mut Context<PdfCompare>) -> PdfCompare {
    let words = CompareWords { old: old.1, new: new.1, ..CompareWords::default() };
    let [old, new] = [old.0, new.0].map(|bytes| cx.new(|cx| PdfView::new(bytes, window, cx)));
    window.focus(&new.focus_handle(cx), cx);
    let mut compare = PdfCompare::new(old, new, cx);
    compare.set_words(words, cx);
    compare
}

fn main() {
    let mut args = std::env::args().skip(1).peekable();
    if args.next_if(|a| a == "--engine").is_some() {
        let name = args.next().unwrap_or_default();
        let Some(engine) = Engine::named(&name) else {
            let has: Vec<_> = Engine::built_in().iter().map(|e| e.name()).collect();
            eprintln!("no engine {name:?} in this program; it has: {}", has.join(", "));
            std::process::exit(2);
        };
        engine.choose();
    }
    let in_tabs = args.next_if(|a| a == "--tabs").is_some();
    let mut files = args.map(|path| match Source::file(&path) {
        Ok(bytes) => (bytes, PathBuf::from(path)),
        Err(e) => {
            eprintln!("{path}: {e}");
            std::process::exit(1);
        }
    });
    let Some((bytes, path)) = files.next() else {
        eprintln!("usage: viewer FILE.pdf [NEW.pdf], or viewer --tabs FILES");
        std::process::exit(2);
    };
    let other = if in_tabs { None } else { files.next() };
    let more: Vec<_> = if in_tabs { files.collect() } else { Vec::new() };
    let name = |path: &PathBuf| SharedString::from(path.file_name().unwrap_or_default().to_string_lossy().into_owned());
    let file = name(&path);
    gpui_platform::application().run(move |cx: &mut App| {
        blood_pdf_gpui::init(cx);
        cx.bind_keys([KeyBinding::new(if cfg!(target_os = "macos") { "cmd-q" } else { "ctrl-q" }, Quit, None), KeyBinding::new(if cfg!(target_os = "macos") { "cmd-s" } else { "ctrl-s" }, Save, None), KeyBinding::new("n", actions::NextPage, Some("PdfPages")), KeyBinding::new("p", actions::PreviousPage, Some("PdfPages"))]);
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.on_window_closed(|cx, _| if cx.windows().is_empty() { cx.quit() }).detach();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds { origin: point(px(80.0), px(80.0)), size: size(px(1200.0), px(800.0)) })),
            titlebar: Some(TitlebarOptions { title: Some(file.clone()), ..Default::default() }),
            ..Default::default()
        };
        let window: Task<Result<(), String>> = match other {
            Some((other, new)) => {
                let new = (other, name(&new));
                let window = cx.open_window(options, |window, cx| cx.new(|cx| compared((bytes, file), new, window, cx)));
                cx.spawn(async move |_| window.await.map(|_| ()).map_err(|e| e.to_string()))
            }
            None if in_tabs => {
                let files = std::iter::once((bytes, path)).chain(more).collect();
                let window = cx.open_window(options, |window, cx| cx.new(|cx| tabbed(files, window, cx)));
                cx.spawn(async move |_| window.await.map(|_| ()).map_err(|e| e.to_string()))
            }
            None => {
                let window = cx.open_window(options, |window, cx| cx.new(|cx| Viewer::new(bytes, path, window, cx)));
                cx.spawn(async move |_| window.await.map(|_| ()).map_err(|e| e.to_string()))
            }
        };
        cx.spawn(async move |cx| {
            if let Err(e) = window.await {
                eprintln!("no window: {e}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
        cx.activate(true);
    });
}
