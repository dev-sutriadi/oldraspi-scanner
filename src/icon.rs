//! Ruztpi application icon (see DESIGN.md in oldraspi-desktop). Embedded, so no image library is needed.

/// The 16x16 and 32x32 icon in the layout of `_NET_WM_ICON`: width, height, ARGB pixels.
pub fn net_wm_icon() -> Vec<u32> {
    let images: [(u32, &[u8]); 2] = [
        (16, include_bytes!("../assets/icon-16.argb")),
        (32, include_bytes!("../assets/icon-32.argb")),
    ];
    let mut out = Vec::with_capacity(2 + 16 * 16 + 2 + 32 * 32);
    for (size, bytes) in images {
        out.extend([size, size]);
        out.extend(
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| u32::from_le_bytes(*b)),
        );
    }
    out
}

/// Toolbar pictures, in the colours of `ruztpi_icons::color`.
pub const SCAN: [&str; 16] = [
    "                ",
    "                ",
    "    ########    ",
    "    #wwwwww#    ",
    "    #w####w#    ",
    "    #wwwwww#    ",
    "    #w####w#    ",
    "    #wwwwww#    ",
    "                ",
    " cccccccccccccc ",
    "################",
    "#wwwwwwwwwwwwww#",
    "#wwwwwwwwwwgggw#",
    "################",
    "                ",
    "                ",
];

pub const SAVE: [&str; 16] = [
    "                ",
    " ############## ",
    " #b#wwwwwwww#b# ",
    " #b#wwwwwwww#b# ",
    " #b#wwwwwwww#b# ",
    " #b#wwwwwwww#b# ",
    " #b##########b# ",
    " #bbbbbbbbbbbb# ",
    " #bbbbbbbbbbbb# ",
    " #bb########bb# ",
    " #bb###ww###bb# ",
    " #bb###ww###bb# ",
    " #bb########bb# ",
    "  ############# ",
    "                ",
    "                ",
];

pub const OCR: [&str; 16] = [
    "                ",
    " ########       ",
    " #wwwwww##      ",
    " #wwwwww#w#     ",
    " #wwwwww####    ",
    " #wwwwwwwww#    ",
    " #w#######w#    ",
    " #wwwwwwwww#    ",
    " #w#######w#    ",
    " #wwwwwwwww#    ",
    " #w####wtttttt# ",
    " #wwwwwwwwtwww  ",
    " #wwwwwwwwtwww  ",
    " #########twww  ",
    "          twww  ",
    "                ",
];

pub const DELETE: [&str; 16] = [
    "                ",
    "                ",
    "  tt        tt  ",
    "  ttt      ttt  ",
    "   ttt    ttt   ",
    "    ttt  ttt    ",
    "     tttttt     ",
    "      tttt      ",
    "      tttt      ",
    "     tttttt     ",
    "    ttt  ttt    ",
    "   ttt    ttt   ",
    "  ttt      ttt  ",
    "  tt        tt  ",
    "                ",
    "                ",
];
