//! Controls are painted outside the existing layout so they never cover the
//! stop button, text field, running task or output paging controls.
use super::*;
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

pub(super) const CONTROL_WIDTH: i32 = 56;
type Point = (i32, i32);

#[derive(Clone, Copy)]
struct Drag {
    offset: Point,
    anchor: Point,
}

thread_local! {
    static DRAG: std::cell::Cell<Option<Drag>> = const { std::cell::Cell::new(None) };
    // Available during presentation, which already holds the state lock.
    static POSITION: std::cell::Cell<Option<Point>> = const { std::cell::Cell::new(None) };
}

pub(super) fn position() -> Option<Point> {
    POSITION.get()
}

pub(super) fn sync_position(st: &NotchWindowState) {
    POSITION.set(DRAG.get().map(|d| d.anchor).or_else(|| st.shared.config.read().notch_position));
}

pub(super) fn begin_drag(hwnd: HWND) -> bool {
    let mut rect = RECT::default();
    let mut pointer = POINT::default();
    unsafe {
        if GetWindowRect(hwnd, &mut rect).is_err() || GetCursorPos(&mut pointer).is_err() {
            return false;
        }
    }
    let anchor = (rect.left + (rect.right - rect.left) / 2, rect.top);
    DRAG.set(Some(Drag { anchor, offset: (pointer.x - anchor.0, pointer.y - anchor.1) }));
    unsafe { let _ = SetCapture(hwnd); }
    true
}

pub(super) fn move_drag(hwnd: HWND) -> bool {
    let Some(mut drag) = DRAG.get() else { return false };
    let mut point = POINT::default();
    if unsafe { GetCursorPos(&mut point) }.is_ok() {
        drag.anchor = (point.x - drag.offset.0, point.y - drag.offset.1);
        DRAG.set(Some(drag));
        POSITION.set(Some(drag.anchor));
        let display = buadive_cursor::MonitorBinding::from_physical_point(drag.anchor.0, drag.anchor.1);
        if let Some(st) = state_slot().lock().as_mut() {
            update_display(st, &display);
        }
        render_and_present(hwnd);
    }
    true
}

pub(super) fn finish_drag(hwnd: HWND, save: bool) -> bool {
    let Some(drag) = DRAG.take() else { return false };
    if let Some(st) = state_slot().lock().as_mut() {
        if save {
            let mut config = st.shared.config.write();
            config.notch_position = Some(drag.anchor);
            if let Err(e) = config.save() { tracing::warn!("Saving notch position: {e}"); }
        }
        sync_position(st);
    }
    unsafe {
        if GetCapture() == hwnd { let _ = ReleaseCapture(); }
    }
    keep_notch_always_on_top(hwnd, true);
    wake();
    true
}

pub(super) fn clamp_panel(anchor: Point, area: RECT, width: i32, height: i32) -> Point {
    let x = anchor.0.saturating_sub(width / 2);
    (x.clamp(area.left, (area.right - width).max(area.left)),
     anchor.1.clamp(area.top, (area.bottom - height).max(area.top)))
}

pub(super) fn control_hit(st: &NotchWindowState, x: i32, y: i32) -> Option<QuickAction> {
    let origin = (st.motion.width() * st.scale).round() as i32;
    button_at((x - origin) as f32 / st.scale, y as f32 / st.scale, st.tracking_mouse)
}

fn button_at(x: f32, y: f32, hover: bool) -> Option<QuickAction> {
    if !(0.0..30.0).contains(&y) { return None; }
    if (0.0..28.0).contains(&x) { return Some(QuickAction::Mute); }
    if hover && (28.0..56.0).contains(&x) { return Some(QuickAction::Visibility); }
    None
}

pub(crate) fn add_controls(frame: Pixmap, st: &NotchWindowState) -> Pixmap {
    sync_position(st);
    let scale = st.scale;
    let muted = st.shared.voice.manual_muted();
    let w = frame.width() + (CONTROL_WIDTH as f32 * scale).round() as u32;
    let Some(mut out) = Pixmap::new(w, frame.height()) else { return frame };
    out.draw_pixmap(0, 0, frame.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
    let left = frame.width() as f32 / scale;
    let tr = Transform::from_scale(scale, scale);
    let mut paint = Paint::default();
    paint.set_color_rgba8(23, 25, 32, 252);
    if let Some(pill) = rounded_rect(left + 1., 1., 54., 28., 14.) {
        out.fill_path(&pill, &paint, FillRule::Winding, tr, None);
    }
    if muted && let Some(badge) = rounded_rect(left + 3., 3., 24., 24., 12.) {
        paint.set_color_rgba8(191, 24, 54, 255);
        out.fill_path(&badge, &paint, FillRule::Winding, tr, None);
    }
    draw_mic(&mut out, left + 15., 15., scale, 255, !muted);
    let mut path = PathBuilder::new();
    if st.tracking_mouse {
        paint.set_color_rgba8(242, 244, 250, 255);
        path.move_to(left + 36., 11.);
        path.line_to(left + 44., 19.);
        path.move_to(left + 44., 11.);
        path.line_to(left + 36., 19.);
    } else {
        paint.set_color_rgba8(152, 161, 181, 220);
        for x in [38., 42.] {
            for y in [11., 15., 19.] {
                path.move_to(left + x, y);
                path.line_to(left + x, y + 0.2);
            }
        }
    }
    if let Some(mark) = path.finish() {
        let stroke = Stroke { width: 1.7, line_cap: LineCap::Round, ..Stroke::default() };
        out.stroke_path(&mark, &paint, &stroke, tr, None);
    }
    out
}

#[test]
fn control_targets_are_separate_and_close_is_hover_only() {
    assert_eq!(button_at(15., 15., false), Some(QuickAction::Mute));
    assert_eq!(button_at(41., 15., true), Some(QuickAction::Visibility));
    assert_eq!(button_at(41., 15., false), None);
    assert_eq!(button_at(-1., 15., true), None);
    assert_eq!(button_at(15., 40., true), None);
}

#[test]
fn position_handles_negative_displays_taskbars_and_disconnected_monitors() {
    let work = RECT { left: -1920, top: -1080, right: 0, bottom: -40 };
    assert_eq!(clamp_panel((-800, -600), work, 240, 32), (-920, -600));
    assert_eq!(clamp_panel((1200, 400), work, 240, 120), (-240, -160));
    assert_eq!(clamp_panel((-2400, -1800), work, 240, 120), (-1920, -1080));
    assert_eq!(clamp_panel((0, 0), work, 3000, 3000), (-1920, -1080));
}
