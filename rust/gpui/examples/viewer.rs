//! cargo run --release --example viewer -- FILE.pdf
//!
//! A window with a toolbar and the outline around a `PdfView`.

use blood_pdf_gpui::{actions, PdfEvent, PdfTheme, PdfView};
use gpui::{
    div, point, prelude::*, px, size, uniform_list, App, Bounds, Context, Entity, Focusable, KeyBinding, SharedString, Subscription,
    TitlebarOptions, Window, WindowBounds, WindowOptions,
};

gpui::actions!(viewer, [Quit]);

struct Viewer {
    pdf: Entity<PdfView>,
    file: SharedString,
    outline: bool,
    dark: bool,
    _events: Subscription,
}

impl Viewer {
    fn new(bytes: Vec<u8>, file: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let pdf = cx.new(|cx| PdfView::new(bytes, window, cx));
        window.focus(&pdf.focus_handle(cx), cx);
        let events = cx.subscribe_in(&pdf, window, |viewer, pdf, event, window, cx| {
            match event {
                PdfEvent::Opened => {
                    let title = pdf.read(cx).info().title.trim().to_string();
                    if !title.is_empty() { window.set_window_title(&title); }
                    viewer.outline = pdf.read(cx).outline().iter().any(|i| i.depth > 0);
                }
                PdfEvent::Failed(e) => eprintln!("{}: {e}", viewer.file),
                PdfEvent::FileLink { path, .. } => eprintln!("a link leads to another file: {path}"),
                _ => {}
            }
            // The toolbar shows the page and the zoom.
            cx.notify();
        });
        Self { pdf, file: file.into(), outline: false, dark: true, _events: events }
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
        let (pages, entries) = (pdf.page_count(), pdf.outline().len());
        let place = if pages == 0 { self.file.clone() } else { format!("Page {} ({} of {pages})", pdf.page_name(pdf.current_page()), pdf.current_page() + 1).into() };
        let zoom = format!("{:.0}%", pdf.zoom() * 100.0);
        let list = self.pdf.clone();
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.panel)
            .text_color(theme.text)
            .text_sm()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1()
                    .p_1()
                    .border_b_1()
                    .border_color(theme.border)
                    .when(entries > 0, |d| d.child(self.button("outline", "Outline", cx, |v, _, cx| { v.outline = !v.outline; cx.notify(); })))
                    .child(self.button("back", "Back", cx, |v, _, cx| v.pdf.update(cx, |p, cx| p.go_back(cx))))
                    .child(div().flex_1().truncate().text_center().child(place))
                    .child(self.button("out", "−", cx, |v, _, cx| v.pdf.update(cx, |p, cx| p.zoom_out(cx))))
                    .child(div().w(px(44.0)).text_center().child(zoom))
                    .child(self.button("in", "+", cx, |v, _, cx| v.pdf.update(cx, |p, cx| p.zoom_in(cx))))
                    .child(self.button("width", "Fit width", cx, |v, _, cx| v.pdf.update(cx, |p, cx| p.fit_width(cx))))
                    .child(self.button("page", "Fit page", cx, |v, _, cx| v.pdf.update(cx, |p, cx| p.fit_page(cx))))
                    .child(self.button("find", "Find", cx, |v, window, cx| v.pdf.update(cx, |p, cx| p.show_search(window, cx))))
                    .child(self.button("theme", "Light or dark", cx, |v, _, cx| {
                        v.dark = !v.dark;
                        let theme = if v.dark { PdfTheme::dark() } else { PdfTheme::light() };
                        v.pdf.update(cx, |p, cx| p.set_theme(theme, cx));
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .when(self.outline && entries > 0, |d| {
                        d.child(
                            uniform_list("entries", entries, move |rows, _, cx| {
                                rows.map(|i| {
                                    let item = &list.read(cx).outline()[i];
                                    let (target, pdf) = (item.target.clone(), list.clone());
                                    div()
                                        .id(i)
                                        .w_full()
                                        .py_1()
                                        .pr_2()
                                        .pl(px(8.0 + 14.0 * item.depth.min(8) as f32))
                                        .truncate()
                                        .cursor_pointer()
                                        .hover(|s| s.bg(gpui::hsla(0.0, 0.0, 0.5, 0.25)))
                                        .child(item.title.clone())
                                        .on_click(move |_, window, cx| pdf.update(cx, |p, cx| p.follow(&target, window, cx)))
                                })
                                .collect()
                            })
                            .w(px(240.0))
                            .h_full()
                            .flex_none(),
                        )
                    })
                    .child(div().flex_1().min_w_0().h_full().child(self.pdf.clone())),
            )
    }
}

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: viewer FILE.pdf");
        std::process::exit(2);
    };
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) => {
            eprintln!("{path}: {e}");
            std::process::exit(1);
        }
    };
    let file = std::path::Path::new(&path).file_name().map_or(path.clone(), |n| n.to_string_lossy().into_owned());
    gpui_platform::application().run(move |cx: &mut App| {
        blood_pdf_gpui::init(cx);
        cx.bind_keys([KeyBinding::new(if cfg!(target_os = "macos") { "cmd-q" } else { "ctrl-q" }, Quit, None), KeyBinding::new("n", actions::NextPage, Some("PdfPages")), KeyBinding::new("p", actions::PreviousPage, Some("PdfPages"))]);
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.on_window_closed(|cx, _| if cx.windows().is_empty() { cx.quit() }).detach();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds { origin: point(px(80.0), px(80.0)), size: size(px(1000.0), px(800.0)) })),
            titlebar: Some(TitlebarOptions { title: Some(file.clone().into()), ..Default::default() }),
            ..Default::default()
        };
        let window = cx.open_window(options, |window, cx| cx.new(|cx| Viewer::new(bytes, file, window, cx)));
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
