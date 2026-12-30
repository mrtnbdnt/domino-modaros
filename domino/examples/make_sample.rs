//! Writes samples/demo-shirt-aama.dxf: a basic shirt (sizes S, M, L) in DXF-AAMA format.
//! Run: cargo run --example make_sample

use std::fmt::Write;

type P = (f64, f64);

fn bez(a: P, c: P, b: P, steps: usize) -> Vec<P> {
    (1..=steps)
        .map(|i| {
            let t = i as f64 / steps as f64;
            let u = 1.0 - t;
            (u * u * a.0 + 2.0 * u * t * c.0 + t * t * b.0, u * u * a.1 + 2.0 * u * t * c.1 + t * t * b.1)
        })
        .collect()
}

struct Piece {
    name: &'static str,
    qty: u32,
    outline: Vec<P>,
    grain: (P, P),
}

fn pieces() -> Vec<Piece> {
    let mut front = vec![(0.0, 0.0), (300.0, 0.0), (300.0, 520.0)];
    front.extend(bez((300.0, 520.0), (235.0, 560.0), (230.0, 740.0), 10));
    front.push((90.0, 770.0));
    front.extend(bez((90.0, 770.0), (85.0, 690.0), (0.0, 680.0), 8));

    let mut back = vec![(0.0, 0.0), (560.0, 0.0), (560.0, 520.0)];
    back.extend(bez((560.0, 520.0), (495.0, 560.0), (490.0, 750.0), 10));
    back.push((360.0, 780.0));
    back.extend(bez((360.0, 780.0), (280.0, 765.0), (200.0, 780.0), 6));
    back.push((70.0, 750.0));
    back.extend(bez((70.0, 750.0), (65.0, 560.0), (0.0, 520.0), 10));

    let mut sleeve = vec![(95.0, 0.0), (355.0, 0.0), (450.0, 470.0)];
    sleeve.extend(bez((450.0, 470.0), (400.0, 620.0), (225.0, 620.0), 10));
    sleeve.extend(bez((225.0, 620.0), (50.0, 620.0), (0.0, 470.0), 10));

    let mut collar = vec![(0.0, 0.0)];
    collar.extend(bez((0.0, 0.0), (210.0, -20.0), (420.0, 0.0), 10));
    collar.push((430.0, 80.0));
    collar.extend(bez((430.0, 80.0), (210.0, 70.0), (-10.0, 80.0), 10));

    let cuff = vec![(10.0, 0.0), (240.0, 0.0), (250.0, 10.0), (250.0, 110.0), (240.0, 120.0), (10.0, 120.0), (0.0, 110.0), (0.0, 10.0)];
    let pocket = vec![(0.0, 150.0), (0.0, 30.0), (65.0, 0.0), (130.0, 30.0), (130.0, 150.0)];
    let mut yoke = vec![(0.0, 0.0), (520.0, 0.0), (520.0, 90.0)];
    yoke.extend(bez((520.0, 90.0), (260.0, 120.0), (0.0, 90.0), 10));

    vec![
        Piece { name: "FRONT", qty: 2, outline: front, grain: ((150.0, 100.0), (150.0, 600.0)) },
        Piece { name: "BACK", qty: 1, outline: back, grain: ((280.0, 100.0), (280.0, 650.0)) },
        Piece { name: "SLEEVE", qty: 2, outline: sleeve, grain: ((225.0, 60.0), (225.0, 540.0)) },
        Piece { name: "COLLAR", qty: 2, outline: collar, grain: ((60.0, 40.0), (360.0, 40.0)) },
        Piece { name: "CUFF", qty: 4, outline: cuff, grain: ((30.0, 60.0), (220.0, 60.0)) },
        Piece { name: "POCKET", qty: 1, outline: pocket, grain: ((65.0, 30.0), (65.0, 130.0)) },
        Piece { name: "YOKE", qty: 2, outline: yoke, grain: ((60.0, 50.0), (460.0, 50.0)) },
    ]
}

fn pair(out: &mut String, code: i32, v: impl std::fmt::Display) {
    let _ = writeln!(out, "{code}\n{v}");
}

fn main() {
    let sizes = [("S", 0.95), ("M", 1.0), ("L", 1.05)];
    let mut out = String::new();
    pair(&mut out, 0, "SECTION");
    pair(&mut out, 2, "BLOCKS");
    let mut names = Vec::new();
    for (size, f) in sizes {
        for p in pieces() {
            let block = format!("{}_{}", p.name, size);
            names.push(block.clone());
            pair(&mut out, 0, "BLOCK");
            pair(&mut out, 8, 1);
            pair(&mut out, 2, &block);
            pair(&mut out, 70, 0);
            pair(&mut out, 10, 0);
            pair(&mut out, 20, 0);
            pair(&mut out, 0, "POLYLINE");
            pair(&mut out, 8, 1);
            pair(&mut out, 66, 1);
            pair(&mut out, 70, 1);
            for (x, y) in &p.outline {
                pair(&mut out, 0, "VERTEX");
                pair(&mut out, 8, 1);
                pair(&mut out, 10, format!("{:.2}", x * f));
                pair(&mut out, 20, format!("{:.2}", y * f));
            }
            pair(&mut out, 0, "SEQEND");
            pair(&mut out, 8, 1);
            let ((x1, y1), (x2, y2)) = p.grain;
            pair(&mut out, 0, "LINE");
            pair(&mut out, 8, 7);
            pair(&mut out, 10, format!("{:.2}", x1 * f));
            pair(&mut out, 20, format!("{:.2}", y1 * f));
            pair(&mut out, 11, format!("{:.2}", x2 * f));
            pair(&mut out, 21, format!("{:.2}", y2 * f));
            for text in [format!("Piece Name: {}", p.name), format!("Size: {size}"), format!("Quantity: {}", p.qty)] {
                pair(&mut out, 0, "TEXT");
                pair(&mut out, 8, 1);
                pair(&mut out, 10, 0);
                pair(&mut out, 20, 0);
                pair(&mut out, 40, 5);
                pair(&mut out, 1, text);
            }
            pair(&mut out, 0, "ENDBLK");
            pair(&mut out, 8, 1);
        }
    }
    pair(&mut out, 0, "ENDSEC");
    pair(&mut out, 0, "SECTION");
    pair(&mut out, 2, "ENTITIES");
    for n in &names {
        pair(&mut out, 0, "INSERT");
        pair(&mut out, 8, 1);
        pair(&mut out, 2, n);
        pair(&mut out, 10, 0);
        pair(&mut out, 20, 0);
    }
    pair(&mut out, 0, "TEXT");
    pair(&mut out, 8, 1);
    pair(&mut out, 10, 0);
    pair(&mut out, 20, 0);
    pair(&mut out, 40, 5);
    pair(&mut out, 1, "Units: METRIC");
    pair(&mut out, 0, "ENDSEC");
    pair(&mut out, 0, "EOF");

    std::fs::create_dir_all("samples").expect("create samples dir");
    std::fs::write("samples/demo-shirt-aama.dxf", out).expect("write sample");
    println!("Wrote samples/demo-shirt-aama.dxf ({} pieces)", names.len());
}
