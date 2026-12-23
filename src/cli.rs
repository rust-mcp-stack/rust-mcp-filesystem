use crate::fs_service::{
    MAX_ZIP_ARCHIVE_BYTES, MAX_ZIP_ENTRIES, MAX_ZIP_ENTRY_BYTES, MAX_ZIP_TOTAL_EXTRACTED_BYTES,
};
use crate::tools::FileSystemTools;
use clap::{Parser, arg, command};
use std::collections::HashSet;

#[derive(Parser, Debug)]
#[command(name =  env!("CARGO_PKG_NAME"))]
#[command(version = env!("CARGO_PKG_VERSION"))]
#[command(about = "A lightning-fast, asynchronous, and lightweight MCP server designed for efficient handling of various filesystem operations",
long_about = None)]
pub struct CommandArguments {
    #[arg(
        short = 'w',
        long,
        action = clap::ArgAction::SetTrue,
        value_parser = clap::value_parser!(bool),
        help = "Enables write mode for the app, allowing both reading and writing. Defaults to disabled.",
        env = "ALLOW_WRITE"
    )]
    pub allow_write: bool,

    #[arg(
        short = 'd',
        long = "disable-tools",
        help = "Comma-separated list of tools to disable. By default, all tools are enabled.\nVisit https://rust-mcp-stack.github.io/rust-mcp-filesystem/#/capabilities to view the full list of available tools.",
        env = "DISABLE_TOOLS"
    )]
    pub disable_tools: Option<String>,

    #[arg(
        short = 't',
        long,
        help = "Enables dynamic directory access control via Roots from the MCP client side. Defaults to disabled.\nWhen enabled, MCP clients that support Roots can dynamically update the allowed directories.\nAny directories provided by the client will completely replace the initially configured allowed directories on the server.",
        action = clap::ArgAction::SetTrue,
        value_parser = clap::value_parser!(bool),
        env = "ENABLE_ROOTS"
    )]
    pub enable_roots: bool,

    #[arg(
        long = "max-unzip-entry-size",
        env = "MAX_UNZIP_ENTRY_SIZE",
        default_value_t = MAX_ZIP_ENTRY_BYTES,
        value_name = "BYTES",
        help = "Maximum expanded size in bytes for a single extracted ZIP entry. Set to 0 to disable this limit. Defaults to 100 MiB."
    )]
    pub max_unzip_entry_size: u64,

    #[arg(
        long = "max-unzip-total-size",
        env = "MAX_UNZIP_TOTAL_SIZE",
        default_value_t = MAX_ZIP_TOTAL_EXTRACTED_BYTES,
        value_name = "BYTES",
        help = "Maximum combined expanded size in bytes for all entries extracted from a ZIP archive. Set to 0 to disable this limit. Defaults to 512 MiB."
    )]
    pub max_unzip_total_size: u64,

    #[arg(
        long = "max-unzip-archive-size",
        env = "MAX_UNZIP_ARCHIVE_SIZE",
        default_value_t = MAX_ZIP_ARCHIVE_BYTES,
        value_name = "BYTES",
        help = "Maximum compressed ZIP archive size in bytes accepted by unzip_file. Set to 0 to disable this limit. Defaults to 256 MiB."
    )]
    pub max_unzip_archive_size: u64,

    #[arg(
        long = "max-unzip-entries",
        env = "MAX_UNZIP_ENTRIES",
        default_value_t = MAX_ZIP_ENTRIES,
        value_name = "COUNT",
        help = "Maximum number of entries accepted in a ZIP archive. Set to 0 to disable this limit. Defaults to 10000."
    )]
    pub max_unzip_entries: usize,

    #[arg(
        help = "List of directories that are permitted for the operation. It is required when 'enable-roots' is not provided OR client does not support Roots.",
        long_help = concat!("Provide a space-separated list of directories that are permitted for the operation.\nThis list allows multiple directories to be provided.\n\nExample:  ", env!("CARGO_PKG_NAME"), " /path/to/dir1 /path/to/dir2 /path/to/dir3"),
        required = false
    )]
    pub allowed_directories: Vec<String>,

    // internal-only field, not exposed as CLI arg
    #[arg(skip)]
    pub disabled_tool_names: Option<Vec<String>>,
}

impl CommandArguments {
    pub fn validate(&mut self) -> Result<(), String> {
        if !self.enable_roots && self.allowed_directories.is_empty() {
            return Err(format!(
                " <ALLOWED_DIRECTORIES> is required when `--enable-roots` is not provided.\n Run `{} --help` to view the usage instructions.",
                env!("CARGO_PKG_NAME")
            ));
        }

        // verify disable_tools are valid
        if let Some(tools) = self.disable_tools.as_ref() {
            let disabled_tools: Vec<_> = tools
                .split(',')
                .map(|t| t.trim().to_lowercase())
                .filter(|t| !t.is_empty())
                .collect();

            let valid_tools: HashSet<_> = FileSystemTools::tools()
                .iter()
                .map(|t| t.name.to_lowercase())
                .collect();

            for tool in &disabled_tools {
                if !valid_tools.contains(tool) {
                    return Err(format!(
                        "Invalid entry detected in the disable-tools list : '{}'",
                        tool
                    ));
                }
            }

            // Update the struct field with the cleaned list as a **comma-separated string**
            self.disabled_tool_names = Some(disabled_tools);
        }
        Ok(())
    }
}
