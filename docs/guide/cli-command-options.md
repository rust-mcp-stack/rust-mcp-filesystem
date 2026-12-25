## CLI Command Options

```sh
A lightning-fast, asynchronous, and lightweight MCP server designed for efficient handling of various filesystem operations

Usage: rust-mcp-filesystem [OPTIONS] [ALLOWED_DIRECTORIES]...

Arguments:
  [ALLOWED_DIRECTORIES]...
          Provide a space-separated list of directories that are permitted for the operation.
          This list allows multiple directories to be provided.

          Example:  rust-mcp-filesystem /path/to/dir1 /path/to/dir2 /path/to/dir3

Options:
  -w, --allow-write
          Enables write mode for the app, allowing both reading and writing. Defaults to disabled.

          [env: ALLOW_WRITE=]

  -d, --disable-tools <DISABLE_TOOLS>
          Comma-separated list of tools to disable. By default, all tools are enabled.
          Visit https://rust-mcp-stack.github.io/rust-mcp-filesystem/#/capabilities to view the full list of available tools.

          [env: DISABLE_TOOLS=]

  -t, --enable-roots
          Enables dynamic directory access control via Roots from the MCP client side. Defaults to disabled.
          When enabled, MCP clients that support Roots can dynamically update the allowed directories.
          Any directories provided by the client will completely replace the initially configured allowed directories on the server.

          [env: ENABLE_ROOTS=]

      --max-unzip-entry-size <BYTES>
          Maximum expanded size in bytes for a single extracted ZIP entry. Set to 0 to disable this limit. Defaults to 100 MiB.

          [env: MAX_UNZIP_ENTRY_SIZE=]
          [default: 104857600]

      --max-unzip-total-size <BYTES>
          Maximum combined expanded size in bytes for all entries extracted from a ZIP archive. Set to 0 to disable this limit. Defaults to 512 MiB.

          [env: MAX_UNZIP_TOTAL_SIZE=]
          [default: 536870912]

      --max-unzip-archive-size <BYTES>
          Maximum compressed ZIP archive size in bytes accepted by unzip_file. Set to 0 to disable this limit. Defaults to 256 MiB.

          [env: MAX_UNZIP_ARCHIVE_SIZE=]
          [default: 268435456]

      --max-unzip-entries <COUNT>
          Maximum number of entries accepted in a ZIP archive. Set to 0 to disable this limit. Defaults to 10000.

          [env: MAX_UNZIP_ENTRIES=]
          [default: 10000]

  -h, --help
          Print help (see a summary with '-h')

  -V, --version
          Print version
```

## Disabling Tools

You can disable specific tools to limit the functionality of the server. This is useful for:

- Security hardening by disabling write operations
- Reducing the number of available tools to save tokens
- Customizing available functionality for specific use cases

### Examples

```sh
# Disable write-related tools
rust-mcp-filesystem -d write_file,edit_file,move_file /path/to/dir

# Disable multiple tools
rust-mcp-filesystem -d read_text_file,search_files /path/to/dir

# Using environment variable
DISABLE_TOOLS=write_file,edit_file rust-mcp-filesystem /path/to/dir

# Disable all write tools at once
rust-mcp-filesystem -d write_file,edit_file,move_file,create_directory,delete_file,zip_files,unzip_file /path/to/dir
```

### Available Tool Names

For a complete list of available tools and their names, see the [Capabilities](https://rust-mcp-stack.github.io/rust-mcp-filesystem/#/capabilities) page. Tool names are case-insensitive (e.g., `read_text_file` and `Read_Text_File` are equivalent).

## ZIP Extraction Limits

`unzip_file` streams each ZIP member to disk and enforces safety limits to protect against memory exhaustion and zip-bomb style archives. Defaults are safe for most use cases and can be overridden with CLI flags or environment variables:

| Limit | CLI flag | Environment variable | Default |
|---|---|---|---|
| Single extracted entry size | `--max-unzip-entry-size` | `MAX_UNZIP_ENTRY_SIZE` | `104857600` (100 MiB) |
| Combined expanded size of all entries | `--max-unzip-total-size` | `MAX_UNZIP_TOTAL_SIZE` | `536870912` (512 MiB) |
| Compressed archive size | `--max-unzip-archive-size` | `MAX_UNZIP_ARCHIVE_SIZE` | `268435456` (256 MiB) |
| Number of archive entries | `--max-unzip-entries` | `MAX_UNZIP_ENTRIES` | `10000` |

Set a limit to `0` to disable that specific check. When a limit is exceeded, extraction fails, the partially extracted target directory is removed, and the tool returns an error message explaining which limit was hit and which flag/environment variable to adjust.

### Examples

```sh
# Allow extracting a single file up to 500 MiB
rust-mcp-filesystem --allow-write --max-unzip-entry-size 524288000 /path/to/dir

# Raise the total expanded size limit to 1 GiB
MAX_UNZIP_TOTAL_SIZE=1073741824 rust-mcp-filesystem --allow-write /path/to/dir

# Disable the per-entry limit only
rust-mcp-filesystem --allow-write --max-unzip-entry-size 0 /path/to/dir
```
