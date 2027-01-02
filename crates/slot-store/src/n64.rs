//! Nintendo 64 dumps come in three byte orders: big-endian .z64 (the
//! console's own, No-Intro's), byte-swapped .v64 and little-endian .n64.
//! Their first word tells which.

/// The cart's first word in each order.
const Z64: [u8; 4] = [0x80, 0x37, 0x12, 0x40];
const V64: [u8; 4] = [0x37, 0x80, 0x40, 0x12];
const N64: [u8; 4] = [0x40, 0x12, 0x37, 0x80];

/// The dump in the console's big-endian order, as No-Intro checksums it:
/// None when it already is (or is no N64 dump).
pub fn to_z64(rom: &[u8]) -> Option<Vec<u8>> {
    let head: [u8; 4] = rom.get(..4)?.try_into().ok()?;
    let mut out = rom.to_vec();
    match head {
        V64 => out.chunks_exact_mut(2).for_each(|w| w.swap(0, 1)),
        N64 => out.chunks_exact_mut(4).for_each(|w| w.reverse()),
        _ => return None,
    }
    Some(out)
}

/// Whether a dump is in the console's own order.
pub fn is_z64(rom: &[u8]) -> bool {
    rom.starts_with(&Z64)
}

/// The cart header's key, as N64 cheat lists name a game: its two
/// checksums and its country byte, "3E5055B6-2E92DA52-45". `head` is the
/// dump's first 64 bytes or more, in any of the three orders.
pub fn header_key(head: &[u8]) -> Option<String> {
    let head = head.get(..0x40)?;
    let head = if is_z64(head) {
        head.to_vec()
    } else {
        to_z64(head)?
    };
    let word = |at: usize| u32::from_be_bytes(head[at..at + 4].try_into().unwrap());
    Some(format!(
        "{:08X}-{:08X}-{:02X}",
        word(0x10),
        word(0x14),
        head[0x3E]
    ))
}

const SIXTY_FPS: &str = include_str!("../data/n64_60fps.tsv");
const WIDESCREEN: &str = include_str!("../data/n64_widescreen.tsv");
/// RetroArch's codes for games Joey64's list doesn't have.
const WIDESCREEN_RETROARCH: &str = include_str!("../data/n64_widescreen_retroarch.tsv");
/// Codes slot. carried over to another version of their game, or put right.
const WIDESCREEN_SLOT: &str = include_str!("../data/n64_widescreen_slot.tsv");

/// A game's line in one of the code tables (key, name, code): its code.
fn code_in(table: &'static str, key: &str) -> Option<&'static str> {
    table
        .lines()
        .filter(|line| !line.starts_with('#'))
        .find_map(|line| {
            let mut parts = line.split('\t');
            (parts.next()? == key).then(|| parts.nth(1)).flatten()
        })
}

/// The words of its memory by which a game leaves out the scenery past a 4:3
/// picture's sides, when it does, as the cores take them (a code of words,
/// their patch "scenery at the sides"): each one's place with the game's own
/// value, then with the wide one's.
pub fn scenery_code(head: &[u8]) -> Option<String> {
    let key = header_key(head)?;
    let words = code_in(SCENERY, key.get(..17)?)?;
    let mut code = String::from("5C000000 0");
    for word in words.split('+') {
        let mut parts = word.split(':');
        let (at, own, wide) = (parts.next()?, parts.next()?, parts.next()?);
        code += &format!("+{at} {own}+{at} {wide}");
    }
    Some(code)
}

/// The game's 60 fps code (one of those Joey64 checked in play: the game
/// keeps its speed, GameShark lines joined by +), when it has one: Settings > Systems > Nintendo 64 > 60 FPS turns it on.
pub fn sixty_fps_code(head: &[u8]) -> Option<&'static str> {
    code_in(SIXTY_FPS, &header_key(head)?)
}

/// The paks a game uses, and the one the Pak row's AUTO puts in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paks {
    pub controller: bool,
    pub rumble: bool,
    /// AUTO: the Rumble Pak, the game's saves being in its cart.
    pub rumble_first: bool,
}

/// What the game's line says of its paks, None for one that has none. Smash
/// Remix, a new version every few months, is known by its name.
pub fn paks(head: &[u8]) -> Option<Paks> {
    let key = header_key(head)?;
    let head = to_z64(&head[..0x40]).unwrap_or_else(|| head[..0x40].to_vec());
    let named = |name: &[u8]| head[0x20..0x34].starts_with(name) && head[0x3B..].starts_with(b"NAL");
    let uses = if named(b"SMASH REMIX") || named(b"REMIX EXTRA") { "R" } else {
        PAKS.lines().find_map(|line| {
            let mut parts = line.split('\t');
            (parts.next() == Some(&key[..17])).then(|| parts.next()).flatten()
        })?
    };
    Some(Paks { controller: uses.contains('C'), rumble: uses.contains('R'), rumble_first: uses.starts_with('R') })
}

/// Whether a save file holds a game on player 1's Controller Pak: one of its
/// 16 notes, 32 bytes each, has the game's code and a first page. Every N64
/// core's file starts with the EEPROM's 2 KB, then the four paks.
pub fn pak_in_use(save: &[u8]) -> bool {
    save.get(0x800 + 0x300..0x800 + 0x500).is_some_and(|notes| notes.chunks(32).any(|note| {
        note[..4].iter().any(|&b| b != 0) && note[6] == 0 && (5..128).contains(&note[7])
    }))
}

const PAKS: &str = include_str!("../data/n64_paks.tsv");
const SCENERY: &str = include_str!("../data/n64_scenery.tsv");
const BORDERS: &str = include_str!("../data/n64_borders.tsv");
const EDGES: &str = include_str!("../data/n64_edges.tsv");
/// A line of an N64 picture (240), in the tables' ten thousandths.
const LINE: f32 = 10000.0 / 240.0;

/// A game code's four numbers in one of the border tables.
fn sides_in(table: &str, code: &str) -> Option<[f32; 4]> {
    let row = table.lines().find_map(|line| line.strip_prefix(code)?.strip_prefix('\t'))?;
    let mut sides = row.split('\t').map(|n| n.parse::<f32>());
    let mut next = || sides.next()?.ok();
    Some([next()?, next()?, next()?, next()?])
}

/// The black a game leaves around its picture and what it draws at the
/// edges for a TV to hide, as Joey64 measured them: left, top, right,
/// bottom, in shares of the frame. None for a game its tables don't have.
pub fn border(head: &[u8]) -> Option<[f32; 4]> {
    let code = game_code(head)?;
    let region = header_key(head).and_then(|key| u8::from_str_radix(key.rsplit('-').next()?, 16).ok())?;
    let whole = format!("{code}{}", region as char);
    let black = sides_in(BORDERS, &whole).map(|[left, top, right, bottom]| {
        // GLideN64 draws the picture a line higher in the frame.
        let up = top.min(LINE);
        [left, top - up, right, bottom + up]
    });
    let edges = sides_in(EDGES, &whole).or_else(|| sides_in(EDGES, &code)).map(|sides| sides.map(|n| n / 2400.0));
    let black = black.map(|sides| sides.map(|n| n / 10000.0));
    match (black, edges) {
        (Some(black), Some(edges)) => Some(std::array::from_fn(|i| black[i].max(edges[i]))),
        (one, other) => one.or(other),
    }
}

/// The lines of a European console's frame that hold an American one's
/// picture: 240 of 288.
const EUROPEAN: f32 = 240.0 / 288.0;

/// A European game that shows its American picture as it is, squashed between
/// black bands above and below (Mario Kart 64): the share of the frame's
/// lines the whole American frame takes there. None for every other game.
pub fn squashed(head: &[u8]) -> Option<f32> {
    let game = game_code(head)?;
    let region = header_key(head).and_then(|key| u8::from_str_radix(key.rsplit('-').next()?, 16).ok())? as char;
    if matches!(region, 'E' | 'J') { return None; }
    let lines = |region: char| sides_in(BORDERS, &format!("{game}{region}"))
        .map(|[_, top, _, bottom]| 1.0 - (top + bottom) / 10000.0);
    let share = lines(region)? / lines('E').or_else(|| lines('J'))?;
    ((share - EUROPEAN).abs() < 0.02).then_some(EUROPEAN)
}

/// How a game is shown wider than 4:3 when Widescreen is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Widescreen {
    /// A code (Joey64's) draws it wider: the picture stretched to that
    /// shape (code_at).
    Code(&'static str),
    /// It has a 16:9 mode of its own, turned on in the game (where): the
    /// picture stretched to 16:9.
    Own(&'static str),
    /// GLideN64's "16:9 adjusted" draws it wider without breaking it.
    Adjusted,
    /// Nothing known to work: it stays 4:3.
    None,
}

/// 16:9 as the codes write it, a float's two halves (3FE38E39 or ..38).
const CODE_ASPECT: &str = "3FE3";

/// The code changes nothing but the camera's shape: any other shape can be
/// written in its place. The longer ones move the menus for 16:9 only.
fn aspect_only(code: &str) -> bool {
    let mut lines = 0;
    let mut aspect = false;
    for line in code.split('+') {
        lines += 1;
        aspect |= line.ends_with(CODE_ASPECT);
    }
    aspect && lines <= 4
}

/// How slot.'s own lines for Paper Mario follow another shape than 16:9, by
/// their address: the camera's width for its height of 240 (America, its
/// LodgeNet version, Europe), then the routine's numbers, how much it narrows
/// the 2D and how much faster its pictures are read (16384 for 1).
const FOLLOWS: [(&str, fn(f32) -> f32); 5] = [
    ("8102D576", |shape| 240.0 * shape),
    ("8102D596", |shape| 240.0 * shape),
    ("8102D896", |shape| 240.0 * shape),
    ("817F02C2", |shape| 16384.0 * (4.0 / 3.0) / shape),
    ("817F019E", |shape| 16384.0 * shape / (4.0 / 3.0)),
];

/// The code is one of those: any shape can be written in it.
fn follows(code: &str) -> bool {
    code.split('+').any(|line| FOLLOWS[..3].iter().any(|(at, _)| line.starts_with(at)))
}

/// A 16:9 code for a picture `shape` wide for 1 high.
pub fn code_at(code: &str, shape: f32) -> String {
    if (shape - 16.0 / 9.0).abs() < 0.01 { return code.to_owned(); }
    if follows(code) {
        let line = |line: &str| match FOLLOWS.iter().find(|(at, _)| line.starts_with(at)) {
            Some((at, of)) => format!("{at} {:04X}", of(shape).round() as u16),
            None => line.to_owned(),
        };
        return code.split('+').map(line).collect::<Vec<_>>().join("+");
    }
    if !aspect_only(code) { return code.to_owned(); }
    let bits = shape.to_bits();
    let line = |line: &str| match line.rsplit_once(' ') {
        Some((at, CODE_ASPECT)) => format!("{at} {:04X}", bits >> 16),
        Some((at, "8E38" | "8E39")) => format!("{at} {:04X}", bits & 0xFFFF),
        _ => line.to_owned(),
    };
    code.split('+').map(line).collect::<Vec<_>>().join("+")
}

impl Widescreen {
    /// How the game fills a screen `shape` wide for 1 high. Narrower than
    /// 16:9 (3:2, 16:10), a long code, which only knows 16:9, gives way to
    /// GLideN64's picture, which takes any shape. A game's own 16:9 mode is
    /// for 16:10 and wider: on a narrower screen it stays 4:3 (Siham
    /// 2026-12-25).
    pub fn at(self, shape: f32) -> Widescreen {
        match self {
            Widescreen::Code(code) if shape < 1.7 && !aspect_only(code) && !follows(code) => Widescreen::Adjusted,
            Widescreen::Own(_) if shape < 1.55 => Widescreen::None,
            other => other,
        }
    }

    /// The same in a core that tells by itself, picture by picture, what is
    /// 3D (Mupen64Plus-Next, Joey64): a game nothing is known about is drawn
    /// wider there, and so is one with a 16:9 mode of its own, with nothing
    /// to turn on in it (once it is on, its camera is not widened again).
    /// `head` is the cart's header: a few games stay as they were.
    pub fn automatic(self, head: &[u8]) -> Widescreen {
        let game = game_code(head).unwrap_or_default();
        match self {
            Widescreen::Own(_) | Widescreen::None if !game.is_empty() && !NOT_AUTOMATIC.contains(&game.as_str()) =>
                Widescreen::Adjusted,
            Widescreen::Code(_) if BETTER_ADJUSTED.contains(&game.as_str()) || hud_at_the_sides(head) => Widescreen::Adjusted,
            other => other,
        }
    }
}

/// The games seen wrong once drawn wider by themselves: Perfect Dark's menus
/// lose the picture behind them, Turok: Rage Wars' portraits come apart,
/// Beetle Adventure Racing draws two black bars over its race.
const NOT_AUTOMATIC: &[&str] = &["NPD", "NRW", "NNS"];

/// The games whose 16:9 code leaves a screen in pieces, right when the core
/// widens them: Wave Race 64's watercraft were beside their frames.
const BETTER_ADJUSTED: &[&str] = &["NWR"];

/// The American games the cores show lives, laps and clocks of at a wide
/// picture's sides (their WideHud.c): Super Mario 64, Mario Kart 64, Super
/// Smash Bros., Banjo-Kazooie and Ocarina of Time. Only once the core widens them: a code
/// narrows or stretches what the game shows by itself.
const HUD_AT_THE_SIDES: &[&str] = &["NSM", "NKT", "NAL", "NBK", "NZL", "CZL"];

fn hud_at_the_sides(head: &[u8]) -> bool {
    game_code(head).is_some_and(|game| HUD_AT_THE_SIDES.contains(&game.as_str()))
        && header_key(head).is_some_and(|key| key.ends_with("-45"))
}

/// The games with a 16:9 mode of their own, by the header's game code
/// without its region letter, and where it is turned on (Joey64's list,
/// the LaunchBox N64 Widescreen Project's first group plus Conker).
const OWN_WIDESCREEN: [(&str, &str); 15] = [
    ("NO7", "Options > Graphics"),
    ("NAR", "Resolution: Hi-Rez-LB"),
    ("NB7", "Settings > Wide-Screen"),
    ("NDO", "Options > Screen Size"),
    ("NGE", "pause watch > Ratio 16:9"),
    ("NJF", "Options > Widescreen"),
    ("NML", "Options > Wide-Screen"),
    ("NMI", "pause > Aspect Ratio 16:9"),
    ("NPD", "Options > Video > Ratio 16:9"),
    ("NDT", "Hi-Rez Letterbox"),
    ("NRC", "Setup > Hi Rez: Full"),
    ("NSC", "pause > 16/9 Ratio"),
    ("NT2", "Resolution: Hi-Rez-LB"),
    ("NTK", "Resolution: Letter Box"),
    ("NFU", "Options > Widescreen"),
];

/// The games GLideN64's "16:9 adjusted" draws well (the LaunchBox N64
/// Widescreen Project's lists, game codes from No-Intro's serials), and
/// Superman, whose own 16:9 needs it too.
const ADJUSTED: &[&str] = &[
    "NDW", "NHV", "NHY", "NWO", "NB4", "NJQ", "NBF", "NBP", "NBV", "NCD", "NCB", "NCH", "NCG",
    "NCF", "NC2", "NXO", "ND6", "NDE", "NDY", "NWI", "NFR", "NFD", "NGD", "NGX", "NHC", "NHW",
    "NIC", "N3H", "NKI", "NKE", "NNB", "NHM", "NBR", "NTM", "NMG", "NMO", "NH5", "NBA", "NB9",
    "NSO", "NBZ", "NBI", "NFB", "NSZ", "NCE", "NHN", "NEA", "NPO", "CPS", "NP3", "CP2", "NET",
    "NWQ", "NRD", "NRR", "NRG", "NR2", "NSF", "NRU", "NSG", "NGU", "NSK", "NK2", "NSW", "NSB",
    "NWA", "NWR", "NWM", "NW3", "NW2", "NWT", "NWD", "NTI", "NW4", "NWW", "NWX", "NXF", "NSP",
    // Seen right on the KONKR: 1080 Snowboarding, Banjo-Kazooie, Blast Corps,
    // Doom 64, Excitebike 64, Gex 3, Gex 64, Mario Party 2, Goemon, Ogre
    // Battle 64, Turok, Vigilante 8, Wipeout 64, both Castlevania, Ocarina of
    // Time, Duke Nukem 64, Super Smash Bros., Majora's Mask, Quake 64,
    // Mario Party 3, Rogue Squadron, Ridge Racer 64.
    "NTE", "NBK", "NBC", "NDM", "NMX", "NX3", "NX2", "NMW", "NG5", "NOB", "NTU", "NV8", "NWP",
    "ND3", "ND4", "CZL", "NZL", "NDN", "NAL", "NZS", "NQK",
    "NMV", "NRS", "NRZ",
];

/// Games drawn wide only while a line's condition holds, 4:3 the rest of the
/// time: header key, condition. GoldenEye places the text of its menus for
/// 4:3 on folders drawn in 3D: wide, the folder grows and the text does not
/// follow. Its current menu is "in a mission" (11) there.
const WIDE_WHILE: [(&str, &str); 2] = [
    ("DCBC50D1-09FD1AA3-45", "D002A8C3 000B"),
    ("0414CA61-2E57B8AA-50", "D0025E13 000B"),
];

/// The condition this game's widescreen code waits for, when it has one.
pub fn wide_while(head: &[u8]) -> Option<&'static str> {
    let key = header_key(head)?;
    WIDE_WHILE.iter().find(|(game, _)| *game == key).map(|(_, condition)| *condition)
}

/// Whether a widescreen code narrows the game's 2D too: it brings a routine
/// of its own for that, in memory no game uses. Such a code waits on screens
/// without 3D, shown at 4:3: Mario Kart 64's cups stood beside their boxes.
pub fn moves_2d(code: &str) -> bool {
    code.contains("817F0000 ")
}

/// How this game goes 16:9: a code first (no setting to find in the
/// game), then its own mode, then GLideN64's adjusted picture.
pub fn widescreen(head: &[u8]) -> Widescreen {
    let Some(key) = header_key(head) else {
        return Widescreen::None;
    };
    let code = [WIDESCREEN_SLOT, WIDESCREEN, WIDESCREEN_RETROARCH].into_iter().find_map(|table| code_in(table, &key));
    if let Some(code) = code {
        return Widescreen::Code(code);
    }
    let game = game_code(head).unwrap_or_default();
    if let Some((_, place)) = OWN_WIDESCREEN.iter().find(|(id, _)| *id == game) {
        return Widescreen::Own(place);
    }
    if ADJUSTED.contains(&game.as_str()) {
        return Widescreen::Adjusted;
    }
    Widescreen::None
}

/// The header's game code without its region letter ("NGE").
fn game_code(head: &[u8]) -> Option<String> {
    let head = head.get(..0x40)?;
    let head = if is_z64(head) {
        head.to_vec()
    } else {
        to_z64(head)?
    };
    std::str::from_utf8(&head[0x3B..0x3E])
        .ok()
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_swapped_dump_reads_as_the_cart_itself() {
        let z64 = [0x80, 0x37, 0x12, 0x40, b'A', b'B', b'C', b'D'];
        let v64 = [0x37, 0x80, 0x40, 0x12, b'B', b'A', b'D', b'C'];
        let n64 = [0x40, 0x12, 0x37, 0x80, b'D', b'C', b'B', b'A'];
        assert!(is_z64(&z64));
        assert_eq!(to_z64(&z64), None);
        assert_eq!(to_z64(&v64).as_deref(), Some(&z64[..]));
        assert_eq!(to_z64(&n64).as_deref(), Some(&z64[..]));
        assert_eq!(to_z64(b"NES\x1a"), None);
    }

    #[test]
    fn a_game_s_paks_and_the_one_it_starts_with() {
        let of = |words: [u32; 2], name: &[u8], code: &[u8; 4]| {
            let mut z64 = vec![0u8; 0x40];
            z64[..4].copy_from_slice(&Z64);
            z64[0x10..0x14].copy_from_slice(&words[0].to_be_bytes());
            z64[0x14..0x18].copy_from_slice(&words[1].to_be_bytes());
            z64[0x20..0x20 + name.len()].copy_from_slice(name);
            z64[0x3B..0x3F].copy_from_slice(code);
            paks(&z64).map(|paks| (paks.controller, paks.rumble, paks.rumble_first))
        };
        // GoldenEye and Star Fox 64 1.1 save in the cart and rumble; Turok 2
        // saves on the Controller Pak; Perfect Dark has both, its game in the
        // cart; Mario Kart 64 keeps its ghosts on the Controller Pak; Super
        // Mario 64 before Shindou and Pokémon Stadium have neither.
        assert_eq!(of([0xDCBC50D1, 0x09FD1AA3], b"", b"NGEE"), Some((false, true, true)));
        assert_eq!(of([0xBA780BA0, 0x0F21DB34], b"", b"NFXE"), Some((false, true, true)));
        assert_eq!(of([0x49088A11, 0x6494957E], b"", b"NT2E"), Some((true, true, false)));
        assert_eq!(of([0x41F2B98F, 0xB458B466], b"", b"NPDE"), Some((true, true, true)));
        assert_eq!(of([0x3E5055B6, 0x2E92DA52], b"", b"NKTE"), Some((true, false, false)));
        assert_eq!(of([0x635A2BFF, 0x8B022326], b"", b"NSME"), Some((false, false, false)));
        assert_eq!(of([0x90F5D9B3, 0x9D0EDCF0], b"", b"NPOE"), Some((false, false, false)));
        assert_eq!(of([1, 2], b"SMASH REMIX", b"NALE"), Some((false, true, true)));
        assert_eq!(of([1, 2], b"SMASH BROTHERS", b"NALE"), None);
        assert_eq!(paks(b"short"), None);
        for line in PAKS.lines().filter(|l| !l.starts_with('#')) {
            let parts: Vec<&str> = line.split('\t').collect();
            assert!(parts.len() == 3 && parts[0].len() == 17 && parts[0].as_bytes()[8] == b'-'
                && ["C", "R", "CR", "RC", "-"].contains(&parts[1]), "{line}");
        }
    }

    #[test]
    fn a_game_kept_on_the_controller_pak_is_seen() {
        let mut save = vec![0u8; 0x48800];
        assert!(!pak_in_use(&save), "a new pak");
        save[0x800 + 0x300 + 32..0x800 + 0x300 + 40].copy_from_slice(b"NDYE4Y\0\x05");
        assert!(pak_in_use(&save));
        save[0x800 + 0x300 + 32..0x800 + 0x300 + 36].fill(0);
        assert!(!pak_in_use(&save), "a note deleted");
        assert!(!pak_in_use(&save[..0x800]));
    }

    #[test]
    fn a_european_game_with_the_american_picture_is_known() {
        let of = |code: &str| {
            let mut z64 = vec![0u8; 0x40];
            z64[..4].copy_from_slice(&Z64);
            z64[0x3B..0x3F].copy_from_slice(code.as_bytes());
            squashed(&z64)
        };
        // Mario Kart 64, Super Mario 64, Wave Race 64 in Europe.
        for code in ["NKTP", "NSMP", "NWRP"] { assert_eq!(of(code), Some(240.0 / 288.0), "{code}"); }
        // The same in America, Banjo-Kazooie made for Europe's lines, and a
        // game the tables don't have.
        for code in ["NKTE", "NSME", "NBKP", "NZZP"] { assert_eq!(of(code), None, "{code}"); }
        let games = BORDERS.lines().filter(|line| !line.starts_with('#'))
            .filter(|line| of(&line[..4]).is_some()).count();
        assert_eq!(games, 78);
    }

    #[test]
    fn a_games_black_border_is_the_one_seen_on_the_konkr() {
        let of = |code: &str| {
            let mut z64 = vec![0u8; 0x40];
            z64[..4].copy_from_slice(&Z64);
            z64[0x3B..0x3F].copy_from_slice(code.as_bytes());
            border(&z64)
        };
        // Measured on the KONKR in 720x480 frames: left, top, right, bottom.
        for (code, seen) in [("NBKE", [40, 22, 30, 30]), ("NGEE", [8, 0, 8, 6]), ("NPFE", [8, 0, 6, 6]),
            ("NSMP", [8, 40, 8, 44]), ("NKTP", [8, 40, 6, 44]), ("NM8E", [30, 18, 32, 16])]
        {
            let border = of(code).expect(code);
            for i in 0..4 {
                let pixels = border[i] * if i % 2 == 0 { 720.0 } else { 480.0 };
                assert!((pixels - seen[i] as f32).abs() <= 5.0, "{code} side {i}: {pixels} for {}", seen[i]);
            }
        }
        // Ocarina of Time draws junk 8 lines in, in every region.
        for code in ["CZLE", "NZLP"] { assert!(of(code).unwrap().iter().all(|n| *n >= 8.0 / 240.0 - 1e-6)); }
        // Star Fox 64: dots of every colour in the 8 lines and columns it never draws.
        for code in ["NFXE", "NFXJ"] {
            let [left, top, right, bottom] = of(code).unwrap();
            assert_eq!([left * 320.0, top * 240.0, right * 320.0, bottom * 240.0].map(f32::round), [8.0; 4]);
        }
        // Wave Race 64's Japanese copy has the USA one's edges.
        assert_eq!(of("NWRJ").map(|b| b[1]), of("NWRE").map(|b| b[1]));
        assert_eq!(of("????"), None);
        // Every row is whole, and leaves most of the picture.
        for table in [BORDERS, EDGES] {
            for line in table.lines().filter(|line| !line.starts_with('#')) {
                let (code, _) = line.split_once('\t').unwrap();
                let sides = sides_in(table, code).expect(line);
                assert!(sides.iter().all(|n| (0.0..=1500.0).contains(n)), "{line}");
            }
        }
    }

    #[test]
    fn a_game_with_a_60_fps_code_is_found_by_its_header_in_any_order() {
        // Mario Kart 64 (Europe) (Rev 1)'s header: checksums 2577C7D4
        // D18FAAAE, country P (0x50).
        let mut z64 = vec![0u8; 0x40];
        z64[..4].copy_from_slice(&Z64);
        z64[0x10..0x18].copy_from_slice(&[0x25, 0x77, 0xC7, 0xD4, 0xD1, 0x8F, 0xAA, 0xAE]);
        z64[0x3E] = 0x50;
        assert_eq!(header_key(&z64).as_deref(), Some("2577C7D4-D18FAAAE-50"));
        let code = sixty_fps_code(&z64).expect("Mario Kart 64 (E) has one");
        assert!(code.starts_with("D1000FC0 2406+"));
        let v64: Vec<u8> = z64.chunks_exact(2).flat_map(|w| [w[1], w[0]]).collect();
        assert_eq!(sixty_fps_code(&v64), Some(code));
        let n64: Vec<u8> = z64
            .chunks_exact(4)
            .flat_map(|w| [w[3], w[2], w[1], w[0]])
            .collect();
        assert_eq!(sixty_fps_code(&n64), Some(code));
        // Another country: no code.
        z64[0x3E] = 0x45;
        assert_eq!(sixty_fps_code(&z64), None);
        assert_eq!(sixty_fps_code(b"not an N64 dump"), None);
    }

    #[test]
    fn a_game_that_would_run_too_fast_has_no_60_fps() {
        // Their codes made the game itself faster (measured 2026-12-27 to
        // 12-29): Wave Race 64's race 1.4 times, clock too, Majora's Mask
        // 2.8 times, the others twice; Donkey Kong 64's story never got past
        // its second scene. Conker's sound drifts and some missions break.
        for key in [
            "492F4B61-04E5146A-45", // Wave Race 64 (USA) (Rev 1)
            "650EFA96-30DDF9A7-50", // Wave Race 64 (Europe)
            "EC58EABF-AD7C7169-45", // Donkey Kong 64 (USA)
            "5354631C-03A2DEF0-45", // Majora's Mask (USA)
            "A7D015F8-2289AA43-45", // Star Fox 64 (USA)
            "2337D8E8-6B8E7CEC-45", // Yoshi's Story (USA)
            "04DAF07F-0D18E688-45", // Duke Nukem - Zero Hour (USA)
            "30C7AC50-7704072D-45", // Conker's Bad Fur Day (USA)
        ] {
            assert_eq!(code_in(SIXTY_FPS, key), None, "{key}");
        }
        assert!(code_in(SIXTY_FPS, "E0B92B94-B9A7E025-45").is_some(), "Turok 2 keeps its speed");
    }

    #[test]
    fn a_game_without_a_code_or_with_its_own_16_9_is_drawn_wider_by_itself() {
        let cart = |code: &[u8; 4]| {
            let mut z64 = vec![0u8; 0x40];
            z64[..4].copy_from_slice(&Z64);
            z64[0x3B..0x3F].copy_from_slice(code);
            z64
        };
        // Star Fox 64, unknown until now; Donkey Kong 64, whose
        // 16:9 is in its options: nothing to turn on, on a 3:2 screen too.
        for code in [b"NFXE", b"NDOE"] {
            let head = cart(code);
            assert_eq!(widescreen(&head).automatic(&head).at(1.5), Widescreen::Adjusted, "{code:?}");
        }
        // A code goes first, as before; no header, nothing known.
        let head = cart(b"NFXE");
        assert_eq!(Widescreen::Code("81000000 3FE3").automatic(&head), Widescreen::Code("81000000 3FE3"));
        assert_eq!(Widescreen::None.automatic(b"not an N64 dump"), Widescreen::None);
        // Lives at the sides: by the core, on a 16:9 screen too, in America's.
        for (code, wide) in [(b"NSME", Widescreen::Adjusted), (b"NSMP", Widescreen::Code("81000000 3FE3"))] {
            assert_eq!(Widescreen::Code("81000000 3FE3").automatic(&cart(code)), wide, "{code:?}");
        }
        for game in NOT_AUTOMATIC {
            let head = cart(format!("{game}E").as_bytes().try_into().unwrap());
            assert_eq!(widescreen(&head).automatic(&head), widescreen(&head), "{game}");
        }
    }

    #[test]
    fn wave_races_watercraft_stay_in_their_frames() {
        let mut head = vec![0u8; 0x40];
        head[..4].copy_from_slice(&Z64);
        head[0x10..0x18].copy_from_slice(&[0x49, 0x2F, 0x4B, 0x61, 0x04, 0xE5, 0x14, 0x6A]);
        head[0x3B..0x3F].copy_from_slice(b"NWRE");
        assert!(matches!(widescreen(&head), Widescreen::Code(_)), "ParaLLEl still needs the code");
        assert_eq!(widescreen(&head).automatic(&head), Widescreen::Adjusted);
    }

    #[test]
    fn a_game_goes_16_9_by_its_code_its_own_mode_or_gliden64() {
        let cart = |crc: [u8; 8], country: u8, code: &[u8; 3]| {
            let mut z64 = vec![0u8; 0x40];
            z64[..4].copy_from_slice(&Z64);
            z64[0x10..0x18].copy_from_slice(&crc);
            z64[0x3B..0x3E].copy_from_slice(code);
            z64[0x3E] = country;
            z64
        };
        // Super Mario 64 (USA): Joey64's code.
        let mario = cart(
            [0x63, 0x5A, 0x2B, 0xFF, 0x8B, 0x02, 0x23, 0x26],
            0x45,
            b"NSM",
        );
        assert!(matches!(widescreen(&mario), Widescreen::Code(code) if code.starts_with("81")));
        // Perfect Dark: its own 16:9, in its options.
        let dark = cart([1; 8], 0x45, b"NPD");
        assert_eq!(
            widescreen(&dark),
            Widescreen::Own("Options > Video > Ratio 16:9")
        );
        // Diddy Kong Racing: GLideN64's adjusted picture.
        assert_eq!(
            widescreen(&cart([2; 8], 0x50, b"NDY")),
            Widescreen::Adjusted
        );
        // Anything else stays 4:3.
        assert_eq!(widescreen(&cart([3; 8], 0x45, b"NZZ")), Widescreen::None);
        assert_eq!(widescreen(b"not an N64 dump"), Widescreen::None);
    }

    #[test]
    fn retroarchs_codes_fill_the_gaps_of_joey64s_list() {
        let keys = |table: &'static str| table.lines().filter(|line| !line.starts_with('#'))
            .filter_map(|line| line.split('\t').next());
        assert_eq!(keys(WIDESCREEN_RETROARCH).count(), 6);
        for key in keys(WIDESCREEN_RETROARCH) {
            assert_eq!(code_in(WIDESCREEN, key), None, "{key} is in both");
        }
        // Mario Tennis (USA).
        let mut z64 = vec![0u8; 0x40];
        z64[..4].copy_from_slice(&Z64);
        z64[0x10..0x18].copy_from_slice(&[0x50, 0x01, 0xCF, 0x4F, 0xF3, 0x0C, 0xB3, 0xBD]);
        z64[0x3B..0x3F].copy_from_slice(b"NM8E");
        assert_eq!(widescreen(&z64), Widescreen::Code("81033CA6 3FE4"));
        assert_eq!(widescreen(&z64).at(1.5), Widescreen::Adjusted);
        // Donkey Kong 64 (USA): its own mode, turned on in the game.
        z64[0x10..0x18].copy_from_slice(&[0xEC, 0x58, 0xEA, 0xBF, 0xAD, 0x7C, 0x71, 0x69]);
        z64[0x3B..0x3F].copy_from_slice(b"NDOE");
        assert_eq!(widescreen(&z64), Widescreen::Own("Options > Screen Size"));
    }

    #[test]
    fn super_mario_64_is_as_wide_in_europe_as_in_america() {
        let code = |crc: [u8; 8], region: u8| {
            let mut z64 = vec![0u8; 0x40];
            z64[..4].copy_from_slice(&Z64);
            z64[0x10..0x18].copy_from_slice(&crc);
            z64[0x3B..0x3F].copy_from_slice(&[b'N', b'S', b'M', region]);
            let wide = widescreen(&z64);
            assert_eq!(wide.at(1.5), Widescreen::Adjusted, "3:2: GLideN64's picture for both");
            let Widescreen::Code(code) = wide else { panic!("a code") };
            code
        };
        let america = code([0x63, 0x5A, 0x2B, 0xFF, 0x8B, 0x02, 0x23, 0x26], b'E');
        let europe = code([0xA0, 0x3C, 0xF0, 0x36, 0xBC, 0xC1, 0xC5, 0xD2], b'P');
        // The same code, but for the two functions' places and the way back.
        let moved: Vec<(&str, &str)> = america.split('+').zip(europe.split('+')).filter(|(a, e)| a != e).collect();
        assert_eq!(america.split('+').count(), europe.split('+').count());
        assert_eq!(moved.len(), 2 + 2 + 6);
        assert!(moved.iter().all(|(a, e)| a.starts_with("817F062") || a[8..] == e[8..]));
    }

    /// Its sky stopped short of the top and the sides, and the intro's story
    /// pictures stood up and to the left of the stage.
    #[test]
    fn paper_marios_skies_and_story_pictures_fill_their_view_in_widescreen() {
        let mut z64 = vec![0u8; 0x40];
        z64[..4].copy_from_slice(&Z64);
        z64[0x10..0x18].copy_from_slice(&[0x65, 0xEE, 0xE5, 0x3A, 0xED, 0x7D, 0x73, 0x3C]);
        z64[0x3B..0x3F].copy_from_slice(b"NMQE");
        let Widescreen::Code(code) = widescreen(&z64) else { panic!("a code") };
        assert!(moves_2d(code));
        let lines: Vec<(&str, u16)> = code.split('+')
            .map(|line| line.split_once(' ').expect("an address and a value"))
            .map(|(address, value)| (address, u16::from_str_radix(value, 16).expect("a value"))).collect();
        assert!(!lines.iter().any(|(address, _)| address.starts_with("810B1")), "the camera's view is the game's");
        // The routine asks for the view's width (800B1D8A) before it narrows.
        let at = |address: &str| lines.iter().find(|(a, _)| *a == address).map(|(_, value)| *value);
        assert_eq!((at("817F0130"), at("817F0132")), (Some(0x081F), Some(0xC0A0)), "j 807F0280");
        assert_eq!((at("817F0280"), at("817F0282"), at("817F0286")), (Some(0x3C0F), Some(0x800B), Some(0x1D8A)));
        assert_eq!((at("817F02A8"), at("817F02AA")), (Some(0x081F), Some(0xC04E)), "back to 807F0138");
        // Every other line is the one of Joey64's list.
        let theirs = code_in(WIDESCREEN, "65EEE53A-ED7D733C-45").expect("Joey64's");
        assert!(code.split('+').filter(|line| !theirs.split('+').any(|l| l == *line))
            .all(|line| ["817F013", "817F014", "817F02"].iter().any(|at| line.starts_with(at))));
    }

    /// On the KONKR pieces of the curtains stayed beside the picture for the
    /// whole play: GLideN64 narrowed the black the game draws there.
    #[test]
    fn paper_marios_code_takes_the_shape_of_the_screen() {
        for (crc, region) in [([0x65u8, 0xEE, 0xE5, 0x3A, 0xED, 0x7D, 0x73, 0x3C], b'E'),
            ([0x19, 0xAB, 0x29, 0xAF, 0xC7, 0x1B, 0xCD, 0x28], b'P')]
        {
            let mut z64 = vec![0u8; 0x40];
            z64[..4].copy_from_slice(&Z64);
            z64[0x10..0x18].copy_from_slice(&crc);
            z64[0x3B..0x3F].copy_from_slice(&[b'N', b'M', b'Q', region]);
            let wide = widescreen(&z64);
            assert_eq!(wide.at(1.5), wide, "not GLideN64's picture");
            let Widescreen::Code(code) = wide else { panic!("a code") };
            assert_eq!(code_at(code, 16.0 / 9.0), code);
            let konkr = code_at(code, 1.5);
            let changed: Vec<&str> = code.split('+').zip(konkr.split('+')).filter(|(a, b)| a != b).map(|(_, b)| b).collect();
            let camera = if region == b'E' { "8102D576 0168" } else { "8102D896 0168" };
            let expected = if region == b'E' { vec![camera, "817F019E 4800", "817F02C2 38E4"] } else { vec![camera] };
            assert_eq!(changed, expected, "360 for 240, the 2D by 8/9");
        }
    }

    #[test]
    fn a_wide_game_takes_the_shape_of_the_screen() {
        // A code that only says the camera's shape says the screen's.
        let camera = "81134EA6 3FE3+81134EA8 8E39";
        assert_eq!(code_at(camera, 1.5), "81134EA6 3FC0+81134EA8 0000", "3:2");
        assert_eq!(code_at(camera, 1.6), "81134EA6 3FCC+81134EA8 CCCD", "16:10");
        assert_eq!(code_at(camera, 16.0 / 9.0), camera);
        assert_eq!(code_at("8101C66C 3C07+8101C66E 3FE3", 1.5), "8101C66C 3C07+8101C66E 3FC0");
        assert_eq!(Widescreen::Code(camera).at(1.5), Widescreen::Code(camera));
        // What only knows 16:9 is drawn wider by GLideN64 on the others.
        let long = "81000000 3FE3+81000002 3F40+81000004 0+81000006 0+81000008 0";
        assert_eq!(code_at(long, 1.5), long);
        assert_eq!(Widescreen::Code(long).at(1.5), Widescreen::Adjusted);
        assert_eq!(Widescreen::Code(long).at(16.0 / 9.0), Widescreen::Code(long));
        assert_eq!(Widescreen::Own("Options").at(1.5), Widescreen::None, "4:3 on the KONKR");
        assert_eq!(Widescreen::Own("Options").at(1.6), Widescreen::Own("Options"));
        assert_eq!(Widescreen::Own("Options").at(2.2), Widescreen::Own("Options"));
        assert_eq!(Widescreen::None.at(1.5), Widescreen::None);
        let shaped = WIDESCREEN.lines().filter(|l| !l.starts_with('#'))
            .filter(|l| l.split('\t').nth(2).is_some_and(aspect_only)).count();
        assert_eq!(shaped, 105, "of the 132 codes");
    }

    #[test]
    fn every_60_fps_line_is_a_key_a_name_and_gameshark_lines() {
        let lines: Vec<&str> = SIXTY_FPS.lines().filter(|l| !l.starts_with('#')).collect();
        assert_eq!(lines.len(), 20);
        let wide: Vec<&str> = WIDESCREEN.lines().filter(|l| !l.starts_with('#')).collect();
        assert_eq!(wide.len(), 132);
        for line in lines.into_iter().chain(wide) {
            let parts: Vec<&str> = line.split('\t').collect();
            assert_eq!(parts.len(), 3, "{line}");
            assert_eq!(parts[0].len(), 20, "{line}");
            assert!(
                parts[2]
                    .split('+')
                    .all(|code| code.len() == 13 && code.as_bytes()[8] == b' '),
                "{line}"
            );
        }
    }

    #[test]
    fn a_games_scenery_is_written_word_by_word() {
        let mut head = [0u8; 0x40];
        head[..4].copy_from_slice(&[0x80, 0x37, 0x12, 0x40]);
        head[0x10..0x18].copy_from_slice(&[0x63, 0x5A, 0x2B, 0xFF, 0x8B, 0x02, 0x23, 0x26]);
        head[0x3E] = 0x45;
        assert_eq!(scenery_code(&head).as_deref(),
            Some("5C000000 0+27D564 3C014334+27D564 3C0142E0"), "Super Mario 64 (USA)");
        head[0x10] = 0;
        assert_eq!(scenery_code(&head), None);
        // Every row: whole words of the console's 8 MB, each place once, one
        // of them changed, and its game drawn wide here.
        let rows: Vec<_> = SCENERY.lines().filter(|line| !line.starts_with('#')).collect();
        assert_eq!(rows.len(), 58);
        for row in rows {
            let parts: Vec<_> = row.split('\t').collect();
            assert_eq!((parts.len(), parts[0].len()), (3, 17), "{row}");
            let mut places = Vec::new();
            let mut changed = 0;
            for word in parts[2].split('+') {
                let numbers: Vec<_> = word.split(':').map(|n| u32::from_str_radix(n, 16).unwrap()).collect();
                assert_eq!(numbers.len(), 3, "{row}");
                assert!(numbers[0] % 4 == 0 && numbers[0] < 0x80_0000 && !places.contains(&numbers[0]), "{row}");
                places.push(numbers[0]);
                changed += usize::from(numbers[1] != numbers[2]);
            }
            assert!(changed > 0, "{row}");
        }
    }
}
