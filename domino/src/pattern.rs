//! Takes the pieces of a marker straight from a pattern: a Modaros pattern (`.mdro`) or a Modaris model
//! (`.MDL`). Modaros's own reader does the work, so seam allowances and pleats are in the outlines.

use crate::dxf::RawPiece;
use crate::geom::{BBox, Pt};
use crate::model::Marker;
use modaros::{cloth, import, model::Pattern};
use std::path::Path;

/// A size and how many garments to cut in it.
#[derive(Clone, Debug, PartialEq)]
pub struct SizeChoice {
    pub name: String,
    pub garments: u32,
}

/// A piece and how many of it one garment needs.
#[derive(Clone, Debug, PartialEq)]
pub struct PieceChoice {
    pub name: String,
    pub fabric: String,
    pub single: u32,
    /// Left and right pairs.
    pub pairs: u32,
}

/// What to take from an opened pattern.
pub struct Setup {
    pub name: String,
    pattern: Pattern,
    pub sizes: Vec<SizeChoice>,
    pub pieces: Vec<PieceChoice>,
    /// The cloths of the pattern, the one with most pieces first. A marker is for one of them.
    pub fabrics: Vec<String>,
    pub fabric: String,
    /// What could not be read, for the user to know.
    pub warnings: Vec<String>,
}

pub fn is_pattern(file: &Path) -> bool {
    file.extension().is_some_and(|e| ["mdl", "mdro"].iter().any(|k| e.eq_ignore_ascii_case(k)))
}

pub fn open(file: &Path) -> Result<Setup, String> {
    let p = import::open(file)?;
    let name = file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    setup(p, &name)
}

pub fn setup(pattern: Pattern, name: &str) -> Result<Setup, String> {
    let (sizes, base) = cloth::sizes(&pattern);
    let wanted: Vec<String> = sizes.get(base).cloned().into_iter().collect();
    let (_, parts) = cloth::parts(&pattern, &wanted)?.into_iter().next().ok_or("this pattern has no pieces")?;
    let mut fabrics: Vec<(String, usize)> = Vec::new();
    for q in parts.iter().filter(|q| q.single + q.pairs > 0) {
        match fabrics.iter_mut().find(|f| f.0 == q.fabric) {
            Some(f) => f.1 += 1,
            None => fabrics.push((q.fabric.clone(), 1)),
        }
    }
    fabrics.sort_by_key(|f| std::cmp::Reverse(f.1));
    let fabrics: Vec<String> = fabrics.into_iter().map(|f| f.0).collect();
    let sizes = if sizes.is_empty() { vec![String::new()] } else { sizes };
    let notes = pattern.source.iter().flat_map(|s| &s.not_understood);
    Ok(Setup {
        name: name.to_string(),
        sizes: sizes.into_iter().enumerate().map(|(n, name)| SizeChoice { name, garments: u32::from(n == base) }).collect(),
        pieces: parts.into_iter().map(|q| PieceChoice { name: q.name, fabric: q.fabric, single: q.single, pairs: q.pairs }).collect(),
        fabric: fabrics.first().cloned().unwrap_or_default(),
        fabrics,
        warnings: notes.filter(|n| n.starts_with("Outlines to check") || n.starts_with("WARNING")).cloned().collect(),
        pattern,
    })
}

impl Setup {
    /// How many copies the choices make.
    pub fn copies(&self) -> u32 {
        let garments: u32 = self.sizes.iter().map(|z| z.garments).sum();
        self.pieces.iter().filter(|q| q.fabric == self.fabric).map(|q| (q.single + 2 * q.pairs) * garments).sum()
    }

    /// Puts the chosen pieces into the chart of a marker. Returns how many copies were added.
    pub fn add_to(&self, m: &mut Marker) -> Result<u32, String> {
        let sizes: Vec<String> = self.sizes.iter().filter(|z| z.garments > 0).map(|z| z.name.clone()).collect();
        if sizes.is_empty() {
            return Err("Choose at least one garment".into());
        }
        let before = m.instances.len();
        for (size, parts) in cloth::parts(&self.pattern, &sizes)? {
            let garments = self.sizes.iter().find(|z| z.name == size).map_or(0, |z| z.garments);
            // Pieces come in the order in which they are listed; two can have the same name.
            let mut used = vec![false; self.pieces.len()];
            for part in &parts {
                let Some(k) = (0..self.pieces.len()).find(|&k| !used[k] && self.pieces[k].name == part.name) else { continue };
                used[k] = true;
                let q = &self.pieces[k];
                if q.fabric == self.fabric {
                    add(m, part, &size, garments, q.single, q.pairs);
                }
            }
            let left_out = |k: &usize| !used[*k] && self.pieces[*k].fabric == self.fabric && self.pieces[*k].single + self.pieces[*k].pairs > 0;
            if let Some(k) = (0..used.len()).find(left_out) {
                return Err(format!("Piece {} has no closed outline in size {size}", self.pieces[k].name));
            }
        }
        Ok((m.instances.len() - before) as u32)
    }
}

/// Adds the copies of one piece: those that all lie one way, and those that come as left and right.
fn add(m: &mut Marker, part: &cloth::Part, size: &str, garments: u32, single: u32, pairs: u32) {
    let outline: Vec<Pt> = part.outline.iter().map(|p| Pt::new(p.x, p.y)).collect();
    let b = BBox::of(&outline);
    let y = (b.min.y + b.max.y) / 2.0;
    let grain = Some([Pt::new(b.min.x + b.width() * 0.3, y), Pt::new(b.min.x + b.width() * 0.7, y)]);
    for (each, paired) in [(single, false), (2 * pairs, true)] {
        if each * garments == 0 {
            continue;
        }
        m.add_pieces(&[RawPiece { name: part.name.clone(), size: size.to_string(), quantity: each * garments, outline: outline.clone(), grain }]);
        let d = m.pieces.len() - 1;
        m.pieces[d].pairs = paired;
        m.pieces[d].per_garment = each;
        m.sync_instances(d);
    }
}

/// The pieces of one size of a model that stands next to an order. The order names the pieces, and the model
/// says how many a garment needs.
pub fn add_size(m: &mut Marker, pattern: &Pattern, size: &str, garments: u32, only: &[String]) -> Result<u32, String> {
    let before = m.instances.len();
    let size = size.trim();
    let wanted = if cloth::sizes(pattern).0.is_empty() { vec![] } else { vec![size.to_string()] };
    for (_, parts) in cloth::parts(pattern, &wanted)? {
        if let Some(name) = only.iter().find(|n| !parts.iter().any(|q| q.name == **n)) {
            return Err(format!("piece {name} has no closed outline in size {size}"));
        }
        for q in parts.iter().filter(|q| only.is_empty() || only.contains(&q.name)) {
            let unsaid = q.single + q.pairs == 0 && !only.is_empty();
            add(m, q, size, garments, if unsaid { 1 } else { q.single }, q.pairs);
        }
    }
    Ok((m.instances.len() - before) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use modaros::geom::Pt as P;
    use modaros::model::{LinePt, Shape};

    /// A 40 x 100 piece drawn upright, with its grain line upright too, and an open line that is no piece.
    fn drawn() -> Pattern {
        let mut p = Pattern::new("t");
        let line = |pts: &[(f64, f64)], closed| Shape::Line { pts: pts.iter().map(|&(x, y)| LinePt { at: P::new(x, y), corner: true, rec: None }).collect(), closed };
        let s = p.add_sheet("front");
        p.add_object(s, line(&[(0., 0.), (40., 0.), (40., 100.), (0., 60.)], true));
        p.add_object(s, Shape::Grain { a: P::new(20., 10.), b: P::new(20., 50.) });
        let s = p.add_sheet("notes");
        p.add_object(s, line(&[(0., 0.), (40., 0.), (40., 100.)], false));
        p
    }

    #[test]
    fn a_drawn_piece_lies_along_its_grain_line() {
        let mut s = setup(drawn(), "t").unwrap();
        assert_eq!(s.pieces, [PieceChoice { name: "front".into(), fabric: "".into(), single: 1, pairs: 0 }]);
        s.sizes[0].garments = 3;
        (s.pieces[0].single, s.pieces[0].pairs) = (1, 1);
        assert_eq!(s.copies(), 9);
        let mut m = Marker::default();
        assert_eq!(s.add_to(&mut m), Ok(9));
        assert_eq!(m.pieces.iter().map(|p| (p.quantity, p.per_garment, p.pairs)).collect::<Vec<_>>(), [(3, 1, false), (6, 2, true)]);
        assert_eq!(m.instances.iter().filter(|i| i.flipped).count(), 3, "half of the pairs");
        let b = BBox::of(&m.pieces[0].outline);
        assert!((b.width() - 100.).abs() < 1e-9 && (b.height() - 40.).abs() < 1e-9);
        // Turned a quarter to the right: the lower left corner of the drawing is now the upper left one.
        assert!(m.pieces[0].outline.iter().any(|q| q.dist(Pt::new(0., 40.)) < 1e-9));
        assert!(!m.pieces[0].outline.iter().any(|q| q.dist(Pt::new(100., 40.)) < 1e-9));
    }

    #[test]
    fn a_pattern_that_was_started_in_modaros_comes_in_every_size() {
        let sizes = ["S", "M", "L"].map(String::from);
        let mut p = modaros::blank::model("t", &sizes, 1).unwrap();
        p.new_sheet().unwrap();
        let s = p.sheets[0].id;
        let corners = [(0., 0.), (90., 0.), (90., 50.), (0., 50.)].map(|(x, y)| P::new(x, y));
        for i in 0..4 {
            let ends = [corners[i], corners[(i + 1) % 4]].map(|q| p.spot(s, q, 0.1));
            p.add_line(&ends).unwrap();
        }
        p.set_seam(s, P::new(45., 0.), 1.0, (10., 10.)).unwrap();
        let axis = modaros::grade::axes(&p.source.as_ref().unwrap().bytes, None).remove(0);
        for q in [corners[1], corners[2]] {
            let k = p.point_near(s, q, 1.0).unwrap();
            let moves: Vec<_> = axis.sizes.iter().map(|z| modaros::grade::Move { step: z.step, x: 5. * z.step, y: 0. }).collect();
            p.set_grading(k, &axis, &moves).unwrap();
        }
        p.cut_out(s, &[P::new(45., 25.)], "front").unwrap();
        let mut set = setup(p, "t").unwrap();
        assert_eq!(set.pieces, [PieceChoice { name: "front".into(), fabric: "".into(), single: 1, pairs: 0 }]);
        set.sizes.iter_mut().for_each(|z| z.garments = 1);
        let mut m = Marker::default();
        assert_eq!(set.add_to(&mut m), Ok(3));
        let boxes: Vec<_> = m.pieces.iter().map(|q| BBox::of(&q.outline)).map(|b| (b.width().round(), b.height().round())).collect();
        assert_eq!(boxes, [(85., 60.), (90., 60.), (95., 60.)]);
    }

    #[test]
    fn nothing_chosen_is_said_and_changes_nothing() {
        let mut s = setup(drawn(), "t").unwrap();
        s.sizes[0].garments = 0;
        let mut m = Marker::default();
        assert!(s.add_to(&mut m).is_err() && m.pieces.is_empty());
        assert!(setup(Pattern::new("t"), "t").is_err(), "no pieces at all");
    }

    #[test]
    fn an_order_that_names_a_missing_piece_is_an_error() {
        let mut m = Marker::default();
        assert_eq!(add_size(&mut m, &drawn(), "38", 2, &["front".into()]), Ok(2));
        assert!(add_size(&mut m, &drawn(), "38", 2, &["back".into()]).is_err());
    }
}
