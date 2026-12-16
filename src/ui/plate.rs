use super::*;

pub unsafe fn draw_mouse(ui: &Ui, dc: HDC, r: &RECT, art_top: i32, active: usize, regions: &[(usize, RECT)]) {
    let area = |index| regions.iter().find(|(i, _)| *i == index).map(|(_, a)| offset(a, 0, r.top - art_top));
    let (Some(left), Some(right)) = (area(0), area(1)) else { return };
    let logical = |v: i32| (v as f32 / ui.scale).round() as i32;
    let g = geom(logical(r.left), 0, logical(r.right - r.left), logical(r.bottom - r.top));
    let body = RECT { left: left.left, right: right.right, top: left.top, bottom: left.top + ui.s(g.h) };
    let radius = (body.right - body.left) * 4 / 10;
    round(dc, &body, radius, Some(CARD), None);
    clip_round(dc, &body, radius, || {
        if active < 2 {
            fill(dc, if active == 0 { &left } else { &right }, mix(ACCENT, CARD, 0.45));
        }
        fill(dc, &rect(right.left, left.top, 1, left.bottom - left.top), TRACK);
        fill(dc, &rect(body.left, left.bottom, body.right - body.left, 1), TRACK);
    });
    round(dc, &body, radius, None, Some((TRACK, 1)));
    let (up, down) = wheel_buttons(ui.buttons());
    for &(i, ref box_) in regions {
        if i < 2 {
            continue;
        }
        let a = offset(box_, 0, r.top - art_top);
        let selected = i == active;
        if Some(i) == up || Some(i) == down {
            let x = (a.left + a.right) / 2;
            let y = (a.top + a.bottom) / 2;
            let k = ui.s(3);
            let sign = if Some(i) == up { -1 } else { 1 };
            polyline(dc, &[POINT { x: x - k, y }, POINT { x, y: y + sign * k }, POINT { x: x + k, y }], if selected { ACCENT } else { MUTED }, ui.s(1));
        } else {
            round(dc, &a, ui.s(3), Some(if selected { ACCENT } else { FIELD }), Some((if selected { ACCENT } else { TRACK }, 1)));
        }
    }
}
