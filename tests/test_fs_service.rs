#[path = "common/common.rs"]
pub mod common;

use common::create_temp_dir;
use common::create_temp_file;
use common::create_temp_file_info;
use common::get_temp_dir;
use common::setup_service;
use dirs::home_dir;
use grep::matcher::Match;
use rust_mcp_filesystem::error::ServiceError;
use rust_mcp_filesystem::fs_service::FileInfo;
use rust_mcp_filesystem::fs_service::FileSystemService;
use rust_mcp_filesystem::fs_service::utils::*;
use rust_mcp_filesystem::tools::EditOperation;
use std::fs::File as StdFile;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use tokio::fs as tokio_fs;
use zip::write::ZipWriter;

use crate::common::create_sub_dir;
use crate::common::create_test_file;
use crate::common::create_test_file_with_line_ending;
use crate::common::sort_duplicate_groups;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

#[tokio::test]
async fn test_try_new_success() {
    let temp_dir = get_temp_dir();
    let dir_path = temp_dir.to_str().unwrap().to_string();

    let result = FileSystemService::try_new(&[dir_path]);
    assert!(result.is_ok());
    let service = result.unwrap();
    assert_eq!(*service.allowed_directories().await, vec![temp_dir]);
}

#[test]
fn test_try_new_invalid_directory() {
    let result = FileSystemService::try_new(&["/does/not/exist".to_string()]);
    assert!(result.is_err());
    assert!(matches!(result, Err(ServiceError::InvalidConfig(_))));
}

#[tokio::test]
async fn test_allowed_directories() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let allowed = service.allowed_directories().await;
    assert_eq!(allowed.len(), 1);
    assert_eq!(allowed[0], temp_dir.join("dir1"));
}

#[tokio::test]
async fn test_validate_path_allowed() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = temp_dir.join("dir1").join("test.txt");
    create_temp_file(temp_dir.join("dir1").as_path(), "test.txt", "content");
    let result = service.resolve(&file_path).await;
    assert!(result.is_ok());
    assert_eq!(result.unwrap().display, file_path);
}

#[cfg(windows)]
#[tokio::test]
async fn test_allowed_directories_not_verbatim() {
    // Regression guard: allowed dirs must be de-verbatimized (`C:\...`, never
    // `\\?\C:\...`) — otherwise UNC shares leak as `\\?\UNC\...` and break.
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let allowed = service.allowed_directories().await;
    assert!(!allowed[0].to_string_lossy().starts_with(r"\\?\"));
    assert_eq!(allowed[0], temp_dir.join("dir1"));
}

#[cfg(windows)]
#[tokio::test]
async fn test_resolve_display_not_verbatim() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_temp_file(temp_dir.join("dir1").as_path(), "test.txt", "content");
    let resolved = service.resolve(&file_path).await.unwrap();
    assert!(!resolved.display.to_string_lossy().starts_with(r"\\?\"));
    assert_eq!(resolved.display, file_path);
}

#[cfg(windows)]
#[tokio::test]
async fn test_try_new_unc_nonexistent_share_fails() {
    // No share needed: an unreachable UNC root must produce an InvalidConfig
    // error rather than succeeding with a broken handle.
    let result =
        FileSystemService::try_new(&[r"\\nonexistent-server-xyz-12345\share\Movies".to_string()]);
    assert!(result.is_err());
    assert!(matches!(result, Err(ServiceError::InvalidConfig(_))));
}

#[tokio::test]
async fn test_validate_path_denied() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let outside_path = temp_dir.join("dir2").join("test.txt");
    let result = service.resolve(&outside_path).await;
    assert!(matches!(result, Err(ServiceError::FromString(_))));
}

#[tokio::test]
async fn test_path_traversal_rejected() {
    // CVE-style PoC: ../.. escape from inside the allowed root must be denied.
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let traversal = temp_dir
        .join("dir1")
        .join("..")
        .join("..")
        .join("dir2")
        .join("pwned.txt");
    let result = service.resolve(&traversal).await;
    assert!(matches!(result, Err(ServiceError::FromString(_))));
}

#[cfg(unix)]
#[tokio::test]
async fn test_path_traversal_with_symlink_rejected() {
    // Symlink in the allowed root pointing outside must be rejected for writes.
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let outside = temp_dir.join("dir2");
    std::fs::create_dir(&outside).unwrap();
    let symlink_path = temp_dir.join("dir1").join("link");
    std::os::unix::fs::symlink(&outside, &symlink_path).unwrap();
    let result = service.resolve(&symlink_path.join("target.txt")).await;
    assert!(matches!(result, Err(ServiceError::FromString(_))));
}

#[tokio::test]
async fn test_path_traversal_via_write_file_rejected() {
    // End-to-end: write_file with .. path must not escape the sandbox.
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let traversal_path = temp_dir
        .join("dir1")
        .join("..")
        .join("dir2")
        .join("pwned.txt");
    let result = service
        .write_file(&traversal_path, &"PWNED".to_string())
        .await;
    assert!(result.is_err());
    assert!(!traversal_path.exists());
    assert!(!temp_dir.join("dir2").join("pwned.txt").exists());
}

#[tokio::test]
async fn test_path_traversal_via_create_directory_rejected() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let traversal_path = temp_dir
        .join("dir1")
        .join("..")
        .join("dir2")
        .join("escape_dir");
    let result = service.create_directory(&traversal_path).await;
    assert!(result.is_err());
    assert!(!traversal_path.exists());
}

#[tokio::test]
async fn test_path_traversal_via_move_file_rejected() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let src = create_temp_file(&temp_dir.join("dir1"), "src.txt", "content");
    let dest = temp_dir
        .join("dir1")
        .join("..")
        .join("dir2")
        .join("moved.txt");
    let result = service.move_file(&src, &dest).await;
    assert!(result.is_err());
    assert!(src.exists());
    assert!(!dest.exists());
}

#[tokio::test]
async fn test_path_traversal_via_edit_save_to_rejected() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let src = create_temp_file(&temp_dir.join("dir1"), "src.txt", "foo = 1\n");
    let save_to = temp_dir
        .join("dir1")
        .join("..")
        .join("dir2")
        .join("escape.txt");
    let edits = vec![EditOperation {
        old_text: "foo = 1\n".into(),
        new_text: "foo = 2\n".into(),
    }];
    let result = service
        .apply_file_edits(&src, edits, Some(false), Some(&save_to), None)
        .await;
    assert!(result.is_err());
    assert!(!save_to.exists());
}

#[tokio::test]
async fn test_path_traversal_multiple_parent_dirs_rejected() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let traversal = temp_dir
        .join("dir1")
        .join("..")
        .join("..")
        .join("..")
        .join("..")
        .join("etc")
        .join("passwd");
    let result = service.resolve(&traversal).await;
    assert!(matches!(result, Err(ServiceError::FromString(_))));
}

#[tokio::test]
async fn test_path_traversal_existing_parent_resolves_correctly() {
    // Path with .. that canonicalizes to inside the allowed root should still work.
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let sub_dir = temp_dir.join("dir1").join("subdir");
    std::fs::create_dir(&sub_dir).unwrap();
    let file_path = sub_dir.join("..").join("subdir").join("test.txt");
    create_temp_file(&sub_dir, "test.txt", "content");
    let result = service.resolve(&file_path).await;
    assert!(result.is_ok());
    assert_eq!(result.unwrap().display, sub_dir.join("test.txt"));
}

#[tokio::test]
async fn test_path_traversal_nonexistent_with_existing_parent_rejected() {
    // Non-existent write target whose parent resolves outside the allowed root.
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let traversal = temp_dir
        .join("dir1")
        .join("..")
        .join("..")
        .join("dir2")
        .join("pwned.txt");
    let result = service.resolve(&traversal).await;
    assert!(matches!(result, Err(ServiceError::FromString(_))));
}

#[tokio::test]
async fn test_path_traversal_defence_in_depth_parent_dir() {
    // Defense-in-depth: even if normalization somehow leaves .., reject it.
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let traversal = temp_dir
        .join("dir1")
        .join("..")
        .join("dir2")
        .join("pwned.txt");
    let result = service.resolve(&traversal).await;
    assert!(matches!(result, Err(ServiceError::FromString(_))));
    // And the path itself should not have been created
    assert!(!traversal.exists());
}

#[test]
fn test_normalize_windows_drive_path_for_mounted_roots() {
    #[cfg(windows)]
    let expected_project = PathBuf::from("C:/Users/Peter/IdeaProjects");
    #[cfg(not(windows))]
    let expected_project = PathBuf::from("/mnt/c/Users/Peter/IdeaProjects");
    let expected_source = expected_project.join("WashlyServer/src/main.rs");

    assert_eq!(
        normalize_windows_drive_path(Path::new(
            r"C:\Users\Peter\IdeaProjects\WashlyServer\src\main.rs"
        )),
        expected_source
    );
    assert_eq!(
        normalize_windows_drive_path(Path::new(r"/c:\Users\Peter\IdeaProjects")),
        expected_project
    );
    assert_eq!(
        parse_file_path("file:///C:/Users/Peter/IdeaProjects").unwrap(),
        expected_project
    );
}

#[cfg(not(windows))]
#[tokio::test]
async fn test_validate_path_accepts_native_windows_path_inside_mounted_root() {
    let service = FileSystemService::try_new(&["/".to_string()]).unwrap();

    let result = service
        .resolve(Path::new(
            r"C:\Users\Peter\IdeaProjects\WashlyServer\src\main.rs",
        ))
        .await;

    assert_eq!(
        result.unwrap().display,
        PathBuf::from("/mnt/c/Users/Peter/IdeaProjects/WashlyServer/src/main.rs")
    );
}

#[cfg(not(windows))]
#[tokio::test]
async fn test_validate_path_rejects_native_windows_path_outside_mounted_root() {
    let temp_dir = get_temp_dir();
    let service = FileSystemService::try_new(&[temp_dir.to_str().unwrap().to_string()]).unwrap();

    let result = service
        .resolve(Path::new(r"C:\Users\Peter\Downloads\outside.txt"))
        .await;

    assert!(matches!(result, Err(ServiceError::FromString(_))));
}

#[cfg(not(windows))]
#[tokio::test]
async fn test_windows_drive_path_with_real_dir() {
    let temp_dir = get_temp_dir();
    let sub_dir = temp_dir.join("workdir");
    std::fs::create_dir(&sub_dir).unwrap();

    let service = FileSystemService::try_new(&[sub_dir.to_str().unwrap().to_string()]).unwrap();

    let result = service
        .resolve(Path::new(r"C:\does_not_exist\test.txt"))
        .await;

    assert!(matches!(result, Err(ServiceError::FromString(_))));
}

#[test]
fn test_normalize_line_endings() {
    let input = "line1\r\nline2\r\nline3";
    let normalized = normalize_line_endings(input);
    assert_eq!(normalized, "line1\nline2\nline3");
}

#[cfg(unix)]
#[tokio::test]
async fn test_dangling_symlink_write_escape_rejected() {
    // Reporter PoC: a dangling symlink inside the allowed dir pointing outside
    // must not let write_file create the target file outside the sandbox.
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let outside = temp_dir.join("outside");
    std::fs::create_dir(&outside).unwrap();
    let outside_target = outside.join("pwned.txt");
    let link_path = temp_dir.join("dir1").join("link");
    std::os::unix::fs::symlink(&outside_target, &link_path).unwrap();

    let result = service
        .write_file(&link_path, &"PWNED-VIA-SYMLINK-ESCAPE".to_string())
        .await;

    assert!(result.is_err());
    assert!(!outside_target.exists());
}

#[cfg(unix)]
#[tokio::test]
async fn test_write_file_through_symlink_to_existing_outside_rejected() {
    // A symlink to an existing file outside the sandbox must not be writable.
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let outside = temp_dir.join("outside");
    std::fs::create_dir(&outside).unwrap();
    let outside_target = outside.join("pwned.txt");
    std::fs::write(&outside_target, "original").unwrap();
    let link_path = temp_dir.join("dir1").join("link");
    std::os::unix::fs::symlink(&outside_target, &link_path).unwrap();

    let result = service
        .write_file(&link_path, &"PWNED-VIA-SYMLINK-ESCAPE".to_string())
        .await;

    assert!(result.is_err());
    assert_eq!(
        std::fs::read_to_string(&outside_target).unwrap(),
        "original"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn test_create_directory_through_symlink_rejected() {
    // create_directory must not follow a symlink out of the sandbox.
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let outside = temp_dir.join("outside");
    std::fs::create_dir(&outside).unwrap();
    let link_path = temp_dir.join("dir1").join("link");
    std::os::unix::fs::symlink(&outside, &link_path).unwrap();

    let result = service.create_directory(&link_path.join("sub")).await;

    assert!(result.is_err());
    assert!(!outside.join("sub").exists());
}

#[tokio::test]
async fn test_get_file_stats() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_temp_file(temp_dir.join("dir1").as_path(), "test.txt", "content");
    let result = service.get_file_stats(&file_path).await.unwrap();
    assert_eq!(result.size, 7); // "content" is 7 bytes
    assert!(result.is_file);
    assert!(!result.is_directory);
    assert!(result.created.is_some());
    assert!(result.modified.is_some());
    assert!(result.accessed.is_some());
}

#[tokio::test]
async fn test_get_file_stats_for_allowed_root() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let root_path = temp_dir.join("dir1");

    let result = service.get_file_stats(&root_path).await.unwrap();

    assert!(result.is_directory);
    assert!(!result.is_file);
}

#[tokio::test]
async fn test_zip_directory() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);

    let dir_path = temp_dir.join("dir1");
    create_temp_file(&dir_path, "file1.txt", "content1");
    create_temp_file(&dir_path, "file2.txt", "content2");
    let zip_path = dir_path.join("output.zip");
    let result = service
        .zip_directory(
            dir_path.to_str().unwrap().to_string(),
            "*.txt".to_string(),
            zip_path.to_str().unwrap().to_string(),
        )
        .await
        .unwrap();
    assert!(zip_path.exists());
    assert!(result.contains("Successfully compressed"));
    assert!(result.contains("output.zip"));
}

#[tokio::test]
async fn test_zip_directory_already_exists() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let dir_path = temp_dir.join("dir1");
    let zip_path = create_temp_file(&dir_path, "output.zip", "dummy");
    let result = service
        .zip_directory(
            dir_path.to_str().unwrap().to_string(),
            "*.txt".to_string(),
            zip_path.to_str().unwrap().to_string(),
        )
        .await;
    assert!(matches!(
        result,
        Err(ServiceError::IoError(ref e)) if e.kind() == std::io::ErrorKind::AlreadyExists
    ));
}

#[tokio::test]
async fn test_zip_files() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let dir_path = temp_dir.join("dir1");

    let file1 = create_temp_file(dir_path.as_path(), "file1.txt", "content1");
    let file2 = create_temp_file(dir_path.as_path(), "file2.txt", "content2");
    let zip_path = dir_path.join("output.zip");
    let result = service
        .zip_files(
            vec![
                file1.to_str().unwrap().to_string(),
                file2.to_str().unwrap().to_string(),
            ],
            zip_path.to_str().unwrap().to_string(),
        )
        .await
        .unwrap();
    assert!(zip_path.exists());
    assert!(result.contains("Successfully compressed 2 files"));
    assert!(result.contains("output.zip"));
}

#[tokio::test]
async fn test_zip_files_empty_input() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let zip_path = temp_dir.join("output.zip");
    let result = service
        .zip_files(vec![], zip_path.to_str().unwrap().to_string())
        .await;
    assert!(matches!(
        result,
        Err(ServiceError::IoError(ref e)) if e.kind() == std::io::ErrorKind::InvalidInput
    ));
}

#[tokio::test]
async fn test_unzip_file() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let dir_path = temp_dir.join("dir1");
    let file1 = create_temp_file(&dir_path, "file1.txt", "content1");
    let zip_path = dir_path.join("output.zip");
    service
        .zip_files(
            vec![file1.to_str().unwrap().to_string()],
            zip_path.to_str().unwrap().to_string(),
        )
        .await
        .unwrap();
    let extract_dir = dir_path.join("extracted");
    let result = service
        .unzip_file(zip_path.to_str().unwrap(), extract_dir.to_str().unwrap())
        .await
        .unwrap();
    assert!(extract_dir.join("file1.txt").exists());
    assert!(result.contains("Successfully extracted 1 file"));
}

#[tokio::test]
async fn test_unzip_file_non_existent() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let temp_dir = temp_dir.join("dir1");
    let zip_path = temp_dir.join("non_existent.zip");
    let extract_dir = temp_dir.join("extracted");
    let result = service
        .unzip_file(zip_path.to_str().unwrap(), extract_dir.to_str().unwrap())
        .await;

    assert!(matches!(
        result,
        Err(ServiceError::IoError(ref e)) if e.kind() == std::io::ErrorKind::NotFound
    ));
}

#[tokio::test]
async fn test_read_file() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_temp_file(temp_dir.join("dir1").as_path(), "test.txt", "content");
    let content = service.read_text_file(&file_path, false).await.unwrap();
    assert_eq!(content, "content");
}

#[tokio::test]
async fn test_read_text_file_with_line_numbers() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_temp_file(
        temp_dir.join("dir1").as_path(),
        "test.txt",
        "line1\nline2\nline3",
    );
    let content = service.read_text_file(&file_path, true).await.unwrap();
    assert_eq!(content, "     1 | line1\n     2 | line2\n     3 | line3");
}

#[tokio::test]
async fn test_read_text_file_without_line_numbers() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_temp_file(
        temp_dir.join("dir1").as_path(),
        "test.txt",
        "line1\nline2\nline3",
    );
    let content = service.read_text_file(&file_path, false).await.unwrap();
    assert_eq!(content, "line1\nline2\nline3");
}

#[tokio::test]
async fn test_read_text_file_with_line_numbers_empty_file() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_temp_file(temp_dir.join("dir1").as_path(), "empty.txt", "");
    let content = service.read_text_file(&file_path, true).await.unwrap();
    assert_eq!(content, "");
}

#[tokio::test]
async fn test_read_text_file_with_line_numbers_single_line() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_temp_file(temp_dir.join("dir1").as_path(), "single.txt", "single line");
    let content = service.read_text_file(&file_path, true).await.unwrap();
    assert_eq!(content, "     1 | single line");
}

#[tokio::test]
async fn test_read_text_file_with_line_numbers_no_trailing_newline() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_temp_file(
        temp_dir.join("dir1").as_path(),
        "no_newline.txt",
        "line1\nline2",
    );
    let content = service.read_text_file(&file_path, true).await.unwrap();
    assert_eq!(content, "     1 | line1\n     2 | line2");
}

#[tokio::test]
async fn test_read_text_file_with_line_numbers_large_file() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    // Create a file with more than 999 lines to test padding
    let mut lines = Vec::new();
    for i in 1..=1000 {
        lines.push(format!("line{i}"));
    }
    let file_content = lines.join("\n");
    let file_path = create_temp_file(temp_dir.join("dir1").as_path(), "large.txt", &file_content);
    let content = service.read_text_file(&file_path, true).await.unwrap();

    // Check first line
    assert!(content.starts_with("     1 | line1\n"));
    // Check line 999
    assert!(content.contains("   999 | line999\n"));
    // Check line 1000 (6 digits with right padding)
    assert!(content.contains("  1000 | line1000"));
}

#[tokio::test]
async fn test_read_text_file_with_line_numbers_windows_line_endings() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_temp_file(
        temp_dir.join("dir1").as_path(),
        "windows.txt",
        "line1\r\nline2\r\nline3",
    );
    let content = service.read_text_file(&file_path, true).await.unwrap();
    assert_eq!(content, "     1 | line1\n     2 | line2\n     3 | line3");
}

#[tokio::test]
async fn test_read_text_file_with_line_numbers_single_newline_unix() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    // A file with just "\n" is treated by lines() as having one empty line before the newline
    // To get two empty lines, we need "\n\n"
    let file_path = create_temp_file(temp_dir.join("dir1").as_path(), "newline_unix.txt", "\n\n");
    let content = service.read_text_file(&file_path, true).await.unwrap();
    assert_eq!(content, "     1 | \n     2 | ");
}

#[tokio::test]
async fn test_read_text_file_with_line_numbers_single_newline_windows() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    // A file with just "\r\n" is treated by lines() as having one empty line
    // To get two empty lines, we need "\r\n\r\n"
    let file_path = create_temp_file(
        temp_dir.join("dir1").as_path(),
        "newline_windows.txt",
        "\r\n\r\n",
    );
    let content = service.read_text_file(&file_path, true).await.unwrap();
    assert_eq!(content, "     1 | \n     2 | ");
}

#[tokio::test]
async fn test_create_directory() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let new_dir = temp_dir.join("dir1").join("new_dir");
    let result = service.create_directory(&new_dir).await;

    assert!(result.is_ok());
    assert!(new_dir.is_dir());
}

#[tokio::test]
async fn test_move_file() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let src_path = create_temp_file(temp_dir.join("dir1").as_path(), "src.txt", "content");
    let dest_path = temp_dir.join("dir1").join("dest.txt");
    let result = service.move_file(&src_path, &dest_path).await;
    assert!(result.is_ok());
    assert!(!src_path.exists());
    assert!(dest_path.exists());
}

#[tokio::test]
async fn test_list_directory() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let dir_path = temp_dir.join("dir1");
    create_temp_file(&dir_path, "file1.txt", "content1");
    create_temp_file(&dir_path, "file2.txt", "content2");
    let entries = service.list_directory(&dir_path).await.unwrap();
    let names: Vec<_> = entries
        .into_iter()
        .map(|e| e.file_name().to_string())
        .collect();
    assert_eq!(names.len(), 2);
    assert!(names.contains(&"file1.txt".to_string()));
    assert!(names.contains(&"file2.txt".to_string()));
}

#[tokio::test]
async fn test_write_file() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = temp_dir.join("dir1").join("test.txt");
    let content = "new content".to_string();
    let result = service.write_file(&file_path, &content).await;
    assert!(result.is_ok());
    assert_eq!(tokio_fs::read_to_string(&file_path).await.unwrap(), content);
}

#[tokio::test]
async fn test_search_files() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let dir_path = temp_dir.join("dir1");
    create_temp_file(&dir_path, "test1.txt", "content");
    create_temp_file(&dir_path, "test2.doc", "content");
    let result = service
        .search_files(&dir_path, "*.txt".to_string(), vec![], None, None)
        .await
        .unwrap();
    let names: Vec<_> = result
        .into_iter()
        .map(|e| e.file_name().to_string())
        .collect();
    assert_eq!(names, vec!["test1.txt"]);
}

#[tokio::test]
async fn test_search_traversal_limit_and_default() {
    let (temp_dir, service, _) = setup_service(vec!["dir1".to_string()]);
    let root = temp_dir.join("dir1");
    for i in 0..4 {
        create_temp_file(&root, &format!("file{i}.txt"), "needle");
    }
    let err = service
        .search_files_with_limit(
            &root,
            "*.nomatch".into(),
            vec!["*".into()],
            None,
            None,
            Some(2),
        )
        .await
        .err()
        .unwrap();
    assert!(err.to_string().contains("traversal exceeded 2 entries"));
    assert!(err.to_string().contains("narrow the search path"));
    assert_eq!(
        service
            .search_files(&root, "*.txt".into(), vec![], None, None)
            .await
            .unwrap()
            .len(),
        4
    );
    assert_eq!(
        service
            .search_files_with_limit(&root, "*.txt".into(), vec![], None, None, Some(4))
            .await
            .unwrap()
            .len(),
        4
    );
}

#[tokio::test]
async fn test_traversal_limit_shared_by_other_searches() {
    let (temp_dir, service, _) = setup_service(vec!["dir1".to_string()]);
    let root = temp_dir.join("dir1");
    create_temp_file(&root, "nested/a.txt", "needle");
    create_temp_file(&root, "nested/b.txt", "needle");
    let duplicate = service
        .find_duplicate_files_with_limit(&root, None, None, None, None, Some(2))
        .await
        .err()
        .unwrap();
    let size = service
        .calculate_directory_size_with_limit(&root, Some(2))
        .await
        .err()
        .unwrap();
    let content = service
        .search_files_content_with_limit(&root, "*.txt", "needle", false, None, None, None, Some(2))
        .await
        .err()
        .unwrap();
    for err in [duplicate, size, content] {
        assert!(err.to_string().contains("traversal exceeded 2 entries"));
    }
    assert_eq!(
        service
            .find_duplicate_files_with_limit(&root, None, None, None, None, Some(3))
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        service
            .calculate_directory_size_with_limit(&root, Some(3))
            .await
            .unwrap(),
        12
    );
    assert_eq!(
        service
            .search_files_content_with_limit(
                &root,
                "*.txt",
                "needle",
                false,
                None,
                None,
                None,
                Some(3)
            )
            .await
            .unwrap()
            .len(),
        2
    );
}

#[tokio::test]
async fn test_search_files_with_exclude() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let dir_path = temp_dir.join("dir1");
    create_temp_file(&dir_path, "test1.txt", "content");
    create_temp_file(&dir_path, "test2.txt", "content");
    let result = service
        .search_files(
            &dir_path,
            "*.txt".to_string(),
            vec!["test2.txt".to_string()],
            None,
            None,
        )
        .await
        .unwrap();
    let names: Vec<_> = result
        .into_iter()
        .map(|e| e.file_name().to_string())
        .collect();
    assert_eq!(names, vec!["test1.txt"]);
}

#[test]
fn test_create_unified_diff() {
    let (_, service, _) = setup_service(vec![]);
    let original = "line1\nline2\nline3".to_string();
    let new = "line1\nline4\nline3".to_string();
    let diff = service.create_unified_diff(&original, &new, Some("test.txt".to_string()));
    assert!(diff.contains("Index: test.txt"));
    assert!(diff.contains("--- test.txt\toriginal"));
    assert!(diff.contains("+++ test.txt\tmodified"));
    assert!(diff.contains("-line2"));
    assert!(diff.contains("+line4"));
}

#[tokio::test]
async fn test_apply_file_edits() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_temp_file(
        temp_dir.join("dir1").as_path(),
        "test.txt",
        "line1\nline2\nline3",
    );
    let edits = vec![EditOperation {
        old_text: "line2".to_string(),
        new_text: "line4".to_string(),
    }];
    let result = service
        .apply_file_edits(&file_path, edits, Some(false), None, None)
        .await
        .unwrap();
    assert!(result.contains("Index:"));
    assert!(result.contains("-line2"));
    assert!(result.contains("+line4"));
    let new_content = tokio_fs::read_to_string(&file_path).await.unwrap();
    assert_eq!(new_content, "line1\nline4\nline3");
}

#[tokio::test]
async fn test_apply_file_edits_dry_run() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_temp_file(
        temp_dir.join("dir1").as_path(),
        "test.txt",
        "line1\nline2\nline3",
    );
    let edits = vec![EditOperation {
        old_text: "line2".to_string(),
        new_text: "line4".to_string(),
    }];
    let result = service
        .apply_file_edits(&file_path, edits, Some(true), None, None)
        .await
        .unwrap();
    assert!(result.contains("Index:"));
    assert!(result.contains("-line2"));
    assert!(result.contains("+line4"));
    let content = tokio_fs::read_to_string(&file_path).await.unwrap();
    assert_eq!(content, "line1\nline2\nline3"); // Unchanged due to dry run
}

#[tokio::test]
async fn test_apply_file_edits_no_match() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_temp_file(
        temp_dir.join("dir1").as_path(),
        "test.txt",
        "line1\nline2\nline3",
    );
    let edits = vec![EditOperation {
        old_text: "non_existent".to_string(),
        new_text: "line4".to_string(),
    }];
    let result = service
        .apply_file_edits(&file_path, edits, Some(false), None, None)
        .await;
    assert!(matches!(result, Err(ServiceError::RpcError(_))));
}

#[test]
fn test_format_system_time() {
    let now = SystemTime::now();
    let formatted = format_system_time(now);
    // Check that the output matches the expected format (e.g., "Sat Apr 12 2025 14:30:45 +00:00")
    assert!(formatted.contains("202")); // Year should appear
    assert!(formatted.contains(":")); // Time should have colons
    assert!(formatted.contains("+") || formatted.contains("-")); // Timezone offset
}

#[cfg(unix)]
#[test]
fn test_format_permissions_unix() {
    use rust_mcp_filesystem::fs_service::utils::format_permissions;

    let temp_dir = get_temp_dir();
    let file_path = temp_dir.join("test.txt");
    File::create(&file_path).unwrap();

    // Set specific permissions (e.g., rw-r--r--)
    fs::set_permissions(&file_path, fs::Permissions::from_mode(0o644)).unwrap();
    let metadata = fs::metadata(&file_path).unwrap();
    let formatted = format_permissions(&metadata);
    assert_eq!(formatted, "0644");

    // Test directory permissions
    let dir_metadata = fs::metadata(temp_dir).unwrap();
    let dir_formatted = format_permissions(&dir_metadata);
    assert!(dir_formatted.starts_with("0")); // Should be octal
}

#[cfg(windows)]
#[test]
fn test_format_permissions_windows() {
    let temp_dir = get_temp_dir();
    let file_path = temp_dir.join("test.txt");
    let mut file = File::create(&file_path).unwrap();
    file.write_all(b"test").unwrap();
    file.flush().unwrap();

    // Set read-only
    let mut perms = fs::metadata(&file_path).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&file_path, perms).unwrap();

    let metadata = fs::metadata(&file_path).unwrap();
    let formatted = format_permissions(&metadata);
    assert_eq!(formatted, "-r"); // Regular file, read-only

    // Test directory
    let dir_metadata = fs::metadata(temp_dir).unwrap();
    let dir_formatted = format_permissions(&dir_metadata);
    assert_eq!(dir_formatted, "dw"); // Directory, typically writable
}

#[test]
fn test_expand_home() {
    // Test with ~ path
    let home_path = PathBuf::from("~/test");
    let expanded = expand_home(home_path.clone());
    if let Some(home) = home_dir() {
        assert_eq!(expanded, home.join("test"));
    } else {
        assert_eq!(expanded, home_path); // No home dir, return original
    }

    // Test non-~ path
    let regular_path = PathBuf::from("/absolute/path");
    let expanded_regular = expand_home(regular_path.clone());
    assert_eq!(expanded_regular, regular_path);
}

#[test]
fn test_format_bytes() {
    assert_eq!(format_bytes(500), "500 bytes");
    assert_eq!(format_bytes(1024), "1.00 KB");
    assert_eq!(format_bytes(1500), "1.46 KB");
    assert_eq!(format_bytes(1024 * 1024), "1.00 MB");
    assert_eq!(format_bytes(1024 * 1024 * 1024), "1.00 GB");
    assert_eq!(format_bytes(1024 * 1024 * 1024 * 1024), "1.00 TB");
    assert_eq!(format_bytes(1500 * 1024 * 1024), "1.46 GB");
}

#[tokio::test]
async fn test_write_zip_entry() {
    let temp_dir = get_temp_dir();
    let input_path = temp_dir.join("input.txt");
    let zip_path = temp_dir.join("output.zip");

    let content = b"Hello, zip!";
    let mut input_file = File::create(&input_path).unwrap();
    input_file.write_all(content).unwrap();
    input_file.flush().unwrap();

    let result = tokio::task::spawn_blocking(move || {
        let file = StdFile::create(&zip_path).unwrap();
        let mut zip_writer = ZipWriter::new(file);
        let options: zip::write::FileOptions<()> = zip::write::FileOptions::default();

        let mut input_file = StdFile::open(&input_path).unwrap();
        let mut buffer = Vec::new();
        std::io::Read::read_to_end(&mut input_file, &mut buffer).unwrap();

        zip_writer.start_file("test.txt", options).unwrap();
        zip_writer.write_all(&buffer).unwrap();
        zip_writer.finish().unwrap();

        std::fs::metadata(&zip_path).unwrap().len()
    })
    .await
    .unwrap();

    assert!(result > 0);
}

#[tokio::test]
async fn test_write_zip_entry_non_existent_file() {
    let temp_dir = get_temp_dir();
    let zip_path = temp_dir.join("output.zip");
    let non_existent_path = temp_dir.join("does_not_exist.txt");

    let result = tokio::task::spawn_blocking(move || {
        let file = StdFile::create(&zip_path).unwrap();
        let mut zip_writer = ZipWriter::new(file);
        let options: zip::write::FileOptions<()> = zip::write::FileOptions::default();

        let open_result = StdFile::open(&non_existent_path);
        if open_result.is_err() {
            return Err(());
        }

        let mut input_file = open_result.unwrap();
        let mut buffer = Vec::new();
        std::io::Read::read_to_end(&mut input_file, &mut buffer).unwrap();

        zip_writer.start_file("test.txt", options).unwrap();
        zip_writer.write_all(&buffer).unwrap();
        zip_writer.finish().unwrap();
        Ok(())
    })
    .await
    .unwrap();

    assert!(result.is_err());
}

#[test]
fn test_file_info_for_regular_file() {
    let (_dir, file_info) = create_temp_file_info(b"Hello, world!");
    assert_eq!(file_info.size, 13); // "Hello, world!" is 13 bytes
    assert!(file_info.is_file);
    assert!(!file_info.is_directory);
    assert!(file_info.created.is_some());
    assert!(file_info.modified.is_some());
    assert!(file_info.accessed.is_some());
}

#[test]
fn test_file_info_for_directory() {
    let (_dir, file_info) = create_temp_dir();
    assert!(file_info.is_directory);
    assert!(!file_info.is_file);
    assert!(file_info.created.is_some());
    assert!(file_info.modified.is_some());
    assert!(file_info.accessed.is_some());
}

#[test]
fn test_display_format_for_file() {
    let (_dir, file_info) = create_temp_file_info(b"Test content");
    let display_output = file_info.to_string();

    // Since permissions and exact times may vary, we just checking the key parts
    assert!(display_output.contains("size: 12"));
    assert!(display_output.contains("isDirectory: false"));
    assert!(display_output.contains("isFile: true"));
    assert!(display_output.contains("created:"));
    assert!(display_output.contains("modified:"));
    assert!(display_output.contains("accessed:"));
    assert!(display_output.contains("permissions:"));
}

#[test]
fn test_display_format_for_empty_timestamps() {
    // Create a FileInfo with no timestamps
    let metadata = fs::metadata(".").unwrap();
    let file_info = FileInfo {
        size: 123,
        created: None,
        modified: None,
        accessed: None,
        is_directory: false,
        is_file: true,
        metadata: metadata.clone(),
    };

    let display_output = file_info.to_string();

    // Only key parts
    assert!(display_output.contains("size: 123"));
    assert!(display_output.contains("created: \n"));
    assert!(display_output.contains("modified: \n"));
    assert!(display_output.contains("accessed: \n"));
    assert!(display_output.contains("isDirectory: false"));
    assert!(display_output.contains("isFile: true"));
}

#[tokio::test]
async fn test_apply_file_edits_mixed_indentation() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_temp_file(
        temp_dir.join("dir1").as_path(),
        "test_indent.txt",
        r#"
            // some descriptions
			const categories = [
				{
					title: 'Подготовка и исследование',
					keywords: ['изуч', 'исследов', 'анализ', 'подготов', 'планиров'],
					tasks: [] as any[]
				},
			];
		// some other descriptions
        "#,
    );
    // different indentation
    let edits = vec![EditOperation {
        old_text: r#"const categories = [
				{
					title: 'Подготовка и исследование',
						keywords: ['изуч', 'исследов', 'анализ', 'подготов', 'планиров'],
					tasks: [] as any[]
				},
			];"#
        .to_string(),
        new_text: r#"const categories = [
				{
					title: 'Подготовка и исследование',
					description: 'Анализ требований и подготовка к разработке',
					keywords: ['изуч', 'исследов', 'анализ', 'подготов', 'планиров'],
					tasks: [] as any[]
				},
			];"#
        .to_string(),
    }];

    let out_file = temp_dir.join("dir1").join("out_indent.txt");

    let result = service
        .apply_file_edits(
            &file_path,
            edits,
            Some(false),
            Some(out_file.as_path()),
            None,
        )
        .await;

    assert!(result.is_ok());
}

#[tokio::test]
async fn test_apply_file_edits_mixed_indentation_2() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_temp_file(
        temp_dir.join("dir1").as_path(),
        "test_indent.txt",
        r#"
            // some descriptions
			const categories = [
				{
					title: 'Подготовка и исследование',
					keywords: ['изуч', 'исследов', 'анализ', 'подготов', 'планиров'],
					tasks: [] as any[]
				},
			];
		// some other descriptions
        "#,
    );
    // different indentation
    let edits = vec![EditOperation {
        old_text: r#"const categories = [
				{
					title: 'Подготовка и исследование',
			keywords: ['изуч', 'исследов', 'анализ', 'подготов', 'планиров'],
					tasks: [] as any[]
				},
			];"#
        .to_string(),
        new_text: r#"const categories = [
				{
					title: 'Подготовка и исследование',
					description: 'Анализ требований и подготовка к разработке',
					keywords: ['изуч', 'исследов', 'анализ', 'подготов', 'планиров'],
					tasks: [] as any[]
				},
			];"#
        .to_string(),
    }];

    let out_file = temp_dir.join("dir1").join("out_indent.txt");

    let result = service
        .apply_file_edits(
            &file_path,
            edits,
            Some(false),
            Some(out_file.as_path()),
            None,
        )
        .await;
    assert!(result.is_ok());
}

#[tokio::test]
async fn test_exact_match() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);

    let file = create_temp_file(
        &temp_dir.as_path().join("dir1"),
        "test_file1.txt",
        "hello world\n",
    );

    let edit = EditOperation {
        old_text: "hello world".to_string(),
        new_text: "hello universe".to_string(),
    };

    let result = service
        .apply_file_edits(file.as_path(), vec![edit], Some(false), None, None)
        .await
        .unwrap();

    let modified_content = fs::read_to_string(file.as_path()).unwrap();
    assert_eq!(modified_content, "hello universe\n");
    assert!(result.contains("-hello world\n+hello universe"));
}

#[tokio::test]
async fn test_exact_match_edit2() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file = create_temp_file(
        &temp_dir.as_path().join("dir1"),
        "test_file1.txt",
        "hello world\n",
    );

    let edits = vec![EditOperation {
        old_text: "hello world\n".into(),
        new_text: "hello Rust\n".into(),
    }];

    let result = service
        .apply_file_edits(&file, edits, Some(false), None, None)
        .await;

    assert!(result.is_ok());
    let updated_content = fs::read_to_string(&file).unwrap();
    assert_eq!(updated_content, "hello Rust\n");
}

#[tokio::test]
async fn test_line_by_line_match_with_indent() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file = create_temp_file(
        &temp_dir.as_path().join("dir1"),
        "test_file2.rs",
        "    let x = 42;\n    println!(\"{}\");\n",
    );

    let edits = vec![EditOperation {
        old_text: "let x = 42;\nprintln!(\"{}\");\n".into(),
        new_text: "let x = 43;\nprintln!(\"x = {}\", x)".into(),
    }];

    let result = service
        .apply_file_edits(&file, edits, Some(false), None, None)
        .await;

    assert!(result.is_ok());

    let content = fs::read_to_string(&file).unwrap();
    assert!(content.contains("let x = 43;"));
    assert!(content.contains("println!(\"x = {}\", x)"));
}

#[tokio::test]
async fn test_dry_run_mode() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file = create_temp_file(
        &temp_dir.as_path().join("dir1"),
        "test_file4.sh",
        "echo hello\n",
    );

    let edits = vec![EditOperation {
        old_text: "echo hello\n".into(),
        new_text: "echo world\n".into(),
    }];

    let result = service
        .apply_file_edits(&file, edits, Some(true), None, None)
        .await;
    assert!(result.is_ok());

    let content = fs::read_to_string(&file).unwrap();
    assert_eq!(content, "echo hello\n"); // Should not be modified
}

#[tokio::test]
async fn test_save_to_different_path() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let orig_file = create_temp_file(
        &temp_dir.as_path().join("dir1"),
        "test_file5.txt",
        "foo = 1\n",
    );

    let save_to = temp_dir.as_path().join("dir1").join("saved_output.txt");

    let edits = vec![EditOperation {
        old_text: "foo = 1\n".into(),
        new_text: "foo = 2\n".into(),
    }];

    let result = service
        .apply_file_edits(&orig_file, edits, Some(false), Some(&save_to), None)
        .await;

    assert!(result.is_ok());

    let original_content = fs::read_to_string(&orig_file).unwrap();
    let saved_content = fs::read_to_string(&save_to).unwrap();
    assert_eq!(original_content, "foo = 1\n");
    assert_eq!(saved_content, "foo = 2\n");
}

#[tokio::test]
async fn test_diff_backtick_formatting() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file = create_temp_file(
        &temp_dir.as_path().join("dir1"),
        "test_file6.md",
        "```\nhello\n```\n",
    );

    let edits = vec![EditOperation {
        old_text: "```\nhello\n```".into(),
        new_text: "```\nworld\n```".into(),
    }];

    let result = service
        .apply_file_edits(&file, edits, Some(true), None, None)
        .await;
    assert!(result.is_ok());

    let diff = result.unwrap();
    assert!(diff.contains("diff"));
    assert!(diff.starts_with("```")); // Should start with fenced backticks
}

#[tokio::test]
async fn test_no_edits_provided() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file = create_temp_file(
        &temp_dir.as_path().join("dir1"),
        "test_file7.toml",
        "enabled = true\n",
    );

    let result = service
        .apply_file_edits(&file, vec![], Some(false), None, None)
        .await;
    assert!(result.is_ok());

    let content = fs::read_to_string(&file).unwrap();
    assert_eq!(content, "enabled = true\n");
}

#[tokio::test]
async fn test_preserve_windows_line_endings() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file = create_temp_file(
        &temp_dir.as_path().join("dir1"),
        "test_file.txt",
        "line1\r\nline2\r\n",
    );

    let edits = vec![EditOperation {
        old_text: "line1\nline2".into(), // normalized format
        new_text: "updated1\nupdated2".into(),
    }];

    let result = service
        .apply_file_edits(&file, edits, Some(false), None, None)
        .await;
    assert!(result.is_ok());

    let output = std::fs::read_to_string(&file).unwrap();
    assert_eq!(output, "updated1\r\nupdated2\r\n"); // Line endings preserved!
}

#[tokio::test]
async fn test_preserve_unix_line_endings() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file = create_temp_file(
        &temp_dir.as_path().join("dir1"),
        "unix_line_file.txt",
        "line1\nline2\n",
    );

    let edits = vec![EditOperation {
        old_text: "line1\nline2".into(),
        new_text: "updated1\nupdated2".into(),
    }];

    let result = service
        .apply_file_edits(&file, edits, Some(false), None, None)
        .await;

    assert!(result.is_ok());

    let updated = std::fs::read_to_string(&file).unwrap();
    assert_eq!(updated, "updated1\nupdated2\n"); // Still uses \n endings
}

#[tokio::test]
// Issue #19: https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/19
async fn test_panic_on_out_of_bounds_edit() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);

    // Set up an edit that expects to match 5 lines
    let edit = EditOperation {
        old_text: "line e\n".repeat(41).to_string(),
        new_text: "replaced content".to_string(),
    };

    // Set up your file content with only 2 lines
    let file_content = "line A\nline B\n";
    let test_path = create_temp_file(
        &temp_dir.as_path().join("dir1"),
        "test_input.txt",
        file_content,
    );

    let result = service
        .apply_file_edits(&test_path, vec![edit], Some(true), None, None)
        .await;

    // It should panic without the fix, or return an error after applying the fix
    assert!(result.is_err());
}

#[tokio::test]
async fn test_apply_file_edits_multiple_matches_fails() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_temp_file(
        temp_dir.join("dir1").as_path(),
        "test_multi.txt",
        "foo\nfoo\nfoo\n",
    );
    let edits = vec![EditOperation {
        old_text: "foo".to_string(),
        new_text: "bar".to_string(),
    }];
    let result = service
        .apply_file_edits(&file_path, edits, Some(false), None, None)
        .await;
    assert!(result.is_err());
    let err_msg = result.unwrap_err().to_string();
    assert!(err_msg.contains("Multiple occurrences of oldText found (3)"));
}

#[tokio::test]
async fn test_apply_file_edits_multiple_matches_replace_all() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_temp_file(
        temp_dir.join("dir1").as_path(),
        "test_multi.txt",
        "foo\nfoo\nfoo\n",
    );
    let edits = vec![EditOperation {
        old_text: "foo".to_string(),
        new_text: "bar".to_string(),
    }];
    let result = service
        .apply_file_edits(&file_path, edits, Some(false), None, Some(true))
        .await;
    assert!(result.is_ok());
    let new_content = tokio_fs::read_to_string(&file_path).await.unwrap();
    assert_eq!(new_content, "bar\nbar\nbar\n");
}

#[tokio::test]
async fn test_apply_file_edits_single_match_no_error() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_temp_file(
        temp_dir.join("dir1").as_path(),
        "test_single.txt",
        "foo\nbaz\nfoo\n",
    );
    let edits = vec![EditOperation {
        old_text: "baz".to_string(),
        new_text: "bar".to_string(),
    }];
    let result = service
        .apply_file_edits(&file_path, edits, Some(false), None, None)
        .await;
    assert!(result.is_ok());
    let new_content = tokio_fs::read_to_string(&file_path).await.unwrap();
    assert_eq!(new_content, "foo\nbar\nfoo\n");
}

#[tokio::test]
async fn test_apply_file_edits_multiple_matches_line_by_line() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_temp_file(
        temp_dir.join("dir1").as_path(),
        "test_multi_lines.txt",
        "const x = 1;\nconst x = 1;\nconst x = 1;\n",
    );
    let edits = vec![EditOperation {
        old_text: "const x = 1;".to_string(),
        new_text: "let y = 10;".to_string(),
    }];
    let result = service
        .apply_file_edits(&file_path, edits, Some(false), None, None)
        .await;
    assert!(result.is_err());
    let err_msg = result.unwrap_err().to_string();
    assert!(err_msg.contains("Multiple occurrences of oldText found (3)"));
}

#[tokio::test]
async fn test_apply_file_edits_multiple_matches_line_by_line_replace_all() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_temp_file(
        temp_dir.join("dir1").as_path(),
        "test_multi_lines.txt",
        "const x = 1;\nconst x = 1;\nconst x = 1;\n",
    );
    let edits = vec![EditOperation {
        old_text: "const x = 1;".to_string(),
        new_text: "let y = 10;".to_string(),
    }];
    let result = service
        .apply_file_edits(&file_path, edits, Some(false), None, Some(true))
        .await;
    assert!(result.is_ok());
    let new_content = tokio_fs::read_to_string(&file_path).await.unwrap();
    assert_eq!(new_content, "let y = 10;\nlet y = 10;\nlet y = 10;\n");
}

#[tokio::test]
async fn test_content_search() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir_search".to_string()]);
    let file = create_temp_file(
        &temp_dir.as_path().join("dir_search"),
        "file_to_search.txt",
        r#"For the Doctor Watsons of this world, as opposed to the Sherlock
        Holmeses, success in the province of detective work must always
        be, to a very large extent, the result of luck. Sherlock Holmes
        can extract a clew from a wisp of straw or a flake of cigar ash;
        but Doctor Watso2n has to have it taken out for him and dusted,
        and exhibited clearly, with Watso\d*n a label attached."#,
    );

    let query = r#"Watso\d*n"#;

    // search as regex
    let result = service
        .content_search(query, &file, Some(true))
        .await
        .unwrap();

    assert!(result.is_some());
    let result = result.unwrap();

    assert_eq!(result.file_path, file);
    assert_eq!(result.matches.len(), 2);
    assert_eq!(result.matches[0].line_number, 1);
    assert_eq!(result.matches[1].line_number, 5);
    assert_eq!(
        result.matches[0].line_text.trim(),
        "For the Doctor Watsons of this world, as opposed to the Sherlock"
    );
    assert_eq!(
        result.matches[1].line_text.trim(),
        "but Doctor Watso2n has to have it taken out for him and dusted,"
    );

    // search as literal
    let result = service
        .content_search(query, &file, Some(false))
        .await
        .unwrap();
    assert!(result.is_some());
    let result = result.unwrap();
    assert_eq!(result.matches.len(), 1);
    assert_eq!(result.matches[0].line_number, 6);
    assert_eq!(
        result.matches[0].line_text.trim(),
        "and exhibited clearly, with Watso\\d*n a label attached."
    );
}

#[test]
fn test_match_near_start_short_line() {
    let (_, service, _) = setup_service(vec!["dir_search".to_string()]);

    let line = "match this text";
    let m = Match::new(0, 5);
    let result = service.extract_snippet(line, m, Some(20), Some(5));

    // Start at 0, should not prepend ...
    // Full line is shorter than SNIPPET_MAX_LENGTH
    assert_eq!(result, "match this text");
}

#[tokio::test]
async fn test_snippet_back_chars() {
    let (_, service, _) = setup_service(vec!["dir_search".to_string()]);
    let line = "this is a long enough line for testing match in middle";
    let m = Match::new(40, 45);
    let result = service.extract_snippet(line, m, Some(20), Some(5));

    assert!(result.starts_with("..."));
    assert!(!result.ends_with("..."));
    assert!(result.contains("match"));

    // larger text, truncates at the end
    let line = "this is a long enough line for testing match in middles .";
    let m = Match::new(40, 45);
    let result = service.extract_snippet(line, m, Some(20), Some(5));
    assert!(result.starts_with("..."));
    assert!(result.ends_with("..."));
    assert!(result.contains("match"));
}

#[test]
fn test_match_triggers_only_end_ellipsis() {
    let (_, service, _) = setup_service(vec!["dir_search".to_string()]);

    let line = "match is at start but line is long";
    let m = Match::new(0, 5);

    let result = service.extract_snippet(line, m, Some(10), Some(5));

    // Only ends in ellipsis
    assert!(!result.starts_with("..."));
    assert!(result.ends_with("..."));
}

#[test]
fn test_match_triggers_only_start_ellipsis() {
    let (_, service, _) = setup_service(vec!["dir_search".to_string()]);

    let line = "line is long and match is near end";
    let m = Match::new(31, 36);
    let result = service.extract_snippet(line, m, Some(10), Some(5));
    // Only starts with ellipsis
    assert!(result.starts_with("..."));
    assert!(!result.ends_with("..."));
}

#[test]
fn test_trim_applied() {
    let (_, service, _) = setup_service(vec!["dir_search".to_string()]);

    let line = "     match here with spaces    ";
    let m = Match::new(5, 10);

    let result = service.extract_snippet(line, m, Some(10), Some(5));

    // Ensure whitespace is trimmed before slicing
    assert!(!result.contains("     "));
    assert!(result.contains("match"));
}

#[test]
fn test_exact_snippet_end() {
    let (_, service, _allowed_dirs) = setup_service(vec!["dir_search".to_string()]);
    let line = "some content with match inside";
    let m = Match::new(18, 23);
    let result = service.extract_snippet(line, m, Some(line.len()), Some(18));
    // Full trimmed line, no ellipses
    assert_eq!(result, "some content with match inside");
}

#[tokio::test]
async fn search_files_content() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir_search".to_string()]);

    create_temp_file(
        &temp_dir.as_path().join("dir_search"),
        "file1.txt",
        r#"For the Doctor Watsons of this world, as opposed to the Sherlock
        Holmeses, success in the province of detective work must always
        be, to a very large extent, the result of luck. Sherlock Holmes
        can extract a clew from a wisp of straw or a flake of cigar ash;
        but Doctor Watso2n has to have it taken out for him and dusted,
        and exhibited clearly, with Watso\d*n a label attached."#,
    );
    create_temp_file(
        &temp_dir.as_path().join("dir_search"),
        "file2.txt",
        r#"For the Doctor Watsons of this world, as opposed to the Sherlock
        Holmeses, success in the province of detective work must always
        be, to a very large extent, the result of luck. Sherlock Holmes
        can extract a clew from a wisp of straw or a flake of cigar ash;
        but Doctor Watso2n has to have it taken out for him and dusted,
        and exhibited clearly, with Watso\d*n a label attached."#,
    );

    let query = r#"Watso\d*n"#;

    let results = service
        .search_files_content(
            temp_dir.as_path().join("dir_search"),
            "*.txt",
            query,
            true,
            None,
            None,
            None,
        )
        .await
        .unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].matches.len(), 2);
    assert_eq!(results[1].matches.len(), 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn search_files_content_anchored_regex_and_literal() {
    let (temp_dir, service, _) = setup_service(vec!["dir_search".to_string()]);
    let root = temp_dir.join("dir_search");
    let mut markdown = "ordinary text\n".repeat(215);
    markdown.push_str("## Heading\n");
    markdown.push_str(&"ordinary text\n".repeat(214));
    create_temp_file(&root, "TARGET-DOC.md", &markdown);
    create_temp_file(&root, "TARGET-DOC.md.backup", "## HEADING\n");
    let crlf_path = create_temp_file(&root, "TARGET-DOC.md.crlf", "## Heading\r\n");
    create_temp_file(&root, "unrelated.md", "## Heading\n");
    for i in 0..400 {
        create_temp_file(
            &root.join(format!("dir{}", i / 40)),
            &format!("file{i}.txt"),
            "other",
        );
    }
    let (regex, literal) = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        tokio::join!(
            service.search_files_content(
                &root,
                "TARGET-DOC.md",
                "^## Heading$",
                true,
                None,
                None,
                None
            ),
            service.search_files_content(
                &root,
                "TARGET-DOC.md",
                "## Heading",
                false,
                None,
                None,
                None
            ),
        )
    })
    .await
    .expect("search timed out");
    let regex = regex.unwrap();
    assert!(regex.iter().any(|result| result.file_path == crlf_path));
    let embedded_cr = create_temp_file(&root, "embedded.md", "prefix\rHeading\n");
    assert!(
        service
            .search_files_content(&embedded_cr, "*.md", "^Heading$", true, None, None, None)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        service
            .search_files_content(
                &embedded_cr,
                "*.md",
                "prefix\rHeading",
                false,
                None,
                None,
                None
            )
            .await
            .unwrap()
            .len(),
        1
    );
    for result in [regex, literal.unwrap()] {
        assert_eq!(result.len(), 3);
        assert!(result.iter().all(|r| {
            r.file_path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("TARGET-DOC.md")
        }));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn search_files_content_regex_long_line_and_alternations() {
    let (temp_dir, service, _) = setup_service(vec!["dir_search".to_string()]);
    let root = temp_dir.join("dir_search");
    let text = format!("{}\n## Heading\n", "x".repeat(1_000_000));
    create_temp_file(&root, "target.md", &text);
    let alternatives = (0..256)
        .map(|i| format!("other{i}"))
        .collect::<Vec<_>>()
        .join("|");
    let query = format!("^## (?:{alternatives}|Heading)$");
    let results = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        service.search_files_content(&root, "target.md", &query, true, None, None, None),
    )
    .await
    .expect("search timed out")
    .unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].matches[0].line_number, 2);
}

#[tokio::test]
async fn search_files_content_single_file_filters() {
    let (temp_dir, service, _) = setup_service(vec!["dir_search".to_string()]);
    let path = create_temp_file(
        &temp_dir.join("dir_search"),
        "TARGET-DOC.md",
        "## Heading\n",
    );
    let found = service
        .search_files_content(&path, "target-doc", "^## heading$", true, None, None, None)
        .await
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].file_path, path);
    assert_eq!(found[0].matches[0].line_number, 1);
    let bounded = service
        .search_files_content(
            &path,
            "*.md",
            "Heading",
            false,
            Some(vec!["other*".to_string()]),
            Some(1),
            Some(100),
        )
        .await
        .unwrap();
    assert_eq!(bounded.len(), 1);
    let no_newline = create_temp_file(&temp_dir.join("dir_search"), "no-newline.md", "## Heading");
    assert_eq!(
        service
            .search_files_content(&no_newline, "*.md", "^## Heading$", true, None, None, None)
            .await
            .unwrap()
            .len(),
        1
    );
    for (pattern, excluded, min, max) in [
        ("*.txt", None, None, None),
        ("*.md", Some(vec!["TARGET-DOC".to_string()]), None, None),
        ("*.md", Some(vec!["/*.md".to_string()]), None, None),
        ("*.md", None, Some(100), None),
        ("*.md", None, None, Some(1)),
    ] {
        assert!(
            service
                .search_files_content(&path, pattern, "Heading", false, excluded, min, max)
                .await
                .unwrap()
                .is_empty()
        );
    }
}

#[tokio::test]
async fn search_files_content_directory_filters_and_shared_roots() {
    let (temp_dir, service, _) = setup_service(vec!["dir_search".to_string()]);
    let root = temp_dir.join("dir_search");
    create_temp_file(&root, "keep.md", "Heading");
    create_temp_file(&root, "skip.md", "Heading");
    create_temp_file(&root, "small.md", "H");
    let results = service
        .search_files_content(
            &root,
            "*.md",
            "Heading",
            false,
            Some(vec!["skip*".to_string()]),
            Some(5),
            Some(10),
        )
        .await
        .unwrap();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].file_path.file_name().unwrap(), "keep.md");
    let clone = service.clone();
    service.update_allowed_paths(Vec::new()).await;
    assert!(
        clone
            .search_files_content(&root, "*.md", "Heading", false, None, None, None)
            .await
            .is_err()
    );
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn search_files_content_blocking_traversal_does_not_block_runtime() {
    use std::time::{Duration, Instant};
    let (temp_dir, service, _) = setup_service(vec!["dir_search".to_string()]);
    let root = temp_dir.join("dir_search");
    let slow = root.join("slow");
    fs::create_dir_all(&slow).unwrap();
    let fast = root.join("fast");
    fs::create_dir_all(&fast).unwrap();
    create_temp_file(&fast, "target.md", "literal");
    let fifo = slow.join("blocked.fifo");
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    struct WriterGuard(Option<std::thread::JoinHandle<()>>);
    impl Drop for WriterGuard {
        fn drop(&mut self) {
            if let Some(writer) = self.0.take() {
                let _ = writer.join();
            }
        }
    }
    let mut writer = WriterGuard(Some(std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1500));
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(fifo)
            .unwrap();
    })));
    let start = Instant::now();
    let service = std::sync::Arc::new(service);
    let search_service = service.clone();
    let blocked = tokio::spawn(async move {
        search_service
            .search_files_content(slow, "*.md", "^## Heading$", true, None, None, None)
            .await
    });
    tokio::time::sleep(Duration::from_millis(150)).await;
    let result = tokio::time::timeout(
        Duration::from_millis(500),
        service.search_files_content(&fast, "target.md", "literal", false, None, None, None),
    )
    .await;
    let elapsed = start.elapsed();
    blocked.abort();
    let after_cancel = tokio::time::timeout(
        Duration::from_millis(500),
        service.search_files_content(&fast, "target.md", "literal", false, None, None, None),
    )
    .await;
    writer.0.take().unwrap().join().unwrap();
    assert_eq!(result.expect("literal search timed out").unwrap().len(), 1);
    assert_eq!(
        after_cancel
            .expect("runtime stalled after cancellation")
            .unwrap()
            .len(),
        1
    );
    assert!(
        elapsed < Duration::from_secs(1),
        "runtime was blocked for {elapsed:?}"
    );
}

#[tokio::test]
async fn test_head_file_normal() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_test_file_with_line_ending(
        &temp_dir,
        "dir1/test.txt",
        vec!["line1", "line2", "line3", "line4", "line5"],
        "\n",
    )
    .await;

    let result = service.head_file(&file_path, 3).await.unwrap();
    assert_eq!(result, "line1\nline2\nline3\n");
}

#[tokio::test]
async fn test_head_file_empty_file() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path =
        create_test_file_with_line_ending(&temp_dir, "dir1/empty.txt", vec![], "\n").await;

    let result = service.head_file(&file_path, 5).await.unwrap();
    assert_eq!(result, "");
}

#[tokio::test]
async fn test_head_file_n_zero() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_test_file_with_line_ending(
        &temp_dir,
        "dir1/test.txt",
        vec!["line1", "line2", "line3"],
        "\n",
    )
    .await;

    let result = service.head_file(&file_path, 0).await.unwrap();
    assert_eq!(result, "");
}

#[tokio::test]
async fn test_head_file_n_larger_than_file() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path =
        create_test_file_with_line_ending(&temp_dir, "dir1/test.txt", vec!["line1", "line2"], "\n")
            .await;

    let result = service.head_file(&file_path, 5).await.unwrap();
    assert_eq!(result, "line1\nline2");
}

#[tokio::test]
async fn test_head_file_no_trailing_newline() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    // Create file without trailing newline
    let file_path = temp_dir.join("dir1/test.txt");
    tokio::fs::create_dir_all(file_path.parent().unwrap())
        .await
        .unwrap();
    let mut file = File::create(&file_path).unwrap();
    file.write_all(b"line1\nline2\nline3").unwrap();

    let result = service.head_file(&file_path, 3).await.unwrap();
    assert_eq!(result, "line1\nline2\nline3");
}

#[tokio::test]
async fn test_head_file_single_line() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path =
        create_test_file_with_line_ending(&temp_dir, "dir1/test.txt", vec!["line1"], "\n").await;

    let result = service.head_file(&file_path, 1).await.unwrap();
    assert_eq!(result, "line1");
}

#[tokio::test]
async fn test_head_file_windows_line_endings() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_test_file_with_line_ending(
        &temp_dir,
        "dir1/test.txt",
        vec!["line1", "line2", "line3"],
        "\r\n",
    )
    .await;

    let result = service.head_file(&file_path, 2).await.unwrap();
    assert_eq!(result, "line1\r\nline2\r\n");
}

#[tokio::test]
async fn test_head_file_invalid_path() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let invalid_path = temp_dir.join("dir2/test.txt"); // Outside allowed_dirs

    let result = service.head_file(&invalid_path, 3).await;
    assert!(result.is_err(), "Expected error for invalid path");
}

#[tokio::test]
async fn test_tail_file_normal() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_test_file_with_line_ending(
        &temp_dir.to_path_buf(),
        "dir1/test.txt",
        vec!["line1", "line2", "line3", "line4", "line5", "line6"],
        "\n",
    )
    .await;

    let result = service.tail_file(&file_path, 3).await.unwrap();
    assert_eq!(result, "line4\nline5\nline6"); // No trailing newline
}

#[tokio::test]
async fn test_tail_file_empty_file() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path =
        create_test_file_with_line_ending(&temp_dir.to_path_buf(), "dir1/empty.txt", vec![], "\n")
            .await;

    let result = service.tail_file(&file_path, 5).await.unwrap();
    assert_eq!(result, "");
}

#[tokio::test]
async fn test_tail_file_n_zero() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_test_file_with_line_ending(
        &temp_dir.to_path_buf(),
        "dir1/test.txt",
        vec!["line1", "line2", "line3"],
        "\n",
    )
    .await;

    let result = service.tail_file(&file_path, 0).await.unwrap();
    assert_eq!(result, "");
}

#[tokio::test]
async fn test_tail_file_n_larger_than_file() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_test_file_with_line_ending(
        &temp_dir.to_path_buf(),
        "dir1/test.txt",
        vec!["line1", "line2"],
        "\n",
    )
    .await;

    let result = service.tail_file(&file_path, 5).await.unwrap();
    assert_eq!(result, "line1\nline2"); // No trailing newline
}

#[tokio::test]
async fn test_tail_file_no_newline_at_end() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_temp_file(
        &temp_dir.join("dir1"),
        "test.txt",
        "line1\nline2\nline3", // No newline at end
    );

    let result = service.tail_file(&file_path, 2).await.unwrap();
    assert_eq!(result, "line2\nline3");
}

#[tokio::test]
async fn test_tail_file_single_line() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_test_file_with_line_ending(
        &temp_dir.to_path_buf(),
        "dir1/test.txt",
        vec!["line1"],
        "\n",
    )
    .await;

    let result = service.tail_file(&file_path, 1).await.unwrap();
    assert_eq!(result, "line1"); // No trailing newline
}

#[tokio::test]
async fn test_tail_file_windows_line_endings() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_test_file_with_line_ending(
        &temp_dir.to_path_buf(),
        "dir1/test.txt",
        vec!["line1", "line2", "line3"],
        "\r\n",
    )
    .await;

    let result = service.tail_file(&file_path, 2).await.unwrap();
    assert_eq!(result, "line2\r\nline3"); // No trailing newline
}

#[tokio::test]
async fn test_tail_file_invalid_path() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let invalid_path = temp_dir.join("dir2/test.txt"); // Outside allowed_dirs

    let result = service.tail_file(&invalid_path, 3).await;
    assert!(result.is_err(), "Expected error for invalid path");
}

#[tokio::test]
async fn test_read_file_lines_normal() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_test_file(
        &temp_dir,
        "dir1/test.txt",
        vec!["line1", "line2", "line3", "line4", "line5"],
    )
    .await;

    let result = service
        .read_file_lines(&file_path, 1, Some(2))
        .await
        .unwrap();
    assert_eq!(result, "line2\nline3\n"); // No trailing newline
}

#[tokio::test]
async fn test_read_file_lines_empty_file() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_test_file(&temp_dir, "dir1/empty.txt", vec![]).await;

    let result = service
        .read_file_lines(&file_path, 0, Some(5))
        .await
        .unwrap();
    assert_eq!(result, "");
}

#[tokio::test]
async fn test_read_file_lines_offset_beyond_file() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_test_file(&temp_dir, "dir1/test.txt", vec!["line1", "line2"]).await;

    let result = service
        .read_file_lines(&file_path, 5, Some(3))
        .await
        .unwrap();
    assert_eq!(result, "");
}

#[tokio::test]
async fn test_read_file_lines_no_limit() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_test_file(
        &temp_dir,
        "dir1/test.txt",
        vec!["line1", "line2", "line3", "line4"],
    )
    .await;

    let result = service.read_file_lines(&file_path, 2, None).await.unwrap();
    assert_eq!(result, "line3\nline4"); // No trailing newline
}

#[tokio::test]
async fn test_read_file_lines_limit_zero() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path =
        create_test_file(&temp_dir, "dir1/test.txt", vec!["line1", "line2", "line3"]).await;

    let result = service
        .read_file_lines(&file_path, 1, Some(0))
        .await
        .unwrap();
    assert_eq!(result, "");
}

#[tokio::test]
async fn test_read_file_lines_exact_file_length() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path =
        create_test_file(&temp_dir, "dir1/test.txt", vec!["line1", "line2", "line3"]).await;

    let result = service
        .read_file_lines(&file_path, 0, Some(3))
        .await
        .unwrap();
    assert_eq!(result, "line1\nline2\nline3"); // No trailing newline
}

#[tokio::test]
async fn test_read_file_lines_no_newline_at_end() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let file_path = create_temp_file(
        &temp_dir.join("dir1"),
        "test.txt",
        "line1\nline2\nline3", // No newline at end
    );

    let result = service
        .read_file_lines(&file_path, 1, Some(2))
        .await
        .unwrap();
    assert_eq!(result, "line2\nline3"); // No trailing newline
}

#[tokio::test]
async fn test_read_file_lines_windows_line_endings() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);

    // Override to use \r\n explicitly
    let file_path = create_temp_file(
        &temp_dir.join("dir1"),
        "test.txt",
        "line1\r\nline2\r\nline3",
    );

    let result = service
        .read_file_lines(&file_path, 1, Some(2))
        .await
        .unwrap();
    assert_eq!(result, "line2\r\nline3"); // No trailing newline
}

#[tokio::test]
async fn test_read_file_lines_invalid_path() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let invalid_path = temp_dir.join("dir2/test.txt"); // Outside allowed_dirs

    let result = service.read_file_lines(&invalid_path, 0, Some(3)).await;
    assert!(result.is_err(), "Expected error for invalid path");
}

#[test]
fn test_extract_snippet_bug_37() {
    let (_, service, _) = setup_service(vec!["dir_search".to_string()]);

    // Input string :  ’ starts spans 3 bytes: 0xE2 0x80 0x99.
    let line = "If and when that happens, however, we will not be able to declare victory quite yet. Defeating the open conspiracy to deprive students of physical access to books will do little to counteract the more diffuse confluence of forces that are depriving students of their education with a curly apostrophe ’ followed by more text";

    let curly_pos = line.find("’").unwrap();

    println!("Curly apostrophe at byte: {curly_pos}"); //position: 301

    // Simulate a match just after the curly apostrophe
    let match_start = curly_pos + 3; // Start of "followed"
    let match_end = match_start + 8; // End of "followed"
    let match_result = Match::new(match_start, match_end);

    // Parameters to make snippet_start in extract_snippet() function to land inside ’ (e.g., byte 302)
    let backward_chars = match_start - (curly_pos + 1); // Land on second byte of ’
    println!(
        "match_start: {match_start}, match_end: {match_end},  backward_chars  {backward_chars} "
    );

    let result = service.extract_snippet(
        line,
        match_result,
        Some(5), // max_length
        Some(backward_chars),
    );

    println!("Snippet: {result}");
}

#[tokio::test]
async fn test_calculate_directory_size_normal() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    create_temp_file(&temp_dir.join("dir1"), "file1.txt", "content1");
    create_temp_file(&temp_dir.join("dir1"), "file2.txt", "content22");

    let size = service
        .calculate_directory_size(&temp_dir.join("dir1"))
        .await
        .unwrap();
    assert_eq!(size, 17); // "content1" (8 bytes) + "content22" (9 bytes) = 17 bytes
}

#[tokio::test]
async fn test_calculate_directory_size_empty_dir() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    create_sub_dir(&temp_dir, "dir1").await;

    let size = service
        .calculate_directory_size(&temp_dir.join("dir1"))
        .await
        .unwrap();
    assert_eq!(size, 0);
}

#[tokio::test]
async fn test_calculate_directory_size_nested_files() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    create_temp_file(&temp_dir.join("dir1"), "file1.txt", "content1");
    create_temp_file(&temp_dir.join("dir1/subdir"), "file2.txt", "content22");

    let size = service
        .calculate_directory_size(&temp_dir.join("dir1"))
        .await
        .unwrap();
    assert_eq!(size, 17); // "content1" (8 bytes) + "content22" (9 bytes) = 17 bytes
}

#[tokio::test]
async fn test_calculate_directory_size_invalid_path() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let invalid_path = temp_dir.join("dir2");

    let result = service.calculate_directory_size(&invalid_path).await;
    assert!(result.is_err(), "Expected error for invalid path");
}

#[tokio::test]
async fn test_find_empty_directories_normal() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    create_sub_dir(&temp_dir, "dir1/empty1").await;
    create_sub_dir(&temp_dir, "dir1/empty2").await;
    create_temp_file(&temp_dir.join("dir1/non_empty"), "file.txt", "content");

    let result = service
        .find_empty_directories(&temp_dir.join("dir1"), None)
        .await
        .unwrap();
    let expected = [
        temp_dir
            .join("dir1")
            .join("empty1")
            .to_str()
            .unwrap()
            .to_string(),
        temp_dir
            .join("dir1")
            .join("empty2")
            .to_str()
            .unwrap()
            .to_string(),
    ];
    assert_eq!(result.len(), 2);
    assert!(result.iter().all(|path| expected.contains(path)));
}

#[tokio::test]
async fn test_find_empty_directories_no_empty_dirs() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    create_temp_file(&temp_dir.join("dir1/dir1"), "file.txt", "content");
    create_temp_file(&temp_dir.join("dir1/dir2"), "file.txt", "content");

    let result = service
        .find_empty_directories(&temp_dir.join("dir1"), None)
        .await
        .unwrap();
    assert_eq!(result, Vec::<String>::new());
}

#[tokio::test]
async fn test_find_empty_directories_empty_root() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    create_sub_dir(&temp_dir, "dir1").await;

    let result = service
        .find_empty_directories(&temp_dir.join("dir1"), None)
        .await
        .unwrap();
    assert_eq!(result, Vec::<String>::new());
}

#[tokio::test]
async fn test_find_empty_directories_invalid_path() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let invalid_path = temp_dir.join("dir2");

    let result = service.find_empty_directories(&invalid_path, None).await;
    assert!(result.is_err(), "Expected error for invalid path");
}

#[tokio::test]
async fn test_find_duplicate_files_normal() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let content = "same content";
    let file1 = create_temp_file(&temp_dir.join("dir1"), "file1.txt", content);
    let file2 = create_temp_file(&temp_dir.join("dir1"), "file2.txt", content);
    let _file3 = create_temp_file(&temp_dir.join("dir1"), "file3.txt", "different");

    let result = service
        .find_duplicate_files(
            &temp_dir.join("dir1"),
            Some("*".to_string()),
            None,
            None,
            None,
        )
        .await
        .unwrap();
    let expected = vec![vec![
        file1.to_str().unwrap().to_string(),
        file2.to_str().unwrap().to_string(),
    ]];

    assert_eq!(result.len(), 1);
    assert_eq!(
        sort_duplicate_groups(result),
        sort_duplicate_groups(expected)
    );
}

#[tokio::test]
async fn test_find_duplicate_files_no_duplicates() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    create_temp_file(&temp_dir.join("dir1"), "file1.txt", "content1");
    create_temp_file(&temp_dir.join("dir1"), "file2.txt", "content2");

    let result = service
        .find_duplicate_files(
            &temp_dir.join("dir1"),
            Some("*".to_string()),
            None,
            None,
            None,
        )
        .await
        .unwrap();
    assert_eq!(result, Vec::<Vec<String>>::new());
}

#[tokio::test]
async fn test_find_duplicate_files_with_pattern() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let content = "same content";
    create_temp_file(&temp_dir.join("dir1"), "file1.txt", content);
    create_temp_file(&temp_dir.join("dir1"), "file2.txt", content);
    create_temp_file(&temp_dir.join("dir1"), "file3.log", content);

    let result = service
        .find_duplicate_files(
            &temp_dir.join("dir1"),
            Some("*.txt".to_string()),
            None,
            None,
            None,
        )
        .await
        .unwrap();
    assert_eq!(result.len(), 1);
    assert!(result[0].iter().all(|p| p.ends_with(".txt")));
}

#[tokio::test]
async fn test_find_duplicate_files_with_exclude_patterns() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let content = "same content";
    create_temp_file(&temp_dir.join("dir1"), "file1.txt", content);
    create_temp_file(&temp_dir.join("dir1"), "file2.txt", content);
    create_temp_file(&temp_dir.join("dir1"), "file3.log", content);

    let result = service
        .find_duplicate_files(
            &temp_dir.join("dir1"),
            Some("*".to_string()),
            Some(vec!["*.log".to_string()]),
            None,
            None,
        )
        .await
        .unwrap();
    assert_eq!(result.len(), 1);
    assert!(result[0].iter().all(|p| !p.ends_with(".log")));
}

#[tokio::test]
async fn test_find_duplicate_files_size_filters() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let content = "same content"; // 12 bytes
    create_temp_file(&temp_dir.join("dir1"), "file1.txt", content);
    create_temp_file(&temp_dir.join("dir1"), "file2.txt", content);
    create_temp_file(&temp_dir.join("dir1"), "file3.txt", "short"); // 5 bytes

    let result = service
        .find_duplicate_files(
            &temp_dir.join("dir1"),
            Some("*".to_string()),
            None,
            Some(10), // min 10 bytes
            Some(15), // max 15 bytes
        )
        .await
        .unwrap();
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].len(), 2); // file1.txt and file2.txt
}

#[tokio::test]
async fn test_find_duplicate_files_empty_dir() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    create_sub_dir(&temp_dir, "dir1").await;

    let result = service
        .find_duplicate_files(
            &temp_dir.join("dir1"),
            Some("*".to_string()),
            None,
            None,
            None,
        )
        .await
        .unwrap();
    assert_eq!(result, Vec::<Vec<String>>::new());
}

#[tokio::test]
async fn test_find_duplicate_files_invalid_path() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let invalid_path = temp_dir.join("dir2");

    let result = service
        .find_duplicate_files(&invalid_path, Some("*".to_string()), None, None, None)
        .await;
    assert!(result.is_err(), "Expected error for invalid path");
}

#[tokio::test]
async fn test_find_duplicate_files_nested_duplicates() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let content = "same content";
    let file1 = create_temp_file(&temp_dir.join("dir1"), "file1.txt", content);
    let file2 = create_temp_file(&temp_dir.join("dir1").join("subdir"), "file2.txt", content);

    let result = service
        .find_duplicate_files(
            &temp_dir.join("dir1"),
            Some("*".to_string()),
            None,
            None,
            None,
        )
        .await
        .unwrap();
    let expected = vec![vec![
        file1.to_str().unwrap().to_string(),
        file2.to_str().unwrap().to_string(),
    ]];
    assert_eq!(result.len(), 1);
    assert_eq!(
        sort_duplicate_groups(result),
        sort_duplicate_groups(expected)
    );
}

#[tokio::test]
async fn test_find_empty_directories_exclude_patterns() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let dir1 = temp_dir.join("dir1");

    // Create empty directory that should be included
    let empty1 = dir1.join("empty1");
    tokio::fs::create_dir_all(&empty1).await.unwrap();

    // Create empty directory that matches exclude pattern
    let empty2 = dir1.join("empty2");
    tokio::fs::create_dir_all(&empty2).await.unwrap();

    // Create non-empty directory
    let non_empty = dir1.join("non_empty");
    tokio::fs::create_dir_all(&non_empty).await.unwrap();
    create_temp_file(&non_empty, "file.txt", "content");

    // Ensure root dir1 exists
    tokio::fs::create_dir_all(&dir1).await.unwrap();

    // Call with exclude_patterns to exclude "*2*"
    let result = service
        .find_empty_directories(&dir1, Some(vec!["*2*".to_string()]))
        .await
        .unwrap();

    // Expect only empty1, not empty2 or non_empty
    let expected = vec![empty1.to_str().unwrap().to_string()];
    assert_eq!(result.len(), 1);
    assert_eq!(result, expected);
}

#[tokio::test]
async fn test_find_empty_directories_exclude_patterns_2() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let root_path = temp_dir.join("dir1");

    // Create empty directories
    tokio::fs::create_dir_all(&root_path.join("empty1"))
        .await
        .unwrap();
    tokio::fs::create_dir_all(&root_path.join("empty2.log"))
        .await
        .unwrap();
    tokio::fs::create_dir_all(&root_path.join("empty3"))
        .await
        .unwrap();

    // Create a non-empty directory to ensure it's not returned
    tokio::fs::create_dir_all(&root_path.join("non_empty"))
        .await
        .unwrap();
    tokio::fs::write(&root_path.join("non_empty/file.txt"), b"content")
        .await
        .unwrap();

    // Test with exclude pattern "*.log"
    let exclude_patterns = Some(vec!["*.log".to_string()]);
    let result = service
        .find_empty_directories(&root_path, exclude_patterns)
        .await
        .unwrap();

    let expected = [
        root_path.join("empty1").to_str().unwrap().to_string(),
        root_path.join("empty3").to_str().unwrap().to_string(),
    ];

    assert_eq!(result.len(), 2);
    assert!(result.iter().all(|path| expected.contains(path)));
    assert!(!result.iter().any(|path| path.contains("empty2.log")));
}

#[tokio::test]
// https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/50
async fn test_search_files_brace_expanded_github_issue_50() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["public".to_string()]);
    let temp_path = temp_dir.join("public").to_path_buf();

    // create a node_modules directory that will be ignored
    let node_modules_dir = temp_dir.join("node_modules");
    create_temp_file(
        &node_modules_dir,
        "file1.js",
        "{const name = 'Rust MCP SDK';}",
    );
    create_temp_file(&node_modules_dir, "file2.json", r#"{"success":true}"#);
    create_temp_file(&temp_path.join("target"), "dont_find.ts", "");

    /*
    temp_dir/
    ├── file1.ts                  ✅ match
    ├── file2.java                ✅ match
    ├── file3.js                  ❌ no match
    ├── sub1/
    │   ├── file4.ts              ✅ match
    │   ├── file5.java            ✅ match
    │   └── file6.js              ❌ no match
    └── sub2/
        └── nested/
            ├── file7.ts          ✅ match
            └── file8.rs          ❌ no match
    */
    // Top-level files
    create_temp_file(&temp_path, "file1.ts", "console.log('hello');");
    create_temp_file(&temp_path, "file2.java", "public class Hello {}");
    create_temp_file(&temp_path, "file3.js", "console.log('not included');");

    // sub1/
    create_temp_file(
        &temp_path.join("sub1"),
        "file4.ts",
        "console.log('sub ts');",
    );
    create_temp_file(&temp_path.join("sub1"), "file5.java", "class Sub {}");
    create_temp_file(
        &temp_path.join("sub1"),
        "file6.js",
        "console.log('sub js');",
    );

    // sub2/nested/
    create_temp_file(
        &temp_path.join("sub2/nested"),
        "file7.ts",
        "const deep = true;",
    );
    create_temp_file(&temp_path.join("sub2/nested"), "file8.rs", "fn main() {}");

    // Perform the glob search
    // Perform the glob search
    // let pattern = "**/*.java".to_string();
    let pattern = "**/*.{java,ts}".to_string();

    let result = service
        .search_files(
            &temp_path,
            pattern,
            vec![
                "/node_modules/".to_string(),
                "/.git/".to_string(),
                "/target/**".to_string(),
            ],
            None,
            None,
        )
        .await
        .unwrap();

    let names: Vec<_> = result
        .into_iter()
        .map(|e| e.file_name().to_string())
        .collect();

    assert!(names.iter().all(|name| {
        [
            "file4.ts",
            "file5.java",
            "file1.ts",
            "file2.java",
            "file7.ts",
        ]
        .contains(&name.as_str())
    }));

    assert_eq!(names.len(), 5);
}

#[tokio::test]
async fn test_zip_directory_no_matching_files() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let dir_path = temp_dir.join("dir1");
    create_temp_file(&dir_path, "file1.txt", "content1");
    create_temp_file(&dir_path, "file2.txt", "content2");
    let zip_path = dir_path.join("output.zip");
    let result = service
        .zip_directory(
            dir_path.to_str().unwrap().to_string(),
            "*.pdf".to_string(),
            zip_path.to_str().unwrap().to_string(),
        )
        .await
        .unwrap();
    assert!(zip_path.exists());
    assert!(result.contains("Successfully compressed"));
}

#[tokio::test]
async fn test_zip_directory_non_existent() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let dir_path = temp_dir.join("dir1");
    let zip_path = dir_path.join("output.zip");
    let result = service
        .zip_directory(
            "/non/existent/path".to_string(),
            "*.txt".to_string(),
            zip_path.to_str().unwrap().to_string(),
        )
        .await;
    assert!(result.is_err());
}

#[tokio::test]
async fn test_zip_directory_nested_structure() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let dir_path = temp_dir.join("dir1");
    create_temp_file(&dir_path, "root.txt", "root content");
    create_temp_file(&dir_path.join("sub1"), "sub1.txt", "sub1 content");
    create_temp_file(
        &dir_path.join("sub2/nested"),
        "nested.txt",
        "nested content",
    );
    let zip_path = dir_path.join("output.zip");
    let result = service
        .zip_directory(
            dir_path.to_str().unwrap().to_string(),
            "*.txt".to_string(),
            zip_path.to_str().unwrap().to_string(),
        )
        .await
        .unwrap();
    assert!(zip_path.exists());
    assert!(result.contains("Successfully compressed"));
}

#[tokio::test]
async fn test_zip_directory_empty_pattern() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let dir_path = temp_dir.join("dir1");
    create_temp_file(&dir_path, "file1.txt", "content");
    let zip_path = dir_path.join("output.zip");
    let result = service
        .zip_directory(
            dir_path.to_str().unwrap().to_string(),
            "".to_string(),
            zip_path.to_str().unwrap().to_string(),
        )
        .await
        .unwrap();
    assert!(zip_path.exists());
    assert!(result.contains("Successfully compressed"));
}

#[tokio::test]
async fn test_zip_files_single_file() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let dir_path = temp_dir.join("dir1");
    let file1 = create_temp_file(dir_path.as_path(), "only.txt", "single file content");
    let zip_path = dir_path.join("output.zip");
    let result = service
        .zip_files(
            vec![file1.to_str().unwrap().to_string()],
            zip_path.to_str().unwrap().to_string(),
        )
        .await
        .unwrap();
    assert!(zip_path.exists());
    assert!(result.contains("Successfully compressed 1 file"));
}

#[tokio::test]
async fn test_zip_files_non_existent_file() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let dir_path = temp_dir.join("dir1");
    let zip_path = dir_path.join("output.zip");
    let result = service
        .zip_files(
            vec![
                dir_path
                    .join("does_not_exist.txt")
                    .to_str()
                    .unwrap()
                    .to_string(),
            ],
            zip_path.to_str().unwrap().to_string(),
        )
        .await;
    assert!(result.is_err());
}

#[tokio::test]
async fn test_zip_files_duplicate_paths() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let dir_path = temp_dir.join("dir1");
    let file1 = create_temp_file(dir_path.as_path(), "file1.txt", "content");
    let zip_path = dir_path.join("output.zip");
    let result = service
        .zip_files(
            vec![
                file1.to_str().unwrap().to_string(),
                file1.to_str().unwrap().to_string(),
            ],
            zip_path.to_str().unwrap().to_string(),
        )
        .await;
    assert!(result.is_err());
}

#[tokio::test]
async fn test_unzip_empty_archive() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let dir_path = temp_dir.join("dir1");
    let zip_path = dir_path.join("empty.zip");
    let file = StdFile::create(&zip_path).unwrap();
    let zip_writer = ZipWriter::new(file);
    zip_writer.finish().unwrap();
    let extract_dir = dir_path.join("extracted");
    let result = service
        .unzip_file(zip_path.to_str().unwrap(), extract_dir.to_str().unwrap())
        .await
        .unwrap();
    assert!(result.contains("Successfully extracted 0 files"));
}

#[tokio::test]
async fn test_unzip_with_subdirectory() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let dir_path = temp_dir.join("dir1");
    let file1 = create_temp_file(&dir_path, "root.txt", "root");
    let file2 = create_temp_file(&dir_path, "nested.txt", "nested");
    let zip_path = dir_path.join("source.zip");
    service
        .zip_files(
            vec![
                file1.to_str().unwrap().to_string(),
                file2.to_str().unwrap().to_string(),
            ],
            zip_path.to_str().unwrap().to_string(),
        )
        .await
        .unwrap();
    let extract_dir = dir_path.join("extracted");
    service
        .unzip_file(zip_path.to_str().unwrap(), extract_dir.to_str().unwrap())
        .await
        .unwrap();
    assert!(extract_dir.join("root.txt").exists());
    assert!(extract_dir.join("nested.txt").exists());
}

#[tokio::test]
async fn test_unzip_invalid_zip_file() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let dir_path = temp_dir.join("dir1");
    let invalid_zip = create_temp_file(&dir_path, "not_a_zip.txt", "this is not a zip file");
    let extract_dir = dir_path.join("extracted");
    let result = service
        .unzip_file(invalid_zip.to_str().unwrap(), extract_dir.to_str().unwrap())
        .await;
    assert!(result.is_err());
}

#[tokio::test]
async fn test_zip_unzip_roundtrip() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let dir_path = temp_dir.join("dir1");
    let file1 = create_temp_file(dir_path.as_path(), "file1.txt", "content of file 1");
    let file2 = create_temp_file(dir_path.as_path(), "file2.txt", "content of file 2");
    let zip_path = dir_path.join("roundtrip.zip");
    service
        .zip_files(
            vec![
                file1.to_str().unwrap().to_string(),
                file2.to_str().unwrap().to_string(),
            ],
            zip_path.to_str().unwrap().to_string(),
        )
        .await
        .unwrap();
    let extract_dir = dir_path.join("extracted");
    service
        .unzip_file(zip_path.to_str().unwrap(), extract_dir.to_str().unwrap())
        .await
        .unwrap();
    let extracted1 = tokio_fs::read_to_string(extract_dir.join("file1.txt"))
        .await
        .unwrap();
    let extracted2 = tokio_fs::read_to_string(extract_dir.join("file2.txt"))
        .await
        .unwrap();
    assert_eq!(extracted1, "content of file 1");
    assert_eq!(extracted2, "content of file 2");
}

#[tokio::test]
async fn test_zip_files_special_characters() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let dir_path = temp_dir.join("dir1");
    create_temp_file(&dir_path, "file with spaces.txt", "spaces");
    create_temp_file(&dir_path, "file-with-dashes.txt", "dashes");
    create_temp_file(&dir_path, "unicode_文件名.txt", "unicode");
    let zip_path = dir_path.join("special.zip");
    let result = service
        .zip_files(
            vec![
                dir_path
                    .join("file with spaces.txt")
                    .to_str()
                    .unwrap()
                    .to_string(),
                dir_path
                    .join("file-with-dashes.txt")
                    .to_str()
                    .unwrap()
                    .to_string(),
                dir_path
                    .join("unicode_文件名.txt")
                    .to_str()
                    .unwrap()
                    .to_string(),
            ],
            zip_path.to_str().unwrap().to_string(),
        )
        .await
        .unwrap();
    assert!(zip_path.exists());
    assert!(result.contains("Successfully compressed 3 files"));
    let extract_dir = dir_path.join("extracted_special");
    service
        .unzip_file(zip_path.to_str().unwrap(), extract_dir.to_str().unwrap())
        .await
        .unwrap();
    assert!(extract_dir.join("file with spaces.txt").exists());
    assert!(extract_dir.join("file-with-dashes.txt").exists());
    assert!(extract_dir.join("unicode_文件名.txt").exists());
}

#[tokio::test]
async fn test_unzip_target_already_exists() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let dir_path = temp_dir.join("dir1");
    let file1 = create_temp_file(&dir_path, "file1.txt", "content");
    let zip_path = dir_path.join("source.zip");
    service
        .zip_files(
            vec![file1.to_str().unwrap().to_string()],
            zip_path.to_str().unwrap().to_string(),
        )
        .await
        .unwrap();
    let extract_dir = dir_path.join("extracted");
    tokio::fs::create_dir_all(&extract_dir).await.unwrap();
    let result = service
        .unzip_file(zip_path.to_str().unwrap(), extract_dir.to_str().unwrap())
        .await;
    assert!(matches!(
        result,
        Err(ServiceError::IoError(ref e)) if e.kind() == std::io::ErrorKind::AlreadyExists
    ));
}

#[tokio::test]
async fn test_zip_multiple_files_roundtrip() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let dir_path = temp_dir.join("dir1");
    let file1 = create_temp_file(&dir_path, "file1.txt", "content1");
    let file2 = create_temp_file(&dir_path, "file2.txt", "content2");
    let file3 = create_temp_file(&dir_path, "file3.txt", "content3");
    let zip_path = dir_path.join("multi.zip");
    service
        .zip_files(
            vec![
                file1.to_str().unwrap().to_string(),
                file2.to_str().unwrap().to_string(),
                file3.to_str().unwrap().to_string(),
            ],
            zip_path.to_str().unwrap().to_string(),
        )
        .await
        .unwrap();
    let extract_dir = dir_path.join("extracted_multi");
    service
        .unzip_file(zip_path.to_str().unwrap(), extract_dir.to_str().unwrap())
        .await
        .unwrap();
    assert!(extract_dir.join("file1.txt").exists());
    assert!(extract_dir.join("file2.txt").exists());
    assert!(extract_dir.join("file3.txt").exists());
}

#[tokio::test]
async fn adhock() {}
