use crate::fs_service::{FileSystemService, utils::format_bytes};
use rust_mcp_sdk::{
    macros::{JsonSchema, mcp_tool},
    schema::{CallToolResult, TextContent, schema_utils::CallToolError},
};
use std::path::Path;

#[derive(::serde::Deserialize, ::serde::Serialize, Clone, Debug, JsonSchema)]
pub enum FileSizeOutputFormat {
    #[serde(rename = "human-readable")]
    HumanReadable,
    #[serde(rename = "bytes")]
    Bytes,
}

#[mcp_tool(
    name = "calculate_directory_size",
    title="Calculate directory size",
    description = concat!("Calculates the total size of a directory specified by `root_path`.",
    "It recursively searches for files and sums their sizes. ",
    "The result can be returned in either a `human-readable` format or as `bytes`, depending on the specified `output_format` argument.",
    " Traversal is limited to 100,000 entries by default; exceeding the limit returns an error. Set max_entries or narrow the search path. Exclusions do not reduce enumeration. Only works within allowed directories."),
    destructive_hint = false,
    idempotent_hint = false,
    open_world_hint = false,
    read_only_hint = true,
    icons = [
        (src = "https://rust-mcp-stack.github.io/rust-mcp-filesystem/_media/tool_icons/calculate_directory_size.png",
        mime_type = "image/png",
        sizes = ["128x128"])
    ],
)]
#[derive(::serde::Deserialize, ::serde::Serialize, Clone, Debug, JsonSchema)]
pub struct CalculateDirectorySize {
    /// The root directory path to start the size calculation.
    pub root_path: String,
    /// Defines the output format, which can be either `human-readable` or `bytes`.
    #[json_schema(default = "human-readable")]
    pub output_format: Option<FileSizeOutputFormat>,
    /// Maximum enumerated entries (default 100,000); exceeding it returns an error.
    pub max_entries: Option<u64>,
}

impl CalculateDirectorySize {
    pub async fn run_tool(
        params: Self,
        context: &FileSystemService,
    ) -> std::result::Result<CallToolResult, CallToolError> {
        let total_bytes = context
            .calculate_directory_size_with_limit(
                Path::new(&params.root_path),
                params
                    .max_entries
                    .map(|limit| usize::try_from(limit).unwrap_or(usize::MAX)),
            )
            .await
            .map_err(CallToolError::new)?;

        let output_content = match params
            .output_format
            .unwrap_or(FileSizeOutputFormat::HumanReadable)
        {
            FileSizeOutputFormat::HumanReadable => format_bytes(total_bytes),
            FileSizeOutputFormat::Bytes => format!("{total_bytes}"),
        };

        Ok(CallToolResult::text_content(vec![TextContent::from(
            output_content,
        )]))
    }
}
