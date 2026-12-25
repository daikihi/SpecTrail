use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Normalizes a file extension by stripping leading dots and converting to ASCII lowercase.
pub fn normalize_extension(ext: &str) -> String {
    ext.trim_start_matches('.').to_ascii_lowercase()
}

/// Extracts the file extension (without leading dot) from a file path, or empty string if absent.
pub fn extension_from_path(path: &str) -> &str {
    Path::new(path)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
}

/// Returns the built-in default comment prefixes for the given file extension.
pub fn default_comment_prefixes_for_extension(extension: &str) -> &'static [&'static str] {
    match normalize_extension(extension).as_str() {
        "rs" | "zig" => &["///", "//!"],
        "c" | "h" | "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => &["///", "//!", "//"],
        "cs" | "fs" | "fsx" | "fsi" | "swift" | "dart" => &["///"],
        "scala" | "sc" | "java" | "kt" | "kts" | "groovy" | "js" | "jsx" | "mjs" | "cjs" | "ts"
        | "tsx" | "mts" | "cts" | "go" => &["///", "//"],
        "php" => &["///", "//", "#"],
        "py" | "pyi" | "rb" | "sh" | "bash" | "zsh" | "yml" | "yaml" | "toml" | "ex" | "exs"
        | "pl" | "pm" => &["#"],
        "r" => &["#'", "#"],
        "lua" => &["---", "--"],
        "sql" => &["--"],
        "hs" => &["-- |", "-- ^", "--"],
        "erl" | "hrl" => &["%%%", "%%", "%"],
        "clj" | "cljs" | "cljc" | "el" | "lisp" => &[";;;", ";;", ";"],
        "md" | "markdown" | "mdx" => &["///"],
        "adoc" | "asciidoc" => &["///", "//"],
        "rst" => &[".."],
        _ => &["///", "//!"],
    }
}

/// Resolves effective comment prefixes for a file extension using the hybrid priority order:
/// 1. Explicit space override (`[source].comment_prefixes` or `[document].comment_prefixes`)
/// 2. Extension override map (`[scanner.comment_prefixes]`)
/// 3. Built-in extension default (with `["///", "//!"]` fallback for unknown extensions)
pub fn resolve_comment_prefixes(
    space_override: Option<&[String]>,
    extension_overrides: &BTreeMap<String, Vec<String>>,
    extension: &str,
) -> Vec<String> {
    if let Some(override_prefixes) = space_override {
        return override_prefixes.to_vec();
    }

    let normalized = normalize_extension(extension);
    if !normalized.is_empty() {
        if let Some(ext_prefixes) = extension_overrides.get(&normalized) {
            return ext_prefixes.clone();
        }
        if let Some((_, ext_prefixes)) = extension_overrides
            .iter()
            .find(|(key, _)| normalize_extension(key) == normalized)
        {
            return ext_prefixes.clone();
        }
    }

    default_comment_prefixes_for_extension(extension)
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

fn validate_comment_prefixes(
    prefixes: &[String],
    field_name: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    if prefixes.iter().any(|p| p.trim().is_empty()) {
        return Err(
            format!("{field_name} must not contain empty or whitespace-only prefixes").into(),
        );
    }
    Ok(())
}

/**
 * configuration loader from a toml file using with parameter
 */
/// [@st-code-libs-config-spec-trail-config] layer: abstract, type: Structure, name: SpecTrailConfig
#[derive(Debug, Deserialize)]
pub struct SpecTrailConfig {
    /// [@st-code-libs-config-spec-trail-config-source] layer: abstract, type: Structure, name: source
    pub source: SourceConfig,
    /// [@st-code-libs-config-spec-trail-config-document] layer: abstract, type: Structure, name: document
    pub document: DocumentConfig,
    /// [@st-code-libs-config-spec-trail-config-annotation] layer: abstract, type: Structure, name: annotation
    pub annotation: AnnotationConfig,
    /// Scanner configuration including ignored prefixes
    #[serde(default)]
    pub scanner: ScannerConfig,
}

impl SpecTrailConfig {
    /// Loads a SpecTrailConfig from a TOML file at the specified path.
    ///
    /// On success, returns the parsed SpecTrailConfig. File I/O failures or TOML
    /// deserialization errors are propagated and returned as a boxed dynamic error.
    ///
    /// # Examples
    ///
    /// ```
    /// use spec_trail::config::SpecTrailConfig;
    /// let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
    ///     .join("tests/resources/test_config.toml");
    /// let config = SpecTrailConfig::from_file(&path).unwrap();
    /// assert_eq!(config.source.head, "src/");
    /// assert_eq!(config.document.head, "specify_manual/");
    /// ```
    pub fn from_file<P: AsRef<Path>>(path: P) -> Result<Self, Box<dyn std::error::Error>> {
        let content: String = fs::read_to_string(path)?;
        let mut config: SpecTrailConfig = toml::from_str(&content)?;
        if config
            .scanner
            .ignored_prefixes
            .iter()
            .any(String::is_empty)
        {
            return Err("scanner.ignored_prefixes must not contain empty prefixes".into());
        }
        if let Some(prefixes) = &config.source.comment_prefixes {
            validate_comment_prefixes(prefixes, "source.comment_prefixes")?;
        }
        if let Some(prefixes) = &config.document.comment_prefixes {
            validate_comment_prefixes(prefixes, "document.comment_prefixes")?;
        }

        let mut normalized_ext_prefixes = BTreeMap::new();
        for (raw_key, prefixes) in std::mem::take(&mut config.scanner.comment_prefixes) {
            if raw_key.chars().any(char::is_whitespace) {
                return Err(format!(
                    "scanner.comment_prefixes key '{raw_key}' must not contain whitespace"
                )
                .into());
            }
            let normalized_key = normalize_extension(&raw_key);
            if normalized_key.is_empty() {
                return Err(
                    format!("scanner.comment_prefixes key '{raw_key}' must not be empty").into(),
                );
            }
            validate_comment_prefixes(&prefixes, &format!("scanner.comment_prefixes.{raw_key}"))?;
            if normalized_ext_prefixes
                .insert(normalized_key.clone(), prefixes)
                .is_some()
            {
                return Err(format!(
                    "scanner.comment_prefixes contains duplicate extension key '{normalized_key}'"
                )
                .into());
            }
        }
        config.scanner.comment_prefixes = normalized_ext_prefixes;

        Ok(config)
    }

    /// Resolves effective comment prefixes for a given extension and optional space override.
    pub fn effective_comment_prefixes_for_extension(
        &self,
        space_override: Option<&[String]>,
        extension: &str,
    ) -> Vec<String> {
        resolve_comment_prefixes(space_override, &self.scanner.comment_prefixes, extension)
    }

    /// Resolves effective comment prefixes for the configured source extension.
    pub fn effective_source_comment_prefixes(&self) -> Vec<String> {
        self.effective_comment_prefixes_for_extension(
            self.source.comment_prefixes.as_deref(),
            &self.source.extension,
        )
    }

    /// Resolves effective comment prefixes for the configured document extension.
    pub fn effective_document_comment_prefixes(&self) -> Vec<String> {
        self.effective_comment_prefixes_for_extension(
            self.document.comment_prefixes.as_deref(),
            &self.document.extension,
        )
    }
}

/**
 * Using for source code specs
 */
/// [@st-code-libs-config-source-config] layer: abstract, type: Structure, name: SourceConfig
#[derive(Debug, Deserialize)]
pub struct SourceConfig {
    pub head: String,
    pub extension: String,
    #[serde(default)]
    pub comment_prefixes: Option<Vec<String>>,
}

/**
 * Using for document specs
 */
/// [@st-code-libs-config-document-config] layer: abstract, type: Structure, name: DocumentConfig
#[derive(Debug, Deserialize)]
pub struct DocumentConfig {
    pub head: String,
    pub extension: String,
    #[serde(default)]
    pub comment_prefixes: Option<Vec<String>>,
}

/**
 * Using for annotation specs
 */
/// [@st-code-libs-config-annotation-config] layer: abstract, type: Structure, name: AnnotationConfig
#[derive(Debug, Deserialize)]
pub struct AnnotationConfig {
    pub prefix: String,
}

/**
 * Using for scanner configuration
 */
#[derive(Debug, Default, Deserialize)]
pub struct ScannerConfig {
    #[serde(default)]
    pub ignored_prefixes: Vec<String>,
    #[serde(default)]
    pub comment_prefixes: BTreeMap<String, Vec<String>>,
}

impl ScannerConfig {
    /// Returns the effective ignored prefixes including the built-in default ["_fixture_"]
    pub fn effective_ignored_prefixes(&self) -> Vec<String> {
        let mut prefixes = vec!["_fixture_".to_string()];
        for p in &self.ignored_prefixes {
            if !prefixes.contains(p) {
                prefixes.push(p.clone());
            }
        }
        prefixes
    }

    /// Looks up configured comment prefixes for a file extension (normalizing leading dots and case).
    pub fn comment_prefixes_for_extension(&self, extension: &str) -> Option<&[String]> {
        let normalized = normalize_extension(extension);
        if normalized.is_empty() {
            return None;
        }
        if let Some(prefixes) = self.comment_prefixes.get(&normalized) {
            return Some(prefixes.as_slice());
        }
        self.comment_prefixes
            .iter()
            .find(|(k, _)| normalize_extension(k) == normalized)
            .map(|(_, v)| v.as_slice())
    }
}

#[cfg(test)]
mod tests_spec_trail_config {
    use super::*;
    use std::env;

    fn write_temp_config(name: &str, content: &str) -> std::path::PathBuf {
        let path = env::temp_dir().join(name);
        fs::write(&path, content).expect("failed to write temp config");
        path
    }

    #[test]
    fn it_works() {
        let config_result: Result<SpecTrailConfig, _> =
            SpecTrailConfig::from_file("src/config/default.toml");
        assert!(config_result.is_ok());
        let config = config_result.unwrap();
        assert_eq!(config.source.head, "src/");
        assert_eq!(config.source.extension, ".rs");
        assert_eq!(config.document.head, "specify_manual/");
        assert_eq!(config.document.extension, ".md");
    }

    #[test]
    fn config_toml_maps_source_to_src_and_document_to_specify_manual() {
        let config = SpecTrailConfig::from_file("src/config/config.toml")
            .expect("src/config/config.toml should parse");
        assert_eq!(config.source.head, "src/");
        assert_eq!(config.source.extension, ".rs");
        assert_eq!(config.document.head, "specify_manual/");
        assert_eq!(config.document.extension, ".md");
    }

    #[test]
    fn test_config_toml_maps_source_to_src_and_document_to_specify_manual() {
        for path in ["test_config.toml", "tests/resources/test_config.toml"] {
            let config = SpecTrailConfig::from_file(path)
                .unwrap_or_else(|e| panic!("{} should parse: {}", path, e));
            assert_eq!(config.source.head, "src/");
            assert_eq!(config.source.extension, ".rs");
            assert_eq!(config.document.head, "specify_manual/");
            assert_eq!(config.document.extension, ".md");
        }
    }

    #[test]
    fn it_fails() {
        use std::env;
        use std::time::{SystemTime, UNIX_EPOCH};
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let nonexistent_path = env::temp_dir().join(format!("nonexistent-{}.toml", nanos));
        let config = SpecTrailConfig::from_file(&nonexistent_path);
        assert!(config.is_err());
    }

    #[test]
    fn from_file_reads_all_fields_correctly() {
        let toml = r#"
[source]
head = "my_source/"
extension = ".rs"

[document]
head = "my_docs/"
extension = ".md"

[annotation]
prefix = "@my-prefix"
"#;
        let path = write_temp_config("spectrail_test_all_fields.toml", toml);
        let config = SpecTrailConfig::from_file(&path).expect("should parse successfully");
        assert_eq!(config.source.head, "my_source/");
        assert_eq!(config.source.extension, ".rs");
        assert_eq!(config.document.head, "my_docs/");
        assert_eq!(config.document.extension, ".md");
        assert_eq!(config.annotation.prefix, "@my-prefix");
    }

    #[test]
    fn from_file_fails_with_invalid_toml_syntax() {
        let path = write_temp_config("spectrail_test_invalid_toml.toml", "this is not valid toml @@@@");
        let result = SpecTrailConfig::from_file(&path);
        assert!(result.is_err());
    }

    #[test]
    fn from_file_fails_when_required_section_is_missing() {
        let toml = r#"
[source]
head = "src/"
extension = ".rs"
"#;
        let path = write_temp_config("spectrail_test_missing_section.toml", toml);
        let result = SpecTrailConfig::from_file(&path);
        assert!(result.is_err());
    }

    #[test]
    fn from_file_fails_when_field_is_missing_from_section() {
        // source.extension is intentionally omitted
        let toml = r#"
[source]
head = "src/"

[document]
head = "docs/"
extension = ".md"

[annotation]
prefix = "@st-"
"#;
        let path = write_temp_config("spectrail_test_missing_field.toml", toml);
        let result = SpecTrailConfig::from_file(&path);
        assert!(result.is_err());
    }

    #[test]
    fn defaults_scanner_ignored_prefixes_to_fixture() {
        let toml = r#"
[source]
head = "src/"
extension = ".rs"

[document]
head = "docs/"
extension = ".md"

[annotation]
prefix = "@st-"
"#;
        let path = write_temp_config("spectrail_test_scanner_default.toml", toml);
        let config = SpecTrailConfig::from_file(&path).expect("should parse");
        assert_eq!(config.scanner.ignored_prefixes.len(), 0);
        assert_eq!(
            config.scanner.effective_ignored_prefixes(),
            vec!["_fixture_".to_string()]
        );
    }

    #[test]
    fn loads_custom_scanner_ignored_prefixes() {
        let toml = r#"
[source]
head = "src/"
extension = ".rs"

[document]
head = "docs/"
extension = ".md"

[annotation]
prefix = "@st-"

[scanner]
ignored_prefixes = ["mock_", "dummy_"]
"#;
        let path = write_temp_config("spectrail_test_scanner_custom.toml", toml);
        let config = SpecTrailConfig::from_file(&path).expect("should parse");
        assert_eq!(config.scanner.ignored_prefixes, vec!["mock_", "dummy_"]);
        assert_eq!(
            config.scanner.effective_ignored_prefixes(),
            vec!["_fixture_".to_string(), "mock_".to_string(), "dummy_".to_string()]
        );
    }

    #[test]
    fn from_file_rejects_empty_scanner_ignored_prefixes() {
        let toml = r#"
[source]
head = "src/"
extension = ".rs"

[document]
head = "docs/"
extension = ".md"

[annotation]
prefix = "@st-"

[scanner]
ignored_prefixes = ["mock_", ""]
"#;
        let path = write_temp_config("spectrail_test_empty_ignored_prefix.toml", toml);
        let result = SpecTrailConfig::from_file(&path);
        assert!(result.is_err());
    }

    #[test]
    fn builtin_comment_prefix_defaults_cover_major_languages_and_fallback() {
        assert_eq!(
            default_comment_prefixes_for_extension(".rs"),
            &["///", "//!"]
        );
        assert_eq!(
            default_comment_prefixes_for_extension("ZIG"),
            &["///", "//!"]
        );
        assert_eq!(
            default_comment_prefixes_for_extension(".cpp"),
            &["///", "//!", "//"]
        );
        assert_eq!(default_comment_prefixes_for_extension(".cs"), &["///"]);
        assert_eq!(default_comment_prefixes_for_extension(".swift"), &["///"]);
        assert_eq!(default_comment_prefixes_for_extension(".dart"), &["///"]);
        assert_eq!(
            default_comment_prefixes_for_extension(".scala"),
            &["///", "//"]
        );
        assert_eq!(
            default_comment_prefixes_for_extension(".ts"),
            &["///", "//"]
        );
        assert_eq!(
            default_comment_prefixes_for_extension(".go"),
            &["///", "//"]
        );
        assert_eq!(
            default_comment_prefixes_for_extension(".php"),
            &["///", "//", "#"]
        );
        assert_eq!(default_comment_prefixes_for_extension(".py"), &["#"]);
        assert_eq!(default_comment_prefixes_for_extension(".rb"), &["#"]);
        assert_eq!(default_comment_prefixes_for_extension(".r"), &["#'", "#"]);
        assert_eq!(
            default_comment_prefixes_for_extension(".lua"),
            &["---", "--"]
        );
        assert_eq!(default_comment_prefixes_for_extension(".sql"), &["--"]);
        assert_eq!(
            default_comment_prefixes_for_extension(".hs"),
            &["-- |", "-- ^", "--"]
        );
        assert_eq!(
            default_comment_prefixes_for_extension(".erl"),
            &["%%%", "%%", "%"]
        );
        assert_eq!(
            default_comment_prefixes_for_extension(".clj"),
            &[";;;", ";;", ";"]
        );
        assert_eq!(default_comment_prefixes_for_extension(".md"), &["///"]);
        assert_eq!(default_comment_prefixes_for_extension(".mdx"), &["///"]);
        assert_eq!(
            default_comment_prefixes_for_extension(".adoc"),
            &["///", "//"]
        );
        assert_eq!(default_comment_prefixes_for_extension(".rst"), &[".."]);
        assert_eq!(
            default_comment_prefixes_for_extension(".unknown_ext"),
            &["///", "//!"]
        );
        assert_eq!(default_comment_prefixes_for_extension(""), &["///", "//!"]);
    }

    #[test]
    fn comment_prefix_resolution_follows_space_then_extension_then_builtin_priority() {
        let toml = r###"
[source]
head = "src/"
extension = ".rs"
comment_prefixes = ["//"]

[document]
head = "docs/"
extension = ".md"

[annotation]
prefix = "@st-"

[scanner.comment_prefixes]
".RS" = ["///", "//!", "//"]
md = ["///", "%%"]
py = ["##"]
"###;
        let path = write_temp_config("spectrail_test_comment_prefix_priority.toml", toml);
        let config = SpecTrailConfig::from_file(&path).expect("should parse");
        let _ = fs::remove_file(&path);

        // Space override beats [scanner.comment_prefixes] and built-in default
        assert_eq!(config.effective_source_comment_prefixes(), vec!["//"]);
        // [scanner.comment_prefixes] beats built-in default when space override is omitted
        assert_eq!(
            config.effective_document_comment_prefixes(),
            vec!["///", "%%"]
        );
        // Extension override works for any extension (with normalized key lookup)
        assert_eq!(
            config.effective_comment_prefixes_for_extension(None, ".py"),
            vec!["##"]
        );
        // Built-in default is used when neither space nor extension override matches
        assert_eq!(
            config.effective_comment_prefixes_for_extension(None, ".sql"),
            vec!["--"]
        );
        // Fallback for unknown extension
        assert_eq!(
            config.effective_comment_prefixes_for_extension(None, ".custom"),
            vec!["///", "//!"]
        );
    }

    #[test]
    fn explicit_empty_comment_prefixes_list_disables_fallback() {
        let toml = r#"
[source]
head = "src/"
extension = ".rs"
comment_prefixes = []

[document]
head = "docs/"
extension = ".md"

[annotation]
prefix = "@st-"

[scanner.comment_prefixes]
md = []
"#;
        let path = write_temp_config("spectrail_test_empty_comment_prefixes_list.toml", toml);
        let config = SpecTrailConfig::from_file(&path).expect("should parse");
        let _ = fs::remove_file(&path);

        assert!(config.effective_source_comment_prefixes().is_empty());
        assert!(config.effective_document_comment_prefixes().is_empty());
    }

    #[test]
    fn rejects_invalid_comment_prefix_configurations() {
        let invalid_cases = [
            (
                "spectrail_test_bad_source_prefix.toml",
                r#"
[source]
head = "src/"
extension = ".rs"
comment_prefixes = ["///", "   "]
[document]
head = "docs/"
extension = ".md"
[annotation]
prefix = "@st-"
"#,
            ),
            (
                "spectrail_test_bad_doc_prefix.toml",
                r#"
[source]
head = "src/"
extension = ".rs"
[document]
head = "docs/"
extension = ".md"
comment_prefixes = [""]
[annotation]
prefix = "@st-"
"#,
            ),
            (
                "spectrail_test_bad_scanner_ext_prefix.toml",
                r##"
[source]
head = "src/"
extension = ".rs"
[document]
head = "docs/"
extension = ".md"
[annotation]
prefix = "@st-"
[scanner.comment_prefixes]
py = ["#", ""]
"##,
            ),
            (
                "spectrail_test_empty_ext_key.toml",
                r##"
[source]
head = "src/"
extension = ".rs"
[document]
head = "docs/"
extension = ".md"
[annotation]
prefix = "@st-"
[scanner.comment_prefixes]
"." = ["#"]
"##,
            ),
            (
                "spectrail_test_whitespace_ext_key.toml",
                r#"
[source]
head = "src/"
extension = ".rs"
[document]
head = "docs/"
extension = ".md"
[annotation]
prefix = "@st-"
[scanner.comment_prefixes]
" rs " = ["///"]
"#,
            ),
            (
                "spectrail_test_duplicate_normalized_ext_keys.toml",
                r#"
[source]
head = "src/"
extension = ".rs"
[document]
head = "docs/"
extension = ".md"
[annotation]
prefix = "@st-"
[scanner.comment_prefixes]
rs = ["///"]
".RS" = ["//!"]
"#,
            ),
        ];

        for (file_name, toml) in invalid_cases {
            let path = write_temp_config(file_name, toml);
            let result = SpecTrailConfig::from_file(&path);
            let _ = fs::remove_file(&path);
            assert!(result.is_err(), "expected error for {file_name}");
        }
    }
}
