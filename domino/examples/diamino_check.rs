//! Checks the Diamino bridge on real files:
//! `cargo run --example diamino_check -- MARKER.PLX MARKER.dxf [OUT.PLX [move]]`
//! Imports the marker, exports it again unchanged and compares every placement line.
//! With OUT and "move", also writes a test marker with pieces moved, turned and mirrored.

use domino::diamino;
use domino::geom::Pt;

/// How far points along `a`'s edges reach inside `b` (0 if none do).
fn depth(a: &[Pt], b: &[Pt]) -> f64 {
    let seg = |p: Pt, u: Pt, v: Pt| {
        let (dx, dy) = (v.x - u.x, v.y - u.y);
        let l = dx * dx + dy * dy;
        let t = if l > 0.0 { (((p.x - u.x) * dx + (p.y - u.y) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
        p.dist(Pt::new(u.x + t * dx, u.y + t * dy))
    };
    let mut worst = 0.0f64;
    for k in 0..a.len() {
        let (u, v) = (a[k], a[(k + 1) % a.len()]);
        for s in 0..=10 {
            let t = s as f64 / 10.0;
            let p = Pt::new(u.x + t * (v.x - u.x), u.y + t * (v.y - u.y));
            if domino::geom::point_in_polygon(p, b) {
                let d = (0..b.len()).map(|e| seg(p, b[e], b[(e + 1) % b.len()])).fold(f64::MAX, f64::min);
                worst = worst.max(d);
            }
        }
    }
    worst
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: diamino_check MARKER.PLX MARKER.dxf [OUT.PLX [move]]");
        std::process::exit(2);
    }
    let plx = String::from_utf8_lossy(&std::fs::read(&args[1]).expect("read plx")).into_owned();
    // "models" instead of a DXF: take the shapes from Diamino's model files next to the PLX.
    let im = if args[2] == "models" {
        let dir = std::path::Path::new(&args[1]).parent().unwrap().to_path_buf();
        let load = diamino::models_in(&dir);
        diamino::import_models(&plx, &load).unwrap_or_else(|e| panic!("import failed: {e}"))
    } else {
        let dxf = String::from_utf8_lossy(&std::fs::read(&args[2]).expect("read dxf")).into_owned();
        diamino::import(&plx, &dxf).unwrap_or_else(|e| panic!("import failed: {e}"))
    };
    let m = &im.marker;
    println!("{}: width {} mm, {} pieces, {} copies, {} placed, length {:.1} mm, efficiency {:.2} %", m.name, m.fabric_width, m.pieces.len(), m.instances.len(), m.placed_count(), m.length(), m.efficiency());
    for w in &im.warnings {
        println!("  warning: {w}");
    }
    // Pieces Domino thinks overlap (or leave the fabric) in a marker Diamino accepted.
    let bad = m.problems();
    let shapes: Vec<_> = (0..m.instances.len()).map(|i| m.placed_shape(i)).collect();
    for i in (0..bad.len()).filter(|&i| bad[i]) {
        let si = shapes[i].as_ref().unwrap();
        let bi = domino::geom::BBox::of(si);
        let mut why = Vec::new();
        if bi.min.x < -0.01 || bi.min.y < -0.01 || bi.max.y > m.fabric_width + 0.01 {
            why.push(format!("fabric edge (y {:.3}..{:.3}, x from {:.3})", bi.min.y, bi.max.y, bi.min.x));
        }
        for j in (0..bad.len()).filter(|&j| j != i) {
            if let Some(sj) = &shapes[j] {
                if domino::geom::polygons_overlap(si, sj) {
                    why.push(format!("overlaps {} by {:.2} mm", m.pieces[m.instances[j].def].name, depth(si, sj).max(depth(sj, si))));
                }
            }
        }
        println!("  problem: {} {}: {}", m.pieces[m.instances[i].def].name, m.pieces[m.instances[i].def].size, why.join(", "));
    }
    let (text, notes) = diamino::export(m, 0).expect("export");
    for n in &notes {
        println!("  note: {n}");
    }
    let doc0 = diamino::PlxDoc::parse(&plx).unwrap();
    let doc1 = diamino::PlxDoc::parse(&text).unwrap();
    let fields = ["IXOR", "IYOR", "IXDI", "IYDI", "ISRF", "IGRS", "IGRF", "IFRS", "IFRF"];
    let mut worst = 0i64;
    let mut differ = 0;
    for (a, b) in doc0.records("IGEO").into_iter().zip(doc1.records("IGEO")) {
        let row = |d: &diamino::PlxDoc, l| fields.iter().map(|f| d.get_i(l, "IGEO", f)).collect::<Vec<_>>();
        let (r0, r1) = (row(&doc0, a), row(&doc1, b));
        let d = r0.iter().zip(&r1).take(4).map(|(x, y)| (x - y).abs()).max().unwrap_or(0);
        worst = worst.max(d);
        let area = (r0[4] - r1[4]).abs() as f64 / r0[4].max(1) as f64;
        if d > 2 || r0[5..] != r1[5..] || area > 0.01 {
            differ += 1;
            println!("  IGEO {}: was {:?} now {:?}", doc0.get(a, "IGEO", "INUM"), r0, r1);
        }
    }
    println!("round trip: {differ} placements differ; largest position/size change {worst} tenths of a mm");
    let changed: Vec<&str> = text.lines().zip(plx.lines()).filter(|(a, b)| a != b).map(|(a, _)| a).collect();
    println!("lines rewritten by an unchanged export: {} {:?}", changed.len(), changed.iter().map(|l| l.chars().take(40).collect::<String>()).collect::<Vec<_>>());

    if args.get(3).map(String::as_str) == Some("nest") && args.len() > 4 {
        // What F9 does in the app: place every piece automatically, then save for Diamino.
        let mut m = im.marker.clone();
        let r = domino::nest::auto_nest(&mut m, domino::nest::NestOptions { keep_placed: false, ..Default::default() });
        m.name = std::path::Path::new(&args[4]).file_stem().unwrap().to_string_lossy().into_owned();
        let bad = m.problems().iter().filter(|b| **b).count();
        println!("nested {} of {} copies: length {:.1} mm, efficiency {:.2} %, {bad} problems, {} ms", r.placed, m.instances.len(), m.length(), m.efficiency(), r.millis);
        let (text, notes) = diamino::export(&m, 1_798_100_000).expect("export");
        for n in &notes {
            println!("  note: {n}");
        }
        std::fs::write(&args[4], text).expect("write");
        println!("wrote {}", args[4]);
        return;
    }

    if args.get(3).map(String::as_str) == Some("dump") && args.len() > 4 {
        // Base outlines in Diamino's frame (y up), one line per piece: name, size, then x y pairs in mm.
        let mut s = String::new();
        for p in &m.pieces {
            s.push_str(&format!("{}\t{}", p.name, p.size));
            for q in domino::geom::normalize(&p.outline.iter().map(|q| Pt::new(q.x, -q.y)).collect::<Vec<_>>()) {
                s.push_str(&format!("\t{:.2} {:.2}", q.x, q.y));
            }
            s.push('\n');
        }
        std::fs::write(&args[4], s).expect("write dump");
        println!("wrote {}", args[4]);
        return;
    }

    if args.get(3).map(String::as_str) == Some("shapes") && args.len() > 5 {
        // Compares each piece's base outline with a reference import (e.g. the marker the test was
        // made from). If Diamino had turned or mirrored a copy differently from what the PLX says,
        // undoing the orientation code would give a different base outline.
        let rp = String::from_utf8_lossy(&std::fs::read(&args[4]).expect("read ref plx")).into_owned();
        let rd = String::from_utf8_lossy(&std::fs::read(&args[5]).expect("read ref dxf")).into_owned();
        let r = diamino::import(&rp, &rd).unwrap_or_else(|e| panic!("reference import failed: {e}")).marker;
        // Largest distance from a point of one outline to the other outline (not just its corners).
        let seg = |p: Pt, u: Pt, v: Pt| {
            let (dx, dy) = (v.x - u.x, v.y - u.y);
            let l = dx * dx + dy * dy;
            let t = if l > 0.0 { (((p.x - u.x) * dx + (p.y - u.y) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
            p.dist(Pt::new(u.x + t * dx, u.y + t * dy))
        };
        let near = |a: &[Pt], b: &[Pt]| a.iter().map(|&p| (0..b.len()).map(|k| seg(p, b[k], b[(k + 1) % b.len()])).fold(f64::MAX, f64::min)).fold(0.0, f64::max);
        let mut worst = 0.0f64;
        for p in &m.pieces {
            let Some(q) = r.pieces.iter().find(|q| q.name == p.name && q.size == p.size) else {
                println!("  {} {}: not in the reference", p.name, p.size);
                continue;
            };
            let d = near(&p.outline, &q.outline).max(near(&q.outline, &p.outline));
            worst = worst.max(d);
            if d > 0.5 {
                println!("  {} {}: outline differs by {d:.2} mm", p.name, p.size);
            }
        }
        println!("shapes: largest outline difference {worst:.2} mm over {} pieces", m.pieces.len());
        let codes: std::collections::BTreeMap<_, usize> = doc0.records("IGEO").into_iter().fold(Default::default(), |mut c, l| {
            *c.entry(doc0.get_i(l, "IGEO", "IGRS")).or_default() += 1;
            c
        });
        println!("orientation codes in the file: {codes:?}");
        return;
    }

    if args.len() > 3 {
        let mut m = im.marker.clone();
        if args.get(4).map(String::as_str) == Some("move") {
            // A visible change Diamino must reproduce: everything 100 mm further along the marker;
            // small pieces turned a quarter, big ones alternately mirrored and turned 180°.
            let w = m.fabric_width;
            for i in 0..m.instances.len() {
                let bb = domino::geom::BBox::of(&m.shape(i));
                let x = &mut m.instances[i];
                if bb.width().max(bb.height()) < 300.0 {
                    x.rot = (x.rot + 1) % 4;
                } else if i % 2 == 0 {
                    x.flipped = !x.flipped;
                } else {
                    x.rot = (x.rot + 2) % 4;
                }
                let h = domino::geom::BBox::of(&m.shape(i)).height();
                let x = &mut m.instances[i];
                if let Some(p) = x.pos {
                    x.pos = Some(Pt::new(p.x + 100.0, p.y.clamp(0.0, (w - h).max(0.0))));
                }
            }
            m.name = format!("{}-DOMINO", m.name);
        }
        let (text, _) = diamino::export(&m, 1_798_100_000).expect("export");
        std::fs::write(&args[3], text).expect("write");
        println!("wrote {}", args[3]);
        for (i, x) in m.instances.iter().enumerate() {
            let s = m.shape(i);
            let bb = domino::geom::BBox::of(&s);
            println!("  piece {:?} {} {}: pos {:?} rot {} flip {} size {:.1} x {:.1}", x.diamino, m.pieces[x.def].name, m.pieces[x.def].size, x.pos.map(|p| (p.x, p.y)), x.rot, x.flipped, bb.width(), bb.height());
        }
    }
}
