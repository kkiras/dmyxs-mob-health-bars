use super::*;
fn label(h: &dyn ClientHost, t: EntityRef) -> Option<String> {
    if let Ok(Some(custom)) = t.custom_name(h) {
        return Some(custom.plain());
    }
    let id = t.kind(h)?.id(h);
    if id == "minecraft:player" {
        return t.name(h);
    }
    let key = format!("entity.{}", id.replace(':', "."));
    h.translate(&key)
        .filter(|s| s != &key)
        .or_else(|| t.name(h))
}
struct Pick {
    error: f64,
    depth: f64,
    id: u32,
    hit: Pos,
    head: Pos,
    info: Info,
}
#[derive(Default)]
pub struct Hud {
    focus: Option<Focus>,
    picks: Vec<Pick>,
}
impl Hud {
    pub fn refresh(&mut self, h: &dyn ClientHost) {
        let read = |key: &str| h.setting(ID, key)?.parse::<f64>().ok();
        self.focus = Some(Focus::new(read("distance"), read("focus")));
    }
}
pub fn draw(
    h: &dyn ClientHost,
    d: &mut dyn DrawContext,
    hud: &mut Hud,
    replaced: &mut u64,
    names: bool,
) {
    let Some(me) = h.local_player() else { return };
    let Some(level) = me.level(h) else { return };
    let Some(cam) = h.camera() else { return };
    let Some(frame) = Frame::new(cam.position, cam.view, cam.projection) else {
        return;
    };
    let Some(player) = me
        .entity()
        .position_at(h, cam.partial_tick)
        .or_else(|| me.entity().position(h))
    else {
        return;
    };
    let Some(focus) = hud.focus else { return };
    let picks = &mut hud.picks;
    picks.clear();
    let cache = CACHE.lock().unwrap();
    picks.extend(cache.iter().filter_map(|(&id, v)| {
        let t = h.entity(id)?;
        let now = t.position(h)?;
        let at = t.position_at(h, cam.partial_tick).unwrap_or(now);
        if !in_cube(player, at, focus.radius) || t.is_alive(h) == Some(false) {
            return None;
        }
        // Move the simulation box to the interpolated pose of the rendered model.
        let bounds = t
            .bounding_box(h)?
            .map(|p| std::array::from_fn(|i| p[i] - now[i] + at[i]));
        let (error, depth, hit) = frame.aim(bounds, player, at, focus)?;
        let [lo, hi] = bounds;
        let head = [(lo[0] + hi[0]) * 0.5, hi[1] + 0.21, (lo[2] + hi[2]) * 0.5];
        Some(Pick {
            error,
            depth,
            id,
            hit,
            head,
            info: *v,
        })
    }));
    drop(cache);
    picks.sort_unstable_by(|a, b| {
        a.error
            .total_cmp(&b.error)
            .then_with(|| a.depth.total_cmp(&b.depth))
            .then_with(|| a.id.cmp(&b.id))
    });
    let clear = |p| {
        level
            .clip(h, frame.origin, p, ClipBlock::Collider, ClipFluid::None)
            .is_some_and(|ray| ray.miss)
    };
    let size = d.size();
    let Some((point, pick)) = picks.iter().find_map(|p| {
        let point = frame.screen(p.head, size)?;
        // The HUD anchor can sit inside a low ceiling even when the mob is visible.
        clear(p.hit).then_some((point, p))
    }) else {
        return;
    };
    let rect = anchored(point);
    // A canopy can cover the projected anchor even when the mob stands at its edge.
    // Only the body ray above decides visibility.
    let mut top = pick.head;
    top[1] -= 0.22;
    let covered = !clear(pick.head)
        || level
            .clip(h, top, pick.head, ClipBlock::Collider, ClipFluid::None)
            .is_some_and(|ray| !ray.miss);
    if names
        && let Some(t) = h.entity(pick.id)
        && let Some(title) = label(h, t)
    {
        let mut name: String = title
            .chars()
            .filter(|ch| !ch.is_control())
            .take(48)
            .collect();
        if d.text_width(&name) > 90. {
            while d.text_width(&name) > 80. && !name.is_empty() {
                name.pop();
            }
            name.push_str("...");
        }
        d.text_scaled(
            &name,
            [point[0] - d.text_width(&name) * 0.5, rect[1] - 11.],
            0xffffffff,
            true,
            1.,
        );
        *replaced = u64::from(pick.id) + 1;
    }
    paint(d, rect, 1., &pick.info, cam.partial_tick, covered);
}

const BACK: [u32; 4] = [0xff582330, 0xff401825, 0xff30131e, 0xff250e19];
const DAMAGE: [u32; 4] = [0xffffa18a, 0xffdb6357, 0xffa43e3e, 0xff7b2c30];
const RED: [u32; 4] = [0xffff7560, 0xffe33931, 0xffc22028, 0xff91182a];
const SILVER: [u32; 4] = [0xffffffff, 0xffebedf2, 0xffc9ced8, 0xff9ea6b6];

fn paint(
    d: &mut dyn DrawContext,
    [x, y, w, height]: Rect,
    s: f32,
    v: &Info,
    partial: f32,
    covered: bool,
) {
    let color = |c| tint(c, covered);

    let label = format!("{}/{}", number(v.hp), number(v.max));
    let armor = if v.armor > 0 {
        number(v.armor as f32)
    } else {
        String::new()
    };
    let aw = d.text_width(&armor);
    let (edge, span, plate) = widths(w, s, aw);
    let inner = height - edge * 2.;
    let left = x + edge;
    let top = y + edge;
    // Avoid stacking translucent fills over a second translucent background.
    let border = color(0xff19111c);
    d.fill([x, y, w, edge], border);
    d.fill([x, y + height - edge, w, edge], border);
    d.fill([x, top, edge, inner], border);
    d.fill([x + w - edge, top, edge, inner], border);
    if plate > 0. {
        d.fill([left + span, top, edge, inner], border);
    }
    let cuts = [
        0.,
        1.,
        (inner * 5. / 12.).round(),
        (inner * 10. / 12.).round(),
        inner,
    ];
    let mut band = |start: f32, end: f32, colors: [u32; 4]| {
        if end <= start {
            return;
        }
        for i in 0..4 {
            d.fill(
                [start, top + cuts[i], end - start, cuts[i + 1] - cuts[i]],
                color(colors[i]),
            );
        }
    };
    let fill = |hp: f32| {
        (span * ratio(hp, v.max).unwrap_or_default())
            .round()
            .max(1.)
    };
    let actual = left + fill(v.hp);
    let trail = left + fill(v.trail.value(v.hp, partial));
    band(left, actual, RED);
    band(actual, trail, DAMAGE);
    band(trail, left + span, BACK);
    let right = x + w - edge;
    if plate > 0. {
        band(right - plate, right, SILVER)
    }
    if v.hp < v.max {
        d.fill([actual - 1., top + 1., 1., inner - 2.], color(0xffff6754))
    }
    let font = s.min((span - 6. * s) / d.text_width(&label).max(1.));
    d.text_scaled(
        &label,
        [
            left + (4. * s).round(),
            y + ((height - 8. * font) / 2.).round(),
        ],
        color(0xfffff9ed),
        true,
        font,
    );
    if plate > 0. {
        let font = s.min((plate - 2.) / aw.max(1.));
        d.text_scaled(
            &armor,
            [
                right - ((plate + aw * font) / 2.).round(),
                y + ((height - 8. * font) / 2.).round(),
            ],
            color(0xff202432),
            false,
            font,
        );
    }
}
