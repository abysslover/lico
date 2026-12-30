//! The colors and labels of the three sidebar tabs (Directories, Chats, Bots): one hue each, so the tabs tell apart at a glance.

/// What the tabs say, in order: Directories (0), Chats (1), Bots (2, `M27-P04`). (`M22-P03`: the Calls tab is gone; the rooms are seen between the agents, on their session tabs.)
pub const TAB_LABELS: [&str; 3] = ["Directories", "Chats", "Bots"];

/// Fill of the tab, ink of its label and the bar over an active tab, each as 0xAARRGGBB.
#[derive(Clone, Copy, Debug)]
pub struct TabPalette {
    pub fill: u32,
    pub ink: u32,
    pub bar: u32,
}

/// One hue per tab: blue for Directories, amber for Chats. An inactive tab keeps a faint tint of its own hue.
pub fn palette(tab: usize, active: bool) -> TabPalette {
    let (bar, on_fill, on_ink, off_fill, off_ink) = match tab {
        0 => (0xFF56_B4FF, 0xFF21_3147, 0xFFEA_F0F7, 0xFF15_2230, 0xFF8F_B8DE),
        1 => (0xFFF2_B13C, 0xFF3A_2F17, 0xFFFF_E9B8, 0xFF27_2012, 0xFFD9_B25F),
        _ => (0xFF5A_D0A0, 0xFF16_3A2E, 0xFFD6_F7E8, 0xFF12_2820, 0xFF7F_CFAE),
    };
    if active {
        TabPalette { fill: on_fill, ink: on_ink, bar }
    } else {
        TabPalette { fill: off_fill, ink: off_ink, bar }
    }
}

#[cfg(test)]
#[path = "../../../tests/components/gui-files/unit/sidebar_tabs__tests.rs"]
mod tests;
