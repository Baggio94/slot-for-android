use super::super::{link_menu_auto_closes, Engine, LinkFail, LinkStep};
use super::motion::frame;
use super::*;
fn search(role: LinkRow) -> LinkMenu {
    LinkMenu::Working {
        role,
        step: LinkStep::Waiting,
        since: 0,
    }
}
fn connected(role: LinkRow, since: u64) -> LinkMenu {
    LinkMenu::Linked {
        role,
        since,
        worked: 0,
        opened: false,
    }
}

#[test]
fn arcade_is_never_chosen_by_core_or_file_extension() {
    for platform in Platform::ALL {
        assert_eq!(uses(platform), platform == Platform::Arcade, "{platform:?}");
    }
}

#[test]
fn arcade_host_can_wait_forever_without_a_second_deposit() {
    let menu = search(LinkRow::Host);
    let at = |ms| frame(menu, ms);
    assert_eq!(at(359).coins[0].lamp, 0.);
    assert_eq!(at(475).coins[0].lamp, 1.);
    assert_eq!(at(475).coins[1].alpha, 0.);
    for now in [690, 4_000, 600_000] {
        let f = at(now);
        assert_eq!(f.coins[1].alpha, 1.);
        assert_eq!(f.coins[1].travel, 0.);
        assert_eq!(f.coins[1].lamp, 0.);
        assert_eq!(f.linked, 0.);
        assert_eq!(f.flash, 0.);
    }
}
#[test]
fn arcade_join_does_not_invent_a_host_for_a_wrong_code() {
    let f = frame(search(LinkRow::Join), 50_000);
    assert_eq!(f.coins[1].alpha, 1.);
    assert!(f.coins.iter().all(|c| c.lamp == 0.));
    let failed = LinkMenu::Failed {
        role: LinkRow::Join,
        fail: LinkFail::WrongCode,
        worked: 0,
        since: 50_000,
    };
    let f = frame(failed, 50_100);
    assert!(f.coins.iter().all(|c| c.lamp == 0.));
    assert_eq!(f.flash, 0.);
    assert_eq!(f.linked, 0.);
}
#[test]
fn arcade_first_lamp_then_second_then_shared_pulse_even_on_instant_links() {
    for role in LinkRow::ALL {
        for since in [0, 155, 360, 485, 690, 120_000] {
            let menu = connected(role, since);
            let mut first = None;
            let mut second = None;
            let mut both = None;
            let mut peak = 0f32;
            for dt in 0..1000 {
                let f = frame(menu, since + dt);
                if f.coins[0].lamp > 0. {
                    first.get_or_insert(dt);
                }
                if f.coins[1].lamp > 0. {
                    second.get_or_insert(dt);
                }
                if f.linked > 0. {
                    both.get_or_insert(dt);
                    assert!(f.coins.iter().all(|c| c.lamp > 0.999));
                }
                peak = peak.max(f.flash);
            }
            assert!(first.unwrap() < second.unwrap() && second.unwrap() < both.unwrap());
            assert!(peak > 0.99);
            assert!(!link_menu_auto_closes(menu, since + 999));
            assert!(link_menu_auto_closes(menu, since + 1000));
            let f = frame(menu, since + 999);
            assert!(f.linked > 0.999 && f.flash < 0.001);
        }
    }
}

#[test]
fn arcade_reopening_is_silent_and_does_not_repeat_the_pulse() {
    for role in LinkRow::ALL {
        let mut motion = Motion::default();
        let mut hits = [0, 0];
        for now in (0..4000).step_by(17) {
            let menu = if now < 3000 {
                search(role)
            } else {
                connected(role, 3000)
            };
            let (_, fire) = motion.advance(menu, now);
            for (hit, trigger) in hits.iter_mut().zip(fire) {
                *hit += u32::from(trigger)
            }
        }
        assert_eq!(hits, [u32::from(role == LinkRow::Host), 1]);
        let reopened = LinkMenu::Linked {
            role,
            worked: 0,
            since: 9000,
            opened: true,
        };
        let (f, fire) = motion.advance(reopened, 9100);
        assert_eq!(fire, [false; 2]);
        assert_eq!(f.linked, 1.);
        assert_eq!(f.flash, 0.);
        assert!(!link_menu_auto_closes(reopened, 900_000));
        let end = LinkMenu::Unplug {
            role,
            since: 9200,
            from: ReleaseFrom::Seated,
        };
        let f = frame(end, 9460);
        assert_eq!(f.coins[role.index()].travel, 0.);
        assert_eq!(f.coins[1 - role.index()].alpha, 0.);
        assert!(f.coins.iter().all(|c| c.lamp == 0.));
    }
}
#[test]
fn arcade_cancel_returns_the_token_from_its_actual_position() {
    for t in [10, 123, 340, 520, 9600] {
        let role = LinkRow::Host;
        let cancel = LinkMenu::Unplug {
            role,
            since: t,
            from: ReleaseFrom::Search { worked: 0 },
        };
        let f = frame(search(role), t);
        let back = frame(cancel, t);
        assert_eq!(f.coins[0].travel, back.coins[0].travel);
        assert_eq!(f.coins[1].alpha, back.coins[1].alpha);
        assert_eq!(frame(cancel, t + 260).coins[0].travel, 0.);
        assert_eq!(frame(cancel, t + 260).coins[1].alpha, 0.);
    }
}
#[test]
fn arcade_swap_is_continuous_and_the_lamps_stay_dark() {
    let mut m = Motion::default();
    let pick = LinkMenu::Pick;
    m.advance(pick(LinkRow::Host), 0);
    let (a, _) = m.advance(pick(LinkRow::Join), 100);
    let (b, _) = m.advance(pick(LinkRow::Join), 213);
    let (c, _) = m.advance(pick(LinkRow::Host), 213);
    assert_eq!(a.swap, 1.);
    assert!((b.swap - 0.5).abs() < 0.01);
    assert_eq!(c.swap, 1. - b.swap);
    assert!(c.coins.iter().all(|c| c.lamp == 0.));
}

#[test]
fn arcade_renders_both_meters_in_the_native_menu() {
    use crate::settings::Appearance;
    let _surface = if std::env::var_os("SLOT_ARCADE_TEST_ES").is_some() {
        slot_gfx::TestEgl::new_es()
    } else {
        slot_gfx::TestEgl::new()
    };
    let mut engine = Engine::new(0, None).unwrap();
    let size = super::super::panel_size();
    engine.gpu.fit(size);
    let mut frames = Vec::new();
    let role = LinkRow::Host;
    let linked = connected(role, 2200);
    let stages = [
        ("host", LinkMenu::Pick(role), 0),
        ("drop1", search(role), 310),
        ("waiting", search(role), 1500),
        ("drop2", linked, 2490),
        ("both", linked, 2650),
        ("pulse", linked, 2832),
        ("linked", linked, 3199),
        (
            "reopened",
            LinkMenu::Linked {
                role,
                worked: 0,
                since: 3380,
                opened: true,
            },
            3500,
        ),
        ("join", LinkMenu::Pick(LinkRow::Join), 4500),
    ];
    let original = engine.settings.appearance;
    let theme = original.bar_theme();
    engine.arcade_link.prepare(&mut engine.gpu, theme);
    let before = engine.arcade_link.textures.as_ref().unwrap().bar;
    for (name, phase, time) in stages {
        engine.link_phase = phase;
        engine.arcade_link.current = frame(phase, time);
        let mut list = Vec::new();
        engine.draw_link_panel(&mut list, true);
        engine.gpu.begin_frame();
        engine.gpu.draw_list(&list);
        let data = engine.gpu.read_frame();
        assert_eq!(engine.gpu.gl_error(), 0);
        assert_eq!(data.len(), (size.0 * size.1 * 4) as usize);
        if let Some(dir) = std::env::var_os("SLOT_ARCADE_TEST_FRAMES") {
            let path =
                std::path::PathBuf::from(dir).join(format!("{name}-{}-{}.rgba", size.0, size.1));
            std::fs::write(path, &data).unwrap();
        }
        let red = |x: i32| {
            let xx = (size.0 / 2) as i32 + x * size.1 as i32 / 480;
            data[((432 * size.1 / 480 * size.0 + xx as u32) * 4) as usize]
        };
        frames.push([red(-70), red(70)]);
    }
    assert!(frames[0][0] < 90 && frames[0][1] < 90);
    assert!(frames[2][0] > 120 && frames[2][1] < 90);
    assert!(frames[4].iter().all(|&x| x > 120));
    assert!(frames[6].iter().all(|&x| x > 170));
    assert_eq!(frames[6], frames[7]);
    for (name, look) in [
        ("light", Appearance::LIGHT),
        ("original", Appearance::ORIGINAL),
        ("dark", Appearance::DARK),
        ("oled", Appearance::OLED),
    ] {
        engine.settings.appearance = look;
        slot_ui::menu_style::set_oled(look.def().black);
        engine
            .arcade_link
            .prepare(&mut engine.gpu, look.bar_theme());
        assert_eq!(engine.arcade_link.textures.as_ref().unwrap().bar, before);
        engine.link_phase = search(role);
        engine.arcade_link.current = frame(engine.link_phase, 1500);
        let mut list = Vec::new();
        engine.draw_link_panel(&mut list, true);
        engine.gpu.begin_frame();
        engine.gpu.draw_list(&list);
        let data = engine.gpu.read_frame();
        assert_eq!(engine.gpu.gl_error(), 0);
        if look == Appearance::OLED {
            assert_eq!(data[..3], [0, 0, 0]);
        }
        if let Some(dir) = std::env::var_os("SLOT_ARCADE_TEST_FRAMES") {
            let path =
                std::path::PathBuf::from(dir).join(format!("{name}-{}-{}.rgba", size.0, size.1));
            std::fs::write(path, &data).unwrap();
        }
    }
    slot_ui::menu_style::set_oled(original.def().black);
}
