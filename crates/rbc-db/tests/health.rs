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

#[test]
fn interrupted_upgrade_preserves_the_previous_version() {
    let path = std::env::temp_dir().join(format!("rbc-interrupt-{}.db", std::process::id()));
    let file = path.to_str().unwrap();
    assert!(!path.exists());
    {
        let db = Db::open(file).unwrap();
        db.connection_for_test().execute_batch("DROP TABLE repetition;
 UPDATE schema_meta SET value='17' WHERE key='version';
 CREATE TRIGGER interrupt BEFORE INSERT ON schema_meta WHEN NEW.value='18' BEGIN SELECT RAISE(ABORT,'interrupted'); END;").unwrap();
    }
    assert!(Db::open(file).is_err());
    assert_eq!(health_report(&path).unwrap()["schema"], 17);
    {
        let raw = rusqlite::Connection::open(&path).unwrap();
        assert!(!raw.table_exists(None, "repetition").unwrap());
        raw.execute_batch("DROP TRIGGER interrupt").unwrap();
    }
    assert_eq!(
        Db::open(file).unwrap().schema_version().unwrap(),
        rbc_db::SCHEMA_VERSION
    );
    std::fs::remove_file(path).unwrap();
}
