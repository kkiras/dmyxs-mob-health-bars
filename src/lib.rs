use mod_api::{self, *};
use std::{
    collections::BTreeMap,
    sync::{Mutex, OnceLock},
};
mod layout;
use layout::*;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
mod view;
const ID: &str = "dmyxs_mob_health_bars";

#[derive(PayloadCodec)]
struct Update {
    rows: Vec<i32>,
}
static CHANNEL: OnceLock<ToClient<Update>> = OnceLock::new();

#[derive(Default, Clone, Copy)]
struct Info {
    hp: f32,
    max: f32,
    armor: i32,
    trail: Trail,
    ttl: u8,
}
static CACHE: Mutex<BTreeMap<u32, Info>> = Mutex::new(BTreeMap::new());
type Row = [i32; 5];
#[derive(Default)]
struct Peer {
    tick: u32,
    last: BTreeMap<u32, Row>,
}
#[derive(Default)]
struct Mod {
    peers: Mutex<BTreeMap<u128, Peer>>,
    names: std::sync::atomic::AtomicBool,
    hidden: std::sync::atomic::AtomicBool,
    replaced: AtomicU64,
    hud: Mutex<view::Hud>,
}
fn collect(h: &dyn Host, p: PlayerRef) -> Option<BTreeMap<u32, Row>> {
    let me = p.entity();
    let pos = me.position(h)?;
    let level = p.level(h)?;
    let mut rows = BTreeMap::new();
    let radius = MAX_SIDE * 0.5;
    for t in level.entities_in(
        h,
        pos.map(|x| x - radius - 1.),
        pos.map(|x| x + radius + 1.),
    )? {
        if t.id() == me.id() {
            continue;
        }
        let Some(body) = h.living(t) else { continue };
        let Some(at) = t.position(h) else { continue };
        if !in_cube(pos, at, radius) || body.player(h).is_some() || t.is_invisible(h) != Some(false)
        {
            continue;
        }
        let Some(kind) = t.kind(h) else { continue };
        let name = kind.id(h);
        if name == "minecraft:armor_stand" {
            continue;
        }
        let (Some(hp), Some(max)) = (body.health(h), body.max_health(h)) else {
            continue;
        };
        if ratio(hp, max).is_none() {
            continue;
        }
        let armor = body
            .attribute_value(h, "minecraft:armor")
            .unwrap_or(0.)
            .floor() as i32;
        rows.insert(
            t.id(),
            [
                t.id() as i32,
                hp.to_bits() as i32,
                max.to_bits() as i32,
                armor,
                0, // reserved for wire compatibility
            ],
        );
    }
    Some(rows)
}
#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        r.register_key_mapping(
            KeyRegistration::new("toggle", "key.keyboard.h").label("Health bars"),
        );
        r.register_key_mapping(KeyRegistration::new("names", "key.keyboard.j").label("Mob names"));
        r.register_setting(SettingSpec::range(
            "distance",
            "Max distance (cube side)",
            MIN_SIDE,
            MAX_SIDE,
            2.,
            DEFAULT_SIDE,
        ))
        .expect("distance setting");
        r.register_setting(SettingSpec::range(
            "focus",
            "Crosshair tolerance (%)",
            0.,
            MAX_FOCUS,
            5.,
            DEFAULT_FOCUS,
        ))
        .expect("focus setting");
        let mut handlers = r.payload_handlers();
        let mut reg = handlers.registrar("1");
        let _ = CHANNEL.set(reg.play_to_client_typed::<Update>(
            PayloadId("dmyxs_mob_health_bars:rows".into()),
            |packet, _| {
                let mut cache = CACHE.lock().unwrap();
                for row in packet.rows.chunks_exact(5) {
                    let id = row[0] as u32;
                    let hp = f32::from_bits(row[1] as u32);
                    let max = f32::from_bits(row[2] as u32);
                    if ratio(hp, max).is_none() {
                        cache.remove(&id);
                        continue;
                    }
                    let info = cache.entry(id).or_default();
                    if info.ttl == 0 || info.max != max {
                        info.trail.update(hp, hp)
                    } else if info.hp != hp {
                        info.trail.update(info.hp, hp)
                    }
                    info.hp = hp;
                    info.max = max;
                    info.armor = row[3];

                    info.ttl = 48;
                }
                Ok(())
            },
        ));
    }
    fn player_tick_post(&self, side: HostSide, e: &mut PlayerTickPostEvent) {
        let HostSide::Server(h) = side else { return };
        let p = e.player;
        let mut peers = self.peers.lock().unwrap();
        let peer = peers.entry(p.uuid()).or_default();
        peer.tick = peer.tick.wrapping_add(1);
        if peer.tick % 4 != 1 {
            return;
        }
        let Some(now) = collect(h, p) else { return };
        let mut rows = Vec::new();
        for (id, row) in &now {
            if peer.tick % 32 == 1 || peer.last.get(id) != Some(row) {
                rows.extend_from_slice(row)
            }
        }
        for id in peer.last.keys().filter(|id| !now.contains_key(id)) {
            rows.extend_from_slice(&[*id as i32, 0, 0, 0, 0])
        }
        if !rows.is_empty()
            && let Some(tx) = CHANNEL.get()
            && tx.send(h, p, &Update { rows }).is_ok()
        {
            peer.last = now
        }
    }
    fn player_logged_out(&self, _: &mut dyn ServerHost, e: &mut PlayerLoggedOutEvent<'_>) {
        self.peers.lock().unwrap().remove(&e.player);
    }
    fn player_changed_dimension(
        &self,
        _: &mut dyn ServerHost,
        e: &mut PlayerChangedDimensionEvent<'_>,
    ) {
        self.peers.lock().unwrap().remove(&e.player);
    }
    fn client_level_unload(&self, _: &mut dyn ClientHost, _: &mut ClientLevelUnloadEvent<'_>) {
        CACHE.lock().unwrap().clear();
        self.replaced.store(0, Relaxed);
        *self.hud.lock().unwrap() = view::Hud::default();
    }
    fn client_tick_post(&self, h: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        if h.local_player().is_some() && h.current_screen().is_none() {
            self.hud.lock().unwrap().refresh(h);
        }
        while h.consume_click(ID, "names") {
            self.names.fetch_xor(true, Relaxed);
        }
        while h.consume_click(ID, "toggle") {
            self.hidden.fetch_xor(true, Relaxed);
        }
        CACHE.lock().unwrap().retain(|_, v| {
            v.ttl = v.ttl.saturating_sub(1);

            v.trail.tick();
            v.ttl > 0
        });
    }
    fn render_name_tag(&self, h: &dyn ClientHost, e: &mut RenderNameTagEvent<'_>) {
        if self.replaced.load(Relaxed) == u64::from(e.entity_id) + 1 && self.show(h) {
            e.visible = false;
        }
    }
    fn render_gui_post(&self, h: &dyn ClientHost, e: &mut RenderGuiPostEvent<'_>) {
        let mut replaced = 0;
        if self.show(h) {
            view::draw(
                h,
                e.draw,
                &mut self.hud.lock().unwrap(),
                &mut replaced,
                self.names.load(Relaxed),
            );
        }
        self.replaced.store(replaced, Relaxed);
    }
}
impl Mod {
    fn show(&self, h: &dyn ClientHost) -> bool {
        !self.hidden.load(Relaxed)
            && h.current_screen().is_none()
            && !h.is_down("arcane_horizons", "wheel")
    }
}
