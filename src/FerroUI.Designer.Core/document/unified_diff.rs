//! Standard unified diff formatting and strict UTF-8 patch parsing for authored documents.

use super::{DesignerError, TextPatch};
use crate::SourceSpan;
use std::fmt::Write as _;

const CONTEXT_LINES: usize = 3;
/// Fallback threshold (a.len() * b.len()) above which we emit a single trimmed hunk
/// instead of allocating an O(N*M) LCS DP table.
const MAX_DP_CELLS: usize = 4_000_000;

#[derive(Clone, Copy, Debug)]
struct LineSlice<'a> {
    /// Byte offset of this line in the original document.
    start: usize,
    /// Byte offset just past the line (including its trailing `\n` or `\r\n` if present).
    end: usize,
    /// Line text without trailing `\n` (preserves `\r` if any so CRLF matches accurately).
    body: &'a str,
    /// Whether this line terminated with `\n`.
    has_newline: bool,
}

fn split_lines(source: &str) -> Vec<LineSlice<'_>> {
    if source.is_empty() {
        return Vec::new();
    }
    let mut lines = Vec::new();
    let mut offset = 0usize;
    for chunk in source.split_inclusive('\n') {
        let end = offset + chunk.len();
        let (body, has_newline) = match chunk.strip_suffix('\n') {
            Some(stripped) => (stripped, true),
            None => (chunk, false),
        };
        lines.push(LineSlice {
            start: offset,
            end,
            body,
            has_newline,
        });
        offset = end;
    }
    lines
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DiffOp {
    Equal(usize, usize),
    Delete(usize),
    Insert(usize),
}

fn compute_ops(old: &[LineSlice<'_>], new: &[LineSlice<'_>]) -> Vec<DiffOp> {
    // Trim common prefix and suffix first so small edits in large documents remain fast.
    let mut prefix = 0usize;
    while prefix < old.len()
        && prefix < new.len()
        && old[prefix].body == new[prefix].body
        && old[prefix].has_newline == new[prefix].has_newline
    {
        prefix += 1;
    }

    let mut suffix = 0usize;
    while suffix + prefix < old.len()
        && suffix + prefix < new.len()
        && old[old.len() - 1 - suffix].body == new[new.len() - 1 - suffix].body
        && old[old.len() - 1 - suffix].has_newline == new[new.len() - 1 - suffix].has_newline
    {
        suffix += 1;
    }

    let mut ops = Vec::with_capacity(old.len() + new.len());
    for i in 0..prefix {
        ops.push(DiffOp::Equal(i, i));
    }

    let old_mid = &old[prefix..old.len() - suffix];
    let new_mid = &new[prefix..new.len() - suffix];

    if old_mid.is_empty() {
        for j in 0..new_mid.len() {
            ops.push(DiffOp::Insert(prefix + j));
        }
    } else if new_mid.is_empty() {
        for i in 0..old_mid.len() {
            ops.push(DiffOp::Delete(prefix + i));
        }
    } else if old_mid.len().saturating_mul(new_mid.len()) <= MAX_DP_CELLS {
        let m = old_mid.len();
        let n = new_mid.len();
        let stride = n + 1;
        let mut dp = vec![0u32; (m + 1) * stride];
        for i in (0..m).rev() {
            for j in (0..n).rev() {
                dp[i * stride + j] = if old_mid[i].body == new_mid[j].body
                    && old_mid[i].has_newline == new_mid[j].has_newline
                {
                    dp[(i + 1) * stride + (j + 1)] + 1
                } else {
                    dp[(i + 1) * stride + j].max(dp[i * stride + (j + 1)])
                };
            }
        }
        let mut i = 0usize;
        let mut j = 0usize;
        while i < m && j < n {
            if old_mid[i].body == new_mid[j].body
                && old_mid[i].has_newline == new_mid[j].has_newline
            {
                ops.push(DiffOp::Equal(prefix + i, prefix + j));
                i += 1;
                j += 1;
            } else if dp[(i + 1) * stride + j] >= dp[i * stride + (j + 1)] {
                ops.push(DiffOp::Delete(prefix + i));
                i += 1;
            } else {
                ops.push(DiffOp::Insert(prefix + j));
                j += 1;
            }
        }
        while i < m {
            ops.push(DiffOp::Delete(prefix + i));
            i += 1;
        }
        while j < n {
            ops.push(DiffOp::Insert(prefix + j));
            j += 1;
        }
    } else {
        for i in 0..old_mid.len() {
            ops.push(DiffOp::Delete(prefix + i));
        }
        for j in 0..new_mid.len() {
            ops.push(DiffOp::Insert(prefix + j));
        }
    }

    let old_tail_start = old.len() - suffix;
    let new_tail_start = new.len() - suffix;
    for k in 0..suffix {
        ops.push(DiffOp::Equal(old_tail_start + k, new_tail_start + k));
    }

    ops
}

/// Format a standard unified diff between `before` and `after`.
///
/// Returns an empty string when `before == after`. The generated diff preserves
/// line endings and missing trailing newlines (`\ No newline at end of file`) so
/// [`parse_unified_diff`] round-trips every UTF-8 document losslessly.
pub fn format_unified_diff(before: &str, after: &str, label: &str) -> String {
    if before == after {
        return String::new();
    }

    let old_lines = split_lines(before);
    let new_lines = split_lines(after);
    let ops = compute_ops(&old_lines, &new_lines);

    // Group non-equal runs into hunks with CONTEXT_LINES of context on each side.
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut idx = 0usize;
    while idx < ops.len() {
        if matches!(ops[idx], DiffOp::Equal(_, _)) {
            idx += 1;
            continue;
        }
        let change_start = idx;
        while idx < ops.len() && !matches!(ops[idx], DiffOp::Equal(_, _)) {
            idx += 1;
        }
        let change_end = idx;
        let hunk_start = change_start.saturating_sub(CONTEXT_LINES);
        let hunk_end = (change_end + CONTEXT_LINES).min(ops.len());
        if let Some(last) = ranges.last_mut() {
            if hunk_start <= last.1 {
                last.1 = hunk_end;
                continue;
            }
        }
        ranges.push((hunk_start, hunk_end));
    }

    if ranges.is_empty() {
        return String::new();
    }

    let safe_label = if label.is_empty() { "document" } else { label };
    let mut out = String::new();
    let _ = writeln!(out, "--- a/{safe_label}");
    let _ = writeln!(out, "+++ b/{safe_label}");

    for (start, end) in ranges {
        let slice = &ops[start..end];
        let old_count = slice
            .iter()
            .filter(|op| matches!(op, DiffOp::Equal(_, _) | DiffOp::Delete(_)))
            .count();
        let new_count = slice
            .iter()
            .filter(|op| matches!(op, DiffOp::Equal(_, _) | DiffOp::Insert(_)))
            .count();

        let first_old_idx = slice.iter().find_map(|op| match *op {
            DiffOp::Equal(i, _) | DiffOp::Delete(i) => Some(i),
            DiffOp::Insert(_) => None,
        });
        let first_new_idx = slice.iter().find_map(|op| match *op {
            DiffOp::Equal(_, j) | DiffOp::Insert(j) => Some(j),
            DiffOp::Delete(_) => None,
        });

        let old_start = match first_old_idx {
            Some(i) => i + 1,
            None => {
                // Pure insertion: 0 when inserting into an empty file, otherwise the preceding old line.
                if old_lines.is_empty() {
                    0
                } else {
                    ops[..start]
                        .iter()
                        .rev()
                        .find_map(|op| match *op {
                            DiffOp::Equal(i, _) | DiffOp::Delete(i) => Some(i + 1),
                            DiffOp::Insert(_) => None,
                        })
                        .unwrap_or(0)
                }
            }
        };
        let new_start = match first_new_idx {
            Some(j) => j + 1,
            None => {
                if new_lines.is_empty() {
                    0
                } else {
                    ops[..start]
                        .iter()
                        .rev()
                        .find_map(|op| match *op {
                            DiffOp::Equal(_, j) | DiffOp::Insert(j) => Some(j + 1),
                            DiffOp::Delete(_) => None,
                        })
                        .unwrap_or(0)
                }
            }
        };

        let _ = writeln!(out, "@@ -{old_start},{old_count} +{new_start},{new_count} @@");
        for &op in slice {
            match op {
                DiffOp::Equal(i, _) => {
                    let line = old_lines[i];
                    out.push(' ');
                    out.push_str(line.body);
                    out.push('\n');
                    if !line.has_newline {
                        out.push_str("\\ No newline at end of file\n");
                    }
                }
                DiffOp::Delete(i) => {
                    let line = old_lines[i];
                    out.push('-');
                    out.push_str(line.body);
                    out.push('\n');
                    if !line.has_newline {
                        out.push_str("\\ No newline at end of file\n");
                    }
                }
                DiffOp::Insert(j) => {
                    let line = new_lines[j];
                    out.push('+');
                    out.push_str(line.body);
                    out.push('\n');
                    if !line.has_newline {
                        out.push_str("\\ No newline at end of file\n");
                    }
                }
            }
        }
    }

    out
}

#[derive(Debug)]
struct HunkHeader {
    old_start: usize,
    old_count: usize,
    new_count: usize,
}

fn parse_hunk_header(line: &str) -> Result<HunkHeader, DesignerError> {
    let rest = line
        .strip_prefix("@@ ")
        .ok_or_else(|| DesignerError::InvalidEdit(format!("Malformed unified diff hunk header: {line}")))?;
    let end = rest
        .find(" @@")
        .ok_or_else(|| DesignerError::InvalidEdit(format!("Malformed unified diff hunk header: {line}")))?;
    let spec = &rest[..end];
    let mut parts = spec.split_whitespace();
    let old_part = parts
        .next()
        .and_then(|s| s.strip_prefix('-'))
        .ok_or_else(|| DesignerError::InvalidEdit(format!("Missing old range in hunk header: {line}")))?;
    let new_part = parts
        .next()
        .and_then(|s| s.strip_prefix('+'))
        .ok_or_else(|| DesignerError::InvalidEdit(format!("Missing new range in hunk header: {line}")))?;
    if parts.next().is_some() {
        return Err(DesignerError::InvalidEdit(format!(
            "Unexpected extra tokens in hunk header: {line}"
        )));
    }

    let (old_start, old_count) = parse_range(old_part, line)?;
    let (_, new_count) = parse_range(new_part, line)?;
    Ok(HunkHeader {
        old_start,
        old_count,
        new_count,
    })
}

fn parse_range(range: &str, full_line: &str) -> Result<(usize, usize), DesignerError> {
    match range.split_once(',') {
        Some((start, count)) => {
            let start = start.parse::<usize>().map_err(|_| {
                DesignerError::InvalidEdit(format!("Invalid hunk start in '{full_line}'"))
            })?;
            let count = count.parse::<usize>().map_err(|_| {
                DesignerError::InvalidEdit(format!("Invalid hunk line count in '{full_line}'"))
            })?;
            Ok((start, count))
        }
        None => {
            let start = range.parse::<usize>().map_err(|_| {
                DesignerError::InvalidEdit(format!("Invalid hunk line number in '{full_line}'"))
            })?;
            Ok((start, 1))
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HunkLineKind {
    Context,
    Delete,
    Insert,
}

struct HunkLine<'a> {
    kind: HunkLineKind,
    text: &'a str,
    has_newline: bool,
}

/// Parse a unified diff against `source` into simultaneous UTF-8 [`TextPatch`] hunks.
///
/// Validates every context (` `) and deletion (`-`) line strictly against `source`.
/// Overlapping hunks, out-of-range line numbers, or mismatched context lines return
/// [`DesignerError::InvalidEdit`].
pub fn parse_unified_diff(source: &str, diff: &str) -> Result<Vec<TextPatch>, DesignerError> {
    if diff.trim().is_empty() {
        return Ok(Vec::new());
    }

    let source_lines = split_lines(source);
    let source_has_crlf = source_lines.iter().any(|l| l.body.ends_with('\r'));
    let diff_lines: Vec<&str> = diff.split('\n').collect();
    // Ignore a single trailing empty element produced by a final '\n'.
    let total_lines = if diff.ends_with('\n') && !diff_lines.is_empty() {
        diff_lines.len() - 1
    } else {
        diff_lines.len()
    };

    let mut cursor = 0usize;
    let mut patches = Vec::new();
    let mut found_hunk = false;

    while cursor < total_lines {
        let raw = diff_lines[cursor];
        let trimmed_cr = raw.strip_suffix('\r').unwrap_or(raw);

        if trimmed_cr.starts_with("@@ ") {
            found_hunk = true;
            let header = parse_hunk_header(trimmed_cr)?;
            cursor += 1;

            let mut hunk_lines: Vec<HunkLine<'_>> = Vec::new();
            let mut seen_old = 0usize;
            let mut seen_new = 0usize;

            while cursor < total_lines {
                let raw_line = diff_lines[cursor];
                // When the target document uses LF line endings, tolerate a diff encoded with CRLF.
                let line = if !source_has_crlf {
                    raw_line.strip_suffix('\r').unwrap_or(raw_line)
                } else {
                    raw_line
                };
                // Stop if we've satisfied the hunk counts and the next line is not a no-newline marker.
                if seen_old == header.old_count
                    && seen_new == header.new_count
                    && !line.starts_with('\\')
                {
                    break;
                }
                if let Some(body) = line.strip_prefix(' ') {
                    hunk_lines.push(HunkLine {
                        kind: HunkLineKind::Context,
                        text: body,
                        has_newline: true,
                    });
                    seen_old += 1;
                    seen_new += 1;
                } else if let Some(body) = line.strip_prefix('-') {
                    hunk_lines.push(HunkLine {
                        kind: HunkLineKind::Delete,
                        text: body,
                        has_newline: true,
                    });
                    seen_old += 1;
                } else if let Some(body) = line.strip_prefix('+') {
                    hunk_lines.push(HunkLine {
                        kind: HunkLineKind::Insert,
                        text: body,
                        has_newline: true,
                    });
                    seen_new += 1;
                } else if line.starts_with('\\') {
                    let prev = hunk_lines.last_mut().ok_or_else(|| {
                        DesignerError::InvalidEdit(
                            "Unexpected '\\ No newline at end of file' without preceding hunk line"
                                .into(),
                        )
                    })?;
                    prev.has_newline = false;
                } else if (line.is_empty() || line == "\r")
                    && seen_old < header.old_count
                    && seen_new < header.new_count
                {
                    // Some editors strip the single space on empty context lines.
                    hunk_lines.push(HunkLine {
                        kind: HunkLineKind::Context,
                        text: if line == "\r" { "\r" } else { "" },
                        has_newline: true,
                    });
                    seen_old += 1;
                    seen_new += 1;
                } else {
                    return Err(DesignerError::InvalidEdit(format!(
                        "Unexpected line inside unified diff hunk: '{line}'"
                    )));
                }
                cursor += 1;
            }

            if seen_old != header.old_count || seen_new != header.new_count {
                return Err(DesignerError::InvalidEdit(format!(
                    "Unified diff hunk line count mismatch: expected -{}/+{}, got -{seen_old}/+{seen_new}",
                    header.old_count, header.new_count
                )));
            }

            let patch = build_hunk_patch(source, &source_lines, &header, &hunk_lines)?;
            patches.push(patch);
        } else if trimmed_cr.starts_with("--- ")
            || trimmed_cr.starts_with("+++ ")
            || trimmed_cr.starts_with("diff ")
            || trimmed_cr.starts_with("index ")
            || trimmed_cr.starts_with("new file mode")
            || trimmed_cr.starts_with("deleted file mode")
            || trimmed_cr.is_empty()
        {
            cursor += 1;
        } else {
            return Err(DesignerError::InvalidEdit(format!(
                "Unexpected line outside unified diff hunk: '{trimmed_cr}'"
            )));
        }
    }

    if !found_hunk {
        return Err(DesignerError::InvalidEdit(
            "Unified diff contains no hunks".into(),
        ));
    }

    // Validate disjointness and UTF-8 boundaries immediately.
    let validated = super::editing::checked_patches(source, patches)?;
    Ok(validated)
}

fn build_hunk_patch(
    source: &str,
    source_lines: &[LineSlice<'_>],
    header: &HunkHeader,
    hunk_lines: &[HunkLine<'_>],
) -> Result<TextPatch, DesignerError> {
    let (span_start, span_end, mut old_idx) = if header.old_count == 0 {
        if header.old_start == 0 {
            (0usize, 0usize, 0usize)
        } else if header.old_start <= source_lines.len() {
            let after_line = source_lines[header.old_start - 1].end;
            (after_line, after_line, header.old_start)
        } else {
            return Err(DesignerError::InvalidEdit(format!(
                "Unified diff insertion line {} is out of range ({} lines in document)",
                header.old_start,
                source_lines.len()
            )));
        }
    } else {
        if header.old_start == 0 {
            return Err(DesignerError::InvalidEdit(
                "Unified diff hunk with non-zero old count cannot start at line 0".into(),
            ));
        }
        let start_idx = header.old_start - 1;
        let end_idx = start_idx + header.old_count;
        if end_idx > source_lines.len() {
            return Err(DesignerError::InvalidEdit(format!(
                "Unified diff hunk -{},{} exceeds document length ({} lines)",
                header.old_start,
                header.old_count,
                source_lines.len()
            )));
        }
        (
            source_lines[start_idx].start,
            source_lines[end_idx - 1].end,
            start_idx,
        )
    };

    let mut replacement = String::new();
    for line in hunk_lines {
        match line.kind {
            HunkLineKind::Context => {
                let actual = source_lines.get(old_idx).ok_or_else(|| {
                    DesignerError::InvalidEdit(format!(
                        "Unified diff context line {} out of bounds",
                        old_idx + 1
                    ))
                })?;
                if actual.body != line.text {
                    return Err(DesignerError::InvalidEdit(format!(
                        "Unified diff context mismatch at line {}: expected {:?}, found {:?}",
                        old_idx + 1,
                        line.text,
                        actual.body
                    )));
                }
                if actual.has_newline != line.has_newline {
                    return Err(DesignerError::InvalidEdit(format!(
                        "Unified diff newline mismatch at context line {}",
                        old_idx + 1
                    )));
                }
                replacement.push_str(&source[actual.start..actual.end]);
                old_idx += 1;
            }
            HunkLineKind::Delete => {
                let actual = source_lines.get(old_idx).ok_or_else(|| {
                    DesignerError::InvalidEdit(format!(
                        "Unified diff deletion line {} out of bounds",
                        old_idx + 1
                    ))
                })?;
                if actual.body != line.text {
                    return Err(DesignerError::InvalidEdit(format!(
                        "Unified diff deletion mismatch at line {}: expected {:?}, found {:?}",
                        old_idx + 1,
                        line.text,
                        actual.body
                    )));
                }
                if actual.has_newline != line.has_newline {
                    return Err(DesignerError::InvalidEdit(format!(
                        "Unified diff newline mismatch at deleted line {}",
                        old_idx + 1
                    )));
                }
                old_idx += 1;
            }
            HunkLineKind::Insert => {
                replacement.push_str(line.text);
                if line.has_newline {
                    replacement.push('\n');
                }
            }
        }
    }

    Ok(TextPatch {
        span: SourceSpan::new(span_start, span_end),
        replacement,
    })
}
