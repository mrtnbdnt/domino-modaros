//! Where every part of the window sits. Distances were measured on a Modaris window.

use eframe::egui::{pos2, Color32, Rect};

/// Which of the two bottom bars are shown, and where.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bars {
    pub help: bool,
    pub state: bool,
    pub help_on_top: bool,
    pub state_on_top: bool,
}

impl Default for Bars {
    fn default() -> Self {
        Bars { help: true, state: true, help_on_top: false, state_on_top: false }
    }
}

#[derive(Clone, Debug)]
pub struct Zones {
    pub logo: Rect,
    pub menu: Rect,
    pub guided: Rect,
    pub mode: Rect,
    pub fields: [Rect; 5],
    pub info: Rect,
    pub desk: Rect,
    pub scroll_v: Rect,
    pub scroll_h: Rect,
    /// The Z button where the scroll bars meet.
    pub all_sheets: Rect,
    pub active: Rect,
    pub state: [Rect; 2],
    pub help: Rect,
    pub tool: Rect,
    pub sheet_mode: Rect,
    pub column: Rect,
    pub pages: Rect,
    pub zoom: Rect,
}

const HELP_H: f32 = 23.0;
const STATE_H: f32 = 42.0;

/// The right column and all bar heights are fixed; the desk takes the rest.
pub fn zones(client: Rect, bars: Bars) -> Zones {
    let (l, t, r, b) = (client.left(), client.top(), client.right(), client.bottom());
    let at = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
    let main_r = r - 183.0;

    let mut top = t + 94.0;
    let mut bottom = b - 3.0;
    let mut place = |shown: bool, on_top: bool, h: f32| {
        if !shown {
            return None;
        }
        if on_top {
            top += h;
            Some(top - h)
        } else {
            bottom -= h;
            Some(bottom)
        }
    };
    // The help line is the lowest bar, so it is placed first at the bottom and last at the top.
    let (help_y, state_y);
    if bars.help_on_top && bars.state_on_top {
        state_y = place(bars.state, true, STATE_H);
        help_y = place(bars.help, true, HELP_H);
    } else {
        help_y = place(bars.help, bars.help_on_top, HELP_H);
        state_y = place(bars.state, bars.state_on_top, STATE_H);
    }
    let help = help_y.map_or(Rect::NOTHING, |y| at(l + 4.0, y + 3.0, main_r, y + 22.0));
    let (active, state) = match state_y {
        Some(y) => (
            at(l + 4.0, y + 3.0, l + 83.0, y + 41.0),
            [at(l + 86.0, y + 3.0, main_r, y + 21.0), at(l + 86.0, y + 23.0, main_r, y + 41.0)],
        ),
        None => (Rect::NOTHING, [Rect::NOTHING; 2]),
    };

    let first = l + 124.0;
    let k = (main_r - 1.0 - first) / (1744.0 - 132.0);
    let field = |a: f32, z: f32| at(first + (a - 132.0) * k, t + 53.0, first + (z - 132.0) * k, t + 70.0);
    Zones {
        logo: at(l + 4.0, t + 2.0, l + 49.0, t + 46.0),
        menu: at(l + 52.0, t + 2.0, r - 4.0, t + 26.0),
        guided: at(l + 52.0, t + 29.0, r - 4.0, t + 49.0),
        mode: at(l + 4.0, t + 53.0, l + 122.0, t + 71.0),
        fields: [field(132.0, 451.0), field(456.0, 773.0), field(779.0, 1096.0), field(1102.0, 1420.0), field(1425.0, 1744.0)],
        info: at(l + 4.0, t + 73.0, main_r, t + 91.0),
        desk: at(l + 6.0, top, r - 204.0, bottom - 23.0),
        scroll_v: at(r - 198.0, top, main_r, bottom - 17.0),
        scroll_h: at(l + 4.0, bottom - 15.0, r - 201.0, bottom),
        all_sheets: at(r - 198.0, bottom - 15.0, main_r, bottom),
        active,
        state,
        help,
        tool: at(r - 178.0, t + 53.0, r - 5.0, t + 71.0),
        sheet_mode: at(r - 178.0, t + 73.0, r - 5.0, t + 91.0),
        column: at(r - 178.0, t + 95.0, r - 5.0, b - 91.0),
        pages: at(r - 178.0, b - 85.0, r - 5.0, b - 34.0),
        zoom: at(r - 178.0, b - 30.0, r - 5.0, b - 4.0),
    }
}

/// Measured dividing lines between the buttons of each bar, first and last included.
pub const MENU: [f32; 14] = [60., 186., 314., 453., 634., 781., 918., 1077., 1219., 1363., 1536., 1683., 1816., 1924.];
pub const GUIDED: [f32; 5] = [60., 510., 982., 1476., 1924.];
pub const STATE: [&[f32]; 2] = [&[94., 443., 767., 1070., 1406., 1745.], &[94., 428., 726., 1059., 1381., 1745.]];

/// Divides `r` in the measured proportions.
pub fn cells(r: Rect, edges: &[f32]) -> Vec<Rect> {
    let (a, z) = (edges[0], edges[edges.len() - 1]);
    let x = |e: f32| r.left() + (e - a) / (z - a) * r.width();
    edges.windows(2).map(|w| Rect::from_min_max(pos2(x(w[0]) + 1.0, r.top()), pos2(x(w[1]), r.bottom()))).collect()
}

/// Height of a page picture on the start page.
pub const PAGE_BUTTON_H: f32 = 93.0;
pub const HEADING_H: f32 = 19.0;

/// Number of tools side by side on each row of a panel. `None` means one per row.
pub fn tool_rows(panel: &str) -> Option<&'static [u8]> {
    Some(match panel {
        "orientation" => &[2, 2, 2, 2, 2, 1],
        "tools" => &[1, 2, 1, 1, 1, 1],
        "change_points" => &[1, 2, 2, 1, 1, 1, 1, 1],
        "industrialisation" => &[1, 1, 1, 1, 1, 1, 2, 1, 1, 1, 1, 1, 1, 1],
        "piece" => &[2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1],
        "derived_pieces" => &[1, 1, 2, 1],
        "grading_changes" => &[1, 1, 2, 1, 1, 2, 1, 1, 2, 2, 1, 1],
        "sizes" => &[1, 1, 1, 1, 1, 2, 1, 1, 1, 1, 1, 1, 1],
        "measurements" => &[1, 2, 2, 1],
        "assembly" => &[2, 1, 1, 1, 1, 1, 1, 1, 1, 1],
        _ => return None,
    })
}

/// Height of a tool row and the free space after each panel, as Modaris divides the column.
/// Rows are never lower than 30, so a long page scrolls, nor higher than 49.
pub fn row_height(column: f32, headings: usize, rows: usize) -> (f32, f32) {
    let slot = ((column - 20.0 * headings as f32) / rows.max(1) as f32).floor().max(30.0);
    let h = slot.min(49.0);
    (h, slot - h)
}

/// Colour of each tool page: 1 to 8 for F1 to F8, 9 for ~F1, 0 for the start page.
pub fn page_color(page: u8) -> Color32 {
    let (r, g, b) = match page {
        1 => (238, 203, 173),
        2 => (238, 176, 76),
        3 => (255, 190, 203),
        4 => (190, 190, 192),
        5 => (205, 181, 205),
        6 => (121, 205, 205),
        7 => (155, 205, 155),
        8 => (238, 220, 130),
        9 => (160, 144, 222),
        _ => (246, 249, 252),
    };
    Color32::from_rgb(r, g, b)
}

pub fn page_name(page: u8) -> String {
    match page {
        0 => "~F8".into(),
        9 => "~F1".into(),
        n => format!("F{n}"),
    }
}
