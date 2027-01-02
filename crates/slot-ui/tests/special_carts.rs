//! The Game Boy family's bigger carts: which games wear them, how they stand
//! on the shelf and go in the slot.
use std::path::PathBuf;

use slot_store::gb::Header;
use slot_store::{Cart, Core, Outline, Platform, ShellChoice, ShellFinish};
use slot_ui::{cart_backing, board_face, board_face_three, board_layout_body, board_toward, body_box, body_chip_face, body_of, body_seated_box, cart_box_for, cart_face, cart_face_with_material, gb_outline_from_header,
    label_rect, lid_rest_body, melt_above_bar, Placed, three_chips, seated_reach, shelf_box_for, shelf_cart_body, Body, CartFace, Draw, SlotChrome, Special};

fn gba(code: &str, shell: Option<ShellChoice>) -> Cart {
    Cart { platform: Platform::Gba, stem: "Test".into(), title: "Test".into(), code: code.into(),
        rom: PathBuf::from("content://roms/test.gba"), label: None, shell, battery: false }
}

fn gb(outline: Outline, colour: [u8; 3], finish: ShellFinish) -> Cart {
    Cart { platform: Platform::Gb, stem: "Test".into(), title: "Test".into(), code: String::new(),
        rom: PathBuf::from("content://roms/test.gb"), label: None,
        shell: Some(ShellChoice { outline, colour, finish }), battery: true }
}

fn worn(m: Special, colour: [u8; 3], finish: ShellFinish) -> Cart {
    let shell = ShellChoice { outline: m.outline(), colour, finish };
    if m.base() == Body::Gba { gba("AAAE", Some(shell)) } else { gb(m.outline(), colour, finish) }
}

fn header(code: &str, cgb: u8, mapper: Option<u8>) -> Header {
    Header { title: String::new(), code: code.into(), cgb, japan: false, mapper }
}

#[test]
fn the_games_that_came_in_a_bigger_cart_wear_it() {
    for (code, special) in [
        ("V49E", Special::GbaRumble), ("V49J", Special::GbaRumbleJp),
        ("RZWE", Special::GbaGyro), ("RZWJ", Special::GbaGyroJp),
        ("U3IE", Special::GbaSolar), ("U32J", Special::GbaSolar), ("U33J", Special::GbaSolar),
        ("KYGE", Special::GbaTilt), ("KYGJ", Special::GbaTilt), ("KHPJ", Special::GbaTilt),
    ] {
        assert_eq!(body_of(&gba(code, None)), Body::Special(special), "{code}");
    }
    // WarioWare, Inc. and Pinball Ruby & Sapphire came in the usual cart.
    for code in ["AZWE", "BPPE", "AMTE", ""] {
        assert_eq!(body_of(&gba(code, None)), Body::Gba, "{code}");
    }
    assert_eq!(gb_outline_from_header(&header("VPHE", 0x80, Some(0x1e))), Outline::GbRumble);
    assert_eq!(gb_outline_from_header(&header("VPHP", 0x80, None)), Outline::GbRumble, "an index from before 3.5.0");
    assert_eq!(gb_outline_from_header(&header("", 0, Some(0xfc))), Outline::GbCamera);
    // Kirby Tilt 'n' Tumble's mapper is no bigger cart, nor any other's.
    assert_eq!(gb_outline_from_header(&header("KTNE", 0xc0, Some(0x22))), Outline::Rounded);
    assert_eq!(gb_outline_from_header(&header("AAUE", 0x80, Some(0x10))), Outline::Notched);
}

#[test]
fn the_players_own_shape_wins_and_a_colour_alone_keeps_the_games() {
    let choice = |outline| Some(ShellChoice { outline, colour: [1, 2, 3], finish: ShellFinish::Solid });
    assert_eq!(body_of(&gba("V49E", choice(Outline::Auto))), Body::Special(Special::GbaRumble));
    assert_eq!(body_of(&gba("V49E", choice(Outline::Gba))), Body::Gba);
    assert_eq!(body_of(&gba("AMTE", choice(Outline::GbaSolar))), Body::Special(Special::GbaSolar));
    // Another system's shape changes nothing.
    assert_eq!(body_of(&gba("AMTE", choice(Outline::GbCamera))), Body::Gba);
}

#[test]
fn a_bigger_cart_goes_in_the_slot_as_any_cart_of_its_system() {
    for m in Special::ALL {
        let (body, base) = (Body::Special(m), m.base());
        assert_eq!(seated_reach(body), body_seated_box(base).1, "{m:?} goes in as deep");
        let ((_, h), (_, usual)) = (body_seated_box(body), body_seated_box(base));
        assert!(h > usual, "{m:?} stands out above it");
        // Nothing sticks out of the top of the screen: the usual cart's top
        // is 428 down.
        assert!(h - usual < 428, "{m:?}");
    }
}

#[test]
fn a_bigger_cart_stands_whole_on_its_shelf() {
    for m in Special::ALL {
        let cart = worn(m, [80, 80, 80], ShellFinish::Solid);
        let (w, h) = shelf_box_for(&cart);
        let usual = body_box(m.base());
        let foot = slot_ui::foot_y(usual.1 as f32);
        assert!(foot - h >= 27.9, "{m:?} top at {}", foot - h);
        assert!(w <= usual.0 as f32 * 1.08, "{m:?} is {w} wide");
        let (bw, bh) = cart_box_for(&cart);
        assert!((w / h - bw as f32 / bh as f32).abs() < 0.01, "{m:?} keeps its shape");
    }
}

fn at(face: &CartFace, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * face.w + x) * 4) as usize;
    face.rgba[i..i + 4].try_into().unwrap()
}

#[test]
fn a_label_fills_its_well_and_never_hides_the_round_corners() {
    for m in Special::ALL {
        let cart = worn(m, [40, 160, 60], ShellFinish::Solid);
        let (lx, ly, lw, lh) = label_rect(&cart);
        let red = [255u8, 0, 0, 255].repeat((lw * lh) as usize);
        let face = cart_face_with_material(&cart, Some(red));
        let mid = at(&face, lx + lw / 2, ly + lh / 2);
        assert!(mid[0] > 200 && mid[1] < 60, "{m:?} label {mid:?}");
        let corner = at(&face, lx, ly);
        assert!(corner[1] > corner[0], "{m:?} corner stays plastic: {corner:?}");
    }
}

#[test]
fn every_finish_keeps_the_carts_outline() {
    for m in Special::ALL {
        let solid = cart_face(&worn(m, [90, 90, 160], ShellFinish::Solid));
        for finish in [ShellFinish::Clear, ShellFinish::Glitter, ShellFinish::SolidGlitter, ShellFinish::ClearGlitter] {
            let face = cart_face_with_material(&worn(m, [90, 90, 160], finish), None);
            assert_eq!((face.w, face.h), m.size());
            for (a, b) in face.rgba.chunks_exact(4).zip(solid.rgba.chunks_exact(4)) {
                assert!(b[3] != 0 || a[3] == 0, "{m:?} {finish:?} paints outside its outline");
            }
        }
    }
}

fn seated(cart: &Cart) -> Vec<Draw> {
    let mut out = Vec::new();
    SlotChrome { cart, face: None, rest: 200.0, scale: 1.0, seat: 1.0, alert: None, dim: 0.0,
        screen: 0.0, game: false, over: true, slot_faces: None }.draw(&mut out);
    out
}

/// Every cart rectangle: top, height, alpha.
fn cart_parts(draws: &[Draw], w: f32) -> Vec<(f32, f32, f32)> {
    draws.iter().filter_map(|d| match d {
        Draw::Rect { y, w: dw, h, colour, .. } if (dw - w).abs() < 0.01 => Some((*y, *h, colour[3])),
        _ => None,
    }).collect()
}

#[test]
fn over_the_screen_menu_a_bigger_cart_melts_away_above_the_slot() {
    const BAR: f32 = 422.0;
    for m in Special::ALL {
        let cart = worn(m, [80, 80, 80], ShellFinish::Solid);
        let (w, h) = body_seated_box(Body::Special(m));
        let mut draws = seated(&cart);
        melt_above_bar(&cart, 1.0, &mut draws, 0);
        let parts = cart_parts(&draws, w as f32);
        let total: f32 = parts.iter().map(|p| p.1).sum();
        assert!((total - h as f32).abs() < 0.1, "{m:?}: no part is missing or drawn twice");
        for pair in parts.windows(2) {
            assert!((pair[0].0 + pair[0].1 - pair[1].0).abs() < 0.01 && pair[0].2 <= pair[1].2, "{m:?} {pair:?}");
        }
        assert!(parts[0].2 < 0.1, "{m:?} its top is gone");
        let (y, _, alpha) = *parts.last().unwrap();
        assert_eq!((y, alpha), (BAR, 1.0), "{m:?} is whole in the slot");
        // As the menu leaves, what stands above the bar leaves with it.
        let mut gone = seated(&cart);
        melt_above_bar(&cart, 0.0, &mut gone, 0);
        assert!(cart_parts(&gone, w as f32).iter().all(|p| p.0 >= BAR || p.2 == 0.0), "{m:?}");
    }
}

/// The board's coverage and its lid's, both at the cart's size.
fn opened(cart: &Cart, three: bool) -> (CartFace, CartFace) {
    (if three { board_face_three(cart) } else { board_face(cart) }, cart_face(cart))
}

#[test]
fn an_opened_bigger_cart_keeps_the_shape_of_its_lid() {
    for m in Special::ALL {
        let cart = worn(m, [90, 90, 90], ShellFinish::Solid);
        let body = body_of(&cart);
        let (board, lid) = opened(&cart, false);
        assert_eq!((board.w, board.h), (lid.w, lid.h), "{m:?}");
        assert_eq!(board_layout_body(body).native, (board.w as f32, board.h as f32), "{m:?}");
        let apart = (0..lid.rgba.len() / 4)
            .filter(|i| (board.rgba[i * 4 + 3] > 128) != (lid.rgba[i * 4 + 3] > 128)).count();
        assert!(apart * 200 < lid.rgba.len() / 4, "{m:?}: {apart} pixels of its back are not its lid's");
        // The two halves lie over each other as it opens, and never touch once open.
        let shut = shelf_cart_body(body, 100.0, 1.0);
        assert_eq!(board_toward(shut, board_layout_body(body).rest, 0.0), shut, "{m:?}");
        let (lid, board) = (lid_rest_body(body), board_layout_body(body).rest);
        assert!(lid.x + lid.w < board.x || lid.y + lid.h < board.y, "{m:?}: {lid:?} over {board:?}");
        // Above the keys' legends (386).
        assert!(board.y + board.h < 380.0 && lid.y > 0.0, "{m:?}");
    }
}

#[test]
fn an_opened_bigger_cart_seats_every_core_inside_its_board() {
    for m in Special::ALL {
        let cart = worn(m, [90, 90, 90], ShellFinish::Solid);
        let layout = board_layout_body(body_of(&cart));
        let three = three_chips(&cart).expect("PokeDaisy plays its system");
        let board = Placed { x: 0.0, y: 0.0, w: layout.native.0, h: layout.native.1 };
        let two = [0, 1].map(|i| layout.at(board, layout.chip_u[i], layout.chip_v));
        let more = three.chip.map(|(u, v)| layout.at(board, u, v));
        for (seats, (w, h), on_three) in [(&two[..], layout.chip, false), (&more[..], three.size, true)] {
            let chip = body_chip_face(body_of(&cart), Some(Core::Mgba));
            assert_eq!((chip.w, chip.h), (w as u32 + 4, h as u32 + 4), "{m:?}");
            let (face, _) = opened(&cart, on_three);
            for (i, &(x, y)) in seats.iter().enumerate() {
                for (cx, cy) in [(x, y), (x + w, y), (x, y + h), (x + w, y + h)] {
                    let [r, g, b, a] = at(&face, cx as u32, cy as u32);
                    assert!(a == 255 && g > r && g > b, "{m:?} seat {i}: {cx},{cy} is off the green board");
                }
                for &(x2, y2) in &seats[i + 1..] {
                    assert!((x - x2).abs() >= w || (y - y2).abs() >= h, "{m:?}: two chips on one seat");
                }
            }
        }
    }
}

/// The colour most of a face is.
fn main_colour(face: &CartFace) -> [u8; 4] {
    let mut count = std::collections::HashMap::new();
    for p in face.rgba.chunks_exact(4).filter(|p| p[3] == 255) {
        *count.entry(<[u8; 4]>::try_from(p).unwrap()).or_insert(0) += 1;
    }
    count.into_iter().max_by_key(|(_, n)| *n).unwrap().0
}

#[test]
fn a_bigger_cart_opens_on_the_green_of_every_other_board() {
    let green = main_colour(&board_face(&gb(Outline::Rounded, [80, 80, 80], ShellFinish::Solid)));
    assert_eq!(main_colour(&board_face(&gba("AMTE", None))), green);
    for m in Special::ALL {
        let cart = worn(m, [90, 90, 90], ShellFinish::Solid);
        assert_eq!(main_colour(&board_face(&cart)), green, "{m:?}");
        assert_eq!(main_colour(&board_face_three(&cart)), green, "{m:?} with three chips");
    }
}

#[test]
fn a_clear_bigger_cart_shows_its_own_board_with_a_chip_on_it() {
    for m in Special::ALL {
        let cart = worn(m, [90, 90, 90], ShellFinish::Clear);
        let (shelf, open) = (cart_backing(&cart), board_face(&worn(m, [90, 90, 90], ShellFinish::Solid)));
        assert_eq!((shelf.w, shelf.h), m.size());
        let layout = board_layout_body(body_of(&cart));
        let whole = Placed { x: 0.0, y: 0.0, w: layout.native.0, h: layout.native.1 };
        let [first, second] = [0, 1].map(|i| layout.at(whole, layout.chip_u[i], layout.chip_v));
        let middle = |(x, y): (f32, f32)| ((x + layout.chip.0 / 2.0) as u32, (y + layout.chip.1 / 4.0) as u32);
        let (x, y) = middle(first);
        assert_eq!(at(&shelf, x, y), [0x1a, 0x1a, 0x1a, 255], "{m:?}: its chip");
        let (x, y) = middle(second);
        assert_eq!(at(&shelf, x, y), at(&open, x, y), "{m:?}: the free seat");
    }
}

#[test]
fn a_usual_cart_over_the_screen_menu_is_left_as_it_was() {
    for cart in [gba("AMTE", None), gb(Outline::Notched, [80, 80, 80], ShellFinish::Solid)] {
        let before = seated(&cart);
        let mut after = before.clone();
        melt_above_bar(&cart, 0.5, &mut after, 0);
        assert_eq!(before, after);
    }
}

fn picture(w: u32, h: u32, at: impl Fn(u32, u32) -> [u8; 4]) -> (Vec<u8>, u32, u32) {
    ((0..w * h).flat_map(|i| at(i % w, i / w)).collect(), w, h)
}

/// A square label on Pinball's strip: the game's strip when there is one,
/// its logo on the label's colours when there isn't, else the whole label.
#[test]
fn a_square_label_on_the_rumble_cart_becomes_a_strip() {
    let cart = worn(Special::GbRumble, [40, 40, 40], ShellFinish::Solid);
    let (w, h) = slot_ui::label_size(&cart);
    let at = |art: &[u8], x: u32, y: u32| -> [u8; 4] { art[((y * w + x) * 4) as usize..][..4].try_into().unwrap() };
    let square = picture(220, 195, |x, _| if x < 110 { [200, 40, 40, 255] } else { [40, 40, 200, 255] });
    let strip = picture(600, 236, |_, _| [20, 200, 20, 255]);
    let art = slot_ui::label_art_with_beside(&cart, &square.0, square.1, square.2, Some(&strip)).unwrap();
    assert!(at(&art, 3, 3)[1] > 190 && at(&art, w / 2, h / 2)[1] > 190, "the strip fills the well");
    // A logo with see-through sides.
    let logo = picture(400, 160, |x, y| if (40..360).contains(&x) && (20..140).contains(&y) { [250, 250, 250, 255] } else { [0; 4] });
    let art = slot_ui::label_art_with_beside(&cart, &square.0, square.1, square.2, Some(&logo)).unwrap();
    assert!(at(&art, w / 2, h / 2)[0] > 240, "the logo is in the middle");
    let (left, right) = (at(&art, 3, h / 2), at(&art, w - 4, h / 2));
    assert!(left[0] > left[2] && left[0] < 160 && right[2] > right[0] && right[2] < 160, "on the label's colours, darker: {left:?} {right:?}");
    let art = slot_ui::label_art_from_rgba(&cart, &square.0, square.1, square.2).unwrap();
    assert!(at(&art, w / 2 - 20, h / 2)[0] > 190 && at(&art, w / 2 + 20, h / 2)[2] > 190, "the label whole");
    assert!(art.chunks_exact(4).all(|p| p[3] == 255));
}

#[test]
fn the_strip_goes_with_the_label_it_was_made_for_only() {
    let dir = tempfile::tempdir().unwrap();
    let (labels, strips) = (dir.path().join("Labels"), dir.path().join("Strips"));
    std::fs::create_dir_all(&labels).unwrap();
    std::fs::create_dir_all(&strips).unwrap();
    let label = labels.join("00ff.png");
    std::fs::write(&label, [0u8; 40]).unwrap();
    std::fs::write(strips.join("00ff-40.png"), b"png").unwrap();
    assert_eq!(slot_ui::beside_label(&label), Some(strips.join("00ff-40.png")));
    // The player's own label since.
    std::fs::write(&label, [0u8; 52]).unwrap();
    assert_eq!(slot_ui::beside_label(&label), None);
}

/// `SCRATCH_CARTS=<dir>`: each bigger cart's face as a PNG, to look at.
#[test]
fn faces_to_look_at() {
    let Ok(dir) = std::env::var("SCRATCH_CARTS") else { return };
    let label = std::env::var("SCRATCH_LABEL").ok().map(PathBuf::from);
    slot_ui::density::with_scale(2.0, || for m in Special::ALL {
        for (name, finish) in [("solid", ShellFinish::Solid), ("clear", ShellFinish::Clear)] {
            let colour = match m {
                Special::GbRumble => [0xe2, 0xb4, 0x13],
                Special::GbCamera => [0x29, 0x2c, 0x39],
                Special::GbaGyro => [0x5f, 0x62, 0x64],
                Special::GbaSolar => [0xd9, 0xdb, 0xd8],
                Special::GbaTilt => [0x2f, 0x8f, 0x4e],
                Special::GbaGyroJp => [0xec, 0xee, 0xe8],
                _ => [0xa9, 0x51, 0x3b],
            };
            let mut cart = worn(m, colour, finish);
            cart.label = label.clone();
            let face = cart_face_with_material(&cart, None);
            let file = std::fs::File::create(format!("{dir}/{m:?}-{name}.png")).unwrap();
            let mut enc = png::Encoder::new(file, face.w * 2, face.h * 2);
            enc.set_color(png::ColorType::Rgba);
            enc.write_header().unwrap().write_image_data(&face.rgba).unwrap();
        }
    });
}

/// An AAA cell is 44.5 mm long and the cart 57 mm wide: the bay's door has to
/// be wider than the cell drawn on the board behind it.
#[test]
fn the_rumble_carts_battery_fits_through_its_door() {
    let cart = worn(Special::GbRumble, [128, 128, 128], ShellFinish::Solid);
    let face = cart_face_with_material(&cart, None);
    let grey = |x: u32| (165..190).map(|y| at(&face, x, y)[1] as f32).sum::<f32>() / 25.0;
    // The door's sides are grooves, darker than the plastic around them.
    let groove = |xs: std::ops::Range<u32>| xs.max_by(|&a, &b| {
        let deep = |x: u32| (grey(x - 4) + grey(x + 4)) / 2.0 - grey(x);
        deep(a).total_cmp(&deep(b))
    }).unwrap();
    let (left, right) = (groove(24..150), groove(162..288));
    // The cell's black sleeve and its yellow end, on the board.
    let board = board_face(&cart);
    let sleeve = |x: u32| {
        let [r, g, b, _] = at(&board, x, 175);
        (r > 200 && b < 90) || (r < 40 && g < 40 && b < 40)
    };
    let middle = board.w / 2;
    let first = (0..middle).rev().take_while(|&x| sleeve(x)).last().unwrap();
    let last = (middle..board.w).take_while(|&x| sleeve(x)).last().unwrap();
    assert!(last - first > 180, "the cell is {first}..{last}");
    assert!(left < first && right > last, "the door {left}..{right}, the cell {first}..{last}");
}

#[test]
fn a_bigger_carts_board_keeps_most_of_its_size_as_it_opens() {
    for m in Special::ALL {
        let body = Body::Special(m);
        let (on_shelf, _) = shelf_box_for(&worn(m, [90, 90, 90], ShellFinish::Solid));
        let open = board_layout_body(body).rest;
        assert!(open.w > on_shelf * 0.77, "{m:?}: {on_shelf} wide on the shelf, {} open", open.w);
    }
}

#[test]
fn wario_twisted_opens_like_a_book_on_the_square_screen_too() {
    for m in [Special::GbaGyro, Special::GbaGyroJp] {
        let (lid, board) = (lid_rest_body(Body::Special(m)), board_layout_body(Body::Special(m)).rest);
        assert!(lid.x + lid.w < board.x, "{m:?}: its front rests beside its board");
        assert!(board.x + board.w - lid.x <= 460.0, "{m:?} fits 480 wide");
    }
    // The wide ones keep opening upward, as every Game Boy Advance cart.
    for m in [Special::GbaRumble, Special::GbaSolar, Special::GbaTilt] {
        let (lid, board) = (lid_rest_body(Body::Special(m)), board_layout_body(Body::Special(m)).rest);
        assert!(lid.y + lid.h < board.y, "{m:?}: its front rests above its board");
    }
}

#[test]
fn a_bigger_cart_goes_in_the_slot_and_opens_from_where_it_stands() {
    let face = slot_ui::TexId::from_raw(3);
    for m in Special::ALL {
        let cart = worn(m, [90, 90, 90], ShellFinish::Solid);
        let shelf = slot_ui::Shelf::new(vec![cart.clone(), cart.clone(), cart.clone()]);
        let (x, y, w, h) = shelf.selected_rect().unwrap();
        let (rest, scale) = shelf.selected_at();
        // Its front as the core picker starts to lift it.
        let opens = shelf_cart_body(Body::Special(m), rest, scale);
        // And the cart as it starts to go down.
        let mut out = Vec::new();
        SlotChrome { cart: &cart, face: Some(face), rest, scale, seat: 0.0, alert: None, dim: 0.0,
            screen: 0.0, game: false, over: true, slot_faces: None }.draw(&mut out);
        let goes = out.iter().find_map(|draw| match *draw {
            Draw::Tex { x, y, w, h, tex, .. } if tex == face => Some([x, y, w, h]),
            _ => None,
        }).expect("the cart is drawn");
        for (what, seen) in [("opens", [opens.x, opens.y, opens.w, opens.h]), ("goes in", goes)] {
            for (a, b) in seen.into_iter().zip([x, y, w, h]) {
                assert!((a - b).abs() < 0.01, "{m:?} {what} at {seen:?}, the shelf has it at {:?}", [x, y, w, h]);
            }
        }
    }
}
