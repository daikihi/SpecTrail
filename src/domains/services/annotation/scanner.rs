/// [@st-code-domain-services-annotation-scanner-file] layer: abstract, type: File, name: scanner.rs
/// This file provides the AnnotationScanner, which orchestrates the parsing and resolution of annotations across multiple files and directories.
use crate::config::{SpecTrailConfig, extension_from_path, resolve_comment_prefixes};
use crate::domains::models::annotation::code_annotation::CodeAnnotation;
use crate::domains::models::annotation::document_annotation::DocumentAnnotation;
use crate::domains::services::annotation::parser::{AnnotationParser, ParseWarning};
use crate::domains::services::annotation::raw_annotation::RawAnnotation;
use crate::domains::services::annotation::resolver::{
    AnnotationResolver, ResolveWarning, ResolvedAnnotation,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Configuration options for scanning code and document directories.
#[derive(Debug, Clone, Default)]
pub struct ScanOptions {
    pub ignored_prefixes: Vec<String>,
    pub source_comment_prefixes: Option<Vec<String>>,
    pub document_comment_prefixes: Option<Vec<String>>,
    pub extension_comment_prefixes: BTreeMap<String, Vec<String>>,
}

impl ScanOptions {
    /// Builds `ScanOptions` from a loaded `SpecTrailConfig`.
    pub fn from_config(config: &SpecTrailConfig) -> Self {
        Self {
            ignored_prefixes: config.scanner.effective_ignored_prefixes(),
            source_comment_prefixes: config.source.comment_prefixes.clone(),
            document_comment_prefixes: config.document.comment_prefixes.clone(),
            extension_comment_prefixes: config.scanner.comment_prefixes.clone(),
        }
    }
}

/// [@st-code-domain-services-annotation-scanner-scan-result] layer: abstract, type: Structure, name: ScanResult
/// Holds the final results of a scan, including categorized annotations and all accumulated warnings.
pub struct ScanResult {
    pub code_annotations: Vec<CodeAnnotation>,
    pub document_annotations: Vec<DocumentAnnotation>,
    pub warnings: Vec<ScanWarning>,
}

/// [@st-code-domain-services-annotation-scanner-scan-warning] layer: abstract, type: Structure, name: ScanWarning
/// Wraps warnings from either the parsing or resolution stages.
#[derive(Debug, Clone)]
pub enum ScanWarning {
    Parse(ParseWarning),
    Resolve(ResolveWarning),
}

/// [@st-code-domain-services-annotation-scanner-annotation-scanner] layer: abstract, type: Structure, name: AnnotationScanner, links: [@st-manual-spec-annotation-parser, @st-manual-spec-mapping-engine]
/// Orchestrates the end-to-end scanning process: file traversal, parsing, resolution, and categorization.
pub struct AnnotationScanner;

impl AnnotationScanner {
    /* Performs a full scan of code and document directories.
     *
     * This method traverses both directories, parses all matching files for annotations,
     * resolves links between them, and then categorizes the results based on their source path. */
    pub fn scan<P: AsRef<Path>>(
        code_path: P,
        code_ext: &str,
        doc_path: P,
        doc_ext: &str,
    ) -> std::io::Result<ScanResult> {
        Self::scan_with_ignored_prefixes(code_path, code_ext, doc_path, doc_ext, &["_fixture_"])
    }

    /* Performs a full scan of code and document directories with custom ignored prefixes. */
    pub fn scan_with_ignored_prefixes<P: AsRef<Path>, S: AsRef<str>>(
        code_path: P,
        code_ext: &str,
        doc_path: P,
        doc_ext: &str,
        ignored_prefixes: &[S],
    ) -> std::io::Result<ScanResult> {
        let options = ScanOptions {
            ignored_prefixes: ignored_prefixes
                .iter()
                .map(|s| s.as_ref().to_string())
                .collect(),
            ..ScanOptions::default()
        };
        Self::scan_with_options(code_path, code_ext, doc_path, doc_ext, &options)
    }

    /* Performs a full scan of code and document directories using explicit ScanOptions. */
    pub fn scan_with_options<P: AsRef<Path>>(
        code_path: P,
        code_ext: &str,
        doc_path: P,
        doc_ext: &str,
        options: &ScanOptions,
    ) -> std::io::Result<ScanResult> {
        let mut raw_annotations = Vec::new();
        let mut warnings = Vec::new();

        /* 1. Scan code files */
        let (mut code_raw, code_parse_warnings) = Self::collect_raw(
            code_path.as_ref(),
            code_ext,
            options.source_comment_prefixes.as_deref(),
            &options.extension_comment_prefixes,
        )?;
        raw_annotations.append(&mut code_raw);
        warnings.extend(code_parse_warnings.into_iter().map(ScanWarning::Parse));

        /* 2. Scan document files */
        let (mut doc_raw, doc_parse_warnings) = Self::collect_raw(
            doc_path.as_ref(),
            doc_ext,
            options.document_comment_prefixes.as_deref(),
            &options.extension_comment_prefixes,
        )?;
        raw_annotations.append(&mut doc_raw);
        warnings.extend(doc_parse_warnings.into_iter().map(ScanWarning::Parse));

        /* 3. Resolve links */
        let resolve_result = AnnotationResolver::resolve_with_ignored_prefixes(
            raw_annotations,
            &options.ignored_prefixes,
        );
        warnings.extend(
            resolve_result
                .warnings
                .into_iter()
                .map(ScanWarning::Resolve),
        );

        /* 4. Categorize by file path */
        let mut code_annotations = Vec::new();
        let mut document_annotations = Vec::new();

        let code_path_str = code_path.as_ref().to_str().unwrap_or("");
        let doc_path_str = doc_path.as_ref().to_str().unwrap_or("");

        /* Use maps to aggregate annotations by file path for both code and documents. */
        let mut code_map: std::collections::HashMap<String, CodeAnnotation> =
            std::collections::HashMap::new();
        let mut doc_map: std::collections::HashMap<String, DocumentAnnotation> =
            std::collections::HashMap::new();

        for resolved in resolve_result.annotations {
            let source_file = resolved.source_file().to_string();

            if !code_path_str.is_empty() && source_file.starts_with(code_path_str) {
                let container =
                    code_map
                        .entry(source_file.clone())
                        .or_insert_with(|| CodeAnnotation {
                            source_file: source_file.clone(),
                            metas: vec![],
                            abstracts: vec![],
                            details: vec![],
                            implementations: vec![],
                        });
                match resolved {
                    ResolvedAnnotation::Meta(a, _) => container.metas.push(a),
                    ResolvedAnnotation::Abstract(a, _) => container.abstracts.push(a),
                    ResolvedAnnotation::SpecDetail(a, _) => container.details.push(a),
                    ResolvedAnnotation::Implementation(a, _) => container.implementations.push(a),
                }
            } else if !doc_path_str.is_empty() && source_file.starts_with(doc_path_str) {
                let container =
                    doc_map
                        .entry(source_file.clone())
                        .or_insert_with(|| DocumentAnnotation {
                            source_file: source_file.clone(),
                            metas: vec![],
                            abstracts: vec![],
                            details: vec![],
                            implementations: vec![],
                        });
                match resolved {
                    ResolvedAnnotation::Meta(a, _) => container.metas.push(a),
                    ResolvedAnnotation::Abstract(a, _) => container.abstracts.push(a),
                    ResolvedAnnotation::SpecDetail(a, _) => container.details.push(a),
                    ResolvedAnnotation::Implementation(a, _) => container.implementations.push(a),
                }
            }
        }

        code_annotations.extend(code_map.into_values());
        document_annotations.extend(doc_map.into_values());

        Ok(ScanResult {
            code_annotations,
            document_annotations,
            warnings,
        })
    }

    /* Recursively collects raw annotations from all files matching the extension in the given path. */
    fn collect_raw(
        path: &Path,
        extension: &str,
        space_comment_prefixes: Option<&[String]>,
        extension_comment_prefixes: &BTreeMap<String, Vec<String>>,
    ) -> std::io::Result<(Vec<RawAnnotation>, Vec<ParseWarning>)> {
        let mut all_raw = Vec::new();
        let mut all_warnings = Vec::new();

        if path.as_os_str().is_empty() {
            return Ok((all_raw, all_warnings));
        }

        let entries = fs::read_dir(path)?;
        for entry in entries {
            let entry = entry?;
            let child_path = entry.path();
            if child_path.is_dir() {
                if child_path.file_name().and_then(|s| s.to_str()) == Some("target") {
                    continue;
                }
                let (raw, warnings) = Self::collect_raw(
                    &child_path,
                    extension,
                    space_comment_prefixes,
                    extension_comment_prefixes,
                )?;
                all_raw.extend(raw);
                all_warnings.extend(warnings);
            } else if child_path.extension().and_then(|s| s.to_str())
                == Some(extension.trim_start_matches('.'))
            {
                let content = fs::read_to_string(&child_path)?;
                let path_str = child_path.to_str().unwrap_or("");
                let file_ext = extension_from_path(path_str);
                let comment_prefixes = resolve_comment_prefixes(
                    space_comment_prefixes,
                    extension_comment_prefixes,
                    file_ext,
                );
                if let Ok(result) = AnnotationParser::parse_with_comment_prefixes(
                    &content,
                    path_str,
                    &comment_prefixes,
                ) {
                    all_raw.extend(result.annotations);
                    all_warnings.extend(result.warnings);
                }
            }
        }

        Ok((all_raw, all_warnings))
    }

    /* Backward compatibility methods */
    pub fn scan_code<P: AsRef<Path>>(
        path: P,
        extension: &str,
    ) -> std::io::Result<Vec<CodeAnnotation>> {
        let result = Self::scan(path.as_ref(), extension, Path::new(""), "")?;
        Ok(result.code_annotations)
    }

    pub fn scan_documents<P: AsRef<Path>>(
        path: P,
        extension: &str,
    ) -> std::io::Result<Vec<DocumentAnnotation>> {
        let result = Self::scan(Path::new(""), "", path.as_ref(), extension)?;
        Ok(result.document_annotations)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;

    #[test]
    fn test_collect_raw_fails_on_nonexistent_directory() {
        let non_existent = Path::new("nonexistent_directory_xyz");
        let result = AnnotationScanner::collect_raw(non_existent, "rs", None, &BTreeMap::new());
        assert!(result.is_err());
    }

    #[test]
    fn test_scan_fails_when_code_path_does_not_exist() {
        let non_existent = Path::new("nonexistent_directory_xyz");
        let result = AnnotationScanner::scan(non_existent, "rs", Path::new(""), "");
        assert!(result.is_err());
    }

    #[test]
    fn test_scan_fails_when_doc_path_does_not_exist() {
        let non_existent = Path::new("nonexistent_directory_xyz");
        let result = AnnotationScanner::scan(Path::new(""), "", non_existent, "md");
        assert!(result.is_err());
    }

    #[test]
    fn test_collect_raw_succeeds_on_empty_path() {
        let empty = Path::new("");
        let result = AnnotationScanner::collect_raw(empty, "rs", None, &BTreeMap::new());
        assert!(result.is_ok());
        let (raw, warnings) = result.unwrap();
        assert!(raw.is_empty());
        assert!(warnings.is_empty());
    }

    #[test]
    fn test_collect_raw_propagates_file_read_error() {
        let temp_dir = std::env::temp_dir().join("spectrail_test_invalid_utf8");
        let _ = fs::remove_dir_all(&temp_dir);
        fs::create_dir_all(&temp_dir).unwrap();

        let file_path = temp_dir.join("invalid.rs");
        // Write invalid UTF-8 bytes to the file
        let mut file = File::create(&file_path).unwrap();
        file.write_all(&[0xFF, 0xFE, 0xFD]).unwrap();
        drop(file);

        let result = AnnotationScanner::collect_raw(&temp_dir, "rs", None, &BTreeMap::new());
        let _ = fs::remove_dir_all(&temp_dir);

        assert!(result.is_err());
    }

    #[test]
    fn test_scan_with_options_applies_builtin_and_override_comment_prefixes() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("spectrail_scanner_prefixes_{nanos}"));
        let src_dir = root.join("src");
        let doc_dir = root.join("docs");
        fs::create_dir_all(&src_dir).unwrap();
        fs::create_dir_all(&doc_dir).unwrap();

        fs::write(
            src_dir.join("worker.py"),
            "# [@st-py-worker] layer: implementation, type: DomainEntity, name: Worker, links: [@st-doc-worker]\n",
        )
        .unwrap();
        fs::write(
            doc_dir.join("spec.md"),
            concat!(
                "# [@st-md-heading] layer: abstract, type: Structure, name: HeadingIgnored\n",
                "/// [@st-doc-worker] layer: spec-detail, type: Func, name: WorkerSpec\n"
            ),
        )
        .unwrap();

        let default_scan = AnnotationScanner::scan_with_options(
            &src_dir,
            ".py",
            &doc_dir,
            ".md",
            &ScanOptions::default(),
        )
        .expect("default scan should succeed");
        assert!(
            default_scan.warnings.is_empty(),
            "warnings: {:?}",
            default_scan.warnings
        );
        assert_eq!(default_scan.code_annotations.len(), 1);
        assert_eq!(default_scan.code_annotations[0].implementations.len(), 1);
        assert_eq!(default_scan.document_annotations.len(), 1);
        assert_eq!(default_scan.document_annotations[0].details.len(), 1);
        assert!(default_scan.document_annotations[0].abstracts.is_empty());

        // Space override restricting source to custom prefix skips "#" annotations
        let custom_options = ScanOptions {
            source_comment_prefixes: Some(vec!["##".to_string()]),
            ..Default::default()
        };
        let overridden_scan =
            AnnotationScanner::scan_with_options(&src_dir, ".py", &doc_dir, ".md", &custom_options)
                .expect("override scan should succeed");
        assert!(overridden_scan.code_annotations.is_empty());
        assert_eq!(overridden_scan.document_annotations.len(), 1);

        let _ = fs::remove_dir_all(&root);
    }
}
