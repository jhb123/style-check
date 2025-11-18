use std::collections::HashSet;

use distance::levenshtein;
use itertools::{Itertools, any};

use crate::{ErrorKind, StyleIssue};

pub fn find_errors<'a>(rule: &'a str, test_str: &'a str) -> Vec<StyleIssue> {
    let mut all_issues = HashSet::new();

    all_issues.extend(check_typo_errors(rule, test_str));
    all_issues.extend(check_for_missing_hyphens(rule, test_str));
    all_issues.extend(check_extra_space_typo(rule, test_str));
    all_issues.extend(check_hyphen_instead_of_space(rule, test_str));
    all_issues.extend(check_capitalisation(rule, test_str));
    all_issues.extend(check_missing_abbriviation(rule, test_str));
    all_issues.extend(check_extra_abbriviation(rule, test_str));
    all_issues.into_iter().collect()
}

fn check_capitalisation<'a>(rule: &'a str, test_str: &'a str) -> Vec<StyleIssue> {
    if rule.to_lowercase() == rule {
        return vec![];
    }
    let mut issues = vec![];
    let words = test_str.split(" ");
    let check = rule.to_lowercase();
    let mut left = 0;
    for word in words {
        let (w, _, _) = remove_punctuation_and_white_space(word);
        if w.to_lowercase() == check && word != rule {
            let issue = StyleIssue {
                contents: w.to_string(),
                suggestion: rule.to_string(),
                span: [left, left + word.len()],
                error: ErrorKind::Capitalisation,
            };
            issues.push(issue);
        }
        left += word.len() + 1;
    }

    issues
}

fn check_typo_errors<'a>(rule: &'a str, test_str: &'a str) -> Vec<StyleIssue> {
    let mut errors = vec![];

    let words: Vec<&str> = test_str.split(' ').collect();
    let mut word_pos = 0;
    for word in words {
        let word_start = word_pos;
        let word_end = word_start + word.len();
        word_pos = word_end + 1; // +1 for the space
        let (w, l, r) = remove_punctuation_and_white_space(word);

        if is_levenshtein_distance_err(&rule.to_lowercase(), &w.to_lowercase()) {
            errors.push(StyleIssue {
                contents: w.to_string(),
                suggestion: rule.to_string(),
                span: [word_start + l, word_end - r],
                error: ErrorKind::Typo,
            });
        }
    }
    errors
}

fn check_for_missing_hyphens(rule: &str, test_str: &str) -> Vec<StyleIssue> {
    if !rule.contains('-') {
        return vec![];
    }
    let mut issues = Vec::new();
    let words_in_rule = rule.split('-').count();

    let mut sentence_offset = 0;
    for sentence in test_str.split('.') {
        let words: Vec<&str> = sentence.split(' ').collect();

        // Track word positions within the sentence
        let mut word_offset = 0;

        // find missing hyphens between words e.g. open source
        for (i, check_this) in words.windows(words_in_rule).enumerate() {
            if any(check_this, |s| s.contains("-")) {
                continue;
            }
            let contents = check_this.join(" ");
            let (w, l, r) = remove_punctuation_and_white_space(&contents);
            if is_levenshtein_distance_err(rule, w) {
                // Calculate position of first word in window
                let start = sentence_offset
                    + word_offset
                    + words[..i].iter().map(|w| w.len() + 1).sum::<usize>();
                let end = start + contents.len();

                issues.push(StyleIssue {
                    contents: w.to_string(),
                    suggestion: rule.to_string(),
                    span: [start + l, end - r],
                    error: ErrorKind::MissingHyphenation,
                });
            }
        }

        // find case where the hyphen is missing in one word e.g opensource
        word_offset = 0;
        for (i, contents) in words.iter().enumerate() {
            if !contents.contains("-") {
                let (w, l, r) = remove_punctuation_and_white_space(contents);

                if is_levenshtein_distance_err(rule, w) {
                    let start = sentence_offset + word_offset + i; // account for spaces
                    let end = start + contents.len();

                    issues.push(StyleIssue {
                        contents: w.to_string(),
                        suggestion: rule.to_string(),
                        span: [start + l, end - r],
                        error: ErrorKind::MissingHyphenation,
                    });
                }
            }
            word_offset += contents.len();
        }

        sentence_offset += sentence.len() + 1; // +1 for the '.'
    }
    issues
}

fn check_hyphen_instead_of_space(rule: &str, test_str: &str) -> Vec<StyleIssue> {
    if !rule.contains(' ') {
        return vec![];
    }
    let mut issues = Vec::new();

    for sentence in test_str.split('.') {
        let words: Vec<&str> = sentence.split(' ').collect();

        // Check each word to see if it's hyphenated when it should have spaces
        for contents in words {
            if contents.contains('-') && is_levenshtein_distance_err(rule, contents) {
                issues.push(StyleIssue {
                    contents: contents.to_string(),
                    suggestion: rule.to_string(),
                    span: [0, 1],
                    error: ErrorKind::HyphenInsteadOfSpace,
                });
            }
        }
    }
    issues
}

fn check_extra_space_typo(rule: &str, test_str: &str) -> Vec<StyleIssue> {
    let mut issues = vec![];
    let mut pos = 0;

    for (left_word, right_word) in test_str.split(" ").tuple_windows() {
        let (left_no_punc, _, _) = remove_punctuation_and_white_space(left_word);
        if left_no_punc == rule {
            continue;
        }
        let (right_no_punc, _, _) = remove_punctuation_and_white_space(right_word);
        if right_no_punc == rule {
            continue;
        }

        let phrase = format!("{left_word} {right_word}");
        let right = pos + phrase.len();
        let (w, l, r) = remove_punctuation_and_white_space(&phrase);

        if is_levenshtein_distance_err(rule, &phrase) {
            issues.push(StyleIssue {
                contents: w.to_string(),
                suggestion: rule.to_string(),
                span: [pos + l, right - r],
                error: ErrorKind::ExtraSpaceTypo,
            });
        }

        pos += left_word.len() + 1; // Move past the first word and space
    }
    issues
}

fn check_missing_abbriviation<'a>(rule: &'a str, test_str: &'a str) -> Vec<StyleIssue> {
    if !rule.contains(".") {
        return vec![];
    }
    let mut issues = vec![];
    let words = test_str.split(" ");
    let check = rule.replace(".", "").to_lowercase();
    let mut left = 0;
    for word in words {
        let (w, _, _) = remove_punctuation_and_white_space(word);
        if w.to_lowercase() == check && word != rule {
            let issue = StyleIssue {
                contents: w.to_string(),
                suggestion: rule.to_string(),
                span: [left, left + word.len()],
                error: ErrorKind::MissingAbbreviation,
            };
            issues.push(issue);
        }
        left += word.len() + 1;
    }
    issues
}

fn check_extra_abbriviation<'a>(rule: &'a str, test_str: &'a str) -> Vec<StyleIssue> {
    let mut issues = vec![];
    let words = test_str.split(" ");
    let mut left = 0;
    for word in words {
        let (w, _, _) = remove_punctuation_and_white_space(word);
        if !w.contains(".") {
            continue;
        }
        let word_nomalised = w.replace(".", "").to_lowercase();
        if word_nomalised == rule.to_lowercase() && word != rule {
            let issue = StyleIssue {
                contents: w.to_string(),
                suggestion: rule.to_string(),
                span: [left, left + word.len()],
                error: ErrorKind::ExtraAbbreviation,
            };
            issues.push(issue);
        }
        left += word.len() + 1;
    }
    issues
}

fn is_levenshtein_distance_err(rule: &str, test_str: &str) -> bool {
    // Determine max error based on length of the rule
    let max_error = match rule.len() {
        0..=4 => 1,
        5..=8 => 2,
        9..=12 => 3,
        _ => 4,
    };
    let distance = levenshtein(rule, test_str);
    distance != 0 && distance <= max_error
}

fn remove_punctuation_and_white_space(word: &str) -> (&str, usize, usize) {
    let punc_func = |c: &char| matches!(c, '.' | ',' | '"' | ' ');
    let left_count = word.chars().take_while(punc_func).count();

    let right_count = word.chars().rev().take_while(punc_func).count();

    let start = left_count;
    let end = word.len() - right_count;

    if start >= end {
        // All punctuation or empty
        ("", left_count, right_count)
    } else {
        (&word[start..end], left_count, right_count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::photodiode("opensource", "open-source", 0)]
    #[case::macos("macOS", "macos", 1)]
    #[case::mac_os_with_puctuation("macOS", "MacOS.", 1)]
    fn test_capitalisation_errors(
        #[case] rule: &str,
        #[case] input: &str,
        #[case] expected: usize,
    ) {
        let errors = check_capitalisation(rule, input);
        assert_eq!(errors.len(), expected)
    }

    #[rstest]
    #[case::macos("macOS", "macos", [0,5])]
    #[case::macos_sentence("macOS", "I love macos", [7,12])]
    fn test_capitalisation_span(
        #[case] rule: &str,
        #[case] input: &str,
        #[case] expected: [usize; 2],
    ) {
        let errors: Vec<_> = check_capitalisation(rule, input)
            .iter()
            .map(|x| x.span)
            .collect();
        assert_eq!(errors[0], expected)
    }

    #[rstest]
    #[case::photodiode_typo("photodiode", "photo-diode", 1)]
    #[case::photodiode_typo("photodiode", "photoiodeo", 1)]
    #[case::photodiode_typo("photodiode", "photodiodeo", 1)]
    #[case::typo_hypen_short("a-a", "a-aa", 1)]
    fn test_typo_errors(#[case] rule: &str, #[case] input: &str, #[case] expected: usize) {
        let errors = check_typo_errors(rule, input);
        assert_eq!(errors.len(), expected)
    }

    #[rstest]
    #[case::well_known_hyphen_typo("well-known", "This is a well known fact.", 1)]
    #[case::open_source_hyphen_typo("open-source", "oopen sourcee", 1)]
    #[case::open_source_hyphen_typo("open source", "open-source", 0)]
    #[case::weird_aa("a-a", "a-aa", 0)]
    #[case::missing_hyphen_with_punctuation("open-source", "FFmpeg is an open-source project", 0)]

    fn test_missing_hyphens_error(
        #[case] rule: &str,
        #[case] input: &str,
        #[case] expected: usize,
    ) {
        let issues: Vec<ErrorKind> = check_for_missing_hyphens(rule, input)
            .iter()
            .filter(|x| x.error == ErrorKind::MissingHyphenation)
            .map(|x| x.error)
            .collect();
        assert_eq!(issues.len(), expected);
    }

    #[rstest]
    #[case::well_known_hyphen_typo("well-known", "This is a well known fact.", [10,20])]
    #[case::open_source_hyphen_typo("open-source", "oopen sourcee", [0,13])]
    #[case::well_known_hyphen_typo("well-known", "test .This is a well known fact.", [16,26])]
    #[case::missing_hyphen_with_punctuation("cross-platform", "this is cross platform, agile software", [8,22])]
    fn test_missing_hyphens_error_span(
        #[case] rule: &str,
        #[case] input: &str,
        #[case] expected: [usize; 2],
    ) {
        let issues: Vec<[usize; 2]> = check_for_missing_hyphens(rule, input)
            .iter()
            .filter(|x| x.error == ErrorKind::MissingHyphenation)
            .map(|x| x.span)
            .collect();
        assert_eq!(issues[0], expected);
    }

    #[rstest]
    #[case::well_known_hyphen_typo("well-known", "This is a well known fact.", "well known")]
    #[case::open_source_hyphen_typo("open-source", "oopen sourcee", "oopen sourcee")]
    #[case::missing_hyphen_with_punctuation(
        "cross-platform",
        "this is cross platform, agile software",
        "cross platform"
    )]
    fn test_missing_hyphens_error_contents(
        #[case] rule: &str,
        #[case] input: &str,
        #[case] expected: &str,
    ) {
        let issues: Vec<_> = check_for_missing_hyphens(rule, input)
            .iter()
            .filter(|x| x.error == ErrorKind::MissingHyphenation)
            .map(|x| x.contents.clone())
            .collect();
        assert_eq!(issues[0], expected);
    }

    #[rstest]
    #[case::photodiode("photodiode", "photo diode", 1)]
    #[case::photodiode_in_sentence("photodiode", "this is a photo diode", 1)]
    #[case::photodiode_in_sentence(
        "photodiode",
        "this is a photo diode. Photodiode. Photo diode",
        2
    )]
    #[case::ok_sentence("photodiode", "this is a photodiode", 0)]
    fn test_extra_space_typo(#[case] rule: &str, #[case] input: &str, #[case] expected: usize) {
        let issues: Vec<ErrorKind> = check_extra_space_typo(rule, input)
            .iter()
            .filter(|x| x.error == ErrorKind::ExtraSpaceTypo)
            .map(|x| x.error)
            .collect();
        assert_eq!(issues.len(), expected);
    }

    #[rstest]
    #[case::well_known_hyphen_typo("well known", "This is a well-known fact.", 1)]
    #[case::open_source_hyphen_typo("open source", "oopen-sourcee", 1)]
    #[case::open_source_hyphen_typo("opensource", "oopen-sourcee", 0)]
    #[case::well_known_hyphen_typo("wellknown", "This is a well-known fact.", 0)]
    fn test_hyphens_instead_of_space_error(
        #[case] rule: &str,
        #[case] input: &str,
        #[case] expected: usize,
    ) {
        let issues: Vec<ErrorKind> = check_hyphen_instead_of_space(rule, input)
            .iter()
            .map(|x| x.error)
            .collect();
        assert_eq!(issues.len(), expected);
    }

    #[rstest]
    #[case::nasa("NASA", "N.A.S.A", 1)]
    #[case::nasa("NASA", "n.A.s.A", 1)]
    #[case::nasa_sentence("NASA", "N.A.S.A is a space organisation", 1)]
    #[case::nasa_end_of_sentence("NASA", "N.A.S.A.", 1)]
    #[case::open_source_hyphen_typo("NSA", "N.A.S.A is a space organisation", 0)]
    #[case::multiple_occurrences("NASA", "N.A.S.A works with N.A.S.A scientists.", 2)]
    fn test_extra_abbrevitaion(#[case] rule: &str, #[case] input: &str, #[case] expected: usize) {
        let issues: Vec<ErrorKind> = check_extra_abbriviation(rule, input)
            .iter()
            .map(|x| x.error)
            .collect();
        assert_eq!(issues.len(), expected);
    }

    #[rstest]
    #[case::nasa_missing_abbr("N.A.S.A", "NASA", 1)] // plain form, abbreviation expected
    #[case::nasa_lowercase_missing("N.A.S.A", "nasa", 1)] // lowercase version still counts as missing
    #[case::nasa_in_sentence("N.A.S.A", "NASA is a space organisation", 1)] // inside a sentence
    #[case::nasa_with_period("N.A.S.A", "NASA.", 1)] // end of sentence
    #[case::unrelated_word("N.S.A", "NASA is a space organisation", 0)] // different word, no issue
    #[case::multiple_occurrences("N.A.S.A", "NASA works with NASA scientists.", 2)] // multiple missing abbreviations
    #[case::mixed_case_abbr("N.A.S.A", "N.a.S.a", 0)] // abbreviation in mixed case still okay
    #[case::abbr_in_sentence("N.A.S.A", "The N.A.S.A team won.", 0)] // proper abbreviation used
    #[case::abbr_in_parentheses("N.A.S.A", "(N.A.S.A)", 0)] // proper abbreviation inside parentheses
    #[case::word_with_punctuation("N.A.S.A", "NASA,", 1)] // followed by punctuation
    #[case::word_with_unicode_periods("N.A.S.A", "N․A․S․A․", 0)] // correct Unicode abbreviation form
    #[case::mixed_content("N.A.S.A", "NASA (N.A.S.A)", 1)] // both appear — only one missing
    fn test_missing_abbriviation(#[case] rule: &str, #[case] input: &str, #[case] expected: usize) {
        let issues: Vec<ErrorKind> = check_missing_abbriviation(rule, input)
            .iter()
            .map(|x| x.error)
            .collect();
        assert_eq!(issues.len(), expected);
    }
}
