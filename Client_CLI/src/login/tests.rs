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
    assert!(v
        .save(10001, &operation(), &[9; 32], &[7; 32], &[])
        .is_err());
    v.save(10001, &operation(), &[9; 32], &[7; 32], &[6; 32])
        .unwrap();
    let patch = rl::UpdateProfileRequest {
        operation_id: operation(),
        gender: Some("  custom  ".into()),
        ..Default::default()
    };
    v.set_profile(10001, Some(&patch)).unwrap();
    let submitted = operation();
    v.set_submission(
        10002,
        Some(vault::Submission::new(submitted.clone(), 12, "draft")),
    )
    .unwrap();
    assert!(v.set_profile(10001, Some(&patch)).is_err());
    let refresh_id = v.saved.as_ref().unwrap().operation.clone();
    drop(v);
    assert!(Vault::at(&dir, host, b"other").unwrap().saved.is_none());
    let mut v = Vault::at(&dir, host, b"ca").unwrap();
    assert_eq!(device, v.device);
    let s = v.saved.as_ref().unwrap();
    let pending = v.submission(10002).unwrap();
    assert_eq!(pending.operation, submitted);
    assert!(pending.matches(12, "draft"));
    assert!(!pending.matches(13, "draft"));
    assert!(!pending.matches(12, "edited"));
    assert_eq!(s.operation, refresh_id);
    assert_eq!(s.refresh, vec![7; 32]);
    assert!(s.device_secret == [6; 32]);
    assert!(v.pending_profile(10002).is_err());
    let id = s.id.clone();
    assert!(v.save(10001, &id, &[3; 32], &[4; 32], &[5; 32]).is_err());
    v.save(10001, &id, &[3; 32], &[4; 32], &[6; 32]).unwrap();
    assert!(v.saved.as_ref().unwrap().device_secret == [6; 32]);
    assert_eq!(v.submission(10002).unwrap().operation, submitted);
    assert_eq!(v.pending_profile(10001).unwrap(), Some(patch));
    v.save(10002, &operation(), &[3; 32], &[4; 32], &[8; 32])
        .unwrap();
    assert!(v.saved.as_ref().unwrap().device_secret == [8; 32]);
    assert!(v.pending_profile(10002).unwrap().is_none());
    assert!(v.submitted_rooms().is_empty());
    v.clear().unwrap();
    drop(v);
    assert!(Vault::at(&dir, host, b"ca").unwrap().saved.is_none());
    for p in std::fs::read_dir(&dir).unwrap() {
        std::fs::remove_file(p.unwrap().path()).unwrap();
    }
    std::fs::remove_dir(dir).unwrap();
}
