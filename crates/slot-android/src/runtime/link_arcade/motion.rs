//! Visual time only. Never drive the network, inputs or play clock from a lamp.
use super::{LinkMenu, LinkRow, ReleaseFrom};
use slot_ui::ease;

const DROP: u64 = 360;
const RISE: u64 = 115;
const NEXT: u64 = DROP + RISE;
const PARKED: u64 = NEXT + 215;
const RETURN: u64 = 260;
const SEATED: u64 = DROP + RISE + 55;
const SUCCESS: u64 = 530;
const WINDOW: u64 = 1000;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Coin {
    pub travel: f32,
    pub alpha: f32,
    pub lamp: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Frame {
    pub coins: [Coin; 2],
    pub linked: f32,
    pub flash: f32,
    pub swap: f32,
    pub confirming: bool,
}
fn ramp(ms: u64, len: u64) -> f32 {
    ease((ms as f32 / len as f32).min(1.0))
}

fn fall(t: u64) -> Coin {
    Coin {
        travel: (t as f32 / DROP as f32).min(1.).powf(1.85),
        alpha: 1.,
        lamp: ramp(t.saturating_sub(DROP), RISE),
    }
}
fn waiting(role: LinkRow, ms: u64) -> Frame {
    let mut f = Frame::default();
    if role == LinkRow::Host {
        f.coins[0] = fall(ms);
        f.coins[1].alpha = ramp(ms.saturating_sub(NEXT), PARKED - NEXT);
    } else {
        // Join has no evidence of a host until the attempt succeeds.
        f.coins[1].alpha = 1.;
    }
    f
}
fn done() -> Frame {
    Frame {
        coins: [fall(NEXT); 2],
        linked: 1.,
        ..Frame::default()
    }
}
fn success(role: LinkRow, work: u64, dt: u64) -> Frame {
    // The menu returns to play one second after success. If a local peer
    // answered immediately, finish the first deposit within that same window.
    if dt >= WINDOW {
        return done();
    }
    let lead = if role == LinkRow::Host {
        PARKED.saturating_sub(work)
    } else {
        RISE
    };
    let t = dt * (lead + SEATED + SUCCESS) / WINDOW;
    let mut f = waiting(role, work.saturating_add(t));
    if role == LinkRow::Join {
        f.coins[0] = Coin {
            lamp: ramp(t, RISE),
            ..Coin::default()
        };
    }
    if t >= lead {
        f.coins[1] = fall(t - lead);
    }
    f.confirming = t < lead + SEATED;
    if !f.confirming {
        let v = t - lead - SEATED;
        f.linked = ramp(v, 160);
        f.flash = ramp(v, 140) * (1. - ramp(v.saturating_sub(140), 375));
    }
    f
}
fn refund(mut f: Frame, role: LinkRow, elapsed: u64) -> Frame {
    let k = 1. - ramp(elapsed, RETURN);
    let fade = 1. - ramp(elapsed, 87);
    f.coins[role.index()].travel *= k;
    f.coins[1 - role.index()].alpha *= fade;
    for c in &mut f.coins {
        c.lamp *= fade;
    }
    f.linked *= fade;
    f.flash = 0.;
    f
}
pub(super) fn frame(menu: LinkMenu, now: u64) -> Frame {
    match menu {
        LinkMenu::Pick(role) => waiting(role, 0),
        LinkMenu::Working { role, since, .. } => waiting(role, now.saturating_sub(since)),
        LinkMenu::Linked { opened: true, .. } => done(),
        LinkMenu::Linked {
            worked,
            since,
            role,
            ..
        } => success(
            role,
            since.saturating_sub(worked),
            now.saturating_sub(since),
        ),
        LinkMenu::Failed {
            worked,
            since,
            role,
            ..
        } => refund(
            waiting(role, since.saturating_sub(worked)),
            role,
            now.saturating_sub(since),
        ),
        LinkMenu::Unplug { role, from, since } => {
            let initial = match from {
                ReleaseFrom::Seated => done(),
                ReleaseFrom::Search { worked } => waiting(role, since.saturating_sub(worked)),
                ReleaseFrom::Failure { worked, failed } => refund(
                    waiting(role, failed.saturating_sub(worked)),
                    role,
                    since.saturating_sub(failed),
                ),
            };
            refund(initial, role, now.saturating_sub(since))
        }
    }
}

/// Keep swaps continuous if the player changes direction midway.
#[derive(Default)]
pub(super) struct Motion {
    switch: Option<(LinkRow, u64, f32)>,
    sounds: [bool; 2],
    attempt: Option<(LinkRow, u64)>,
}
impl Motion {
    pub fn advance(&mut self, menu: LinkMenu, now: u64) -> (Frame, [bool; 2]) {
        let mut f = frame(menu, now);
        if let LinkMenu::Pick(role) = menu {
            let t = match self.switch {
                Some((last, start, from)) => {
                    let value = from * (1. - ramp(now.saturating_sub(start), 226));
                    if last != role {
                        self.switch = Some((role, now, 1. - value));
                        1. - value
                    } else {
                        value
                    }
                }
                None => {
                    self.switch = Some((role, now, 0.));
                    0.
                }
            };
            f.swap = t;
        } else {
            self.switch = None
        }
        let current = match menu {
            LinkMenu::Working { role, since, .. } => Some((role, since)),
            LinkMenu::Linked {
                role,
                worked,
                opened: false,
                ..
            } => Some((role, worked)),
            _ => None,
        };
        if self.attempt != current {
            self.attempt = current;
            self.sounds = [false; 2];
        }
        let mut fire = [false; 2];
        if let Some((role, _)) = current {
            for (i, c) in f.coins.iter().enumerate() {
                if c.travel >= 1. && !self.sounds[i] && (i == 1 || role == LinkRow::Host) {
                    self.sounds[i] = true;
                    fire[i] = true;
                }
            }
        }
        (f, fire)
    }
}
