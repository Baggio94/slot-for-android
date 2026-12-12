/// The colours of the slot's housing, recess, opening and edge that
/// slot_ui::slot_chrome draws with.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Theme {
    pub housing: [u8; 3],
    pub recess: [u8; 3],
    pub opening: [u8; 3],
    pub edge: [u8; 3],
}

impl Default for Theme {
    fn default() -> Self {
        Theme {
            housing: [0x24, 0x24, 0x29],
            recess: [0x1a, 0x1a, 0x1d],
            opening: [0x05, 0x05, 0x08],
            edge: [0x4d, 0x4d, 0x57],
        }
    }
}
