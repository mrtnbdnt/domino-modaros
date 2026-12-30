//! Finds the closed area around a place in a drawing: the lines around it are followed from crossing to
//! crossing. Several areas that touch can be taken together.

use crate::geom::{signed_area, BBox, Pt};
use std::collections::{HashMap, HashSet};

/// Lines that come closer to each other than this, in mm, meet.
const MEET: f64 = 0.1;

/// The part of a line that is one side of an area.
#[derive(Clone, Debug, PartialEq)]
pub struct Side {
    /// Which of the given lines.
    pub line: usize,
    pub pts: Vec<Pt>,
}

/// A part of a line between two crossings.
struct Edge {
    line: usize,
    ends: [usize; 2],
    pts: Vec<Pt>,
}

/// An edge and the direction it is followed in.
type Half = (usize, bool);

struct Net {
    nodes: Vec<Pt>,
    edges: Vec<Edge>,
}

fn boxed(p: &[Pt]) -> BBox {
    let b = BBox::of(p);
    BBox { min: Pt::new(b.min.x - MEET, b.min.y - MEET), max: Pt::new(b.max.x + MEET, b.max.y + MEET) }
}

fn apart(a: &BBox, b: &BBox) -> bool {
    a.min.x > b.max.x || b.min.x > a.max.x || a.min.y > b.max.y || b.min.y > a.max.y
}

/// How far along `a`-`b` the place nearest to `p` is, from 0 to 1, and how far `p` is from it.
fn beside(a: Pt, b: Pt, p: Pt) -> (f64, f64) {
    let v = b - a;
    let t = (((p.x - a.x) * v.x + (p.y - a.y) * v.y) / (v.x * v.x + v.y * v.y).max(1e-18)).clamp(0.0, 1.0);
    (t, p.dist(Pt::new(a.x + v.x * t, a.y + v.y * t)))
}

impl Net {
    fn new(lines: &[Vec<Pt>]) -> Net {
        // Where each line is cut: number of the step, and how far along it.
        let mut cuts: Vec<Vec<(usize, f64)>> = lines.iter().map(|l| vec![(0, 0.0), (l.len().saturating_sub(2), 1.0)]).collect();
        let boxes: Vec<BBox> = lines.iter().map(|l| boxed(l)).collect();
        for i in 0..lines.len() {
            for j in i..lines.len() {
                if lines[i].len() < 2 || lines[j].len() < 2 || apart(&boxes[i], &boxes[j]) {
                    continue;
                }
                let near: Vec<usize> = (0..lines[j].len() - 1).filter(|&k| !apart(&boxed(&lines[j][k..k + 2]), &boxes[i])).collect();
                for m in 0..lines[i].len() - 1 {
                    let (a, b) = (lines[i][m], lines[i][m + 1]);
                    let bb = boxed(&[a, b]);
                    if apart(&bb, &boxes[j]) {
                        continue;
                    }
                    for &k in &near {
                        // A line meets itself only in steps that do not follow each other.
                        if i == j && k <= m + 1 {
                            continue;
                        }
                        let (c, d) = (lines[j][k], lines[j][k + 1]);
                        if apart(&bb, &boxed(&[c, d])) {
                            continue;
                        }
                        let (r, s, q) = (b - a, d - c, c - a);
                        let den = r.x * s.y - r.y * s.x;
                        if den.abs() > 1e-9 * a.dist(b) * c.dist(d) {
                            let (t, u) = ((q.x * s.y - q.y * s.x) / den, (q.x * r.y - q.y * r.x) / den);
                            if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
                                cuts[i].push((m, t));
                                cuts[j].push((k, u));
                            }
                        }
                        // Ends that stop just short of the other line, or lie on it.
                        let (first, last) = (|l: usize, n: usize| n == 0 && !lines[l].is_empty(), |l: usize, n: usize| n + 2 == lines[l].len());
                        for (is_end, p) in [(first(i, m), a), (last(i, m), b)] {
                            let (u, far) = beside(c, d, p);
                            if is_end && far <= MEET {
                                cuts[j].push((k, u));
                            }
                        }
                        for (is_end, p) in [(first(j, k), c), (last(j, k), d)] {
                            let (t, far) = beside(a, b, p);
                            if is_end && far <= MEET {
                                cuts[i].push((m, t));
                            }
                        }
                    }
                }
            }
        }
        let mut net = Net { nodes: Vec::new(), edges: Vec::new() };
        let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (line, (l, cut)) in lines.iter().zip(&mut cuts).enumerate() {
            if l.len() < 2 {
                continue;
            }
            cut.sort_by(|a, b| (a.0 as f64 + a.1).total_cmp(&(b.0 as f64 + b.1)));
            let at = |c: &(usize, f64)| Pt::new(l[c.0].x + (l[c.0 + 1].x - l[c.0].x) * c.1, l[c.0].y + (l[c.0 + 1].y - l[c.0].y) * c.1);
            for w in cut.windows(2) {
                let (from, to) = (net.node(&mut cells, at(&w[0])), net.node(&mut cells, at(&w[1])));
                let mut pts = vec![net.nodes[from]];
                pts.extend((w[0].0 + 1..=w[1].0).map(|k| l[k]).filter(|p| p.dist(net.nodes[from]) > MEET && p.dist(net.nodes[to]) > MEET));
                pts.push(net.nodes[to]);
                // A step inside one crossing is nothing; a loop back to it is something.
                if from != to || pts.len() > 3 {
                    net.edges.push(Edge { line, ends: [from, to], pts });
                }
            }
        }
        net
    }

    /// The crossing at a place; crossings closer than `MEET` are one.
    fn node(&mut self, cells: &mut HashMap<(i64, i64), Vec<usize>>, p: Pt) -> usize {
        let cell = ((p.x / MEET).floor() as i64, (p.y / MEET).floor() as i64);
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(k) = cells.get(&(cell.0 + dx, cell.1 + dy)).into_iter().flatten().find(|&&k| self.nodes[k].dist(p) <= MEET) {
                    return *k;
                }
            }
        }
        self.nodes.push(p);
        cells.entry(cell).or_default().push(self.nodes.len() - 1);
        self.nodes.len() - 1
    }

    fn start(&self, h: Half) -> usize {
        self.edges[h.0].ends[usize::from(!h.1)]
    }

    fn end(&self, h: Half) -> usize {
        self.edges[h.0].ends[usize::from(h.1)]
    }

    fn pts(&self, h: Half) -> Vec<Pt> {
        let mut p = self.edges[h.0].pts.clone();
        if !h.1 {
            p.reverse();
        }
        p
    }

    /// Direction in which an edge leaves its start.
    fn leaves(&self, h: Half) -> f64 {
        let p = self.pts(h);
        // A short way along the line, so that the first tiny step of a curve does not decide.
        let q = p.iter().skip(1).find(|q| q.dist(p[0]) > 0.5).unwrap_or(&p[p.len() - 1]);
        (q.y - p[0].y).atan2(q.x - p[0].x)
    }

    /// The closed ways around, following `use_` half edges and turning as sharply left as possible.
    fn loops(&self, use_: &HashSet<Half>) -> Vec<Vec<Half>> {
        let mut out_of: HashMap<usize, Vec<(f64, Half)>> = HashMap::new();
        for &h in use_ {
            out_of.entry(self.start(h)).or_default().push((self.leaves(h), h));
        }
        out_of.values_mut().for_each(|l| l.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))));
        let mut left: HashSet<Half> = use_.clone();
        let mut all: Vec<Half> = use_.iter().copied().collect();
        all.sort_unstable();
        let mut out = Vec::new();
        for first in all {
            if !left.contains(&first) {
                continue;
            }
            let (mut way, mut h) = (Vec::new(), first);
            while left.remove(&h) {
                way.push(h);
                let back = (h.0, !h.1);
                let angle = self.leaves(back);
                let Some(next) = out_of.get(&self.end(h)) else { break };
                // The next one clockwise from where we came.
                let mut l: Vec<&(f64, Half)> = next.iter().filter(|n| n.1 != back).collect();
                l.sort_by(|a, b| turn(angle, a.0).total_cmp(&turn(angle, b.0)));
                match l.first() {
                    Some(n) => h = n.1,
                    None if next.iter().any(|n| n.1 == back) => h = back,
                    None => break,
                }
            }
            if way.first().map(|&f| self.start(f)) == way.last().map(|&l| self.end(l)) {
                out.push(way);
            }
        }
        out
    }

    fn outline(&self, way: &[Half]) -> Vec<Pt> {
        way.iter().flat_map(|&h| { let mut p = self.pts(h); p.pop(); p }).collect()
    }
}

/// How far clockwise it is from one direction to another; almost nothing counts as all the way round.
fn turn(from: f64, to: f64) -> f64 {
    let t = (from - to).rem_euclid(std::f64::consts::TAU);
    if t < 1e-9 { std::f64::consts::TAU } else { t }
}

fn inside(path: &[Pt], p: Pt) -> bool {
    let next = path.iter().skip(1).chain(path.first());
    path.iter().zip(next).filter(|(a, b)| (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x).count() % 2 == 1
}

/// An area: the way around it, its outline and its size.
type Face = (Vec<Half>, Vec<Pt>, f64);

fn areas(lines: &[Vec<Pt>]) -> (Net, Vec<Face>) {
    let mut net = Net::new(lines);
    // Lines that lead nowhere are no border.
    loop {
        let mut count = vec![0usize; net.nodes.len()];
        net.edges.iter().flat_map(|e| e.ends).for_each(|n| count[n] += 1);
        let before = net.edges.len();
        net.edges.retain(|e| e.ends.iter().all(|&n| count[n] > 1));
        if net.edges.len() == before {
            break;
        }
    }
    let all: HashSet<Half> = (0..net.edges.len()).flat_map(|k| [(k, true), (k, false)]).collect();
    let faces: Vec<Face> = net
        .loops(&all)
        .into_iter()
        .map(|w| { let o = net.outline(&w); let a = signed_area(&o); (w, o, a) })
        .filter(|f| f.2 > 1.0)
        .collect();
    (net, faces)
}

/// The outline of every closed area.
pub fn all(lines: &[Vec<Pt>]) -> Vec<Vec<Pt>> {
    areas(lines).1.into_iter().map(|f| f.1).collect()
}

/// The outline around all the places, anticlockwise, as parts of the lines. A place that is given twice does
/// not count.
pub fn around(lines: &[Vec<Pt>], places: &[Pt]) -> Result<Vec<Side>, String> {
    let (net, faces) = areas(lines);
    let mut chosen: HashSet<usize> = HashSet::new();
    for &p in places {
        let hit = (0..faces.len()).filter(|&k| inside(&faces[k].1, p)).min_by(|&a, &b| faces[a].2.total_cmp(&faces[b].2));
        let k = hit.ok_or("The lines around this place do not close. Click inside a closed area")?;
        if !chosen.remove(&k) {
            chosen.insert(k);
        }
    }
    let mut border: HashSet<Half> = HashSet::new();
    for k in chosen {
        for &h in &faces[k].0 {
            // A border between two chosen areas falls away.
            if !border.remove(&(h.0, !h.1)) {
                border.insert(h);
            }
        }
    }
    if border.is_empty() {
        return Ok(Vec::new());
    }
    let mut outer: Vec<Vec<Half>> = net.loops(&border).into_iter().filter(|w| signed_area(&net.outline(w)) > 0.0).collect();
    if outer.len() != 1 {
        return Err("These areas do not touch each other along a line".into());
    }
    let way = outer.remove(0);
    // Begin where one line gives way to another, so no side is cut in two.
    let line = |h: Half| net.edges[h.0].line;
    let n = way.len();
    let first = (0..n).find(|&k| line(way[k]) != line(way[(k + n - 1) % n])).unwrap_or(0);
    let mut out: Vec<Side> = Vec::new();
    for k in 0..n {
        let h = way[(first + k) % n];
        let pts = net.pts(h);
        match out.last_mut().filter(|s| s.line == line(h) && !bends(&s.pts, &pts)) {
            Some(s) => s.pts.extend(&pts[1..]),
            None => out.push(Side { line: line(h), pts }),
        }
    }
    Ok(specks(fewest(out, lines), lines))
}

/// Sides that are together shorter than this, in mm, only cut off a corner of the two sides beside them.
const SPECK: f64 = 2.5;

/// Where several lines cross at almost one place, the way around cuts off a tiny corner. The corner is then where
/// the two long sides cross.
fn specks(mut sides: Vec<Side>, lines: &[Vec<Pt>]) -> Vec<Side> {
    let long = |s: &Side| s.pts.windows(2).map(|w| w[0].dist(w[1])).sum::<f64>();
    let mut k = 0;
    while k < sides.len() && sides.len() > 3 {
        let n = sides.len();
        // Up to three short sides after side `k`.
        let run = (1..=3.min(n - 3)).find_map(|m| {
            let all: f64 = (1..=m).map(|i| long(&sides[(k + i) % n])).sum();
            let (a, b) = (&sides[k], &sides[(k + m + 1) % n]);
            if all >= SPECK || a.line == b.line || long(a) < SPECK || long(b) < SPECK {
                return None;
            }
            let at = a.pts[a.pts.len() - 1];
            crossings(&lines[a.line], &lines[b.line]).into_iter().filter(|c| c.dist(at) < SPECK).min_by(|p, q| p.dist(at).total_cmp(&q.dist(at))).map(|c| (m, c))
        });
        let Some((m, c)) = run else {
            k += 1;
            continue;
        };
        let b = (k + m + 1) % n;
        let far = |p: &Pt| p.dist(c) > SPECK;
        let (first, last) = (sides[b].pts[sides[b].pts.len() - 1], sides[k].pts[0]);
        let mut p: Vec<Pt> = sides[k].pts.iter().copied().take_while(far).collect();
        if p.is_empty() {
            p.push(last);
        }
        p.push(c);
        sides[k].pts = p;
        let mut p: Vec<Pt> = sides[b].pts.iter().rev().copied().take_while(far).collect();
        if p.is_empty() {
            p.push(first);
        }
        p.push(c);
        p.reverse();
        sides[b].pts = p;
        let mut gone: Vec<usize> = (1..=m).map(|i| (k + i) % n).collect();
        gone.sort_unstable();
        k -= gone.iter().filter(|&&g| g < k).count();
        gone.into_iter().rev().for_each(|g| { sides.remove(g); });
    }
    sides
}

fn crossings(a: &[Pt], b: &[Pt]) -> Vec<Pt> {
    let mut out = Vec::new();
    for u in a.windows(2) {
        for v in b.windows(2) {
            let (r, s, q) = (u[1] - u[0], v[1] - v[0], v[0] - u[0]);
            let d = r.x * s.y - r.y * s.x;
            let (t, w) = ((q.x * s.y - q.y * s.x) / d, (q.x * r.y - q.y * r.x) / d);
            if d.abs() > 1e-12 && (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&w) {
                out.push(Pt::new(u[0].x + r.x * t, u[0].y + r.y * t));
            }
        }
    }
    out
}

/// Drawings hold lines that lie almost on top of each other, and the way around can change from one to the other
/// and back. In another size they can lie apart, so a side that also lies on the line of a longer neighbour
/// becomes a part of that neighbour.
fn fewest(mut sides: Vec<Side>, lines: &[Vec<Pt>]) -> Vec<Side> {
    let long = |s: &Side| s.pts.windows(2).map(|w| w[0].dist(w[1])).sum::<f64>();
    let lies_on = |s: &Side, line: usize| s.pts.iter().all(|&p| lines[line].windows(2).any(|w| beside(w[0], w[1], p).1 <= 1.5 * MEET));
    loop {
        let n = sides.len();
        if n < 3 {
            return sides;
        }
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|&a, &b| long(&sides[a]).total_cmp(&long(&sides[b])));
        let found = order.into_iter().find_map(|k| {
            let next = [(k + n - 1) % n, (k + 1) % n].into_iter().filter(|&m| sides[m].line != sides[k].line && long(&sides[m]) >= long(&sides[k]));
            next.filter(|&m| lies_on(&sides[k], sides[m].line)).max_by(|&a, &b| long(&sides[a]).total_cmp(&long(&sides[b]))).map(|m| (k, sides[m].line))
        });
        let Some((k, line)) = found else { return sides };
        sides[k].line = line;
        // Neighbours on one line are one side.
        let first = (0..n).find(|&i| sides[i].line != sides[(i + n - 1) % n].line).unwrap_or(0);
        sides.rotate_left(first);
        let mut out: Vec<Side> = Vec::new();
        for s in sides {
            match out.last_mut().filter(|l| l.line == s.line && !bends(&l.pts, &s.pts)) {
                Some(l) => l.pts.extend(&s.pts[1..]),
                None => out.push(s),
            }
        }
        if out.len() == n {
            return out;
        }
        sides = out;
    }
}

/// Whether one line turns a real corner where it goes on, so both parts are sides of their own.
fn bends(a: &[Pt], b: &[Pt]) -> bool {
    let d = |p: Pt, q: Pt| (q.y - p.y).atan2(q.x - p.x);
    let t = d(b[0], b[1]) - d(a[a.len() - 2], a[a.len() - 1]);
    t.cos() < -0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(p: &[(f64, f64)]) -> Vec<Pt> {
        p.iter().map(|&(x, y)| Pt::new(x, y)).collect()
    }

    /// Two squares of 100 side by side, drawn with lines that run on past each other, and a loose line in the left one.
    fn window() -> Vec<Vec<Pt>> {
        vec![
            line(&[(-20., 0.), (220., 0.)]),
            line(&[(-20., 100.), (220., 100.)]),
            line(&[(0., -20.), (0., 120.)]),
            line(&[(100., -20.), (100., 120.)]),
            line(&[(200., -20.), (200., 120.)]),
            line(&[(30., 30.), (50., 60.)]),
        ]
    }

    fn area(s: &[Side]) -> f64 {
        signed_area(&s.iter().flat_map(|s| s.pts[..s.pts.len() - 1].to_vec()).collect::<Vec<_>>())
    }

    #[test]
    fn the_area_around_a_place_is_found() {
        let s = around(&window(), &[Pt::new(20., 80.)]).unwrap();
        assert_eq!(s.len(), 4);
        assert!((area(&s) - 1e4).abs() < 1e-6);
        assert_eq!(s.iter().map(|s| s.line).collect::<HashSet<_>>(), HashSet::from([0, 1, 2, 3]));
    }

    #[test]
    fn areas_that_touch_become_one_and_a_second_click_takes_one_away() {
        let (a, b) = (Pt::new(20., 80.), Pt::new(150., 50.));
        let s = around(&window(), &[a, b]).unwrap();
        assert!((area(&s) - 2e4).abs() < 1e-6 && s.len() == 4, "the long sides stay whole: {s:?}");
        assert!((area(&around(&window(), &[a, b, a]).unwrap()) - 1e4).abs() < 1e-6);
        assert!(around(&window(), &[a, a]).unwrap().is_empty());
    }

    #[test]
    fn open_places_and_loose_areas_are_said() {
        assert!(around(&window(), &[Pt::new(210., 50.)]).is_err());
        let mut l = window();
        l.push(line(&[(300., 0.), (400., 0.), (400., 100.), (300., 100.), (300., 0.)]));
        assert!(around(&l, &[Pt::new(350., 50.)]).is_ok());
        assert!(around(&l, &[Pt::new(350., 50.), Pt::new(20., 80.)]).is_err());
    }

    #[test]
    fn ends_that_almost_meet_do_meet_but_a_real_gap_stays_open() {
        let square = |gap: f64| vec![line(&[(0., 0.), (100., 0.)]), line(&[(100., gap), (100., 100.)]), line(&[(100., 100.), (0., 100.)]), line(&[(0., 100.), (0., 0.)])];
        assert_eq!(around(&square(0.05), &[Pt::new(50., 50.)]).unwrap().len(), 4);
        assert!(around(&square(1.0), &[Pt::new(50., 50.)]).is_err());
    }

    #[test]
    fn a_tiny_cut_off_corner_goes_back_to_the_crossing() {
        let mut l = window();
        l.push(line(&[(-0.3, 0.9), (0.9, -0.3)]));
        let s = around(&l, &[Pt::new(20., 80.)]).unwrap();
        assert!(s.len() == 4 && (area(&s) - 1e4).abs() < 1e-6, "{} {s:?}", area(&s));
        // A real slanted corner stays.
        l.push(line(&[(-5., 15.), (15., -5.)]));
        assert_eq!(around(&l, &[Pt::new(20., 80.)]).unwrap().len(), 5);
    }

    #[test]
    fn a_line_almost_on_top_of_a_side_does_not_break_it() {
        let mut l = window();
        // Weaves around the bottom line within a tenth of a millimetre.
        l.push(line(&[(10., 0.05), (40., -0.05), (70., 0.05), (90., -0.05)]));
        let s = around(&l, &[Pt::new(20., 80.)]).unwrap();
        assert!(s.len() == 4 && s.iter().all(|s| s.line != 6), "{:?}", s.iter().map(|s| s.line).collect::<Vec<_>>());
    }

    #[test]
    fn a_curve_that_closes_on_itself_is_an_area() {
        let ring: Vec<Pt> = (0..=60).map(|k| Pt::new(50. * (k as f64 / 60. * std::f64::consts::TAU).cos(), 50. * (k as f64 / 60. * std::f64::consts::TAU).sin())).collect();
        let s = around(&[ring.clone()], &[Pt::new(3., 4.)]).unwrap();
        assert!((area(&s) - 7840.).abs() < 20., "{}", area(&s));
        // Cut in half by a line.
        let s = around(&[ring, line(&[(-80., 0.), (80., 0.)])], &[Pt::new(3., 14.)]).unwrap();
        assert!(s.len() == 2 && (area(&s) - 3920.).abs() < 20.);
    }
}
