//! Colors as forms have them.

/// The colors of the system by their numbers, as `0xRRGGBB`.
const SYSTEM: [u32; 31] = [
    0xC8C8C8, 0x000000, 0x99B4D1, 0xBFCDDB, 0xF0F0F0, 0xFFFFFF, 0x646464, 0x000000, 0x000000, 0x000000, 0xB4B4B4, 0xF4F7FC,
    0xABABAB, 0x0078D7, 0xFFFFFF, 0xF0F0F0, 0xA0A0A0, 0x6D6D6D, 0x000000, 0x000000, 0xFFFFFF, 0x696969, 0xE3E3E3, 0x000000,
    0xFFFFE1, 0xF0F0F0, 0x0066CC, 0xB9D1EA, 0xD7E4F2, 0x3399FF, 0xF0F0F0,
];

/// A color of a form, `&H00BBGGRR` or `&H800000NN` for one of the system, as `0xRRGGBB`.
pub fn rgb_of(color: i32) -> u32 {
    let color = color as u32;
    if color & 0x8000_0000 != 0 {
        return SYSTEM.get((color & 0xFF) as usize).copied().unwrap_or(0xF0F0F0);
    }
    (color & 0xFF) << 16 | (color & 0xFF00) | (color >> 16) & 0xFF
}

/// The same color without a number of the system, as `RGB` gives it.
pub(crate) fn plain_color(color: i32) -> i32 {
    let color = rgb_of(color);
    ((color & 0xFF) << 16 | (color & 0xFF00) | color >> 16) as i32
}
