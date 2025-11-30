use std::collections::{HashMap, HashSet};

use crate::{ErrorKind, StyleIssue};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleIssueAggregate {
    pub contents: String,
    pub suggestion: String,
    pub span: [usize; 2],
    pub errors: HashSet<ErrorKind>,
}

fn spans_overlap(span1: [usize; 2], span2: [usize; 2]) -> bool {
    // Check if spans overlap or touch
    span1[0] <= span2[1] && span2[0] <= span1[1]
}

fn merge_spans(span1: [usize; 2], span2: [usize; 2]) -> [usize; 2] {
    [span1[0].min(span2[0]), span1[1].max(span2[1])]
}

pub fn aggregate_errors(issues: Vec<StyleIssue>) -> Vec<StyleIssueAggregate> {
    if issues.is_empty() {
        return vec![];
    }

    // First group by exact span
    let mut map: HashMap<[usize; 2], StyleIssueAggregate> = HashMap::new();

    for issue in issues {
        map.entry(issue.span)
            .and_modify(|agg| {
                agg.errors.insert(issue.error);
            })
            .or_insert_with(|| StyleIssueAggregate {
                contents: issue.contents,
                suggestion: issue.suggestion,
                span: issue.span,
                errors: [issue.error].into_iter().collect(),
            });
    }

    let mut aggregates: Vec<StyleIssueAggregate> = map.into_values().collect();

    // Sort by span start position
    aggregates.sort_by_key(|agg| agg.span[0]);

    // Merge overlapping spans in a single pass
    let mut merged: Vec<StyleIssueAggregate> = Vec::new();

    for agg in aggregates {
        if let Some(last) = merged.last_mut()
            && spans_overlap(last.span, agg.span)
        {
            // Merge into the last aggregate
            last.span = merge_spans(last.span, agg.span);
            last.errors.extend(&agg.errors);

            // Use the longer contents/suggestion
            if agg.contents.len() > last.contents.len() {
                last.contents = agg.contents;
                last.suggestion = agg.suggestion;
            }
            continue;
        }
        merged.push(agg);
    }

    merged
}

#[cfg(test)]
mod test {
    use crate::{ErrorKind, StyleIssue, aggregation::aggregate_errors};

    #[test]
    fn test_no_overlap() {
        let issues = vec![
            StyleIssue {
                contents: "ffmpeg".to_string(),
                suggestion: "FFmpeg".to_string(),
                span: [0, 6],
                error: ErrorKind::Capitalisation,
            },
            StyleIssue {
                contents: "macos".to_string(),
                suggestion: "macOS".to_string(),
                span: [10, 15],
                error: ErrorKind::Capitalisation,
            },
        ];

        let result = aggregate_errors(issues);
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn test_exact_overlap() {
        let issues = vec![
            StyleIssue {
                contents: "opensource".to_string(),
                suggestion: "open-source".to_string(),
                span: [0, 10],
                error: ErrorKind::HyphenInsteadOfSpace,
            },
            StyleIssue {
                contents: "opensource".to_string(),
                suggestion: "open-source".to_string(),
                span: [0, 10],
                error: ErrorKind::Typo,
            },
        ];

        let result = aggregate_errors(issues);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].errors.len(), 2);
        assert!(result[0].errors.contains(&ErrorKind::HyphenInsteadOfSpace));
        assert!(result[0].errors.contains(&ErrorKind::Typo));
    }
}
