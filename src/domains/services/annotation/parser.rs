/// [@st-code-domain-services-annotation-parser-file] layer: abstract, type: File, name: parser.rs
/// This file provides the parser for extracting raw annotations from source text.
use crate::config::{
    default_comment_prefixes_for_extension, extension_from_path, normalize_extension,
};
use crate::domains::models::line_number::LineNumber;
use crate::domains::services::annotation::raw_annotation::RawAnnotation;

/// [@st-code-domain-services-annotation-parser-annotation-parser] layer: abstract, type: Structure, name: AnnotationParser, links: [@st-manual-spec-annotation-parser, @st-manual-spec-parser-code-annotations, @st-manual-spec-parser-spec-docs]
/// Responsible for scanning file content and identifying annotation patterns.
pub struct AnnotationParser;

/// [@st-code-domain-services-annotation-parser-parse-result] layer: abstract, type: Structure, name: ParseResult
/// Holds the results of a parsing operation, including any extracted annotations and warnings.
pub struct ParseResult {
    pub annotations: Vec<RawAnnotation>,
    pub warnings: Vec<ParseWarning>,
}

/// [@st-code-domain-services-annotation-parser-parse-warning] layer: abstract, type: Structure, name: ParseWarning
/// Represents a non-fatal issue encountered during parsing, such as malformed syntax.
#[derive(Debug, Clone)]
pub struct ParseWarning {
    pub source_file: String,
    pub line: LineNumber,
    pub message: String,
    pub raw_text: String,
}

/// [@st-code-domain-services-annotation-parser-parse-error] layer: abstract, type: Structure, name: ParseError
/// Represents a fatal error that prevents parsing from continuing.
#[derive(Debug)]
pub enum ParseError {
    IoError(std::io::Error),
}

impl From<std::io::Error> for ParseError {
    fn from(err: std::io::Error) -> Self {
        ParseError::IoError(err)
    }
}

fn parse_fence_marker(trimmed_line: &str) -> Option<(char, usize, &str)> {
    let first = trimmed_line.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let count = trimmed_line.chars().take_while(|&c| c == first).count();
    if count >= 3 {
        Some((first, count, &trimmed_line[count..]))
    } else {
        None
    }
}

fn strip_comment_prefix<'a>(trimmed_line: &'a str, sorted_prefixes: &[&str]) -> &'a str {
    for prefix in sorted_prefixes {
        if let Some(rest) = trimmed_line.strip_prefix(prefix) {
            return rest.trim_start();
        }
    }
    trimmed_line
}

fn extract_annotation_candidate<'a>(line: &'a str, sorted_prefixes: &[&str]) -> Option<&'a str> {
    let trimmed = line.trim_start();
    if trimmed.starts_with("[@") {
        return Some(trimmed);
    }
    let body = strip_comment_prefix(trimmed, sorted_prefixes);
    body.starts_with("[@").then_some(body)
}

fn split_fields(input: &str) -> Result<Vec<&str>, &'static str> {
    let mut parts = Vec::new();
    let mut bracket_depth: usize = 0;
    let mut in_quotes = false;
    let mut escaped = false;
    let mut start = 0;

    for (idx, ch) in input.char_indices() {
        if in_quotes {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_quotes = false;
            }
            continue;
        }

        match ch {
            '"' => in_quotes = true,
            '[' => bracket_depth += 1,
            ']' => bracket_depth = bracket_depth.saturating_sub(1),
            ',' if bracket_depth == 0 => {
                parts.push(&input[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }

    if in_quotes {
        return Err("unterminated quoted string");
    }

    parts.push(&input[start..]);
    Ok(parts)
}

fn unquote_value(raw: &str) -> Result<String, &'static str> {
    if !raw.starts_with('"') {
        return Ok(raw.to_string());
    }
    if raw.len() < 2 || !raw.ends_with('"') {
        return Err("malformed quoted value");
    }

    let inner = &raw[1..raw.len() - 1];
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => return Err("dangling escape in quoted value"),
            }
        } else if ch == '"' {
            return Err("unexpected unescaped quote inside value");
        } else {
            out.push(ch);
        }
    }
    Ok(out)
}

fn push_parse_warning(
    warnings: &mut Vec<ParseWarning>,
    source_file: &str,
    line: LineNumber,
    raw_line: &str,
    message: String,
) {
    warnings.push(ParseWarning {
        source_file: source_file.to_string(),
        line,
        message,
        raw_text: raw_line.to_string(),
    });
}

fn parse_candidate_line(
    candidate: &str,
    raw_line: &str,
    source_file: &str,
    line: LineNumber,
    warnings: &mut Vec<ParseWarning>,
) -> Option<RawAnnotation> {
    let after_open = candidate.strip_prefix("[@")?;
    let Some(close_idx) = after_open.find(']') else {
        push_parse_warning(
            warnings,
            source_file,
            line,
            raw_line,
            "Malformed annotation: missing closing ']' in tag".to_string(),
        );
        return None;
    };

    let id = after_open[..close_idx].trim();
    if id.is_empty() {
        push_parse_warning(
            warnings,
            source_file,
            line,
            raw_line,
            "Malformed annotation: empty annotation ID".to_string(),
        );
        return None;
    }

    let fields_str = after_open[close_idx + 1..].trim();
    let mut layer: Option<String> = None;
    let mut annotation_type: Option<String> = None;
    let mut name: Option<String> = None;
    let mut links: Vec<String> = Vec::new();
    let mut links_seen = false;
    let mut artifact: Option<String> = None;
    let mut status: Option<String> = None;

    if !fields_str.is_empty() {
        let segments = match split_fields(fields_str) {
            Ok(segs) => segs,
            Err(reason) => {
                push_parse_warning(
                    warnings,
                    source_file,
                    line,
                    raw_line,
                    format!("Malformed annotation @{}: {}", id, reason),
                );
                return None;
            }
        };

        for segment in segments {
            let trimmed = segment.trim();
            if trimmed.is_empty() {
                push_parse_warning(
                    warnings,
                    source_file,
                    line,
                    raw_line,
                    format!("Malformed annotation @{}: empty field segment", id),
                );
                continue;
            }

            let Some((raw_key, raw_val)) = trimmed.split_once(':') else {
                push_parse_warning(
                    warnings,
                    source_file,
                    line,
                    raw_line,
                    format!(
                        "Malformed field '{}' in @{}: expected 'key: value'",
                        trimmed, id
                    ),
                );
                continue;
            };

            let key = raw_key.trim();
            let val = raw_val.trim();

            match key {
                "layer" => {
                    if layer.is_some() {
                        push_parse_warning(
                            warnings,
                            source_file,
                            line,
                            raw_line,
                            format!("Duplicate field 'layer' in @{}", id),
                        );
                    } else if val.is_empty() {
                        push_parse_warning(
                            warnings,
                            source_file,
                            line,
                            raw_line,
                            format!("Empty value for required field 'layer' in @{}", id),
                        );
                    } else {
                        layer = Some(val.to_string());
                    }
                }
                "type" => {
                    if annotation_type.is_some() {
                        push_parse_warning(
                            warnings,
                            source_file,
                            line,
                            raw_line,
                            format!("Duplicate field 'type' in @{}", id),
                        );
                    } else if val.is_empty() {
                        push_parse_warning(
                            warnings,
                            source_file,
                            line,
                            raw_line,
                            format!("Empty value for required field 'type' in @{}", id),
                        );
                    } else {
                        annotation_type = Some(val.to_string());
                    }
                }
                "name" => {
                    if name.is_some() {
                        push_parse_warning(
                            warnings,
                            source_file,
                            line,
                            raw_line,
                            format!("Duplicate field 'name' in @{}", id),
                        );
                    } else if val.is_empty() {
                        push_parse_warning(
                            warnings,
                            source_file,
                            line,
                            raw_line,
                            format!("Empty value for required field 'name' in @{}", id),
                        );
                    } else {
                        match unquote_value(val) {
                            Ok(parsed) if parsed.trim().is_empty() => {
                                push_parse_warning(
                                    warnings,
                                    source_file,
                                    line,
                                    raw_line,
                                    format!("Empty value for required field 'name' in @{}", id),
                                );
                            }
                            Ok(parsed) => name = Some(parsed),
                            Err(reason) => {
                                push_parse_warning(
                                    warnings,
                                    source_file,
                                    line,
                                    raw_line,
                                    format!("Malformed field 'name' in @{}: {}", id, reason),
                                );
                            }
                        }
                    }
                }
                "links" => {
                    if links_seen {
                        push_parse_warning(
                            warnings,
                            source_file,
                            line,
                            raw_line,
                            format!("Duplicate field 'links' in @{}", id),
                        );
                    } else {
                        links_seen = true;
                        if let Some(inner) = val.strip_prefix('[').and_then(|s| s.strip_suffix(']'))
                        {
                            for link_id in inner.split(',') {
                                let link_id = link_id.trim();
                                if !link_id.is_empty() {
                                    links.push(link_id.to_string());
                                }
                            }
                        } else {
                            push_parse_warning(
                                warnings,
                                source_file,
                                line,
                                raw_line,
                                format!(
                                    "Malformed 'links' field '{}' in @{}: expected '[...]' list",
                                    val, id
                                ),
                            );
                        }
                    }
                }
                "status" => {
                    if status.is_some() {
                        push_parse_warning(
                            warnings,
                            source_file,
                            line,
                            raw_line,
                            format!("Duplicate field 'status' in @{}", id),
                        );
                    } else if val.is_empty() {
                        push_parse_warning(
                            warnings,
                            source_file,
                            line,
                            raw_line,
                            format!("Empty value for field 'status' in @{}", id),
                        );
                    } else {
                        status = Some(val.to_string());
                    }
                }
                "artifact" => {
                    if artifact.is_some() {
                        push_parse_warning(
                            warnings,
                            source_file,
                            line,
                            raw_line,
                            format!("Duplicate field 'artifact' in @{}", id),
                        );
                    } else if val.is_empty() {
                        push_parse_warning(
                            warnings,
                            source_file,
                            line,
                            raw_line,
                            format!("Empty value for field 'artifact' in @{}", id),
                        );
                    } else {
                        match unquote_value(val) {
                            Ok(parsed) if parsed.trim().is_empty() => {
                                push_parse_warning(
                                    warnings,
                                    source_file,
                                    line,
                                    raw_line,
                                    format!("Empty value for field 'artifact' in @{}", id),
                                );
                            }
                            Ok(parsed) => artifact = Some(parsed),
                            Err(reason) => {
                                push_parse_warning(
                                    warnings,
                                    source_file,
                                    line,
                                    raw_line,
                                    format!("Malformed field 'artifact' in @{}: {}", id, reason),
                                );
                            }
                        }
                    }
                }
                _ => {
                    push_parse_warning(
                        warnings,
                        source_file,
                        line,
                        raw_line,
                        format!("Unknown annotation field '{}' in @{}", key, id),
                    );
                }
            }
        }
    }

    let mut missing = Vec::new();
    if layer.is_none() {
        missing.push("layer");
    }
    if annotation_type.is_none() {
        missing.push("type");
    }
    if name.is_none() {
        missing.push("name");
    }

    if !missing.is_empty() {
        push_parse_warning(
            warnings,
            source_file,
            line,
            raw_line,
            format!(
                "Missing required field(s) [{}] in @{}",
                missing.join(", "),
                id
            ),
        );
        return None;
    }

    Some(RawAnnotation {
        id: id.to_string(),
        layer: layer.unwrap(),
        annotation_type: annotation_type.unwrap(),
        name: name.unwrap(),
        links,
        artifact,
        status,
        source_file: source_file.to_string(),
        line,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RustLexState {
    Normal,
    String,
    RawString(usize),
    BlockComment(usize),
}

fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn try_consume_raw_string_start(bytes: &[u8], idx: usize) -> Option<(usize, usize)> {
    // Must not be part of a longer identifier such as `str`
    if idx > 0 && is_ident_continue(bytes[idx - 1]) {
        return None;
    }

    let r_pos = if bytes[idx] == b'r' {
        idx
    } else if (bytes[idx] == b'b' || bytes[idx] == b'c')
        && idx + 1 < bytes.len()
        && bytes[idx + 1] == b'r'
    {
        idx + 1
    } else {
        return None;
    };

    let mut cursor = r_pos + 1;
    let mut hashes = 0;
    while cursor < bytes.len() && bytes[cursor] == b'#' {
        hashes += 1;
        cursor += 1;
    }

    if cursor < bytes.len() && bytes[cursor] == b'"' {
        Some((hashes, cursor + 1))
    } else {
        None
    }
}

fn try_consume_char_literal(line: &str, idx: usize) -> Option<usize> {
    let bytes = line.as_bytes();
    if bytes[idx] != b'\'' {
        return None;
    }
    let after_open = idx + 1;
    if after_open >= bytes.len() {
        return None;
    }

    if bytes[after_open] == b'\\' {
        // Escaped char literal like '\'' , '\"', '\\', '\x7f', '\u{...}'
        let mut cursor = after_open + 1;
        if cursor >= bytes.len() {
            return None;
        }
        // Skip the escaped character first (handles '\'' without stopping early)
        cursor += 1;
        while cursor < bytes.len() {
            if bytes[cursor] == b'\'' {
                return Some(cursor + 1);
            }
            if bytes[cursor] == b' ' || bytes[cursor] == b';' {
                return None;
            }
            cursor += 1;
        }
        None
    } else {
        let ch = line[after_open..].chars().next()?;
        if ch == '\'' {
            return None;
        }
        let close_pos = after_open + ch.len_utf8();
        if close_pos < bytes.len() && bytes[close_pos] == b'\'' {
            Some(close_pos + 1)
        } else {
            None
        }
    }
}

fn advance_rust_lex_state(line: &str, mut state: RustLexState) -> RustLexState {
    let bytes = line.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        match state {
            RustLexState::Normal => {
                if bytes[i] == b'/' && i + 1 < bytes.len() {
                    if bytes[i + 1] == b'/' {
                        // Line comment runs to end of line
                        return RustLexState::Normal;
                    }
                    if bytes[i + 1] == b'*' {
                        state = RustLexState::BlockComment(1);
                        i += 2;
                        continue;
                    }
                }

                if let Some((hashes, next_idx)) = try_consume_raw_string_start(bytes, i) {
                    state = RustLexState::RawString(hashes);
                    i = next_idx;
                    continue;
                }

                if let Some(next_idx) = try_consume_char_literal(line, i) {
                    i = next_idx;
                    continue;
                }

                if bytes[i] == b'"' {
                    state = RustLexState::String;
                    i += 1;
                    continue;
                }

                i += 1;
            }
            RustLexState::String => {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(bytes.len());
                } else if bytes[i] == b'"' {
                    state = RustLexState::Normal;
                    i += 1;
                } else {
                    i += 1;
                }
            }
            RustLexState::RawString(hashes) => {
                if bytes[i] == b'"'
                    && i + 1 + hashes <= bytes.len()
                    && bytes[i + 1..i + 1 + hashes].iter().all(|&b| b == b'#')
                {
                    state = RustLexState::Normal;
                    i += 1 + hashes;
                } else {
                    i += 1;
                }
            }
            RustLexState::BlockComment(depth) => {
                if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                    state = RustLexState::BlockComment(depth + 1);
                    i += 2;
                } else if bytes[i] == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
                    state = if depth == 1 {
                        RustLexState::Normal
                    } else {
                        RustLexState::BlockComment(depth - 1)
                    };
                    i += 2;
                } else {
                    i += 1;
                }
            }
        }
    }

    state
}

impl AnnotationParser {
    /* Parses all annotations from the given content string using the built-in default
     * comment prefixes for `source_file`'s extension.
     *
     * Scans line-by-line, skips Markdown fenced code blocks (for Markdown files), Rust multiline
     * string literals / block comments (for `.rs` files), and non-annotation lines, parses
     * key-value fields in any order, and collects ParseWarnings for malformed annotation lines. */
    pub fn parse(content: &str, source_file: &str) -> Result<ParseResult, ParseError> {
        let default_prefixes =
            default_comment_prefixes_for_extension(extension_from_path(source_file));
        Self::parse_with_comment_prefixes(content, source_file, default_prefixes)
    }

    /* Parses all annotations from the given content string using explicit comment prefixes.
     *
     * Prefixes are matched longest-first before checking for an annotation tag (`[@...]`).
     * Bare lines starting directly with `[@` are always recognized for backward compatibility. */
    pub fn parse_with_comment_prefixes<S: AsRef<str>>(
        content: &str,
        source_file: &str,
        comment_prefixes: &[S],
    ) -> Result<ParseResult, ParseError> {
        let mut sorted_prefixes: Vec<&str> = comment_prefixes
            .iter()
            .map(AsRef::as_ref)
            .filter(|p| !p.trim().is_empty())
            .collect();
        sorted_prefixes.sort_by_key(|b| std::cmp::Reverse(b.len()));

        let mut annotations = Vec::new();
        let mut warnings = Vec::new();
        let mut active_fence: Option<(char, usize)> = None;
        let ext = normalize_extension(extension_from_path(source_file));
        let track_rust_literals = ext == "rs";
        let track_markdown_fences = matches!(ext.as_str(), "md" | "markdown" | "mdx");
        let mut rust_state = RustLexState::Normal;

        for (idx, raw_line) in content.lines().enumerate() {
            let line_text = raw_line.trim_end_matches('\r');
            let trimmed = line_text.trim_start();

            if track_rust_literals {
                let started_in_normal = rust_state == RustLexState::Normal;
                rust_state = advance_rust_lex_state(line_text, rust_state);
                if !started_in_normal {
                    continue;
                }
            } else if track_markdown_fences {
                if let Some((fence_char, fence_len)) = active_fence {
                    if let Some((ch, count, rest)) = parse_fence_marker(trimmed)
                        && ch == fence_char
                        && count >= fence_len
                        && rest.trim().is_empty()
                    {
                        active_fence = None;
                    }
                    continue;
                }

                if let Some((ch, count, rest)) = parse_fence_marker(trimmed)
                    && (ch != '`' || !rest.contains('`'))
                {
                    active_fence = Some((ch, count));
                    continue;
                }
            }

            let Some(candidate) = extract_annotation_candidate(line_text, &sorted_prefixes) else {
                continue;
            };

            let line = LineNumber::new(idx + 1);
            if let Some(raw_annotation) =
                parse_candidate_line(candidate, line_text, source_file, line, &mut warnings)
            {
                annotations.push(raw_annotation);
            }
        }

        Ok(ParseResult {
            annotations,
            warnings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_valid_annotation() {
        let content = "/// [@st-app] layer: meta, type: Philosophy, name: App";
        let result = AnnotationParser::parse(content, "src/main.rs").unwrap();
        assert_eq!(result.annotations.len(), 1);
        let anno = &result.annotations[0];
        assert_eq!(anno.id, "st-app");
        assert_eq!(anno.layer, "meta");
        assert_eq!(anno.annotation_type, "Philosophy");
        assert_eq!(anno.name, "App");
        assert_eq!(anno.source_file, "src/main.rs");
    }

    #[test]
    fn test_parse_with_links() {
        let content = "/// [@_fixture_bar] layer: abstract, type: Page, name: Bar, links: [@_fixture_foo, @_fixture_baz]";
        let result = AnnotationParser::parse(content, "src/bar.rs").unwrap();
        assert_eq!(result.annotations.len(), 1);
        let anno = &result.annotations[0];
        assert_eq!(anno.links, vec!["@_fixture_foo", "@_fixture_baz"]);
        assert_eq!(anno.line, LineNumber::new(1));
    }

    #[test]
    fn test_parse_multiline_line_number() {
        let content =
            "line 1\nline 2\n/// [@st-line3] layer: meta, type: Philosophy, name: Line3\nline 4";
        let result = AnnotationParser::parse(content, "src/test.rs").unwrap();
        assert_eq!(result.annotations.len(), 1);
        assert_eq!(result.annotations[0].line, LineNumber::new(3));
    }

    #[test]
    fn test_parse_implementation_status_and_artifact_in_any_order() {
        let content = concat!(
            "/// [@_fixture_impl1] layer: implementation, type: DomainEntity, name: User, links: [@_fixture_spec], status: Completed, artifact: src/domain/user.rs\n",
            "/// [@_fixture_impl2] layer: implementation, type: DaoRepository, name: UserRepo, artifact: src/repo/user.rs, status: InProgress, links: [@_fixture_spec]\n",
            "/// [@_fixture_impl3] layer: implementation, type: Structure, name: Plain\n"
        );
        let result = AnnotationParser::parse(content, "src/impls.rs").unwrap();
        assert_eq!(result.annotations.len(), 3);

        let first = &result.annotations[0];
        assert_eq!(first.links, vec!["@_fixture_spec"]);
        assert_eq!(first.status.as_deref(), Some("Completed"));
        assert_eq!(first.artifact.as_deref(), Some("src/domain/user.rs"));

        let second = &result.annotations[1];
        assert_eq!(second.links, vec!["@_fixture_spec"]);
        assert_eq!(second.status.as_deref(), Some("InProgress"));
        assert_eq!(second.artifact.as_deref(), Some("src/repo/user.rs"));

        let third = &result.annotations[2];
        assert!(third.links.is_empty());
        assert_eq!(third.status, None);
        assert_eq!(third.artifact, None);
    }

    #[test]
    fn test_ignores_annotations_inside_markdown_fenced_code_blocks() {
        let content = concat!(
            "/// [@st-before] layer: meta, type: Philosophy, name: Before\n",
            "```rust\n",
            "/// [@st-inside-backticks] layer: abstract, type: Structure, name: InsideBackticks\n",
            "```\n",
            "~~~rust `example`\n",
            "/// [@st-inside-tildes] layer: abstract, type: Structure, name: InsideTildes\n",
            "~~~\n",
            "/// [@st-after] layer: abstract, type: Structure, name: After\n"
        );
        let result = AnnotationParser::parse(content, "docs/spec.md").unwrap();
        let ids: Vec<&str> = result.annotations.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, vec!["st-before", "st-after"]);
        assert_eq!(result.annotations[0].line, LineNumber::new(1));
        assert_eq!(result.annotations[1].line, LineNumber::new(8));
        assert!(result.warnings.is_empty());
    }

    #[test]
    fn test_backtick_in_info_string_does_not_open_backtick_fence() {
        let content = concat!(
            "```rust `example`\n",
            "/// [@st-visible] layer: meta, type: Rule, name: Visible\n"
        );
        let result = AnnotationParser::parse(content, "docs/spec.md").unwrap();
        let ids: Vec<&str> = result.annotations.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, vec!["st-visible"]);
        assert!(result.warnings.is_empty());
    }

    #[test]
    fn test_ignores_longer_nested_fence_until_matching_close() {
        let content = concat!(
            "````markdown\n",
            "```\n",
            "/// [@st-still-inside] layer: meta, type: Rule, name: StillInside\n",
            "```\n",
            "````\n",
            "/// [@st-outside] layer: meta, type: Rule, name: Outside\n"
        );
        let result = AnnotationParser::parse(content, "docs/spec.md").unwrap();
        let ids: Vec<&str> = result.annotations.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, vec!["st-outside"]);
        assert_eq!(result.annotations[0].line, LineNumber::new(6));
    }

    #[test]
    fn test_ignores_inline_code_and_string_literals_and_prose() {
        let content = concat!(
            "let s = \"/// [@st-in-string] layer: meta, type: Philosophy, name: InString\";\n",
            "- Example: `/// [@st-in-inline-code] layer: abstract, type: Structure, name: InInline`\n",
            "/// Mentioning [@st-in-prose] layer: abstract, type: Structure, name: InProse\n",
            "    /// [@st-indented] layer: abstract, type: Structure, name: Indented\n",
            "[@st-bare] layer: meta, type: Rule, name: Bare\n"
        );
        let result = AnnotationParser::parse(content, "src/example.rs").unwrap();
        let ids: Vec<&str> = result.annotations.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, vec!["st-indented", "st-bare"]);
        assert_eq!(result.annotations[0].line, LineNumber::new(4));
        assert_eq!(result.annotations[1].line, LineNumber::new(5));
    }

    #[test]
    fn test_handles_crlf_line_endings_and_empty_input() {
        let empty = AnnotationParser::parse("", "src/empty.rs").unwrap();
        assert!(empty.annotations.is_empty());
        assert!(empty.warnings.is_empty());

        let crlf = "line1\r\n/// [@st-crlf] layer: abstract, type: Structure, name: Crlf\r\n";
        let result = AnnotationParser::parse(crlf, "src/crlf.rs").unwrap();
        assert_eq!(result.annotations.len(), 1);
        assert_eq!(result.annotations[0].id, "st-crlf");
        assert_eq!(result.annotations[0].name, "Crlf");
        assert_eq!(result.annotations[0].line, LineNumber::new(2));
    }

    #[test]
    fn test_parses_required_and_optional_fields_in_arbitrary_order() {
        let content = concat!(
            "/// [@st-reordered] name: Reordered, type: Func, layer: spec-detail\n",
            "/// [@st-full] status: Planned, links: [@a, @b], artifact: src/x.rs, name: Full, type: DomainEntity, layer: implementation\n",
            "/// [@st-empty-links] layer: abstract, type: Structure, name: EmptyLinks, links: []\n"
        );
        let result = AnnotationParser::parse(content, "src/order.rs").unwrap();
        assert!(result.warnings.is_empty(), "got warnings: {:?}", result.warnings);
        assert_eq!(result.annotations.len(), 3);

        assert_eq!(result.annotations[0].id, "st-reordered");
        assert_eq!(result.annotations[0].layer, "spec-detail");
        assert_eq!(result.annotations[0].annotation_type, "Func");
        assert_eq!(result.annotations[0].name, "Reordered");

        assert_eq!(result.annotations[1].id, "st-full");
        assert_eq!(result.annotations[1].layer, "implementation");
        assert_eq!(result.annotations[1].annotation_type, "DomainEntity");
        assert_eq!(result.annotations[1].name, "Full");
        assert_eq!(result.annotations[1].links, vec!["@a", "@b"]);
        assert_eq!(result.annotations[1].status.as_deref(), Some("Planned"));
        assert_eq!(result.annotations[1].artifact.as_deref(), Some("src/x.rs"));

        assert_eq!(result.annotations[2].id, "st-empty-links");
        assert!(result.annotations[2].links.is_empty());
    }

    #[test]
    fn test_emits_warning_for_missing_closing_bracket_or_empty_id() {
        let content = concat!(
            "/// [@st-unclosed layer: meta, type: Rule, name: Unclosed\n",
            "/// [@] layer: meta, type: Rule, name: EmptyId\n",
            "/// [@   ] layer: meta, type: Rule, name: WhitespaceId\n"
        );
        let result = AnnotationParser::parse(content, "src/bad_tags.rs").unwrap();
        assert!(result.annotations.is_empty());
        assert_eq!(result.warnings.len(), 3);

        assert_eq!(result.warnings[0].line, LineNumber::new(1));
        assert!(result.warnings[0].message.contains("missing closing ']'"));
        assert_eq!(
            result.warnings[0].raw_text,
            "/// [@st-unclosed layer: meta, type: Rule, name: Unclosed"
        );

        assert_eq!(result.warnings[1].line, LineNumber::new(2));
        assert!(result.warnings[1].message.contains("empty annotation ID"));

        assert_eq!(result.warnings[2].line, LineNumber::new(3));
        assert!(result.warnings[2].message.contains("empty annotation ID"));
    }

    #[test]
    fn test_emits_warning_for_missing_or_empty_required_fields() {
        let content = concat!(
            "/// [@st-no-name] layer: abstract, type: Structure\n",
            "/// [@st-no-layer] type: Structure, name: NoLayer\n",
            "/// [@st-no-type] layer: abstract, name: NoType\n",
            "/// [@st-no-fields]\n",
            "/// [@st-empty-name] layer: abstract, type: Structure, name: \n"
        );
        let result = AnnotationParser::parse(content, "src/missing.rs").unwrap();
        assert!(result.annotations.is_empty());

        // Line 1: missing [name]
        assert!(result.warnings.iter().any(|w| {
            w.line == LineNumber::new(1) && w.message.contains("Missing required field(s) [name]")
        }));
        // Line 2: missing [layer]
        assert!(result.warnings.iter().any(|w| {
            w.line == LineNumber::new(2) && w.message.contains("Missing required field(s) [layer]")
        }));
        // Line 3: missing [type]
        assert!(result.warnings.iter().any(|w| {
            w.line == LineNumber::new(3) && w.message.contains("Missing required field(s) [type]")
        }));
        // Line 4: missing all three
        assert!(result.warnings.iter().any(|w| {
            w.line == LineNumber::new(4)
                && w.message
                    .contains("Missing required field(s) [layer, type, name]")
        }));
        // Line 5: empty value for name + missing required field
        assert!(result.warnings.iter().any(|w| {
            w.line == LineNumber::new(5)
                && w.message.contains("Empty value for required field 'name'")
        }));
    }

    #[test]
    fn test_emits_warning_for_malformed_links_unknown_keys_duplicates_and_bad_tokens() {
        let content = concat!(
            "/// [@st-bad-links1] layer: abstract, type: Structure, name: L1, links: [@a, @b\n",
            "/// [@st-bad-links2] layer: abstract, type: Structure, name: L2, links: @a\n",
            "/// [@st-typo] layer: implementation, type: Structure, name: Typo, statu: Completed\n",
            "/// [@st-dup] layer: meta, layer: abstract, type: Rule, name: Dup\n",
            "/// [@st-no-colon] layer: meta, broken_field, type: Rule, name: NoColon\n",
            "/// [@st-trailing-comma] layer: meta, type: Rule, name: Trailing,\n",
            "/// [@st-empty-opt] layer: implementation, type: Structure, name: EmptyOpt, status: , artifact: \n"
        );
        let result = AnnotationParser::parse(content, "src/warnings.rs").unwrap();
        // All 7 lines still have valid layer, type, and name so annotations are recovered
        assert_eq!(result.annotations.len(), 7);

        assert!(result.warnings.iter().any(|w| {
            w.line == LineNumber::new(1) && w.message.contains("Malformed 'links' field")
        }));
        assert!(result.warnings.iter().any(|w| {
            w.line == LineNumber::new(2) && w.message.contains("Malformed 'links' field")
        }));
        assert!(result.warnings.iter().any(|w| {
            w.line == LineNumber::new(3) && w.message.contains("Unknown annotation field 'statu'")
        }));
        assert!(result.warnings.iter().any(|w| {
            w.line == LineNumber::new(4) && w.message.contains("Duplicate field 'layer'")
        }));
        assert!(result.warnings.iter().any(|w| {
            w.line == LineNumber::new(5) && w.message.contains("expected 'key: value'")
        }));
        assert!(result.warnings.iter().any(|w| {
            w.line == LineNumber::new(6) && w.message.contains("empty field segment")
        }));
        assert!(result.warnings.iter().any(|w| {
            w.line == LineNumber::new(7) && w.message.contains("Empty value for field 'status'")
        }));
        assert!(result.warnings.iter().any(|w| {
            w.line == LineNumber::new(7) && w.message.contains("Empty value for field 'artifact'")
        }));
    }

    #[test]
    fn test_recovers_valid_annotations_when_mixed_with_malformed_lines() {
        let content = concat!(
            "/// [@st-ok-1] layer: meta, type: Philosophy, name: Ok1\n",
            "/// [@st-bad] layer: abstract\n",
            "/// [@st-ok-2] name: Ok2, layer: abstract, type: Structure\n"
        );
        let result = AnnotationParser::parse(content, "src/mixed.rs").unwrap();
        let ids: Vec<&str> = result.annotations.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, vec!["st-ok-1", "st-ok-2"]);
        assert_eq!(result.annotations[0].line, LineNumber::new(1));
        assert_eq!(result.annotations[1].line, LineNumber::new(3));
        assert_eq!(result.warnings.len(), 1);
        assert_eq!(result.warnings[0].line, LineNumber::new(2));
        assert_eq!(result.warnings[0].source_file, "src/mixed.rs");
    }

    #[test]
    fn test_parses_quoted_values_with_commas_and_escapes() {
        let content = concat!(
            "/// [@st-comma] layer: abstract, type: Structure, name: \"Auth, Session, and Tokens\", links: [@st-x]\n",
            "/// [@st-escaped] layer: implementation, type: DomainEntity, name: \"Quote \\\"Hero\\\"\", artifact: \"src/a, b/hero.rs\", status: Completed\n"
        );
        let result = AnnotationParser::parse(content, "src/quoted.rs").unwrap();
        assert!(result.warnings.is_empty(), "got warnings: {:?}", result.warnings);
        assert_eq!(result.annotations.len(), 2);

        assert_eq!(result.annotations[0].name, "Auth, Session, and Tokens");
        assert_eq!(result.annotations[0].links, vec!["@st-x"]);

        assert_eq!(result.annotations[1].name, "Quote \"Hero\"");
        assert_eq!(
            result.annotations[1].artifact.as_deref(),
            Some("src/a, b/hero.rs")
        );
        assert_eq!(result.annotations[1].status.as_deref(), Some("Completed"));
    }

    #[test]
    fn test_emits_warning_for_unterminated_or_empty_quoted_values() {
        let content = concat!(
            "/// [@st-unterm] layer: abstract, type: Structure, name: \"Unclosed\n",
            "/// [@st-empty-quote] layer: abstract, type: Structure, name: \"   \"\n",
            "/// [@st-trailing-quote] layer: abstract, type: Structure, name: \"Foo\" bar\n"
        );
        let result = AnnotationParser::parse(content, "src/bad_quotes.rs").unwrap();
        assert!(result.annotations.is_empty());

        assert!(result.warnings.iter().any(|w| {
            w.line == LineNumber::new(1) && w.message.contains("unterminated quoted string")
        }));
        assert!(result.warnings.iter().any(|w| {
            w.line == LineNumber::new(2)
                && w.message.contains("Empty value for required field 'name'")
        }));
        assert!(result.warnings.iter().any(|w| {
            w.line == LineNumber::new(3) && w.message.contains("Malformed field 'name'")
        }));
    }

    #[test]
    fn test_does_not_treat_inline_triple_backtick_span_as_opening_fence() {
        let content = concat!(
            "```example```\n",
            "/// [@st-after-inline-span] layer: abstract, type: Structure, name: AfterInlineSpan\n",
            "```rust\n",
            "/// [@st-inside-real-fence] layer: abstract, type: Structure, name: InsideFence\n",
            "```\n",
            "/// [@st-after-real-fence] layer: meta, type: Rule, name: AfterRealFence\n"
        );
        let result = AnnotationParser::parse(content, "docs/spec.md").unwrap();
        assert!(result.warnings.is_empty(), "warnings: {:?}", result.warnings);
        let ids: Vec<&str> = result.annotations.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, vec!["st-after-inline-span", "st-after-real-fence"]);
        assert_eq!(result.annotations[0].line, LineNumber::new(2));
        assert_eq!(result.annotations[1].line, LineNumber::new(6));
    }

    #[test]
    fn test_skips_multiline_rust_raw_and_regular_string_literals_and_block_comments() {
        let content = concat!(
            "/// [@st-before] layer: meta, type: Philosophy, name: Before\n",
            "let raw_example = r#\"\n",
            "/// [@st-in-raw] layer: abstract\n",
            "/// [@st-in-raw-full] layer: abstract, type: Structure, name: InRaw\n",
            "\"#;\n",
            "let reg_example = \"\n",
            "/// [@st-in-regular] layer: abstract\n",
            "\";\n",
            "let quote_char = '\"';\n",
            "let str_var = \"ok\";\n",
            "/*\n",
            "/// [@st-in-block-comment] layer: abstract\n",
            "*/\n",
            "/// [@st-after] layer: abstract, type: Structure, name: After\n"
        );
        let result = AnnotationParser::parse(content, "src/example.rs").unwrap();
        assert!(result.warnings.is_empty(), "warnings: {:?}", result.warnings);
        let ids: Vec<&str> = result.annotations.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, vec!["st-before", "st-after"]);
        assert_eq!(result.annotations[0].line, LineNumber::new(1));
        assert_eq!(result.annotations[1].line, LineNumber::new(14));
    }

    #[test]
    fn test_parses_rust_inner_doc_comments_and_ignores_non_doc_prefixes() {
        let content = concat!(
            "//! [@st-inner] layer: abstract, type: File, name: InnerDoc\n",
            "    //! [@st-indented-inner] name: \"Quoted, Inner\", type: Structure, layer: implementation\n",
            "//! [@st-bad-inner] layer: abstract\n",
            "// [@st-regular-comment] layer: abstract, type: Structure, name: RegularComment\n",
            "//// [@st-four-slashes] layer: abstract, type: Structure, name: FourSlashes\n",
            "///! [@st-mixed-prefix] layer: abstract, type: Structure, name: MixedPrefix\n",
            "//! Prose mentioning [@st-prose-inner] layer: abstract, type: Structure, name: Prose\n",
            "let raw = r#\"\n",
            "//! [@st-inner-in-raw] layer: abstract, type: Structure, name: InRaw\n",
            "\"#;\n",
            "/*\n",
            "//! [@st-inner-in-block] layer: abstract, type: Structure, name: InBlock\n",
            "*/\n"
        );
        let result = AnnotationParser::parse(content, "src/lib.rs").unwrap();
        let ids: Vec<&str> = result.annotations.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, vec!["st-inner", "st-indented-inner"]);
        assert_eq!(result.annotations[0].line, LineNumber::new(1));
        assert_eq!(result.annotations[1].line, LineNumber::new(2));
        assert_eq!(result.annotations[1].name, "Quoted, Inner");
        assert_eq!(result.warnings.len(), 1);
        assert_eq!(result.warnings[0].line, LineNumber::new(3));
        assert!(
            result.warnings[0]
                .message
                .contains("Missing required field(s) [type, name]")
        );
    }

    #[test]
    fn test_parses_multilanguage_builtin_comment_prefixes() {
        let py = concat!(
            "# [@st-py] layer: implementation, type: DomainEntity, name: PythonEntity\n",
            "\"\"\"\n",
            "```python\n",
            "\"\"\"\n",
            "# [@st-py-after-backticks] layer: abstract, type: Structure, name: AfterBackticks\n"
        );
        let py_res = AnnotationParser::parse(py, "scripts/job.py").unwrap();
        assert!(
            py_res.warnings.is_empty(),
            "warnings: {:?}",
            py_res.warnings
        );
        let py_ids: Vec<&str> = py_res.annotations.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(py_ids, vec!["st-py", "st-py-after-backticks"]);

        let scala = concat!(
            "// [@st-scala-line] layer: implementation, type: DomainEntity, name: ScalaLine\n",
            "/// [@st-scala-triple] layer: abstract, type: Structure, name: ScalaTriple\n"
        );
        let scala_res = AnnotationParser::parse(scala, "src/User.scala").unwrap();
        assert!(scala_res.warnings.is_empty());
        let scala_ids: Vec<&str> = scala_res
            .annotations
            .iter()
            .map(|a| a.id.as_str())
            .collect();
        assert_eq!(scala_ids, vec!["st-scala-line", "st-scala-triple"]);

        let hs = concat!(
            "-- | [@st-hs-haddock] layer: abstract, type: Structure, name: Haddock\n",
            "-- ^ [@st-hs-arg] layer: spec-detail, type: Func, name: ArgDoc\n",
            "-- [@st-hs-line] layer: implementation, type: Structure, name: LineDoc\n"
        );
        let hs_res = AnnotationParser::parse(hs, "src/Main.hs").unwrap();
        assert!(hs_res.warnings.is_empty());
        let hs_ids: Vec<&str> = hs_res.annotations.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(hs_ids, vec!["st-hs-haddock", "st-hs-arg", "st-hs-line"]);

        let md = concat!(
            "# [@st-heading] layer: meta, type: Philosophy, name: NotAnAnnotation\n",
            "/// [@st-md-ok] layer: meta, type: Philosophy, name: ValidMarkdown\n",
            "```rust\n",
            "//! [@st-md-fenced-inner] layer: abstract, type: Structure, name: FencedInner\n",
            "```\n"
        );
        let md_res = AnnotationParser::parse(md, "docs/spec.md").unwrap();
        assert!(md_res.warnings.is_empty());
        let md_ids: Vec<&str> = md_res.annotations.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(md_ids, vec!["st-md-ok"]);

        let mdx_res = AnnotationParser::parse(md, "docs/guide.mdx").unwrap();
        assert!(mdx_res.warnings.is_empty());
        let mdx_ids: Vec<&str> = mdx_res.annotations.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(mdx_ids, vec!["st-md-ok"]);

        let adoc = concat!(
            "// [@st-adoc-double] layer: abstract, type: Structure, name: AdocDouble\n",
            "/// [@st-adoc-triple] layer: abstract, type: Structure, name: AdocTriple\n"
        );
        let adoc_res = AnnotationParser::parse(adoc, "docs/spec.adoc").unwrap();
        assert!(adoc_res.warnings.is_empty());
        let adoc_ids: Vec<&str> = adoc_res.annotations.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(adoc_ids, vec!["st-adoc-double", "st-adoc-triple"]);
    }

    #[test]
    fn test_custom_comment_prefixes_longest_match_and_empty_list() {
        let content = concat!(
            "/// [@st-triple] layer: abstract, type: Structure, name: Triple\n",
            "// [@st-double] layer: abstract, type: Structure, name: Double\n",
            "[@st-bare] layer: meta, type: Rule, name: Bare\n"
        );
        // Unsorted prefixes: "//" listed before "///" must still match "///" first
        let longest =
            AnnotationParser::parse_with_comment_prefixes(content, "src/app.ts", &["//", "///"]);
        let longest = longest.unwrap();
        assert!(longest.warnings.is_empty());
        let ids: Vec<&str> = longest.annotations.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, vec!["st-triple", "st-double", "st-bare"]);

        // Explicit empty prefixes: only bare [@...] lines are recognized
        let bare_only =
            AnnotationParser::parse_with_comment_prefixes::<&str>(content, "src/app.ts", &[])
                .unwrap();
        assert!(bare_only.warnings.is_empty());
        let bare_ids: Vec<&str> = bare_only
            .annotations
            .iter()
            .map(|a| a.id.as_str())
            .collect();
        assert_eq!(bare_ids, vec!["st-bare"]);

        // Prefixes overlapping the bare "[@" marker must still recognize bare annotations
        let overlapping = AnnotationParser::parse_with_comment_prefixes(
            "[@st-bare] layer: meta, type: Rule, name: Bare\n",
            "docs/spec.md",
            &["[", "[@"],
        )
        .unwrap();
        assert!(overlapping.warnings.is_empty());
        assert_eq!(overlapping.annotations.len(), 1);
        assert_eq!(overlapping.annotations[0].id, "st-bare");
    }
}
