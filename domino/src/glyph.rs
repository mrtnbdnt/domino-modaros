//! Icons of the function column. Each shows the same idea as Diamino's button in that position, but the
//! drawings are original: never copy Lectra's bitmaps. They are made by `tools/tool_icons.py` in the format
//! of Modaros.

use eframe::egui::{Painter, Rect};
use modaros::glyph::Icons;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Glyph {
    RejectGroup,
    RestoreSaved,
    Lowering,
    Fuse,
    Marriage,
    CutPiece,
    Zoom,
    Overlaps,
    BarV,
    BarH,
    EndBar,
    ZoomIn,
    Whole,
    ZoomOut,
    SliceV,
    SliceH,
    Finish,
    Optimize,
    ShakeAll,
    ShakeZone,
    ShakeSelected,
    Up,
    Down,
    Left,
    Right,
}

impl Glyph {
    fn name(self) -> &'static str {
        match self {
            Glyph::RejectGroup => "reject_group",
            Glyph::RestoreSaved => "restore_saved",
            Glyph::Lowering => "lowering",
            Glyph::Fuse => "fuse",
            Glyph::Marriage => "marriage",
            Glyph::CutPiece => "cut_piece",
            Glyph::Zoom => "zoom",
            Glyph::Overlaps => "overlaps",
            Glyph::BarV => "bar_v",
            Glyph::BarH => "bar_h",
            Glyph::EndBar => "end_bar",
            Glyph::ZoomIn => "zoom_in",
            Glyph::Whole => "whole",
            Glyph::ZoomOut => "zoom_out",
            Glyph::SliceV => "slice_v",
            Glyph::SliceH => "slice_h",
            Glyph::Finish => "finish",
            Glyph::Optimize => "optimize",
            Glyph::ShakeAll => "shake_all",
            Glyph::ShakeZone => "shake_zone",
            Glyph::ShakeSelected => "shake_selected",
            Glyph::Up => "up",
            Glyph::Down => "down",
            Glyph::Left => "left",
            Glyph::Right => "right",
        }
    }
}

fn icons() -> &'static Icons {
    static ICONS: OnceLock<Icons> = OnceLock::new();
    ICONS.get_or_init(|| Icons::read(include_str!("../assets/icons.txt")).expect("built-in icons"))
}

/// Paints `g` inside `rect`.
pub fn paint(p: &Painter, rect: Rect, g: Glyph) {
    icons().paint(p, rect, g.name());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_button_has_a_drawing() {
        for g in [Glyph::RejectGroup, Glyph::RestoreSaved, Glyph::Lowering, Glyph::Fuse, Glyph::Marriage, Glyph::CutPiece, Glyph::Zoom, Glyph::Overlaps, Glyph::BarV, Glyph::BarH, Glyph::EndBar, Glyph::ZoomIn, Glyph::Whole, Glyph::ZoomOut, Glyph::SliceV, Glyph::SliceH, Glyph::Finish, Glyph::Optimize, Glyph::ShakeAll, Glyph::ShakeZone, Glyph::ShakeSelected, Glyph::Up, Glyph::Down, Glyph::Left, Glyph::Right] {
            assert!(icons().has(g.name()), "{g:?}");
        }
    }
}
