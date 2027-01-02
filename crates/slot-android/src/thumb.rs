use slot_retro::{GBA_H, GBA_W};

pub fn png(xrgb8888: &[u8]) -> Option<Vec<u8>> {
    let n = (GBA_W * GBA_H) as usize;
    if xrgb8888.len() < n * 4 {
        return None;
    }
    let mut rgb = Vec::with_capacity(n * 3);
    for px in xrgb8888[..n * 4].chunks_exact(4) {
        rgb.extend_from_slice(&[px[2], px[1], px[0]]);
    }
    encode(&rgb, (GBA_W, GBA_H))
}

/// The picture of any other frame: twice a GBA's, so that it holds every
/// line a home console shows.
const WIDE: (u32, u32) = (2 * GBA_W, 2 * GBA_H);

/// A frame of any size in a 3:2 picture: it keeps its display aspect, black
/// bars fill the rest. Every one of its lines counts: picked one by one in
/// 160, a Super Nintendo title lost a third of them and its letters were cut
/// (2027-01-01).
pub fn png_fit(xrgb8888: &[u8], (w, h): (u32, u32), aspect: f32) -> Option<Vec<u8>> {
    if (w, h) == (GBA_W, GBA_H) && aspect <= 0.0 {
        return png(xrgb8888);
    }
    if w == 0 || h == 0 || xrgb8888.len() < (w * h * 4) as usize {
        return None;
    }
    let aspect = if aspect > 0.0 { aspect } else { w as f32 / h as f32 };
    let (tw, th) = (WIDE.0 as f32, WIDE.1 as f32);
    let (pw, ph) = if aspect > tw / th { (tw, tw / aspect) } else { (th * aspect, th) };
    let (pw, ph) = ((pw.round() as u32).clamp(1, WIDE.0), (ph.round() as u32).clamp(1, WIDE.1));
    let (x0, y0) = ((WIDE.0 - pw) / 2, (WIDE.1 - ph) / 2);
    let mut opaque = xrgb8888[..(w * h * 4) as usize].to_vec();
    opaque.chunks_exact_mut(4).for_each(|px| px[3] = 255);
    let picture = crate::custom_overlay::resize(&opaque, (w, h), (pw, ph));
    let mut rgb = vec![0u8; (WIDE.0 * WIDE.1 * 3) as usize];
    for (y, row) in picture.chunks_exact((pw * 4) as usize).enumerate() {
        let at = (((y0 as usize + y) * WIDE.0 as usize) + x0 as usize) * 3;
        for (to, px) in rgb[at..at + (pw * 3) as usize].chunks_exact_mut(3).zip(row.chunks_exact(4)) {
            to.copy_from_slice(&[px[2], px[1], px[0]]);
        }
    }
    encode(&rgb, WIDE)
}

/// Where such a picture goes for the game in it to be at `game` (x, y, w, h):
/// its black bars around.
pub fn over_game([x, y, w, h]: [f32; 4], aspect: f32) -> [f32; 4] {
    let own = aspect * GBA_H as f32 / GBA_W as f32;
    let (across, down) = if own > 1.0 { (1.0, 1.0 / own) } else { (own, 1.0) };
    let (pw, ph) = (w / across, h / down);
    [x - (pw - w) / 2.0, y - (ph - h) / 2.0, pw, ph]
}

fn encode(rgb: &[u8], (w, h): (u32, u32)) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().ok()?;
    writer.write_image_data(rgb).ok()?;
    writer.finish().ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixels(png: Vec<u8>) -> (Vec<u8>, usize) {
        let mut reader = png::Decoder::new(std::io::Cursor::new(png)).read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf).unwrap();
        (buf, info.width as usize)
    }

    #[test]
    fn home_frame_fits_the_thumbnail_with_bars() {
        let frame = vec![255u8; 256 * 224 * 4];
        let (buf, w) = pixels(png_fit(&frame, (256, 224), 4.0 / 3.0).unwrap());
        // 4:3 in 3:2: 427 columns of 480 lit, black bars left and right.
        assert_eq!(&buf[0..3], &[0, 0, 0]);
        let mid = (160 * w + 240) * 3;
        assert_eq!(&buf[mid..mid + 3], &[255, 255, 255]);
    }

    #[test]
    fn a_states_picture_shows_the_game_at_its_own_place_and_size() {
        // 4:3 over the whole of a square screen, then a wide picture.
        for (game, aspect) in [([0.0, 0.0, 720.0, 720.0], 4.0 / 3.0), ([0.0, 90.0, 960.0, 540.0], 16.0 / 9.0)] {
            let [x, y, w, h] = over_game(game, aspect);
            let (across, down) = ((aspect / 1.5).min(1.0), (1.5 / aspect).min(1.0));
            let shown = [x + w * (1.0 - across) / 2.0, y + h * (1.0 - down) / 2.0, w * across, h * down];
            for (a, b) in shown.into_iter().zip(game) { assert!((a - b).abs() < 0.01, "{shown:?} {game:?}"); }
        }
        assert_eq!(over_game([1.0, 2.0, 240.0, 160.0], 1.5), [1.0, 2.0, 240.0, 160.0]);
    }

    /// ActRaiser's "START" had its top bars missing on the States page.
    #[test]
    fn a_states_picture_keeps_every_line_of_the_games_letters() {
        for lit in (0..224usize).step_by(5) {
            let mut frame = vec![0u8; 256 * 224 * 4];
            frame[lit * 256 * 4..(lit + 1) * 256 * 4].fill(255);
            let (buf, w) = pixels(png_fit(&frame, (256, 224), 4.0 / 3.0).unwrap());
            let light: u32 = (0..buf.len() / 3 / w).map(|y| u32::from(buf[(y * w + w / 2) * 3])).sum();
            assert!(light > 300, "line {lit} of 224: {light}");
        }
    }
}
