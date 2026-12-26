use crate::{
    error::ServiceResult,
    fs_service::{FileSystemService, FsEntry, core::walk_dir_bounded, utils::filesize_in_range},
};
use glob_match::glob_match;
use sha2::{Digest, Sha256};
use std::{collections::HashMap, io::Read, path::Path};

pub(super) fn search_glob(pattern: &str) -> String {
    if pattern.contains('*') {
        pattern.to_lowercase()
    } else {
        format!("**/*{}*", pattern.to_lowercase())
    }
}

pub(super) fn name_matches(glob: &str, name: &str) -> bool {
    glob_match(glob, &name.to_lowercase())
}

pub(super) fn excluded_path(path: &str, exclude_patterns: &[String]) -> bool {
    exclude_patterns.iter().any(|pattern| {
        let glob = if pattern.contains('*') {
            pattern.strip_prefix('/').unwrap_or(pattern).to_owned()
        } else {
            format!("*{pattern}*")
        };
        glob_match(&glob, path)
    })
}

fn filter_entries(
    all_entries: Vec<FsEntry>,
    resolved_rel: &Path,
    glob_pattern: &str,
    exclude_patterns: &[String],
    min_bytes: Option<u64>,
    max_bytes: Option<u64>,
) -> Vec<FsEntry> {
    all_entries
        .into_iter()
        .filter(|entry| {
            matches_search(
                entry,
                resolved_rel,
                glob_pattern,
                exclude_patterns,
                min_bytes,
                max_bytes,
            )
        })
        .collect()
}

fn matches_search(
    entry: &FsEntry,
    resolved_rel: &Path,
    glob_pattern: &str,
    exclude_patterns: &[String],
    min_bytes: Option<u64>,
    max_bytes: Option<u64>,
) -> bool {
    let relative_path = entry.rel.strip_prefix(resolved_rel).unwrap_or(&entry.rel);
    if excluded_path(relative_path.to_str().unwrap_or(""), exclude_patterns) {
        return false;
    }
    if !entry.is_dir
        && (min_bytes.is_some() || max_bytes.is_some())
        && !filesize_in_range(entry.len, min_bytes, max_bytes)
    {
        return false;
    }
    name_matches(glob_pattern, &entry.file_name)
}

impl FileSystemService {
    /// Searches for files in the directory tree starting at `root_path` that match the given `pattern`,
    /// excluding paths that match any of the `exclude_patterns`.
    pub async fn search_files(
        &self,
        root_path: &Path,
        pattern: String,
        exclude_patterns: Vec<String>,
        min_bytes: Option<u64>,
        max_bytes: Option<u64>,
    ) -> ServiceResult<Vec<FsEntry>> {
        self.search_files_iter(root_path, pattern, exclude_patterns, min_bytes, max_bytes)
            .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn search_files_with_limit(
        &self,
        root_path: &Path,
        pattern: String,
        exclude_patterns: Vec<String>,
        min_bytes: Option<u64>,
        max_bytes: Option<u64>,
        max_entries: Option<usize>,
    ) -> ServiceResult<Vec<FsEntry>> {
        self.search_files_iter_with_limit(
            root_path,
            pattern,
            exclude_patterns,
            min_bytes,
            max_bytes,
            max_entries,
        )
        .await
    }

    /// Returns files and directories in the tree rooted at `root_path` matching
    /// the given `pattern`, excluding paths matching `exclude_patterns`.
    ///
    /// Traversal is confined to the allowed directory by `cap-std`, so symlink
    /// escapes are never followed.
    pub async fn search_files_iter(
        &self,
        root_path: &Path,
        pattern: String,
        exclude_patterns: Vec<String>,
        min_bytes: Option<u64>,
        max_bytes: Option<u64>,
    ) -> ServiceResult<Vec<FsEntry>> {
        self.search_files_iter_with_limit(
            root_path,
            pattern,
            exclude_patterns,
            min_bytes,
            max_bytes,
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn search_files_iter_with_limit(
        &self,
        root_path: &Path,
        pattern: String,
        exclude_patterns: Vec<String>,
        min_bytes: Option<u64>,
        max_bytes: Option<u64>,
        max_entries: Option<usize>,
    ) -> ServiceResult<Vec<FsEntry>> {
        let resolved = self.resolve(root_path).await?;

        let glob_pattern = search_glob(&pattern);

        // Confined recursive traversal.
        let mut all_entries = Vec::new();
        walk_dir_bounded(&resolved, &mut all_entries, max_entries.unwrap_or(100_000))?;

        Ok(filter_entries(
            all_entries,
            &resolved.rel,
            &glob_pattern,
            &exclude_patterns,
            min_bytes,
            max_bytes,
        ))
    }

    /// Finds groups of duplicate files within the given root path.
    pub async fn find_duplicate_files(
        &self,
        root_path: &Path,
        pattern: Option<String>,
        exclude_patterns: Option<Vec<String>>,
        min_bytes: Option<u64>,
        max_bytes: Option<u64>,
    ) -> ServiceResult<Vec<Vec<String>>> {
        self.find_duplicate_files_with_limit(
            root_path,
            pattern,
            exclude_patterns,
            min_bytes,
            max_bytes,
            None,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn find_duplicate_files_with_limit(
        &self,
        root_path: &Path,
        pattern: Option<String>,
        exclude_patterns: Option<Vec<String>>,
        min_bytes: Option<u64>,
        max_bytes: Option<u64>,
        max_entries: Option<usize>,
    ) -> ServiceResult<Vec<Vec<String>>> {
        let entries = self
            .search_files_iter_with_limit(
                root_path,
                pattern.unwrap_or("**/*".to_string()),
                exclude_patterns.unwrap_or_default(),
                min_bytes,
                max_bytes,
                max_entries,
            )
            .await?;

        let mut duplicate_groups = Vec::new();
        for (_size, group) in group_by_size(entries)
            .into_iter()
            .filter(|(_, g)| g.len() > 1)
        {
            for (_quick, quick_group) in group_by_quick_hash(group)
                .into_iter()
                .filter(|(_, g)| g.len() > 1)
            {
                for (_hash, paths) in group_by_full_hash(quick_group)
                    .into_iter()
                    .filter(|(_, p)| p.len() > 1)
                {
                    duplicate_groups.push(paths);
                }
            }
        }

        Ok(duplicate_groups)
    }
}

fn group_by_size(entries: Vec<FsEntry>) -> HashMap<u64, Vec<FsEntry>> {
    let mut groups: HashMap<u64, Vec<FsEntry>> = HashMap::new();
    for entry in entries.into_iter().filter(|e| e.is_file()) {
        groups.entry(entry.len).or_default().push(entry);
    }
    groups
}

fn group_by_quick_hash(mut entries: Vec<FsEntry>) -> HashMap<Vec<u8>, Vec<FsEntry>> {
    let mut groups: HashMap<Vec<u8>, Vec<FsEntry>> = HashMap::new();
    for entry in entries.drain(..) {
        let hash = match quick_hash(&entry) {
            Some(hash) => hash,
            None => continue,
        };
        groups.entry(hash).or_default().push(entry);
    }
    groups
}

fn group_by_full_hash(mut entries: Vec<FsEntry>) -> HashMap<Vec<u8>, Vec<String>> {
    let mut groups: HashMap<Vec<u8>, Vec<String>> = HashMap::new();
    for entry in entries.drain(..) {
        if let (Some(hash), Some(path)) = (full_hash(&entry), entry.display.to_str()) {
            groups.entry(hash).or_default().push(path.to_string());
        }
    }
    groups
}

fn quick_hash(entry: &FsEntry) -> Option<Vec<u8>> {
    let mut file = entry.open().ok()?.into_std();
    let mut buffer = vec![0u8; 4096];
    let bytes_read = file.read(&mut buffer).ok()?;
    let mut hasher = Sha256::new();
    hasher.update(&buffer[..bytes_read]);
    Some(hasher.finalize().to_vec())
}

fn full_hash(entry: &FsEntry) -> Option<Vec<u8>> {
    let mut file = entry.open().ok()?.into_std();
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 8192];
    loop {
        let bytes_read = file.read(&mut buffer).ok()?;
        if bytes_read == 0 {
            break;
        }
        hasher.update(&buffer[..bytes_read]);
    }
    Some(hasher.finalize().to_vec())
}
