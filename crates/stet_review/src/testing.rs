//! Helpers for the tests of the rules.

use crate::{Finding, Prose, ProseKind, Rule, Settings, review};

/// Reviews blocks that follow each other in one document. Returns the document
/// and the findings.
pub(crate) fn review_blocks(blocks: &[(ProseKind, &str)]) -> (String, Vec<Finding>) {
    let mut document = String::new();
    let mut prose = Vec::new();
    for (kind, text) in blocks {
        prose.push(Prose::new(*kind, document.len(), text));
        document.push_str(text);
        document.push_str("\n\n");
    }
    let findings = review(&prose, &Settings::default());
    (document, findings)
}

/// Reviews one paragraph.
pub(crate) fn review_text(text: &str) -> Vec<Finding> {
    review_blocks(&[(ProseKind::Paragraph, text)]).1
}

/// Returns the texts that a rule finds in blocks.
pub(crate) fn found_in_blocks(rule: Rule, blocks: &[(ProseKind, &str)]) -> Vec<String> {
    let (document, findings) = review_blocks(blocks);
    findings
        .into_iter()
        .filter(|finding| finding.rule == rule)
        .map(|finding| document[finding.range].to_owned())
        .collect()
}

/// Returns the texts that a rule finds in one block.
pub(crate) fn found_in(kind: ProseKind, rule: Rule, text: &str) -> Vec<String> {
    found_in_blocks(rule, &[(kind, text)])
}

/// Returns the texts that a rule finds in one paragraph.
pub(crate) fn found(rule: Rule, text: &str) -> Vec<String> {
    found_in(ProseKind::Paragraph, rule, text)
}

/// Applies the first replacement of each finding of a rule, from the end of the
/// document to its start.
pub(crate) fn fixed_blocks(rule: Rule, blocks: &[(ProseKind, &str)]) -> String {
    let (mut document, findings) = review_blocks(blocks);
    for finding in findings.iter().rev().filter(|finding| finding.rule == rule) {
        if let Some(replacement) = finding.replacements.first() {
            document.replace_range(replacement.range.clone(), &replacement.text);
        }
    }
    document.trim_end().to_owned()
}

/// Applies the replacements of a rule to one paragraph.
pub(crate) fn fixed(rule: Rule, text: &str) -> String {
    fixed_blocks(rule, &[(ProseKind::Paragraph, text)])
}
