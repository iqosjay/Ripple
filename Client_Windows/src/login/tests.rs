use super::*;

#[test]
fn validation_preserves_unicode_and_rejects_terminal_controls() {
    assert!(valid_password(&"🌊".repeat(15)));
    assert!(!valid_password(&"a".repeat(14)));
    assert!(!valid_password(&"a".repeat(129)));
    assert!(!valid_password("control\ncharacters"));
    assert!(!valid_password("                "));
    assert_eq!(clean("line\r\n\u{1b}[31m"), "line[31m");
}

#[test]
fn vault_survives_restart_is_bound_to_ca_and_rejects_concurrent_writers() {
    let dir = std::env::temp_dir().join(Uuid::new_v4().to_string());
    let host = "127.0.0.1:7444".parse().unwrap();
    let mut v = Vault::at(&dir, host, b"ca").unwrap();
    assert!(Vault::at(&dir, host, b"ca").is_err());
    let device = v.device;
    let session = pb::Session {
        access_token: vec![9; 32],
        refresh_token: vec![7; 32],
        session_id: operation(),
        ..Default::default()
    };
    v.save(session, 10001).unwrap();
    let refresh_id = v.saved.as_ref().unwrap().operation.clone();
    drop(v);
    assert!(Vault::at(&dir, host, b"other").unwrap().saved.is_none());
    let mut v = Vault::at(&dir, host, b"ca").unwrap();
    assert_eq!(device, v.device);
    let s = v.saved.as_ref().unwrap();
    assert_eq!(s.operation, refresh_id);
    assert_eq!(s.refresh, vec![7; 32]);
    v.clear().unwrap();
    drop(v);
    assert!(Vault::at(&dir, host, b"ca").unwrap().saved.is_none());
    for p in std::fs::read_dir(&dir).unwrap() {
        std::fs::remove_file(p.unwrap().path()).unwrap();
    }
    std::fs::remove_dir(dir).unwrap();
}
