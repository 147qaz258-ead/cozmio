use super::*;

fn temp_project_dir() -> tempfile::TempDir {
    tempfile::tempdir().expect("failed to create temp dir")
}

#[test]
fn create_project_normal() {
    let project_dir = temp_project_dir();
    let project_path = project_dir.path().to_string_lossy().to_string();

    let result = create_project_inner(project_path.clone());
    assert!(
        result.is_ok(),
        "create_project should succeed for valid dir"
    );

    let entry = result.unwrap();
    assert_eq!(entry.path, project_path);
    assert!(!entry.name.is_empty());
    assert!(entry.last_opened_at > 0);

    let list = list_projects_inner().unwrap();
    assert!(list.iter().any(|e| e.path == project_path));
}

#[test]
fn create_project_inaccessible_path() {
    let result = create_project_inner("/nonexistent/path/that/does/not/exist".to_string());
    assert!(
        result.is_err(),
        "create_project should fail for nonexistent path"
    );
    assert!(
        result.unwrap_err().contains("path not accessible"),
        "error message should mention path not accessible"
    );
}

#[test]
fn list_projects_empty_and_with_entries() {
    let result = list_projects_inner();
    assert!(result.is_ok(), "list_projects should not error");

    let project_dir = temp_project_dir();
    let project_path = project_dir.path().to_string_lossy().to_string();
    create_project_inner(project_path.clone()).unwrap();

    let list = list_projects_inner().unwrap();
    assert!(
        list.iter().any(|e| e.path == project_path),
        "list should contain the added project"
    );
}

#[test]
fn delete_project() {
    let project_dir = temp_project_dir();
    let project_path = project_dir.path().to_string_lossy().to_string();

    create_project_inner(project_path.clone()).unwrap();
    let result = delete_project_inner(project_path.clone());
    assert!(result.is_ok(), "delete_project should succeed");

    let list = list_projects_inner().unwrap();
    assert!(
        !list.iter().any(|e| e.path == project_path),
        "deleted project should not appear in list"
    );

    let result2 = delete_project_inner(project_path.clone());
    assert!(
        result2.is_ok(),
        "deleting non-existent project should be ok"
    );
}

#[test]
fn folder_name_extracts_correctly() {
    assert_eq!(folder_name(r"C:\Users\test\my-project"), "my-project");
    assert_eq!(folder_name("/home/user/workspace"), "workspace");
    assert_eq!(folder_name("simple"), "simple");
    assert_eq!(folder_name(r"C:\Users\test\my-project\"), "my-project");
    assert_eq!(folder_name("/home/user/workspace/"), "workspace");
}

#[test]
fn set_active_project_validates_membership() {
    let result = set_active_project_inner("/absolutely/not/a/registered/project".to_string());
    assert!(
        result.is_err(),
        "set_active_project should reject paths not in the project list"
    );
}

#[test]
fn create_project_updates_existing() {
    let project_dir = temp_project_dir();
    let project_path = project_dir.path().to_string_lossy().to_string();

    let first = create_project_inner(project_path.clone()).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(10));
    let second = create_project_inner(project_path.clone()).unwrap();

    assert!(second.last_opened_at >= first.last_opened_at);
    let list = list_projects_inner().unwrap();
    let count = list.iter().filter(|e| e.path == project_path).count();
    assert_eq!(count, 1, "upsert should not duplicate entries");
}
