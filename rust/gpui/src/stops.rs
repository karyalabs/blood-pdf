//! Reaching links and fields with the keyboard: Tab goes from one to the next, Enter follows a link.

use blood_pdf::{Field, Rect, Target};
use gpui::{div, prelude::*, px, AnyElement, Context, FocusHandle, Role, SharedString, Window};

use crate::{form::can_fill, view::PdfView, words::may_open};

/// The link the keyboard is at.
pub(crate) struct Stops {
    pub at: Option<Stop>,
    pub focus: FocusHandle,
}

pub(crate) struct Stop {
    pub page: usize,
    pub link: usize,
    areas: Vec<Rect>,
}

enum Next {
    Link(Stop),
    Field(usize, Field),
}

impl Next {
    fn area(&self) -> Rect {
        match self { Next::Link(s) => s.areas[0], Next::Field(_, f) => f.area }
    }
}

/// The links of a page and, unless `read_only`, its fields, in the order Tab takes them.
fn stops(doc: &blood_pdf::Document, page: usize, read_only: bool) -> Vec<Next> {
    let links = doc.links(page).unwrap_or_default().into_iter().enumerate();
    let mut out: Vec<Next> = links
        .filter(|(_, l)| l.target != Target::Nothing && !l.areas.is_empty())
        .map(|(link, l)| Next::Link(Stop { page, link, areas: l.areas }))
        .collect();
    if read_only { return out; }
    let links = out.len();
    out.extend(doc.fields(page).unwrap_or_default().into_iter().filter(can_fill).map(|f| Next::Field(page, f)));
    // Each kind comes in the document's own order, which is only given up to mix the two.
    if links > 0 && links < out.len() { out.sort_by(|a, b| a.area().y0.total_cmp(&b.area().y0)); }
    out
}

impl PdfView {
    /// Goes to the next link or field on any page, or the one before. Past the last one the keyboard leaves the view.
    pub(crate) fn next_stop(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let at = self.stops.at.as_ref().map(|s| (s.page, s.link));
        let Some(doc) = self.document().cloned() else { return cx.propagate() };
        // Going back from the pages themselves leads out of them.
        if at.is_none() && !forward { return cx.propagate(); }
        let top = self.layout.mark_at(0.0, 0.0);
        let from = at.map_or(top.page, |a| a.0);
        let opened = self.opened;
        let read_only = self.read_only();
        let next = self.workers.run(move || {
            let mut pages: Box<dyn Iterator<Item = usize>> = if forward { Box::new(from..doc.page_count()) } else { Box::new((0..=from).rev()) };
            pages.find_map(|page| {
                let mut all = stops(&doc, page, read_only);
                if !forward { all.reverse(); }
                let past = match at {
                    Some((p, link)) if p == page => all.iter().position(|s| matches!(s, Next::Link(s) if s.link == link)).map_or(0, |i| i + 1),
                    // What has been scrolled past is not next.
                    None if page == from => all.iter().position(|s| s.area().y1 > top.y).unwrap_or(all.len()),
                    _ => 0,
                };
                all.into_iter().nth(past)
            })
        });
        self.hopping = cx.spawn_in(window, async move |view, cx| {
            let Ok(next) = next.await else { return };
            let _ = view.update_in(cx, |view, window, cx| {
                if view.opened != opened { return; }
                match next {
                    Some(Next::Link(stop)) => {
                        view.layout.reveal(stop.page, stop.areas[0]);
                        view.chase(stop.page);
                        view.stops.at = Some(stop);
                        window.focus(&view.stops.focus, cx);
                    }
                    Some(Next::Field(page, field)) => {
                        view.stops.at = None;
                        // Fields are filled in on the pages.
                        view.set_reading(false, cx);
                        view.layout.reveal(page, field.area);
                        window.focus(&view.focus, cx);
                        view.enter_field(page, field, false, window, cx);
                    }
                    None => {
                        view.leave_stop(window, cx);
                        if forward { window.focus_next(cx) } else { window.focus_prev(cx) }
                    }
                }
                view.moved(cx);
            });
        });
    }

    /// Takes the keyboard from a link back to the pages. Returns whether it was at one.
    pub(crate) fn leave_stop(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.stops.at.take().is_none() { return false; }
        window.focus(&self.focus, cx);
        cx.notify();
        true
    }

    /// Follows the link the keyboard is at. Returns whether it is at one.
    pub(crate) fn follow_stop(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((page, link)) = self.stops.at.as_ref().map(|s| (s.page, s.link)) else { return false };
        self.follow_link(page, link, window, cx);
        true
    }

    pub(crate) fn follow_link(&mut self, page: usize, link: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(target) = self.link_target(page, link) else { return };
        // The next Tab starts where the link led.
        if matches!(target, Target::Page(_)) { self.leave_stop(window, cx); }
        self.follow(&target, window, cx);
    }

    fn link_target(&self, page: usize, link: usize) -> Option<Target> {
        let read = self.pages.get(&page).and_then(|p| p.links.get(link)).map(|l| l.target.clone());
        // The page may not be read yet when the keyboard is quick.
        read.or_else(|| self.document()?.links(page).ok()?.into_iter().nth(link).map(|l| l.target))
    }

    /// Where a link leads, in words.
    pub(crate) fn leads_to(&self, page: usize, link: usize) -> Option<SharedString> {
        Some(match self.link_target(page, link)? {
            Target::Nothing => return None,
            Target::Page(to) => self.words().page(&self.page_name(to.page)),
            Target::Uri(address) if may_open(&address) => address,
            Target::Uri(address) => self.words().not_opened.replace("{address}", &address),
            Target::File { path, .. } => self.words().other_file.replace("{path}", &path),
        }.into())
    }

    /// Where the link the keyboard is at leads.
    pub(crate) fn stop_hint(&self) -> Option<SharedString> {
        let s = self.stops.at.as_ref()?;
        self.leads_to(s.page, s.link)
    }

    /// The frame around the link the keyboard is at.
    pub(crate) fn stop_ring(&self) -> Option<AnyElement> {
        let stop = self.stops.at.as_ref()?;
        if stop.page >= self.page_count() { return None; }
        let k = self.layout.backing;
        let at = |v: f64| px((v / k) as f32);
        let color = self.theme().selection.alpha(1.0);
        let frame = |area: &Rect| {
            let s = self.layout.area_spot(stop.page, *area);
            div().absolute().left(at(s.x) - px(2.0)).top(at(s.y) - px(2.0)).w(at(s.w) + px(4.0)).h(at(s.h) + px(4.0)).rounded_sm().border_2().border_color(color)
        };
        let first = frame(&stop.areas[0])
            .id("link")
            .role(Role::Link)
            .aria_label(self.link_text(stop.page, &stop.areas).or_else(|| self.leads_to(stop.page, stop.link)).unwrap_or_default())
            .track_focus(&self.stops.focus);
        Some(div().absolute().size_full().overflow_hidden().children(stop.areas[1..].iter().map(frame)).child(first).into_any_element())
    }

    fn link_text(&self, page: usize, areas: &[Rect]) -> Option<SharedString> {
        let text = &self.pages.get(&page)?.text;
        let on = |r: Rect| areas.iter().any(|a| r.x0 + r.x1 >= 2.0 * a.x0 && r.x0 + r.x1 <= 2.0 * a.x1 && r.y0 + r.y1 >= 2.0 * a.y0 && r.y0 + r.y1 <= 2.0 * a.y1);
        let said: String = text.chars().filter(|c| on(c.1)).filter_map(|c| text.text[c.0..].chars().next()).collect();
        Some(said.trim().to_string().into()).filter(|s: &SharedString| !s.is_empty())
    }
}
