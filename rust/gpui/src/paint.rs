//! Paints the pages and listens to the pointer.

use gpui::{
    canvas, fill, outline, point, prelude::*, px, size, App, BorderStyle, Bounds, ContentMask, Corners, CursorStyle, DispatchPhase, Entity, Hitbox, HitboxBehavior,
    Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, PinchEvent, Pixels, Point, RenderImage, ScrollDelta, ScrollEvent,
    SharedString, TextAlign, TextRun, Window,
};
use std::sync::Arc;

use crate::{
    layout::Spot,
    view::{Over, PdfView, Sketch},
};

/// Everything one frame shows, in order.
struct Scene {
    pages: Vec<Bounds<Pixels>>,
    /// Of a page before it is drawn, and of what is written on it.
    sheet: (Hsla, Hsla),
    tiles: Vec<(Bounds<Pixels>, Arc<RenderImage>)>,
    marks: Vec<(Bounds<Pixels>, Hsla)>,
    /// Outlines of boxes, with the roundness of their corners, and lines.
    frames: Vec<(Bounds<Pixels>, Pixels, Hsla, bool)>,
    paths: Vec<(Vec<Point<Pixels>>, Hsla)>,
    /// Why a page stays blank.
    reasons: Vec<(Bounds<Pixels>, SharedString)>,
    /// The magnifier, and what is seen through it.
    lens: Option<(Bounds<Pixels>, Option<(Bounds<Pixels>, Arc<RenderImage>)>, Hsla)>,
    thumb: Option<(Bounds<Pixels>, Hsla)>,
    cursor: CursorStyle,
    hitbox: Hitbox,
}

/// The pages of `view`, filling the element this is put in.
pub(crate) fn pages(view: Entity<PdfView>) -> impl IntoElement {
    let painted = view.clone();
    canvas(
        move |bounds, window, cx| view.update(cx, |view, cx| compose(view, bounds, window, cx)),
        move |bounds, scene, window, cx| {
            listen(&painted, bounds, &scene.hitbox, window);
            window.with_content_mask(Some(ContentMask { bounds }), |window| paint(scene, window, cx));
        },
    )
    .absolute()
    .size_full()
}

fn compose(view: &mut PdfView, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut gpui::Context<PdfView>) -> Scene {
    let k = f64::from(window.scale_factor());
    let pixels = |v: Pixels| (f64::from(f32::from(v)) * k).round();
    view.prepare(pixels(bounds.size.width), pixels(bounds.size.height), k, window, cx);
    let place = |s: Spot| Bounds::new(bounds.origin + point(px((s.x / k) as f32), px((s.y / k) as f32)), size(px((s.w / k) as f32), px((s.h / k) as f32)));
    let visible = view.layout.visible_pages();
    let mut marks = Vec::new();
    for page in visible.clone() {
        let tint = view.theme().field;
        marks.extend(view.fillable(page).into_iter().map(|area| (place(view.layout.area_spot(page, area)), tint)));
        marks.extend(view.highlights(page).into_iter().map(|(area, color)| (place(view.layout.area_spot(page, area)), color)));
    }
    let (mut frames, mut paths) = (Vec::new(), Vec::new());
    for sketch in view.sketches() {
        match sketch {
            Sketch::Box { page, area, round, color, filled } => {
                let at = place(view.layout.area_spot(page, area));
                frames.push((at, if round { at.size.width.min(at.size.height) / 2.0 } else { px(0.0) }, color, filled));
            }
            Sketch::Path { page, points, color } => {
                let spot = |p: &(f32, f32)| place(view.layout.area_spot(page, blood_pdf::Rect { x0: p.0, y0: p.1, x1: p.0, y1: p.1 })).origin;
                paths.push((points.iter().map(spot).collect(), color));
            }
        }
    }
    marks.extend(view.drawn_box().map(|(spot, color)| (place(spot), color)));
    let edge = view.theme().selection.alpha(1.0);
    let lens = view.lens(cx).map(|l| (place(l.lens), l.picture.map(|(at, image)| (place(at), image)), edge));
    let bar = 8.0 * k;
    Scene {
        pages: visible.clone().map(|i| place(view.layout.page_spot(i))).collect(),
        sheet: view.sheet(),
        tiles: view.shown_tiles().into_iter().map(|(spot, image)| (place(spot), image)).collect(),
        marks,
        frames,
        paths,
        reasons: visible
            .filter_map(|i| Some((place(view.layout.page_spot(i)), view.failure(i)?)))
            .collect(),
        lens,
        thumb: view.layout.thumb().filter(|_| !view.presenting()).map(|(top, height)| {
            let held = view.over == Over::Bar || view.dragging();
            (place(Spot { x: view.layout.vw - bar - 3.0 * k, y: top, w: bar, h: height }), gpui::hsla(0.0, 0.0, 0.45, if held { 0.9 } else { 0.6 }))
        }),
        cursor: view.cursor(),
        hitbox: window.insert_hitbox(bounds, HitboxBehavior::Normal),
    }
}

fn paint(scene: Scene, window: &mut Window, cx: &mut App) {
    window.set_cursor_style(scene.cursor, &scene.hitbox);
    // Each kind in a layer of its own, or the order would only hold where things overlap.
    window.paint_layer(|window| for page in scene.pages { window.paint_quad(fill(page, scene.sheet.0)); });
    for (bounds, image) in scene.tiles { let _ = window.paint_image(bounds, bounds, Corners::default(), image, 0, false); }
    window.paint_layer(|window| for (bounds, color) in scene.marks { window.paint_quad(fill(bounds, color)); });
    window.paint_layer(|window| for (bounds, round, color, filled) in scene.frames {
        let frame = if filled { fill(bounds, color) } else { outline(bounds, color, BorderStyle::Solid).border_widths(px(1.5)) };
        window.paint_quad(frame.corner_radii(round));
    });
    for (points, color) in scene.paths {
        let mut path = PathBuilder::stroke(px(2.0));
        for (i, &p) in points.iter().enumerate() { if i == 0 { path.move_to(p) } else { path.line_to(p) } }
        if let Ok(path) = path.build() { window.paint_path(path, color); }
    }
    for (page, reason) in scene.reasons {
        let style = window.text_style();
        let run = TextRun { len: reason.len(), font: style.font(), color: scene.sheet.1, background_color: None, underline: None, strikethrough: None };
        let line = window.text_system().shape_line(reason, px(14.0), &[run], None);
        let _ = line.paint(page.origin + point(px(16.0), px(16.0)), px(20.0), TextAlign::Left, None, window, cx);
    }
    if let Some((glass, picture, edge)) = scene.lens {
        // In a layer of its own each, to lie on top of the pages and in this order.
        window.paint_layer(|window| window.paint_quad(fill(glass, scene.sheet.0)));
        if let Some((at, image)) = picture {
            window.with_content_mask(Some(ContentMask { bounds: glass }), |window| { let _ = window.paint_image(at, at, Corners::default(), image, 0, false); });
        }
        window.paint_layer(|window| window.paint_quad(outline(glass, edge, BorderStyle::Solid).border_widths(px(1.5))));
    }
    if let Some((bounds, color)) = scene.thumb { window.paint_quad(fill(bounds, color).corner_radii(px(4.0))); }
}

fn listen(view: &Entity<PdfView>, bounds: Bounds<Pixels>, hitbox: &Hitbox, window: &mut Window) {
    let k = f64::from(window.scale_factor());
    // From the window's points to the view's pixels.
    let place = move |p: Point<Pixels>| {
        let p = p - bounds.origin;
        (f64::from(f32::from(p.x)) * k, f64::from(f32::from(p.y)) * k)
    };
    window.on_mouse_event({
        let (view, hitbox) = (view.clone(), hitbox.clone());
        move |e: &MouseDownEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || !matches!(e.button, MouseButton::Left | MouseButton::Middle) || !hitbox.is_hovered(window) { return; }
            let (x, y) = place(e.position);
            window.capture_pointer(hitbox.id);
            if e.button == MouseButton::Middle { return view.update(cx, |view, cx| view.grab(x, y, cx)); }
            view.update(cx, |view, cx| view.press(x, y, e.click_count, e.modifiers.shift, window, cx));
            // The press would give the keyboard to the pages, but the box that just opened has it.
            if view.read(cx).in_field() || view.read(cx).writing() { window.prevent_default(); }
        }
    });
    window.on_mouse_event({
        let (view, hitbox) = (view.clone(), hitbox.clone());
        move |e: &MouseMoveEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble { return; }
            let (x, y) = place(e.position);
            let inside = hitbox.is_hovered(window);
            view.update(cx, |view, cx| {
                // The button can come up where the window does not hear of it.
                if view.dragging() && e.pressed_button.is_none() { view.release(window, cx); }
                view.point(x, y, inside, cx);
            });
        }
    });
    window.on_mouse_event({
        let view = view.clone();
        move |e: &MouseUpEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || !matches!(e.button, MouseButton::Left | MouseButton::Middle) { return; }
            view.update(cx, |view, cx| if view.dragging() { view.release(window, cx) });
            // The box for the text of a new note opens now, and keeps the keyboard.
            if view.read(cx).writing() { window.prevent_default(); }
        }
    });
    window.on_mouse_event({
        let (view, hitbox) = (view.clone(), hitbox.clone());
        move |e: &ScrollEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || !hitbox.should_handle_scroll(window) { return; }
            cx.stop_propagation();
            let delta = e.delta.pixel_delta(px(20.0));
            let (dx, dy) = (f64::from(f32::from(delta.x)), f64::from(f32::from(delta.y)));
            if e.modifiers.secondary(cx) || e.modifiers.control {
                let factor = match e.delta {
                    ScrollDelta::Lines(lines) if lines.y == 0.0 => return,
                    ScrollDelta::Lines(lines) => 1.1f64.powf(f64::from(lines.y.signum())),
                    ScrollDelta::Pixels(_) => (dy / 200.0).exp(),
                };
                let (x, y) = place(e.position);
                return view.update(cx, |view, cx| view.zoom_by(factor, x, y, cx));
            }
            let (dx, dy) = if e.modifiers.shift && dx == 0.0 { (dy, 0.0) } else { (dx, dy) };
            view.update(cx, |view, cx| view.wheel(dx * k, dy * k, cx));
        }
    });
    window.on_mouse_event({
        let (view, hitbox) = (view.clone(), hitbox.clone());
        move |e: &PinchEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || !hitbox.is_hovered_at(e.position, window) { return; }
            cx.stop_propagation();
            let (x, y) = place(e.position);
            view.update(cx, |view, cx| view.zoom_by(f64::from(1.0 + e.delta).max(0.1), x, y, cx));
        }
    });
}
