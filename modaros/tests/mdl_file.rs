use modaros::edit::{At, Picked};
use modaros::geom::Pt;
use modaros::import::read;
use modaros::mdl_file::*;
use modaros::model::*;
mod common;
use common::*;

fn dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("modaros-mdl-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn saves_a_new_file_that_opens_with_the_changes() {
    let (m, c, _) = graded();
    let d = dir("new");
    let original = d.join("a.mdl");
    std::fs::write(&original, &m.b).unwrap();
    let mut p = modaros::import::open(&original).unwrap();
    let k = Picked { sheet: p.sheets[0].id, at: At::Rec(c[1] as i64) };
    p.move_point(k, Pt::new(7., 0.)).unwrap();
    let to = d.join("b.mdl");
    save(&p, &to).unwrap();
    let q = modaros::import::open(&to).unwrap();
    assert_eq!(q.position(Picked { sheet: q.sheets[0].id, ..k }), Some(Pt::new(107., 0.)));
    // Neither the original nor any other file is ever replaced, and nothing is left lying about.
    for f in [&original, &to] {
        let was = std::fs::read(f).unwrap();
        assert!(save(&p, f).unwrap_err().contains("already a file"));
        assert_eq!(std::fs::read(f).unwrap(), was);
    }
    assert_eq!(std::fs::read(&original).unwrap(), m.b);
    assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn a_file_that_differs_is_not_let_through() {
    let (m, c, _) = graded();
    let p = read(m.b.clone(), "t").unwrap();
    assert_eq!(check(&p, m.b.clone()), Ok(()));
    let k = Picked { sheet: p.sheets[0].id, at: At::Rec(c[1] as i64) };
    // Moved in every size.
    let mut q = p.clone();
    q.move_point(k, Pt::new(0.5, 0.)).unwrap();
    let bytes = |p: &Pattern| p.source.as_ref().unwrap().bytes.to_vec();
    assert_eq!(check(&p, bytes(&q)).unwrap_err(), "SQ is not the same in the file");
    // The same in the base size, and different in the others.
    let mut s = modaros::store::Store::parse(&m.b).unwrap();
    let reg = s.int(s.ints(c[1] as i64, "Loi")[0], "Reg");
    let twice: Vec<f64> = s.floats(reg, "x").iter().map(|x| x * 2.).collect();
    s.set_floats(reg, "x", &twice).unwrap();
    let e = check(&p, s.bytes()).unwrap_err();
    assert!(e.contains("SQ in size"), "{e}");
    assert!(check(&p, m.b[..m.b.len() - 3].to_vec()).is_err());
}

#[test]
fn says_what_an_mdl_cannot_hold() {
    let mut p = read(graded().0.b, "t").unwrap();
    assert_eq!(left_out(&p), Ok(vec![]));
    let s = p.sheets[0].id;
    p.sheet_mut(s).unwrap().name = "NEW".into();
    p.add_sheet("mine");
    let l = left_out(&p).unwrap();
    assert!(l.len() == 2 && l[0].contains("NEW (SQ") && l[1].contains("mine"), "{l:?}");
    p.delete_sheet(s);
    assert!(left_out(&p).unwrap().iter().any(|l| l.contains("SQ was deleted")));
    assert!(left_out(&Pattern::new("x")).unwrap_err().contains(".mdro"));
}
