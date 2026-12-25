//! What became of the document's signatures, for above the pages. Only with the feature `signatures`.

use blood_pdf::{Outcome, Signature, Trust, Verdict};
use gpui::{div, prelude::*, px, rgb, Context, Entity, FontWeight, Hsla, Role, SharedString, Subscription, Task, Window};

use crate::view::{PdfEvent, PdfView};

/// A line that says whether the signatures of what a [`PdfView`] shows are valid, with every check behind it. It takes no room for a
/// document without signatures. Put it above the view. The checks are of the file as it was
/// opened, and are made again when its pages change, which no signature outlives.
pub struct PdfSignatures {
    pdf: Entity<PdfView>,
    trust: Option<Trust>,
    found: Vec<Signature>,
    open: bool,
    checking: Task<()>,
    _subscriptions: [Subscription; 2],
}

/// The worst result stands for the document: a valid signature does not make up for a false one.
fn worst(found: &[Signature]) -> Verdict {
    let any = |v| found.iter().any(|s| s.verdict == v);
    if any(Verdict::Invalid) { Verdict::Invalid } else if any(Verdict::Unsure) || found.is_empty() { Verdict::Unsure } else { Verdict::Valid }
}

fn line(found: &[Signature]) -> String {
    let count = |v| found.iter().filter(|s| s.verdict == v).count();
    let (n, good) = (found.len(), count(Verdict::Valid));
    match n {
        1 => found[0].summary.clone(),
        2 if good == 2 => "Both signatures are valid.".into(),
        _ if good == n => format!("All {n} signatures are valid."),
        _ => {
            let parts = [(count(Verdict::Invalid), "invalid"), (count(Verdict::Unsure), "not fully checked"), (good, "valid")];
            let parts: Vec<String> = parts.iter().filter(|p| p.0 > 0).map(|p| format!("{} {}", p.0, p.1)).collect();
            format!("{n} signatures: {}.", parts.join(", "))
        }
    }
}

impl PdfSignatures {
    /// Trusts whom this computer trusts.
    pub fn new(pdf: Entity<PdfView>, cx: &mut Context<Self>) -> Self { Self::start(pdf, None, cx) }

    /// Trusts only those in `trust`.
    pub fn with_trust(pdf: Entity<PdfView>, trust: Trust, cx: &mut Context<Self>) -> Self { Self::start(pdf, Some(trust), cx) }

    fn start(pdf: Entity<PdfView>, trust: Option<Trust>, cx: &mut Context<Self>) -> Self {
        let subscriptions = [
            // For the view's colors.
            cx.observe(&pdf, |_, _, cx| cx.notify()),
            cx.subscribe(&pdf, |me, _, event, cx| if matches!(event, PdfEvent::Opened | PdfEvent::PagesChanged) { me.check(cx) }),
        ];
        let mut me = Self { pdf, trust, found: Vec::new(), open: false, checking: Task::ready(()), _subscriptions: subscriptions };
        me.check(cx);
        me
    }

    fn check(&mut self, cx: &mut Context<Self>) {
        self.found.clear();
        let pdf = self.pdf.read(cx);
        let Some(doc) = pdf.document().cloned() else { return };
        let trust = self.trust.clone();
        let found = pdf.workers.run_untimed(move || {
            let trust = trust.unwrap_or_else(Trust::system);
            (doc.signatures(&trust).unwrap_or_default(), trust)
        });
        self.checking = cx.spawn(async move |me, cx| {
            let Ok((found, trust)) = found.await else { return };
            let _ = me.update(cx, |me, cx| {
                me.found = found;
                me.trust = Some(trust);
                cx.notify();
            });
        });
        cx.notify();
    }

    /// The signatures, once they were checked.
    pub fn signatures(&self) -> &[Signature] { &self.found }

    /// The result in one line; `None` without signatures.
    pub fn summary(&self) -> Option<String> { (!self.found.is_empty()).then(|| line(&self.found)) }

    /// Shows or hides every check.
    pub fn show_details(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.open = shown;
        cx.notify();
    }
}

fn mark(good: bool, bad: bool, dark: bool) -> (&'static str, Hsla) {
    let (mark, on_dark, on_light) = if good { ("✓", 0x86efac, 0x15803d) } else if bad { ("✗", 0xfca5a5, 0xb91c1c) } else { ("?", 0xfde047, 0xa16207) };
    (mark, rgb(if dark { on_dark } else { on_light }).into())
}

impl Render for PdfSignatures {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(summary) = self.summary() else { return div() };
        let theme = *self.pdf.read(cx).theme();
        let dark = theme.panel.l < 0.5;
        let row = |(mark, color): (&'static str, Hsla), text: SharedString| {
            div().flex().gap_2().child(div().w(px(14.0)).flex_none().text_color(color).child(mark)).child(div().flex_1().min_w_0().child(text))
        };
        let worst = worst(&self.found);
        let look = mark(worst == Verdict::Valid, worst == Verdict::Invalid, dark);
        let open = self.open;
        let label = if open { "Hide" } else { "Details" };
        let details = self.found.iter().map(|s| {
            let head = row(mark(s.verdict == Verdict::Valid, s.verdict == Verdict::Invalid, dark), if s.signer.is_empty() { s.field.clone() } else { s.signer.clone() }.into());
            let issuer = if s.issuer.is_empty() { String::new() } else { format!("{}. Certificate from {}.", s.signer_details, s.issuer) };
            let quiet = [issuer, if s.reason.is_empty() { String::new() } else { format!("Reason: {}", s.reason) }, if s.place.is_empty() { String::new() } else { format!("Place: {}", s.place) }];
            div()
                .flex()
                .flex_col()
                .child(head.font_weight(FontWeight::SEMIBOLD))
                .children(quiet.into_iter().filter(|t| !t.is_empty()).map(|t| div().pl(px(22.0)).text_color(theme.text.opacity(0.6)).child(t)))
                .children(s.checks.iter().map(|c| row(mark(c.outcome == Outcome::Passed, c.outcome == Outcome::Failed, dark), c.text.clone().into())))
        });
        div()
            .w_full()
            .flex_none()
            .flex()
            .flex_col()
            .gap_1()
            .px_3()
            .py_1()
            .text_sm()
            .text_color(theme.text)
            .bg(theme.panel)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div().flex().items_start().gap_2().child(div().flex_1().min_w_0().child(row(look, summary.into()))).child(
                    div()
                        .id("signature-details")
                        .role(Role::Button)
                        .aria_label(label)
                        .px_2()
                        .rounded_md()
                        .cursor_pointer()
                        .hover(move |s| s.bg(theme.text.opacity(0.12)))
                        .child(label)
                        .on_click(cx.listener(move |me, _, _, cx| me.show_details(!open, cx))),
                ),
            )
            .when(open, |d| d.child(div().id("signature-checks").flex().flex_col().gap_2().max_h(px(300.0)).overflow_y_scroll().children(details)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signed(verdict: Verdict) -> Signature {
        Signature {
            verdict, is_timestamp: false, certifies: false, summary: "Signed by Asha.".into(), field: String::new(), signer: String::new(),
            signer_details: String::new(), issuer: String::new(), reason: String::new(), place: String::new(), said_time: None, proven_time: None,
            covers: 0, checks: Vec::new(),
        }
    }

    #[test]
    fn the_worst_signature_stands_for_all() {
        use Verdict::*;
        let of = |all: &[Verdict]| { let all: Vec<_> = all.iter().map(|&v| signed(v)).collect(); (worst(&all), line(&all)) };
        assert_eq!(of(&[Valid]), (Valid, "Signed by Asha.".into()));
        assert_eq!(of(&[Valid, Valid]), (Valid, "Both signatures are valid.".into()));
        assert_eq!(of(&[Valid, Unsure]), (Unsure, "2 signatures: 1 not fully checked, 1 valid.".into()));
        assert_eq!(of(&[Valid, Unsure, Invalid]), (Invalid, "3 signatures: 1 invalid, 1 not fully checked, 1 valid.".into()));
        assert_ne!(worst(&[]), Valid);
    }
}
