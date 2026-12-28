use rbc_db::{Db, health_report};
#[test]
fn reporting_never_creates_or_upgrades() {
    let dir = std::env::temp_dir().join(format!("rbc-health-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("library.sqlite");
    assert!(health_report(&path).is_err());
    assert!(!path.exists());
    drop(Db::open(path.to_str().unwrap()).unwrap());
    let bytes = std::fs::read(&path).unwrap();
    let report = health_report(&path).unwrap();
    assert_eq!(report["orphan_cards"], 0);
    assert_eq!(report["quick_check"], "ok");
    assert_eq!(bytes, std::fs::read(&path).unwrap());
    std::fs::remove_dir_all(dir).unwrap();
}
