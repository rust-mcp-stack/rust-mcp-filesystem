use crate::{
    error::{ServiceError, ServiceResult},
    fs_service::{FileSystemService, core::open_regular_write_std},
};
use positioned_io::RandomAccessFile;
use rc_zip_tokio::ReadZipWithSize;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use tokio::io::AsyncReadExt;

/// Maximum size of the compressed ZIP archive itself.
pub const MAX_ZIP_ARCHIVE_BYTES: u64 = 256 * 1024 * 1024; // 256 MiB
/// Maximum expanded size of a single extracted member.
pub const MAX_ZIP_ENTRY_BYTES: u64 = 100 * 1024 * 1024; // 100 MiB
/// Maximum combined expanded size of all extracted members.
pub const MAX_ZIP_TOTAL_EXTRACTED_BYTES: u64 = 512 * 1024 * 1024; // 512 MiB
/// Maximum number of entries in a ZIP archive.
pub const MAX_ZIP_ENTRIES: usize = 10_000;
/// Fixed-size buffer used to stream each member to disk.
const COPY_BUFFER_SIZE: usize = 64 * 1024;

#[derive(Clone, Copy, Debug)]
pub struct UnzipLimits {
    /// Maximum compressed archive size in bytes. `0` disables this limit.
    pub max_archive_bytes: u64,
    /// Maximum expanded size of a single entry in bytes. `0` disables this limit.
    pub max_entry_bytes: u64,
    /// Maximum combined expanded size of all entries in bytes. `0` disables this limit.
    pub max_total_bytes: u64,
    /// Maximum number of entries. `0` disables this limit.
    pub max_entries: usize,
}

impl Default for UnzipLimits {
    fn default() -> Self {
        Self {
            max_archive_bytes: MAX_ZIP_ARCHIVE_BYTES,
            max_entry_bytes: MAX_ZIP_ENTRY_BYTES,
            max_total_bytes: MAX_ZIP_TOTAL_EXTRACTED_BYTES,
            max_entries: MAX_ZIP_ENTRIES,
        }
    }
}

fn limit_exceeded(message: String) -> ServiceError {
    io::Error::new(io::ErrorKind::InvalidData, message).into()
}

fn entry_limit_exceeded(name: &str, limit: u64) -> ServiceError {
    limit_exceeded(format!(
        "ZIP entry '{name}' exceeds the maximum allowed expanded size of {limit} bytes. Increase --max-unzip-entry-size / MAX_UNZIP_ENTRY_SIZE, or set it to 0 to disable this limit."
    ))
}

fn total_limit_exceeded(limit: u64) -> ServiceError {
    limit_exceeded(format!(
        "ZIP archive exceeds the maximum allowed total expanded size of {limit} bytes. Increase --max-unzip-total-size / MAX_UNZIP_TOTAL_SIZE, or set it to 0 to disable this limit."
    ))
}

/// Validates a sanitized ZIP entry name and converts it to a relative path made
/// only of normal components (no absolute paths, prefixes, or parent dirs).
fn safe_entry_path(name: &str) -> io::Result<PathBuf> {
    let path = Path::new(name);
    let mut components = path.components().peekable();
    if path.is_absolute()
        || components.peek().is_none()
        || components.any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid entry name",
        ));
    }
    Ok(path.to_path_buf())
}

impl FileSystemService {
    pub async fn unzip_file(&self, zip_file: &str, target_dir: &str) -> ServiceResult<String> {
        self.unzip_file_with_limits(zip_file, target_dir, self.unzip_limits)
            .await
    }

    async fn unzip_file_with_limits(
        &self,
        zip_file: &str,
        target_dir: &str,
        limits: UnzipLimits,
    ) -> ServiceResult<String> {
        let resolved_zip = self.resolve(Path::new(zip_file)).await?;
        let resolved_target = self.resolve(Path::new(target_dir)).await?;

        if !resolved_zip.dir.exists(&resolved_zip.rel) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "Zip file does not exists.",
            )
            .into());
        }

        if resolved_target.dir.exists(&resolved_target.rel) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                format!("'{target_dir}' directory already exists!"),
            )
            .into());
        }

        // Open the archive without reading it into memory, and bound how much
        // of the file we are willing to parse.
        let zip_handle = resolved_zip.open_regular_std()?;
        let zip_size = zip_handle.metadata()?.len();
        if limits.max_archive_bytes != 0 && zip_size > limits.max_archive_bytes {
            return Err(limit_exceeded(format!(
                "ZIP archive is too large to extract (size: {zip_size} bytes, limit: {} bytes). Increase --max-unzip-archive-size / MAX_UNZIP_ARCHIVE_SIZE, or set it to 0 to disable this limit.",
                limits.max_archive_bytes
            )));
        }

        let archive_file = Arc::new(RandomAccessFile::try_new(zip_handle)?);
        let archive = archive_file.read_zip_with_size(zip_size).await?;

        let file_count = archive.entries().count();
        if limits.max_entries != 0 && file_count > limits.max_entries {
            return Err(limit_exceeded(format!(
                "ZIP archive contains too many entries ({file_count}, limit: {}). Increase --max-unzip-entries / MAX_UNZIP_ENTRIES, or set it to 0 to disable this limit.",
                limits.max_entries
            )));
        }

        // Create the target directory exclusively so that cleanup can never
        // remove a directory that we did not create.
        resolved_target.create_dir_rel_exclusive(&resolved_target.rel)?;

        let extraction_result: ServiceResult<()> = async {
            let mut buffer = vec![0u8; COPY_BUFFER_SIZE];
            let mut total_extracted: u64 = 0;

            for entry in archive.entries() {
                let name = entry
                    .sanitized_name()
                    .filter(|name| !name.is_empty())
                    .ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidData, "Invalid entry name")
                    })?;
                let entry_rel = resolved_target.rel.join(safe_entry_path(name)?);

                if entry.kind().is_dir() || name.ends_with('/') {
                    resolved_target.create_dir_all_rel(&entry_rel)?;
                    continue;
                }

                if let Some(parent) = entry_rel.parent() {
                    resolved_target.create_dir_all_rel(parent)?;
                }

                let mut reader = entry.reader();
                let mut output_file =
                    open_regular_write_std(&resolved_target.dir, &entry_rel, &entry_rel)?;
                let mut entry_extracted: u64 = 0;

                loop {
                    let read = reader.read(&mut buffer).await?;
                    if read == 0 {
                        break;
                    }

                    let read = read as u64;
                    let next_entry_total = entry_extracted
                        .checked_add(read)
                        .ok_or_else(|| entry_limit_exceeded(name, limits.max_entry_bytes))?;
                    if limits.max_entry_bytes != 0 && next_entry_total > limits.max_entry_bytes {
                        return Err(entry_limit_exceeded(name, limits.max_entry_bytes));
                    }

                    let next_total = total_extracted
                        .checked_add(read)
                        .ok_or_else(|| total_limit_exceeded(limits.max_total_bytes))?;
                    if limits.max_total_bytes != 0 && next_total > limits.max_total_bytes {
                        return Err(total_limit_exceeded(limits.max_total_bytes));
                    }

                    output_file.write_all(&buffer[..read as usize])?;
                    entry_extracted = next_entry_total;
                    total_extracted = next_total;
                }

                output_file.flush()?;
            }

            Ok(())
        }
        .await;

        if let Err(err) = extraction_result {
            // Best-effort cleanup of the partially extracted directory tree.
            let _ = resolved_target.remove_dir_all_rel(&resolved_target.rel);
            return Err(err);
        }

        let result_message = format!(
            "Successfully extracted {} {} into '{}'.",
            file_count,
            if file_count == 1 { "file" } else { "files" },
            resolved_target.display.display()
        );

        Ok(result_message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File};
    use tempfile::TempDir;
    use zip::write::FileOptions;
    use zip::{CompressionMethod, ZipWriter};

    fn setup() -> (TempDir, FileSystemService, PathBuf) {
        let temp = TempDir::new().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let service = FileSystemService::try_new(&[root.to_str().unwrap().to_string()]).unwrap();
        (temp, service, root)
    }

    fn tests_limits() -> UnzipLimits {
        UnzipLimits {
            max_archive_bytes: 1024 * 1024,
            max_entry_bytes: 1024,
            max_total_bytes: 4096,
            max_entries: 10,
        }
    }

    fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
        write_zip_with_dirs(path, &[], entries);
    }

    fn write_zip_with_dirs(path: &Path, dirs: &[&str], entries: &[(&str, &[u8])]) {
        let file = File::create(path).unwrap();
        let mut writer = ZipWriter::new(file);
        let options = FileOptions::<()>::default().compression_method(CompressionMethod::Deflated);
        for dir in dirs {
            writer.add_directory(*dir, options).unwrap();
        }
        for (name, data) in entries {
            writer.start_file(*name, options).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap();
    }

    fn path_str(path: &Path) -> &str {
        path.to_str().unwrap()
    }

    #[tokio::test]
    async fn streams_large_member_across_multiple_chunks() {
        let (_temp, service, root) = setup();
        let content: Vec<u8> = (0..200_000).map(|i| (i % 251) as u8).collect();
        let zip_path = root.join("large.zip");
        write_zip(&zip_path, &[("large.bin", &content)]);
        let extract_dir = root.join("extracted");

        let result = service
            .unzip_file(path_str(&zip_path), path_str(&extract_dir))
            .await
            .unwrap();
        assert!(result.contains("Successfully extracted 1 file"));
        assert_eq!(fs::read(extract_dir.join("large.bin")).unwrap(), content);
    }

    #[tokio::test]
    async fn service_uses_configured_limits() {
        let (_temp, service, root) = setup();
        let service = service.with_unzip_limits(tests_limits());
        let zip_path = root.join("bomb.zip");
        write_zip(&zip_path, &[("big.bin", &vec![b'a'; 2048])]);
        let extract_dir = root.join("extracted");

        let result = service
            .unzip_file(path_str(&zip_path), path_str(&extract_dir))
            .await;
        assert!(result.is_err());
        assert!(!extract_dir.exists());
    }

    #[tokio::test]
    async fn zero_limits_disable_limit_checks() {
        let (_temp, service, root) = setup();
        let zip_path = root.join("unlimited.zip");
        write_zip(&zip_path, &[("a.bin", &vec![b'a'; 2048])]);
        let extract_dir = root.join("extracted");
        let limits = UnzipLimits {
            max_archive_bytes: 0,
            max_entry_bytes: 0,
            max_total_bytes: 0,
            max_entries: 0,
        };

        let result = service
            .unzip_file_with_limits(path_str(&zip_path), path_str(&extract_dir), limits)
            .await
            .unwrap();
        assert!(result.contains("Successfully extracted 1 file"));
        assert_eq!(fs::read(extract_dir.join("a.bin")).unwrap().len(), 2048);
    }

    #[tokio::test]
    async fn rejects_member_over_entry_limit_and_cleans_up() {
        let (_temp, service, root) = setup();
        let zip_path = root.join("bomb.zip");
        write_zip(&zip_path, &[("big.bin", &vec![b'a'; 2048])]);
        let extract_dir = root.join("extracted");

        let result = service
            .unzip_file_with_limits(path_str(&zip_path), path_str(&extract_dir), tests_limits())
            .await;
        let err = result.unwrap_err();
        assert!(matches!(err, ServiceError::IoError(_)));
        let message = err.to_string();
        assert!(message.contains("maximum allowed expanded size"));
        assert!(message.contains("--max-unzip-entry-size"));
        assert!(message.contains("MAX_UNZIP_ENTRY_SIZE"));
        assert!(!extract_dir.exists());
    }

    #[tokio::test]
    async fn rejects_total_expanded_size_over_limit_and_cleans_up() {
        let (_temp, service, root) = setup();
        let zip_path = root.join("bomb.zip");
        let data = vec![b'b'; 800];
        write_zip(&zip_path, &[("a.bin", &data), ("b.bin", &data)]);
        let extract_dir = root.join("extracted");
        let limits = UnzipLimits {
            max_total_bytes: 1500,
            ..tests_limits()
        };

        let result = service
            .unzip_file_with_limits(path_str(&zip_path), path_str(&extract_dir), limits)
            .await;
        let err = result.unwrap_err();
        let message = err.to_string();
        assert!(message.contains("maximum allowed total expanded size"));
        assert!(message.contains("--max-unzip-total-size"));
        assert!(message.contains("MAX_UNZIP_TOTAL_SIZE"));
        assert!(!extract_dir.exists());
    }

    #[tokio::test]
    async fn rejects_archive_over_size_limit_before_creating_target() {
        let (_temp, service, root) = setup();
        let zip_path = root.join("archive.zip");
        write_zip(&zip_path, &[("a.txt", b"hello")]);
        let extract_dir = root.join("extracted");
        let limits = UnzipLimits {
            max_archive_bytes: 10,
            ..tests_limits()
        };

        let result = service
            .unzip_file_with_limits(path_str(&zip_path), path_str(&extract_dir), limits)
            .await;
        let err = result.unwrap_err();
        let message = err.to_string();
        assert!(message.contains("ZIP archive is too large"));
        assert!(message.contains("--max-unzip-archive-size"));
        assert!(message.contains("MAX_UNZIP_ARCHIVE_SIZE"));
        assert!(!extract_dir.exists());
    }

    #[tokio::test]
    async fn rejects_too_many_entries_before_creating_target() {
        let (_temp, service, root) = setup();
        let zip_path = root.join("many.zip");
        write_zip(
            &zip_path,
            &[("a.txt", b"a"), ("b.txt", b"b"), ("c.txt", b"c")],
        );
        let extract_dir = root.join("extracted");
        let limits = UnzipLimits {
            max_entries: 2,
            ..tests_limits()
        };

        let result = service
            .unzip_file_with_limits(path_str(&zip_path), path_str(&extract_dir), limits)
            .await;
        let err = result.unwrap_err();
        let message = err.to_string();
        assert!(message.contains("too many entries"));
        assert!(message.contains("--max-unzip-entries"));
        assert!(message.contains("MAX_UNZIP_ENTRIES"));
        assert!(!extract_dir.exists());
    }

    #[tokio::test]
    async fn cleans_up_partial_output_on_extraction_failure() {
        let (_temp, service, root) = setup();
        let zip_path = root.join("conflict.zip");
        write_zip(
            &zip_path,
            &[("a.txt", b"file"), ("a.txt/child.txt", b"conflict")],
        );
        let extract_dir = root.join("extracted");

        let result = service
            .unzip_file(path_str(&zip_path), path_str(&extract_dir))
            .await;
        assert!(result.is_err());
        assert!(!extract_dir.exists());
    }

    #[tokio::test]
    async fn extracts_directory_entries_and_files() {
        let (_temp, service, root) = setup();
        let zip_path = root.join("dirs.zip");
        write_zip_with_dirs(&zip_path, &["nested/"], &[("nested/file.txt", b"hello")]);
        let extract_dir = root.join("extracted");

        service
            .unzip_file(path_str(&zip_path), path_str(&extract_dir))
            .await
            .unwrap();
        assert!(extract_dir.join("nested").is_dir());
        assert_eq!(
            fs::read_to_string(extract_dir.join("nested/file.txt")).unwrap(),
            "hello"
        );
    }

    #[tokio::test]
    async fn empty_archive_creates_empty_target_directory() {
        let (_temp, service, root) = setup();
        let zip_path = root.join("empty.zip");
        write_zip(&zip_path, &[]);
        let extract_dir = root.join("extracted");

        let result = service
            .unzip_file(path_str(&zip_path), path_str(&extract_dir))
            .await
            .unwrap();
        assert!(result.contains("Successfully extracted 0 files"));
        assert!(extract_dir.is_dir());
    }

    #[tokio::test]
    async fn existing_target_is_rejected_and_untouched() {
        let (_temp, service, root) = setup();
        let zip_path = root.join("archive.zip");
        write_zip(&zip_path, &[("a.txt", b"hello")]);
        let extract_dir = root.join("extracted");
        fs::create_dir(&extract_dir).unwrap();
        let sentinel = extract_dir.join("keep.txt");
        fs::write(&sentinel, b"keep").unwrap();

        let result = service
            .unzip_file(path_str(&zip_path), path_str(&extract_dir))
            .await;
        assert!(matches!(
            result,
            Err(ServiceError::IoError(ref e)) if e.kind() == io::ErrorKind::AlreadyExists
        ));
        assert_eq!(fs::read(&sentinel).unwrap(), b"keep");
    }

    #[test]
    fn safe_entry_path_rejects_non_normal_components() {
        assert!(safe_entry_path("../escape").is_err());
        assert!(safe_entry_path("/absolute").is_err());
        assert!(safe_entry_path("a/../b").is_err());
        assert!(safe_entry_path("").is_err());
        assert_eq!(safe_entry_path("a/./b").unwrap(), PathBuf::from("a/./b"));
        assert_eq!(
            safe_entry_path("a/b.txt").unwrap(),
            PathBuf::from("a/b.txt")
        );
        assert_eq!(
            safe_entry_path("nested/").unwrap(),
            PathBuf::from("nested/")
        );
    }
}
