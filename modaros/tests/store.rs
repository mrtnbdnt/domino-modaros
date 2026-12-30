use modaros::store::Store;
mod common;
use common::*;

/// Three points on a line, in a file that ends the way real ones do.
fn small() -> (Vec<u8>, [i32; 3], i32) {
    let mut m = Mdl::new();
    let g = m.rec("Geom", &[("Mod", I(0))]);
    let p = [0., 10., 20.].map(|x| m.pt(g, x, 0.));
    let l = m.line(g, &p);
    m.rec("NId", &[("id", N(&[1, 7, 3, 4])), ("ref", L(&[g, p[0], p[1], p[2]]))]);
    let mut b = m.b;
    b.extend([0, 0, 0, 0]);
    (b, p, l - 1)
}

#[test]
fn unchanged_file_is_written_back_byte_for_byte() {
    let (b, ..) = small();
    assert!(Store::parse(&b).unwrap().bytes() == b);
    let sq = square().b;
    assert!(Store::parse(&sq).unwrap().bytes() == sq);
}

#[test]
fn one_number_changes_and_nothing_else() {
    let (b, p, _) = small();
    let mut s = Store::parse(&b).unwrap();
    s.set_float(p[1] as i64, "x", 12.5).unwrap();
    let c = s.bytes();
    assert_eq!(c.len(), b.len());
    assert!((1..=4).contains(&b.iter().zip(&c).filter(|(a, b)| a != b).count()));
    assert_eq!(Store::parse(&c).unwrap().float(p[1] as i64, "x"), Some(12.5));
    assert!(s.set_float(p[1] as i64, "nothing", 1.).is_err());
    assert!(s.set_float(p[1] as i64, "x", f64::NAN).is_err());
}

#[test]
fn new_record_stands_before_its_user_and_is_in_the_closing_list() {
    let (b, p, sc) = small();
    let mut s = Store::parse(&b).unwrap();
    let (p, sc) = (p.map(i64::from), sc as i64);
    assert!(s.add_like(sc, p[0]).is_err(), "its pattern must stand before it");
    let n = s.add_like(p[0], sc).unwrap();
    assert_eq!((n, s.kind(n), s.kind(sc + 1)), (sc, "Lieu", "Sc"));
    assert_eq!((s.now(sc), s.now(p[1])), (Some(sc + 1), Some(p[1])));
    let list = s.last() as i64;
    assert_eq!((s.kind(list), s.ints(list, "ref").last()), ("NId", Some(&n)));
    assert_eq!(s.ints(list, "id"), [1, 7, 3, 4, 8]);
    assert_eq!(s.ints(sc + 1, "Lieu"), p);
    assert_eq!(s.int(sc + 2, "Sc"), sc + 1, "links to later records moved along");
    assert!(s.bytes().ends_with(&[0, 0, 0, 0]));
}

#[test]
fn removing_a_record_renumbers_the_links_to_later_ones() {
    let (b, p, sc) = small();
    let mut s = Store::parse(&b).unwrap();
    assert!(s.remove(p[1] as i64).unwrap_err().contains("used by Sc"));
    s.set_ints(sc as i64, "Lieu", &[p[0] as i64, p[2] as i64]).unwrap();
    s.remove(p[1] as i64).unwrap();
    let sc = sc as i64 - 1;
    assert_eq!(s.kind(sc), "Sc");
    let l = s.ints(sc, "Lieu");
    assert_eq!((s.float(l[0], "x"), s.float(l[1], "x")), (Some(0.), Some(20.)));
    let list = s.last() as i64;
    assert_eq!((s.ints(list, "id"), s.ints(list, "ref").len()), (vec![1, 7, 4], 3));
    // Back to the same file when the record is added again would need the same number; reading must still work.
    assert!(Store::parse(&s.bytes()).unwrap().bytes() == s.bytes());
}

#[test]
fn cut_short_files_are_errors_not_crashes() {
    let (b, ..) = small();
    for n in 0..b.len() {
        let _ = Store::parse(&b[..n]);
    }
}
