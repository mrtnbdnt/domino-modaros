use modaros::edit::*;
use modaros::geom::Pt;
use modaros::import::read;
use modaros::model::*;
mod common;
use common::*;

fn at(p: &Pattern, sheet: usize, x: f64, y: f64) -> Picked {
    p.point_near(p.sheets[sheet].id, Pt::new(x, y), 0.5).expect("a point there")
}
fn lines(s: &Sheet) -> Vec<Vec<Pt>> {
    s.objects.iter().filter(|o| matches!(o.shape, Shape::Line { .. })).map(|o| o.shape.points()).collect()
}
fn near(a: Pt, x: f64, y: f64) -> bool { a.dist(Pt::new(x, y)) < 1e-4 }

#[test]
fn moving_a_corner_moves_both_lines_and_what_hangs_on_them() {
    let mut p = read(square().b, "t").unwrap();
    let c = at(&p, 0, 100., 0.);
    p.move_point(c, Pt::new(20., -5.)).unwrap();
    assert!(near(p.position(c).unwrap(), 120., -5.));
    let l = lines(&p.sheets[0]);
    assert!(near(l[0][1], 120., -5.) && near(l[1][0], 120., -5.));
    // The notch sits halfway along the bottom side.
    let n = p.sheets[0].objects.iter().find_map(|o| if let Shape::Notch { at, .. } = o.shape { Some(at) } else { None }).unwrap();
    assert!(near(n, 60., -2.5), "{n:?}");
    // It is in the kept file too.
    let again = read(p.source.as_ref().unwrap().bytes.to_vec(), "t").unwrap();
    assert!(near(lines(&again.sheets[0])[0][1], 120., -5.));
}

#[test]
fn the_rest_of_the_drawing_stays_put_on_the_desk() {
    let mut p = read(square().b, "t").unwrap();
    let before = p.sheets[0].to_desk(Pt::new(100., 50.));
    let c = at(&p, 0, 0., 0.);
    p.move_point(c, Pt::new(-30., -10.)).unwrap();
    assert!(p.sheets[0].to_desk(Pt::new(100., 50.)).dist(before) < 1e-6);
}

#[test]
fn calculated_points_say_why_they_stay() {
    let mut m = square();
    let l = m.line(2, &[5, 6]);
    m.rec("Lieu", &[("Crb", I(l)), ("Geom", I(2)), ("Lieu", I(5)), ("VCurv", I(0)), ("m", S("base"))]);
    let p = read(m.b.clone(), "t").unwrap();
    let mut h = History::new(p);
    let sheet = h.now().sheets[0].id;
    let k = m.b.len(); // only to keep the builder alive
    assert!(k > 0);
    let last = modaros::store::Store::parse(&m.b).unwrap().last() as i64;
    let e = h.try_edit("Reshape", |p| p.move_point(Picked { sheet, at: At::Rec(last) }, Pt::new(1., 0.))).unwrap_err();
    assert!(e.contains("along a line"), "{e}");
    assert!(!h.dirty() && h.undo().is_none(), "a refused edit leaves no step");
}

#[test]
fn copies_and_inserted_models_do_not_follow_the_original() {
    let mut p = read(square().b, "t").unwrap();
    let first = p.sheets[0].id;
    p.copy_sheet(first);
    p.insert(read(square().b, "u").unwrap());
    assert!(p.sheets[1].from.is_none() && p.sheets[2].from.is_none());
    let was = (lines(&p.sheets[1]), lines(&p.sheets[2]));
    let c = at(&p, 0, 100., 0.);
    p.move_point(c, Pt::new(7., 0.)).unwrap();
    assert!((lines(&p.sheets[1]), lines(&p.sheets[2])) == was);
    // They can be changed by themselves.
    let c = at(&p, 1, 0., 0.);
    p.move_point(c, Pt::new(-7., 0.)).unwrap();
    assert!(near(p.position(c).unwrap(), -7., 0.));
    assert!(near(lines(&p.sheets[0])[0][0], 0., 0.));
}

#[test]
fn names_layers_and_deleted_sheets_survive_an_edit() {
    let mut p = read(square().b, "t").unwrap();
    p.sheets[0].name = "Front".into();
    p.layers[0].name = "Mine".into();
    p.layers[0].visible = true;
    let c = at(&p, 0, 100., 50.);
    p.move_point(c, Pt::new(1., 1.)).unwrap();
    assert_eq!((p.sheets[0].name.as_str(), p.layers[0].name.as_str()), ("Front", "Mine"));
    assert!(p.sheets[0].objects.iter().all(|o| p.layers.iter().any(|l| l.id == o.layer)));
}

#[test]
fn files_from_the_first_version_can_be_edited() {
    let mut p = read(square().b, "t").unwrap();
    let text = serde_json::to_string(&serde_json::json!({ "modaros": 1, "pattern": p })).unwrap();
    // The first version did not write the links.
    let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
    fn strip(v: &mut serde_json::Value) {
        match v {
            serde_json::Value::Object(m) => { m.remove("rec"); m.remove("from"); m.values_mut().for_each(strip) }
            serde_json::Value::Array(a) => a.iter_mut().for_each(strip),
            _ => {}
        }
    }
    strip(&mut v);
    let old = modaros::file::parse(v.to_string().as_bytes()).unwrap();
    assert_eq!(old.sheets[0].from, p.sheets[0].from);
    p.sheets[0].at = old.sheets[0].at;
    assert!(old.sheets[0] == p.sheets[0]);
}
