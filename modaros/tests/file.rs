use modaros::file::*;
use modaros::geom::Pt;
use modaros::model::*;
use std::fs;

fn dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("modaros-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn sample() -> Pattern {
    let mut p = Pattern::new("shirt");
    let s = p.add_sheet("front");
    p.add_object(s, Shape::Point(Pt::new(0.1 + 0.2, 1.0 / 3.0)));
    p.source = Some(Source { name: "a.mdl".into(), bytes: std::sync::Arc::new((0..=255).collect()), not_understood: vec!["Loi".into()] });
    p
}

#[test]
fn round_trip_is_exact_and_keeps_source() {
    let f = dir("round").join("a.mdro");
    save(&sample(), &f).unwrap();
    assert_eq!(load(&f).unwrap(), sample());
}

#[test]
fn second_save_keeps_previous_as_bak() {
    let f = dir("bak").join("a.mdro");
    save(&sample(), &f).unwrap();
    save(&Pattern::new("second"), &f).unwrap();
    assert_eq!(load(&f).unwrap().name, "second");
    assert_eq!(load(&f.with_extension("mdro.bak")).unwrap().name, "shirt");
}

#[test]
fn failed_save_leaves_old_file() {
    let d = dir("ro");
    let f = d.join("a.mdro");
    save(&sample(), &f).unwrap();
    let mut perm = fs::metadata(&f).unwrap().permissions();
    perm.set_readonly(true);
    fs::set_permissions(&f, perm.clone()).unwrap();
    assert!(save(&Pattern::new("second"), &f).is_err());
    assert_eq!(load(&f).unwrap().name, "shirt");
    assert_eq!(fs::read_dir(&d).unwrap().count(), 1, "no leftovers");
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    fs::set_permissions(&f, perm).unwrap();
}

#[test]
fn damaged_files_are_errors() {
    let f = dir("bad").join("a.mdro");
    save(&sample(), &f).unwrap();
    let b = fs::read(&f).unwrap();
    fs::write(&f, &b[..b.len() / 2]).unwrap();
    assert!(load(&f).is_err());
    fs::write(&f, r#"{"modaros": 99, "pattern": {}}"#).unwrap();
    assert!(load(&f).unwrap_err().contains("newer version of Modaros"));
}

#[test]
fn recovery_is_found_and_cleared() {
    let d = dir("rec");
    write_recovery(&d, &sample(), Some(std::path::Path::new("C:/x/a.mdro"))).unwrap();
    let r = find_recovery(&d);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].original.as_deref(), Some(std::path::Path::new("C:/x/a.mdro")));
    assert_eq!(load(&r[0].file).unwrap(), sample());
    clear_recovery(&d);
    assert!(find_recovery(&d).is_empty());
}

#[test]
fn a_pattern_that_could_not_be_read_back_is_not_saved() {
    let mut p = Pattern::new("x");
    let s = p.add_sheet("a");
    p.add_object(s, Shape::Point(modaros::geom::Pt::new(f64::NAN, 1.0)));
    let f = std::env::temp_dir().join(format!("modaros-nan-{}.mdro", std::process::id()));
    assert!(modaros::file::save(&p, &f).is_err());
    assert!(!f.exists());
}
