// Interface > Cart Shadow: off draws exactly what it always did; on adds one
// soft shadow per visible cart, all before the carts, following each cart.
use slot_gfx::{Draw, TexId};
use slot_store::{Cart, Platform};
use slot_ui::{DropShadow, Shelf};
use slot_ui::cartridge_shadow::{CastShadow, ShadowKind};

fn shelf(n: usize) -> Shelf {
    Shelf::new(
        (0..n)
            .map(|i| Cart {
                platform: Platform::Gba,
                stem: format!("Game {i}"),
                rom: format!("Games/GBA/Game {i}.gba").into(),
                label: None,
                code: String::new(),
                shell: None,
                battery: false,
                title: format!("GAME {i}"),
            })
            .collect(),
    )
}

fn row(shelf: &Shelf, hidden: Option<&str>, recede: f32) -> Vec<Draw> {
    let mut out = Vec::new();
    shelf.draw_row(hidden, 0.0, recede, 1.0, &mut out);
    out
}

const TEX: TexId = TexId::from_raw(7);
const SHADOW: DropShadow = DropShadow { tex: TEX, pad_x: 0.05, pad_y: 0.08 };

fn lit(n: usize) -> Shelf {
    let mut s = shelf(n);
    s.set_drop_shadow(0.5);
    for i in 0..n {
        s.set_render_shadow(i, ShadowKind::Drop, CastShadow::from_drop(SHADOW, 1.0));
    }
    s
}

fn is_shadow(d: &Draw) -> bool {
    matches!(d, Draw::Tex { tex, .. } if *tex == TEX)
}

#[test]
fn off_changes_nothing_even_with_shadows_built() {
    let mut s = lit(5);
    let on = row(&s, None, 0.0);
    s.set_drop_shadow(0.0);
    let off = row(&s, None, 0.0);
    assert!(!off.iter().any(is_shadow));
    assert_eq!(on[on.iter().filter(|d| is_shadow(d)).count()..], off[..], "only the shadows differ");
}

#[test]
fn a_shape_without_its_shadow_is_asked_for_only_while_on_and_in_view() {
    let mut s = shelf(5);
    s.set_cart_shadow_level(0);
    assert_eq!(s.shadow_kind(), None, "off: nothing is requested");
    s.set_drop_shadow(0.5);
    assert_eq!(s.shadow_kind(), Some(ShadowKind::Drop));
    assert!(s.cast_shadow(0).is_none());
    assert!(!row(&s, None, 0.0).iter().any(is_shadow), "and it draws none until built");
    s.set_render_shadow(0, ShadowKind::Drop, CastShadow::from_drop(SHADOW, 1.0));
    assert!(s.cast_shadow(0).is_some());
}

#[test]
fn one_shadow_per_cart_drawn_in_front_of_the_row() {
    let s = lit(9);
    let mut plain = lit(9);
    plain.set_drop_shadow(0.0);
    let (plain, shadowed) = (row(&plain, None, 0.0), row(&s, None, 0.0));
    let shadows = shadowed.iter().take_while(|d| is_shadow(d)).count();
    let carts = plain.iter().filter(|d| matches!(d, Draw::Rect { .. })).count();
    assert!(carts >= 3, "the middle cart and its neighbours are on screen");
    assert_eq!(shadows, carts, "one for each cart drawn, none for those off screen");
    assert_eq!(shadowed[shadows..], plain[..], "the carts themselves are untouched");
}

#[test]
fn a_hidden_cart_casts_none_and_a_receding_row_fades_its_shadows() {
    let s = lit(5);
    let alpha = |d: &Draw| match d { Draw::Tex { alpha, .. } => *alpha, _ => 0.0 };
    let all = row(&s, None, 0.0);
    let count = |v: &[Draw]| v.iter().filter(|d| is_shadow(d)).count();
    assert_eq!(count(&row(&s, Some("Game 0"), 0.0)), count(&all) - 1);
    assert!(alpha(&row(&s, None, 0.5)[0]) < alpha(&all[0]));
}

#[test]
fn strength_scales_the_shadow_and_zero_is_off() {
    let alpha = |s: &Shelf| match row(s, None, 0.0)[0] { Draw::Tex { alpha, .. } => alpha, _ => 0.0 };
    let mut s = lit(3);
    let soft = alpha(&s);
    s.set_drop_shadow(1.0);
    assert!((alpha(&s) - 2.0 * soft).abs() < 1e-5, "STRONG is twice SOFT here");
    s.set_drop_shadow(0.0);
    assert_eq!(s.shadow_kind(), None);
    assert!(!row(&s, None, 0.0).iter().any(is_shadow));
}

#[test]
fn the_selected_cart_can_hand_its_shadow_to_the_core_picker() {
    let mut s = lit(3);
    assert!(matches!(s.cast_shadow(s.index).unwrap().draw(0.0,0.0,100.0,100.0,1.0),
        Draw::Tex { tex, .. } if tex == TEX));
    s.set_drop_shadow(0.0);
    assert!(s.cast_shadow(s.index).is_none(), "off: the picker keeps its ellipse");
    assert!(shelf(3).cast_shadow(0).is_none());
}

#[test]
fn the_shadow_is_wider_and_lower_than_its_cart_and_centred_on_it() {
    let s = lit(1);
    let out = row(&s, None, 0.0);
    let (Draw::Tex { x: sx, y: sy, w: sw, h: sh, alpha, .. }, Draw::Rect { x, y, w, h, .. }) = (out[0], out[1])
        else { panic!("shadow then cart, got {out:?}") };
    assert!((sw - w * 1.1).abs() < 0.01 && sx < x, "past the cart on both sides");
    assert!(sy + sh > y + h, "and its bottom falls below the cart's");
    assert!(((sy + sh) - (y + h)) > (y - sy), "dropped: more shadow below than above");
    assert!((sx + sw / 2.0 - (x + w / 2.0)).abs() < 0.01, "centred");
    assert!(alpha > 0.0 && alpha < 0.6, "a soft shadow, not a second cart");
}

#[test]
fn a_cart_away_from_the_shelf_keeps_a_fading_shadow_that_falls_further() {
    let s = lit(3);
    let at = |shown: f32, alpha: f32| {
        let mut out = Vec::new();
        s.draw_selected_shadow([100.0, 50.0, 200.0, 120.0], shown, alpha, &mut out);
        out
    };
    let parts = |d: &Draw| match d { Draw::Tex { y, h, alpha, .. } => (*y + *h, *alpha), _ => panic!("{d:?}") };
    let (full, half) = (at(1.0, 1.0), at(0.5, 1.0));
    assert_eq!((full.len(), half.len()), (1, 1));
    let ((full_bottom, full_alpha), (half_bottom, half_alpha)) = (parts(&full[0]), parts(&half[0]));
    assert!((half_alpha - full_alpha / 2.0).abs() < 1e-5, "half the shadow shows");
    assert!(half_bottom > full_bottom, "and it falls further, as the cart rises");
    assert!((parts(&at(1.0, 0.5)[0]).1 - full_alpha / 2.0).abs() < 1e-5, "a grey cart's alpha counts too");
    assert!(at(0.0, 1.0).is_empty(), "none at the end of the fade");
    let mut off = lit(3);
    off.set_drop_shadow(0.0);
    let mut out = Vec::new();
    off.draw_selected_shadow([0.0, 0.0, 10.0, 10.0], 1.0, 1.0, &mut out);
    assert!(out.is_empty(), "and none when Cart Shadow is off");
}

#[test]
fn levels_select_exactly_one_shadow_and_keep_the_original_medium_and_strong() {
    let mut shelf = lit(1);
    shelf.set_face(0, TexId::from_raw(8));
    shelf.set_render_shadow(0, ShadowKind::Drop, CastShadow::from_drop(SHADOW, 1.0));
    shelf.set_cast_shadow(0, slot_ui::cartridge_shadow::CastShadow::from_drop(
        DropShadow { tex: TexId::from_raw(9), pad_x: 0.05, pad_y: 0.08 }, 0.53));
    let active = |s: &Shelf| s.cast_shadow(0).map(|shadow| match shadow.draw(0.0,0.0,100.0,100.0,1.0) {
        Draw::Tex { tex, alpha, .. } => (tex, alpha), _ => panic!("shadow quad") });
    for (level, expected) in [(0,None),(1,Some((TexId::from_raw(9),0.53))),
                             (2,Some((TEX,0.75))),(3,Some((TEX,1.0))),
                             (1,Some((TexId::from_raw(9),0.53))),(0,None)] {
        shelf.set_cart_shadow_level(level);
        assert_eq!(active(&shelf), expected);
        let count = row(&shelf,None,0.0).iter().filter(|d| matches!(d, Draw::Tex{tex,..} if *tex == TEX || *tex == TexId::from_raw(9))).count();
        assert_eq!(count, usize::from(level != 0));
    }
}

#[test]
fn game_boy_neighbours_do_not_draw_a_second_silhouette_during_picker_recession() {
    use slot_store::{Outline,ShellChoice,ShellFinish};
    for finish in [ShellFinish::Solid,ShellFinish::Clear] {
        let mut carts=shelf(5).carts;
        for cart in &mut carts {
            cart.platform=Platform::Gb;
            cart.shell=Some(ShellChoice{outline:Outline::Notched,colour:[91,162,191],finish});
        }
        let mut s=Shelf::new(carts);
        let backing=TexId::from_raw(20);
        s.set_gb_shadow(slot_ui::GbShell::Notched,backing);
        s.set_faces(vec![TexId::from_raw(21);5]);
        s.set_cart_shadow_level(0);
        let drawn=row(&s,None,0.26);
        assert!(drawn.iter().any(|d|matches!(d,Draw::Tex{tex,..} if *tex==TexId::from_raw(21))));
        assert!(!drawn.iter().any(|d|matches!(d,Draw::Tex{tex,..} if *tex==backing)),
            "a ready GB face must fade without a second contour");
    }
}


#[test]
fn shelf_morph_uses_exact_row_geometry_and_owns_face_and_shadow() {
    let mut s=lit(5);
    let faces:Vec<_>=(0..5).map(|i|TexId::from_raw(30+i)).collect();
    s.set_faces(faces.clone());
    // Replacing a face invalidates its shadow, as in production. Attach
    // the test shadows after uploading the faces, not before.
    for i in 0..faces.len() {
        s.set_render_shadow(i, ShadowKind::Drop, CastShadow::from_drop(SHADOW, 1.0));
    }
    s.select(2);
    for position in [0.0,0.23,0.77] {
        s.scroll=s.scroll_target()+position;
        let poses=s.transition_poses();
        let all=row(&s,None,0.0);
        let (_,i,[x,y,w,h])=poses.iter().find(|(slot,_,_)|*slot==0).copied().unwrap();
        let expected=Draw::Tex{x,y,w,h,tex:faces[i],alpha:1.0};
        assert!(all.contains(&expected),"morph must begin at the real carousel rectangle");
        let mut rest=Vec::new();
        s.draw_row_except(&[0],1.0,&mut rest);
        assert!(!rest.contains(&expected));
        assert_eq!(all.iter().filter(|d|is_shadow(d)).count(),rest.iter().filter(|d|is_shadow(d)).count()+1);
    }
}
