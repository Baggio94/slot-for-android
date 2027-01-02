// A cart open like a book on the RG Rotate's square screen: its front leans,
// and its corner left the glass.
use slot_gfx::{out_w, set_canvas_for_panel};
use slot_ui::{board_layout_body, lid_rest_body, platform_body, Body, Placed, Special, LID_TURN};
use slot_store::Platform;

/// How far left and right the leaning front reaches.
fn reach(lid: Placed) -> (f32, f32) {
    let half = (lid.w * LID_TURN.cos().abs() + lid.h * LID_TURN.sin().abs()) / 2.0;
    let middle = lid.x + lid.w / 2.0;
    (middle - half, middle + half)
}

#[test]
fn an_open_cart_stays_on_the_square_screen() {
    let bodies = || Platform::ALL.into_iter().map(platform_body).chain(Special::ALL.into_iter().map(Body::Special));
    for panel in [(720, 720), (1240, 1080), (960, 640)] {
        set_canvas_for_panel(panel);
        for body in bodies() {
            let (lid, board) = (lid_rest_body(body), board_layout_body(body).rest);
            let (left, right) = reach(lid);
            assert!(left >= 2.0, "{panel:?} {body:?}: its front starts at {left}");
            assert!(board.x + board.w <= out_w() as f32 - 2.0, "{panel:?} {body:?}: {board:?}");
            // Side by side, the front never lies on the board.
            if board.y < lid.y + lid.h { assert!(right < board.x, "{panel:?} {body:?}: {right} over {}", board.x); }
        }
    }
}
