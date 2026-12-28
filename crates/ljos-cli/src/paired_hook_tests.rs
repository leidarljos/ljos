use super::{
    hook_events_of, hook_location, paired_events, served_events, standalone_hooks, write_file,
};
use serde_json::{json, Value};

fn settings(names: &[String]) -> Value {
    let mut data = json!({"hooks": {}});
    for name in names {
        data["hooks"][name.as_str()] =
            json!([{"hooks":[{"type":"command","command":"/opt/seat/bin/ljos hook"}]}]);
    }
    data
}

#[test]
fn a_split_hook_needs_every_declared_event() {
    let _env_read = crate::test_env_read_lock();
    let rows: super::Harnesses = toml::from_str(super::HARNESSES_EXAMPLE).unwrap();
    let mut harness = rows
        .harness
        .into_iter()
        .find(|h| paired_events(h).is_some())
        .unwrap();
    let required = hook_events_of(&harness);
    assert_eq!(required.len(), 8);
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.json");
    harness.hooks = Some(file.display().to_string());
    assert!(standalone_hooks(&harness).is_none());
    let mut shared = settings(&required);
    let separate = "PostToolUseFailure";
    shared["hooks"][separate][0]["hooks"][0]["command"] = json!("another hook");
    let beside = served_events(&shared);
    assert_eq!(beside.len(), 7);
    assert!(hook_location(&file, &required, &beside).is_none());
    write_file(&file, settings(&[separate.to_string()]).to_string()).unwrap();
    let shown = hook_location(&file, &required, &beside).unwrap();
    assert!(
        shown.contains("settings.json") && shown.contains("shared settings"),
        "{shown}"
    );
    write_file(&file, settings(&[]).to_string()).unwrap();
    assert!(hook_location(&file, &required, &beside).is_none());
    assert!(hook_location(&file, &required, &[]).is_none());
    write_file(&file, settings(&required).to_string()).unwrap();
    assert_eq!(
        hook_location(&file, &required, &[]).as_deref(),
        file.to_str()
    );
    harness.hooks_trust = Some("trust".into());
    assert_eq!(standalone_hooks(&harness), file.to_str());
}

#[test]
fn full_shared_coverage_needs_no_second_file() {
    let _env_read = crate::test_env_read_lock();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("absent.json");
    let required = vec!["Stop".to_string(), "SessionEnd".to_string()];
    let beside = served_events(&settings(&required));
    assert_eq!(
        hook_location(&file, &required, &beside).as_deref(),
        Some("shared settings")
    );
    assert!(hook_location(&file, &required, &beside[..1]).is_none());
    assert!(hook_location(&file, &[], &beside).is_none());
    assert!(!file.exists());
}
