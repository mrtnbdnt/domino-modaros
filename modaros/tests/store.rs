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
fn new_record_stands_before_the_closing_list_and_is_in_it() {
    let (b, p, sc) = small();
    let mut s = Store::parse(&b).unwrap();
    let last = s.last() as i64;
    let n = s.add_like(p[0] as i64).unwrap();
    assert_eq!((n, s.kind(n), s.kind(n + 1)), (last, "Lieu", "NId"));
    assert_eq!(s.ints(n + 1, "ref").last(), Some(&n));
    assert_eq!(s.ints(n + 1, "id"), [1, 7, 3, 4, 8]);
    assert_eq!(s.ints(sc as i64, "Lieu"), p.map(i64::from));
    assert!(b.ends_with(&[0, 0, 0, 0]) && s.bytes().ends_with(&[0, 0, 0, 0]));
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
