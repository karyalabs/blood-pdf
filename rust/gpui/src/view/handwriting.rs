//! Signing by hand: a box to draw, type or choose a picture of a signature in, which then goes where the reader clicks. It is a drawing on
//! the page and says so everywhere, since only a digital signature proves who signed.

use std::{cell::Cell, path::PathBuf, rc::Rc};

use blood_pdf::{Annotation, AnnotationKind, Handwritten};
use gpui::{canvas, img, point, AnyElement, Bounds, PathBuilder, Point};
use image::{ImageDecoder, ImageReader};

use super::{look::image_of, *};

/// The words of the box to sign by hand in.
#[derive(Debug, Clone, PartialEq)]
pub struct HandwritingWords {
    /// On the button that opens the box, over it, and in the list of comments.
    pub title: SharedString,
    /// What such a signature is not. Keep this clear in every language, so that nobody relies on a drawing.
    pub warning: SharedString,
    pub draw: SharedString,
    pub type_name: SharedString,
    pub picture: SharedString,
    pub clear: SharedString,
    /// In the empty box for the name.
    pub name: SharedString,
    pub other_style: SharedString,
    /// No font has the letters, or they cannot be typed this way.
    pub no_style: SharedString,
    pub choose: SharedString,
    pub leave_out_paper: SharedString,
    pub bad_picture: SharedString,
    pub black: SharedString,
    pub blue: SharedString,
    /// Over those kept from before, and what a screen reader calls each and the sign that drops it.
    pub kept: SharedString,
    pub use_kept: SharedString,
    pub drop_kept: SharedString,
    pub keep: SharedString,
    pub cancel: SharedString,
    pub place: SharedString,
    /// What to do once the box is gone.
    pub hint: SharedString,
}

impl Default for HandwritingWords {
    fn default() -> Self {
        Self {
            title: "Handwritten signature".into(),
            warning: "This puts a drawing on the page. It does not prove who signed, or that the file is unchanged. Only a digital signature with a certificate does.".into(),
            draw: "Draw".into(),
            type_name: "Type".into(),
            picture: "Picture".into(),
            clear: "Clear".into(),
            name: "Your name".into(),
            other_style: "Other style".into(),
            no_style: "No font here can write this by hand. Draw it instead.".into(),
            choose: "Choose a picture".into(),
            leave_out_paper: "Leave out the paper".into(),
            bad_picture: "This is no picture with something on it.".into(),
            black: "Black".into(),
            blue: "Blue".into(),
            kept: "Used before".into(),
            use_kept: "Use this one".into(),
            drop_kept: "Forget this one".into(),
            keep: "Keep for next time".into(),
            cancel: "Cancel".into(),
            place: "Place on the page".into(),
            hint: "Click where the signature goes".into(),
        }
    }
}

const BLACK: u32 = 0x18181b;
const BLUE: u32 = 0x1d3a8a;
/// The place to draw in.
const PAD: (f32, f32) = (460.0, 150.0);
/// How large a click puts one down, in points: as high as two or three lines.
const PLACED: (f32, f32) = (150.0, 48.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Way {
    #[default]
    Draw,
    Type,
    Picture,
}

/// The box while it is open.
struct Pad {
    way: Way,
    strokes: Vec<Vec<(f32, f32)>>,
    /// Where the place to draw in was painted last.
    spot: Rc<Cell<Bounds<Pixels>>>,
    drawing: bool,
    name: Entity<Input>,
    /// Which of the styles for the name.
    style: usize,
    photo: Option<(u32, u32, Arc<[u8]>)>,
    leave_out_paper: bool,
    /// What the name or the picture makes, and how it looks.
    made: Option<(Handwritten, Arc<RenderImage>)>,
    trouble: bool,
    /// Counts what was asked for, so that a late answer is not taken for the last.
    asked: u64,
    keep: bool,
    _typed: Subscription,
    choosing: Task<()>,
}

#[derive(Default)]
pub(super) struct Handwriting {
    pad: Option<Pad>,
    color: Option<u32>,
    /// What the next click puts down.
    ready: Option<Arc<Handwritten>>,
    /// Those from before, if the host keeps any.
    kept: Option<Vec<(Handwritten, Option<Arc<RenderImage>>)>>,
}

impl Handwriting {
    /// Closes the box and drops what is in hand. Those kept stay.
    pub fn forget(&mut self) { (self.pad, self.ready) = (None, None); }
}

fn look_of(hand: &Handwritten, height: u32) -> Option<Arc<RenderImage>> { image_of(hand.preview(height, BLACK).ok()?, Paper::White).ok() }

/// The pixels of a PNG or JPEG file, upright.
fn pixels_of(bytes: &[u8]) -> Option<(u32, u32, Arc<[u8]>)> {
    let mut decoder = ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?.into_decoder().ok()?;
    let turned = decoder.orientation().ok()?;
    let mut picture = image::DynamicImage::from_decoder(decoder).ok()?;
    picture.apply_orientation(turned);
    let picture = picture.to_rgba8();
    Some((picture.width(), picture.height(), picture.into_raw().into()))
}

impl PdfView {
    /// Lets the reader keep handwritten signatures for the next time, starting with `kept`, or with `None`, as at first, does not offer to.
    /// The view stores nothing: after [`PdfEvent::HandwritingKept`] take [`PdfView::handwriting`] and store
    /// [`Handwritten::to_bytes`] where only this person can read it, since whoever has it can put it on any page.
    pub fn set_handwriting(&mut self, kept: Option<Vec<Handwritten>>, cx: &mut Context<Self>) {
        self.handwriting.kept = kept.map(|all| all.into_iter().map(|h| { let look = look_of(&h, 80); (h, look) }).collect());
        cx.notify();
    }

    /// The handwritten signatures that are kept.
    pub fn handwriting(&self) -> Vec<Handwritten> { self.handwriting.kept.iter().flatten().map(|k| k.0.clone()).collect() }

    /// Opens the box in which the reader draws, types or chooses a signature. A view with controls of the host's shows it too.
    pub fn show_handwriting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.document().is_none() || self.presenting() { return; }
        self.end_writing(true, window, cx);
        self.dismiss_mark();
        self.handwriting.ready = None;
        let name = cx.new(|cx| Input::new(self.words.handwriting.name.clone(), false, cx));
        let typed = cx.subscribe_in(&name, window, |view, _, event: &InputEvent, window, cx| match event {
            InputEvent::Changed => view.write_name(cx),
            InputEvent::Submitted { .. } => view.place_handwriting(window, cx),
            InputEvent::Cancelled => view.close_handwriting(window, cx),
            InputEvent::Moved { .. } => {}
        });
        self.handwriting.pad = Some(Pad {
            way: Way::Draw, strokes: Vec::new(), spot: Rc::default(), drawing: false, name, style: 0, photo: None, leave_out_paper: true, made: None,
            trouble: false, asked: 0, keep: false, _typed: typed, choosing: Task::ready(()),
        });
        cx.notify();
    }

    /// Whether that box is open.
    pub fn showing_handwriting(&self) -> bool { self.handwriting.pad.is_some() }

    pub fn close_handwriting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.handwriting.pad = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Has the next click or drag on a page put `hand` there. The click gives its middle, and the drag the box it is to fit in.
    pub fn take_handwritten(&mut self, hand: Handwritten, window: &mut Window, cx: &mut Context<Self>) {
        self.close_handwriting(window, cx);
        // This drops what was in hand.
        self.set_mark_tool(MarkTool::Select, window, cx);
        (self.marking.tool, self.tool) = (MarkTool::Handwritten, Tool::Text);
        self.handwriting.ready = Some(Arc::new(hand));
    }

    /// Puts a handwritten signature on a page, as large as fits into the middle of `area`.
    pub fn add_handwritten(&mut self, page: usize, area: Rect, hand: Handwritten, cx: &mut Context<Self>) { self.put_handwritten(page, area, Arc::new(hand), cx); }

    fn put_handwritten(&mut self, page: usize, area: Rect, hand: Arc<Handwritten>, cx: &mut Context<Self>) {
        let mut like = Annotation { color: Some(self.handwriting.color.unwrap_or(BLACK)), ..Annotation::new(AnnotationKind::Stamp, area) };
        self.sign(&mut like);
        self.edit_marks(cx, move |doc| Ok(vec![(page, Some(hand.add_to(doc, page, &like)?))]));
    }

    /// Ends a press with a signature in hand, from corner to corner on a page of some size.
    pub(super) fn drop_handwritten(&mut self, page: usize, a: (f32, f32), b: (f32, f32), (width, height): (f32, f32), cx: &mut Context<Self>) {
        let Some(hand) = self.handwriting.ready.take() else { return };
        // One at a time, so that a second click does not sign twice.
        self.marking.tool = MarkTool::Select;
        let mut area = Rect { x0: a.0.min(b.0), y0: a.1.min(b.1), x1: a.0.max(b.0), y1: a.1.max(b.1) };
        if area.x1 - area.x0 < 8.0 || area.y1 - area.y0 < 4.0 {
            let h = PLACED.1.min(PLACED.0 / hand.aspect());
            let (w, h) = ((h * hand.aspect()).min(width), h.min(height));
            let (x, y) = ((a.0 - w / 2.0).clamp(0.0, width - w), (a.1 - h / 2.0).clamp(0.0, height - h));
            area = Rect { x0: x, y0: y, x1: x + w, y1: y + h };
        }
        self.put_handwritten(page, area, hand, cx);
    }

    /// Takes what is in the box to the page.
    fn place_handwriting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pad) = &self.handwriting.pad else { return };
        let made = if pad.way == Way::Draw { Handwritten::drawn(&pad.strokes, PAD.1) } else { pad.made.as_ref().map(|m| m.0.clone()) };
        let Some(hand) = made else { return };
        let keep = pad.keep;
        if let Some(kept) = self.handwriting.kept.as_mut().filter(|k| keep && k.iter().all(|k| k.0 != hand)) {
            kept.push((hand.clone(), look_of(&hand, 80)));
            cx.emit(PdfEvent::HandwritingKept);
        }
        self.take_handwritten(hand, window, cx);
    }

    fn drop_kept(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(kept) = self.handwriting.kept.as_mut().filter(|k| i < k.len()) else { return };
        kept.remove(i);
        cx.emit(PdfEvent::HandwritingKept);
        cx.notify();
    }

    fn change_pad(&mut self, change: impl FnOnce(&mut Pad), cx: &mut Context<Self>) {
        if let Some(pad) = &mut self.handwriting.pad { change(pad); }
        cx.notify();
    }

    fn turn_to(&mut self, way: Way, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pad) = &mut self.handwriting.pad else { return };
        if pad.way == way { return; }
        (pad.way, pad.made, pad.trouble, pad.drawing) = (way, None, false, false);
        let focus = if way == Way::Type { pad.name.focus_handle(cx) } else { self.focus.clone() };
        window.focus(&focus, cx);
        if way == Way::Type { self.write_name(cx); } else { self.cut_picture(cx); }
        cx.notify();
    }

    /// Has `make` prepare the signature on another thread. `None` from it is a trouble to tell of.
    fn make_ready(&mut self, make: impl FnOnce() -> Option<Handwritten> + Send + 'static, cx: &mut Context<Self>) {
        let Some(pad) = &mut self.handwriting.pad else { return };
        pad.asked += 1;
        let asked = pad.asked;
        let done = self.workers.run_untimed(move || { let hand = make()?; let look = look_of(&hand, 180)?; Some((hand, look)) });
        cx.spawn(async move |view, cx| {
            let made = done.await.ok().flatten();
            let _ = view.update(cx, |view, cx| {
                let Some(pad) = view.handwriting.pad.as_mut().filter(|p| p.asked == asked) else { return };
                (pad.trouble, pad.made) = (made.is_none(), made);
                cx.notify();
            });
        })
        .detach();
    }

    fn write_name(&mut self, cx: &mut Context<Self>) {
        let Some(pad) = &mut self.handwriting.pad else { return };
        let (name, style) = (pad.name.read(cx).text().to_string(), pad.style);
        if name.trim().is_empty() {
            (pad.made, pad.trouble, pad.asked) = (None, false, pad.asked + 1);
            return cx.notify();
        }
        self.make_ready(move || {
            let styles = Handwritten::styles(&name);
            Handwritten::typed(&name, styles.get(style % styles.len().max(1))?).ok()
        }, cx);
    }

    fn cut_picture(&mut self, cx: &mut Context<Self>) {
        let Some(pad) = &self.handwriting.pad else { return };
        let (Some((w, h, pixels)), leave_out) = (pad.photo.clone(), pad.leave_out_paper) else { return };
        self.make_ready(move || Handwritten::picture(w, h, &pixels, leave_out), cx);
    }

    /// Asks for a picture with the system's own window.
    fn ask_for_picture(&mut self, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(gpui::PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
        let choosing = cx.spawn(async move |view, cx| {
            let Ok(answer) = asked.await else { return };
            let _ = view.update(cx, |view, cx| match answer {
                Ok(Some(paths)) => if let Some(path) = paths.into_iter().next() { view.read_picture(path, cx) },
                Ok(None) => {}
                Err(e) => cx.emit(PdfEvent::FilesNotAsked(e.to_string().into())),
            });
        });
        self.change_pad(|pad| pad.choosing = choosing, cx);
    }

    pub(super) fn read_picture(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let read = self.workers.run_untimed(move || pixels_of(&std::fs::read(path).ok()?));
        let choosing = cx.spawn(async move |view, cx| {
            let photo = read.await.ok().flatten();
            let _ = view.update(cx, |view, cx| {
                view.change_pad(|pad| (pad.trouble, pad.made, pad.photo) = (photo.is_none(), None, photo), cx);
                view.cut_picture(cx);
            });
        });
        self.change_pad(|pad| pad.choosing = choosing, cx);
    }

    /// Follows the pointer over the place to draw in.
    fn pen(&mut self, at: Point<Pixels>, down: bool, cx: &mut Context<Self>) {
        self.change_pad(|pad| {
            let from = pad.spot.get().origin;
            // A stroke may leave the box, but not without end.
            let p = (f32::from(at.x - from.x).clamp(0.0, PAD.0), f32::from(at.y - from.y).clamp(0.0, PAD.1));
            if down { pad.strokes.push(vec![p]); pad.drawing = true; } else if let Some(s) = pad.strokes.last_mut() { s.push(p); }
        }, cx);
    }

    /// What to say while a signature is in hand.
    pub(super) fn handwriting_hint(&self) -> Option<SharedString> { self.handwriting.ready.as_ref().filter(|_| self.marking.tool == MarkTool::Handwritten).map(|_| self.words.handwriting.hint.clone()) }

    /// The box.
    pub(super) fn handwriting_box(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let pad = self.handwriting.pad.as_ref()?;
        let (theme, words) = (self.theme, self.words.handwriting.clone());
        let color = self.handwriting.color.unwrap_or(BLACK);
        let row = || div().flex().flex_wrap().items_center().gap_1();
        let ways = [("draw", words.draw, Way::Draw), ("type", words.type_name, Way::Type), ("picture", words.picture, Way::Picture)].map(|(id, name, way)| {
            let on = pad.way == way;
            div().rounded_md().when(on, |d| d.bg(theme.selection)).child(self.button(id, name, cx, move |v, window, cx| v.turn_to(way, window, cx)).aria_toggled(if on { Toggled::True } else { Toggled::False }))
        });
        // White like the paper it is for, whatever the colors around it.
        let sheet = || div().relative().w(px(PAD.0)).h(px(PAD.1)).max_w_full().rounded_md().border_1().border_color(theme.border).bg(gpui::white()).overflow_hidden();
        let look = |text: SharedString| {
            sheet().flex().items_center().justify_center().p_4().map(|d| match &pad.made {
                Some((_, image)) => d.child(img(image.clone()).max_w_full().max_h_full().object_fit(gpui::ObjectFit::Contain)),
                None => d.text_color(gpui::rgb(0x71717a)).text_center().child(text),
            })
        };
        let tint = pad.way == Way::Draw || pad.made.as_ref().is_none_or(|m| m.0.takes_color());
        let body = match pad.way {
            Way::Draw => {
                let (spot, strokes) = (pad.spot.clone(), pad.strokes.clone());
                let paper = canvas(move |bounds, _, _| spot.set(bounds), move |bounds, _, window, _| {
                    for s in strokes {
                        let mut path = PathBuilder::stroke(px(PAD.1 * Handwritten::PEN));
                        // A dot is a stroke that goes nowhere, which would not show.
                        let end = s.last().map(|p| (p.0 + 0.1, p.1));
                        for (i, p) in s.iter().chain(&end).enumerate() {
                            let p = bounds.origin + point(px(p.0), px(p.1));
                            if i == 0 { path.move_to(p) } else { path.line_to(p) }
                        }
                        if let Ok(path) = path.build() { window.paint_path(path, gpui::rgb(color)); }
                    }
                });
                let line = div().absolute().left(px(24.0)).right(px(24.0)).bottom(px(36.0)).h(px(1.0)).bg(gpui::rgb(0xd4d4d8));
                sheet().id("signature-pad").debug_selector(|| "signature-pad".into()).cursor_crosshair().child(line).child(paper.absolute().size_full())
                    .on_mouse_down(MouseButton::Left, cx.listener(|v, e: &gpui::MouseDownEvent, _, cx| v.pen(e.position, true, cx)))
                    .into_any_element()
            }
            Way::Type => div().flex().flex_col().gap_2().child(self.field(&pad.name, px(PAD.0))).child(look(if pad.trouble { words.no_style } else { "".into() })).into_any_element(),
            Way::Picture => look(if pad.trouble { words.bad_picture } else { "".into() }).into_any_element(),
        };
        let tools = row().map(|d| match pad.way {
            Way::Draw => d.child(self.button("clear-signature", words.clear, cx, |v, _, cx| v.change_pad(|pad| pad.strokes.clear(), cx))),
            Way::Type => d.child(self.button("other-style", words.other_style, cx, |v, _, cx| { v.change_pad(|pad| pad.style += 1, cx); v.write_name(cx); })),
            Way::Picture => d
                .child(self.button("choose-picture", words.choose, cx, |v, _, cx| v.ask_for_picture(cx)))
                .child(self.switch("leave-out-paper", words.leave_out_paper, pad.leave_out_paper, cx, |v, cx| { v.change_pad(|pad| pad.leave_out_paper = !pad.leave_out_paper, cx); v.cut_picture(cx); })),
        });
        let tools = tools.child(div().flex_1()).when(tint, |d| {
            d.children([("black-ink", words.black, BLACK), ("blue-ink", words.blue, BLUE)].map(|(id, name, ink)| {
                self.switch(id, name, color == ink, cx, move |v, cx| { v.handwriting.color = Some(ink); cx.notify(); })
            }))
        });
        let kept = self.handwriting.kept.as_ref().filter(|k| !k.is_empty()).map(|kept| {
            div().flex().flex_col().gap_1().child(words.kept).child(row().children(kept.iter().enumerate().map(|(i, (hand, image))| {
                let hand = hand.clone();
                div().flex().items_start()
                    .child(
                        div().id(("kept", i)).role(Role::Button).aria_label(words.use_kept.clone()).flex().items_center().justify_center().w(px(130.0)).h(px(48.0)).p_1().rounded_md().border_1()
                            .border_color(theme.border).bg(gpui::white()).cursor_pointer()
                            .children(image.clone().map(|image| img(image).max_w_full().max_h_full().object_fit(gpui::ObjectFit::Contain)))
                            .on_click(cx.listener(move |v, _, window, cx| v.take_handwritten(hand.clone(), window, cx))),
                    )
                    .child(div().id(("drop-kept", i)).role(Role::Button).aria_label(words.drop_kept.clone()).px_1().cursor_pointer().child("×").on_click(cx.listener(move |v, _, _, cx| v.drop_kept(i, cx))))
            })))
        });
        let there = if pad.way == Way::Draw { !pad.strokes.is_empty() } else { pad.made.is_some() };
        let end = row()
            .when(self.handwriting.kept.is_some(), |d| d.child(self.switch("keep-signature", words.keep, pad.keep, cx, |v, cx| v.change_pad(|pad| pad.keep = !pad.keep, cx))))
            .child(div().flex_1())
            .child(self.button("cancel-signature", words.cancel, cx, |v, window, cx| v.close_handwriting(window, cx)))
            .child(div().when(!there, |d| d.opacity(0.4)).child(self.button("place-signature", words.place, cx, |v, window, cx| v.place_handwriting(window, cx))));
        let panel = div().w(px(PAD.0 + 34.0)).max_w_full().max_h_full().flex().flex_col().gap_2().p_4().rounded_lg().bg(theme.panel).border_1().border_color(theme.border)
            .id("handwriting").overflow_y_scroll()
            .child(div().font_weight(gpui::FontWeight::BOLD).child(words.title))
            .child(div().text_xs().opacity(0.8).child(words.warning))
            .children(kept)
            .child(row().children(ways))
            .child(body)
            .child(tools)
            .child(end);
        let back = div().absolute().size_full().flex().items_center().justify_center().occlude().child(panel)
            // The pen may leave its place, and come up anywhere. The panel is no obstacle to the pointer, or this would not hear of it.
            .on_mouse_move(cx.listener(|v, e: &gpui::MouseMoveEvent, _, cx| {
                if !v.handwriting.pad.as_ref().is_some_and(|p| p.drawing) { return; }
                if e.pressed_button == Some(MouseButton::Left) { v.pen(e.position, false, cx); } else { v.change_pad(|pad| pad.drawing = false, cx); }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|v, _, _, cx| v.change_pad(|pad| pad.drawing = false, cx)));
        Some(back.into_any_element())
    }
}
