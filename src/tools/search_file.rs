use std::path::Path;

use rust_mcp_sdk::macros::{JsonSchema, mcp_tool};
use rust_mcp_sdk::schema::TextContent;
use rust_mcp_sdk::schema::{CallToolResult, schema_utils::CallToolError};

use crate::fs_service::FileSystemService;
#[mcp_tool(
    name = "search_files",
    title="Search files",
    description = concat!("Recursively search for files and directories matching a pattern. ",
  "Searches through all subdirectories from the starting path. The search is case-insensitive ",
  "and matches partial names. Returns full paths to all matching items.",
  "Optional 'min_bytes' and 'max_bytes' arguments can be used to filter files by size, ",
  "ensuring that only files within the specified byte range are included in the search. ",
  "This tool is great for finding files when you don't know their exact location or find files by their size.",
  " Traversal is limited to 100,000 entries by default; exceeding it returns an error. Set max_entries or narrow the search path. Exclusions do not reduce enumeration. Only searches within allowed directories."),
    destructive_hint = false,
    idempotent_hint = false,
    open_world_hint = false,
    read_only_hint = true,
    icons = [
        (src = "https://rust-mcp-stack.github.io/rust-mcp-filesystem/_media/tool_icons/search_files.png",
        mime_type = "image/png",
        sizes = ["128x128"])
    ],
)]
#[derive(::serde::Deserialize, ::serde::Serialize, Clone, Debug, JsonSchema)]

/// A tool for searching files based on a path and pattern.
pub struct SearchFiles {
    /// The directory path to search in.
    pub path: String,
    /// Glob pattern used to match target files (e.g., "*.rs").
    pub pattern: String,
    #[serde(rename = "excludePatterns")]
    /// Optional list of patterns to exclude from the search.
    pub exclude_patterns: Option<Vec<String>>,
    /// Minimum file size (in bytes) to include in the search (optional).
    pub min_bytes: Option<u64>,
    /// Maximum file size (in bytes) to include in the search (optional).
    pub max_bytes: Option<u64>,
    /// Maximum enumerated entries (default 100,000); exceeding it returns an error.
    pub max_entries: Option<u64>,
}
impl SearchFiles {
    pub async fn run_tool(
        params: Self,
        context: &FileSystemService,
    ) -> std::result::Result<CallToolResult, CallToolError> {
        let list = context
            .search_files_with_limit(
                Path::new(&params.path),
                params.pattern,
                params.exclude_patterns.unwrap_or_default(),
                params.min_bytes,
                params.max_bytes,
                params
                    .max_entries
                    .map(|limit| usize::try_from(limit).unwrap_or(usize::MAX)),
            )
            .await
            .map_err(CallToolError::new)?;

        let result = if !list.is_empty() {
            list.iter()
                .map(|entry| entry.path().display().to_string())
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            "No matches found".to_string()
        };
        Ok(CallToolResult::text_content(vec![TextContent::from(
            result,
        )]))
    }
}
