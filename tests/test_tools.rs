#[path = "common/common.rs"]
pub mod common;

use common::setup_service;
use rust_mcp_filesystem::tools::*;
use rust_mcp_sdk::schema::{ContentBlock, schema_utils::CallToolError};
use std::{collections::HashSet, fs};

#[tokio::test]
async fn test_create_directory_new_directory() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let new_dir = temp_dir.join("dir1").join("new_dir");
    let params = CreateDirectory {
        path: new_dir.to_str().unwrap().to_string(),
    };

    let result = CreateDirectory::run_tool(params, &service).await;
    assert!(result.is_ok());
    let call_result = result.unwrap();

    assert_eq!(call_result.content.len(), 1);
    let content = call_result.content.first().unwrap();

    match content {
        ContentBlock::TextContent(text_content) => {
            assert_eq!(
                text_content.text,
                format!(
                    "Successfully created directory {}",
                    new_dir.to_str().unwrap()
                )
            );
        }
        _ => panic!("Expected TextContent result"),
    }

    assert!(new_dir.is_dir());
}

#[tokio::test]
async fn test_create_directory_existing_directory() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let existing_dir = temp_dir.join("dir1").join("existing_dir");
    fs::create_dir_all(&existing_dir).unwrap();
    let params = CreateDirectory {
        path: existing_dir.to_str().unwrap().to_string(),
    };

    let result = CreateDirectory::run_tool(params, &service).await;
    assert!(result.is_ok());
    let call_result = result.unwrap();

    assert_eq!(call_result.content.len(), 1);
    let content = call_result.content.first().unwrap();

    match content {
        ContentBlock::TextContent(text_content) => {
            assert_eq!(
                text_content.text,
                format!(
                    "Successfully created directory {}",
                    existing_dir.to_str().unwrap()
                )
            );
        }
        _ => panic!("Expected TextContent result"),
    }

    assert!(existing_dir.is_dir());
}

#[tokio::test]
async fn test_create_directory_nested() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let nested_dir = temp_dir.join("dir1").join("nested/subdir");
    let params = CreateDirectory {
        path: nested_dir.to_str().unwrap().to_string(),
    };

    let result = CreateDirectory::run_tool(params, &service).await;
    assert!(result.is_ok());
    let call_result = result.unwrap();

    assert_eq!(call_result.content.len(), 1);
    let content = call_result.content.first().unwrap();

    match content {
        ContentBlock::TextContent(text_content) => {
            assert_eq!(
                text_content.text,
                format!(
                    "Successfully created directory {}",
                    nested_dir.to_str().unwrap()
                )
            );
        }
        _ => panic!("Expected TextContent result"),
    }
}

#[tokio::test]
async fn test_create_directory_outside_allowed() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let outside_dir = temp_dir.join("dir2").join("forbidden");
    let params = CreateDirectory {
        path: outside_dir.to_str().unwrap().to_string(),
    };

    let result = CreateDirectory::run_tool(params, &service).await;
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(matches!(err, CallToolError { .. }));
    assert!(!outside_dir.exists());
}

#[tokio::test]
async fn test_create_directory_invalid_path() {
    let (temp_dir, service, _allowed_dirs) = setup_service(vec!["dir1".to_string()]);
    let invalid_path = temp_dir.join("dir1").join("invalid\0dir");
    let params = CreateDirectory {
        path: invalid_path
            .to_str()
            .map_or("invalid\0dir".to_string(), |s| s.to_string()),
    };

    let result = CreateDirectory::run_tool(params, &service).await;
    assert!(result.is_err());
    let err = result.unwrap_err();
    assert!(matches!(err, CallToolError { .. }));
}

#[tokio::test]
async fn test_search_files_tool_traversal_limit() {
    let (temp_dir, service, _) = setup_service(vec!["dir1".to_string()]);
    let root = temp_dir.join("dir1");
    let first = common::create_temp_file(&root, "a.txt", "needle");
    common::create_temp_file(&root, "b.txt", "needle");
    let mut params = SearchFiles {
        path: root.to_str().unwrap().to_string(),
        pattern: "*.txt".into(),
        exclude_patterns: None,
        min_bytes: None,
        max_bytes: None,
        max_entries: Some(2),
    };
    let result = SearchFiles::run_tool(params.clone(), &service)
        .await
        .unwrap();
    assert!(format!("{:?}", result.content).contains(first.to_str().unwrap()));
    params.max_entries = Some(1);
    let error = SearchFiles::run_tool(params, &service).await.unwrap_err();
    let message = format!("{error:?}");
    assert!(message.contains("traversal exceeded 1 entries"));
    assert!(message.contains("narrow the search path"));
}

#[tokio::test]
async fn test_find_duplicate_files_tool_traversal_limit() {
    let (temp_dir, service, _) = setup_service(vec!["dir1".to_string()]);
    let root = temp_dir.join("dir1");
    let first = common::create_temp_file(&root, "a.txt", "needle");
    let second = common::create_temp_file(&root, "b.txt", "needle");
    let mut params = FindDuplicateFiles {
        root_path: root.to_str().unwrap().to_string(),
        pattern: None,
        exclude_patterns: None,
        min_bytes: None,
        max_bytes: None,
        max_entries: Some(2),
        output_format: None,
    };
    let result = FindDuplicateFiles::run_tool(params.clone(), &service)
        .await
        .unwrap();
    let content = format!("{:?}", result.content);
    assert!(content.contains(first.to_str().unwrap()));
    assert!(content.contains(second.to_str().unwrap()));
    params.max_entries = Some(1);
    let error = FindDuplicateFiles::run_tool(params, &service)
        .await
        .unwrap_err();
    assert!(format!("{error:?}").contains("traversal exceeded 1 entries"));
}

#[tokio::test]
async fn test_calculate_directory_size_tool_traversal_limit() {
    let (temp_dir, service, _) = setup_service(vec!["dir1".to_string()]);
    let root = temp_dir.join("dir1");
    common::create_temp_file(&root, "a.txt", "needle");
    common::create_temp_file(&root, "b.txt", "needle");
    let mut params = CalculateDirectorySize {
        root_path: root.to_str().unwrap().to_string(),
        output_format: Some(FileSizeOutputFormat::Bytes),
        max_entries: Some(2),
    };
    let result = CalculateDirectorySize::run_tool(params.clone(), &service)
        .await
        .unwrap();
    match result.content.first().unwrap() {
        ContentBlock::TextContent(text) => assert_eq!(text.text, "12"),
        _ => panic!("Expected TextContent result"),
    }
    params.output_format = Some(FileSizeOutputFormat::HumanReadable);
    assert!(
        CalculateDirectorySize::run_tool(params.clone(), &service)
            .await
            .is_ok()
    );
    params.max_entries = Some(1);
    let error = CalculateDirectorySize::run_tool(params, &service)
        .await
        .unwrap_err();
    assert!(format!("{error:?}").contains("traversal exceeded 1 entries"));
}

#[tokio::test]
async fn test_search_files_content_tool_traversal_limit() {
    let (temp_dir, service, _) = setup_service(vec!["dir1".to_string()]);
    let root = temp_dir.join("dir1");
    let first = common::create_temp_file(&root, "a.txt", "needle");
    common::create_temp_file(&root, "b.txt", "needle");
    let mut params = SearchFilesContent {
        path: root.to_str().unwrap().to_string(),
        pattern: "*.txt".into(),
        query: "needle".into(),
        is_regex: None,
        exclude_patterns: None,
        min_bytes: None,
        max_bytes: None,
        max_entries: Some(2),
    };
    let result = SearchFilesContent::run_tool(params.clone(), &service)
        .await
        .unwrap();
    assert!(format!("{:?}", result.content).contains(first.to_str().unwrap()));
    let mut invalid_regex = params.clone();
    invalid_regex.is_regex = Some(true);
    invalid_regex.query = "[".into();
    for path in [root.as_path(), first.as_path()] {
        invalid_regex.path = path.to_str().unwrap().to_string();
        let result = SearchFilesContent::run_tool(invalid_regex.clone(), &service)
            .await
            .unwrap();
        assert_eq!(result.is_error, Some(true));
        assert!(format!("{:?}", result.content).contains("No matches found"));
    }
    params.max_entries = Some(1);
    let result = SearchFilesContent::run_tool(params, &service)
        .await
        .unwrap();
    assert_eq!(result.is_error, Some(true));
    let content = format!("{:?}", result.content);
    assert!(content.contains("traversal exceeded 1 entries"));
    assert!(content.contains("narrow the search path"));
}

// Github Issue #54
// https://github.com/rust-mcp-stack/rust-mcp-filesystem/issues/54
#[tokio::test]
async fn ensure_tools_duplication() {
    let mut names = HashSet::new();
    let mut duplicate_names = vec![];

    let mut titles = HashSet::new();
    let mut duplicate_titles = vec![];

    let mut descriptions = HashSet::new();
    let mut duplicate_descriptions = vec![];

    for t in FileSystemTools::tools() {
        if !names.insert(t.name.to_string()) {
            duplicate_names.push(t.name.to_string());
        }

        if let Some(title) = t.title
            && !titles.insert(title.to_string())
        {
            duplicate_titles.push(title.to_string());
        }

        if let Some(description) = t.description
            && !descriptions.insert(description.to_string())
        {
            duplicate_descriptions.push(description.to_string());
        }
    }

    assert_eq!(duplicate_names.join(","), "");
    assert_eq!(duplicate_titles.join(","), "");
    assert_eq!(duplicate_descriptions.join(","), "");
}

#[tokio::test]
async fn adhoc() {}
