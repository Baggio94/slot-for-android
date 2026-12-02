use crate::hud::Millis;

const REFUSAL_MS: Millis = 300;

const SHAKE_PX: f32 = 6.0;
const SHAKE_HZ: f32 = 14.0;

#[derive(Copy, Clone)]
pub struct Refusal {
    started: Millis,
}

impl Refusal {
    pub fn started(now: Millis) -> Self {
        Refusal { started: now }
    }

    pub fn active(&self, now: Millis) -> bool {
        now.saturating_sub(self.started) < REFUSAL_MS
    }

    pub fn offset(&self, now: Millis) -> f32 {
        let age = now.saturating_sub(self.started);
        if age >= REFUSAL_MS {
            return 0.0;
        }
        let decay = 1.0 - age as f32 / REFUSAL_MS as f32;
        let secs = age as f32 / 1000.0;
        (secs * SHAKE_HZ * std::f32::consts::TAU).cos() * SHAKE_PX * decay
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refusal_expires_and_cannot_keep_a_shelf_transition_blocked() {
        let mut refusal=Some(Refusal::started(100));
        assert!(refusal.unwrap().active(399));
        assert_eq!(refusal.unwrap().offset(400),0.0);
        if refusal.is_some_and(|r|!r.active(400)){refusal=None;}
        assert!(refusal.is_none());
    }
}
