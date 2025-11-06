use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

use clap::{Arg, ArgAction, command};
use distance::levenshtein;
use itertools::{Itertools, all, any, join};

const MAX_PEEK_SIZE: u64 = 1024;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
enum ErrorKind {
    Capitalisation,
    HyphenInsteadOfSpace,
    MissingHyphenation,
    ExtraSpaceTypo,
    Typo,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct StyleIssue {
    contents: String,
    suggestion: String,
    span: [usize; 2],
    error: ErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StyleIssueAggregate {
    contents: String,
    suggestion: String,
    span: [usize; 2],
    errors: HashSet<ErrorKind>,
}

fn spans_overlap(span1: [usize; 2], span2: [usize; 2]) -> bool {
    // Check if spans overlap or touch
    span1[0] <= span2[1] && span2[0] <= span1[1]
}

fn merge_spans(span1: [usize; 2], span2: [usize; 2]) -> [usize; 2] {
    [span1[0].min(span2[0]), span1[1].max(span2[1])]
}

fn aggregate_errors(issues: Vec<StyleIssue>) -> Vec<StyleIssueAggregate> {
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

    // Now merge overlapping spans
    let mut merged = Vec::new();
    let mut used = vec![false; aggregates.len()];

    for i in 0..aggregates.len() {
        if used[i] {
            continue;
        }

        let mut current = aggregates[i].clone();
        used[i] = true;

        // Keep merging until no more overlaps found
        let mut found_overlap = true;
        while found_overlap {
            found_overlap = false;

            for j in 0..aggregates.len() {
                if used[j] {
                    continue;
                }

                if spans_overlap(current.span, aggregates[j].span) {
                    // Merge the spans
                    current.span = merge_spans(current.span, aggregates[j].span);

                    // Merge the errors
                    current.errors.extend(&aggregates[j].errors);

                    // Use the longer contents/suggestion (or could use other logic)
                    if aggregates[j].contents.len() > current.contents.len() {
                        current.contents = aggregates[j].contents.clone();
                        current.suggestion = aggregates[j].suggestion.clone();
                    }

                    used[j] = true;
                    found_overlap = true;
                }
            }
        }

        merged.push(current);
    }

    // Sort by span start position for consistent output
    merged.sort_by_key(|agg| agg.span[0]);

    merged
}

fn is_text(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }

    let file = match File::open(path) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let mut buffer: Vec<u8> = vec![];
    let _ = file.take(MAX_PEEK_SIZE).read_to_end(&mut buffer);
    let content_type = content_inspector::inspect(&buffer);
    return content_type.is_text();
}

fn main() {
    let matches = command!()
        .arg(
            Arg::new("files")
                .action(ArgAction::Append)
                .value_parser(clap::value_parser!(PathBuf))
                .help("List of files"),
        )
        .arg(
            Arg::new("config")
                .short('c')
                .value_parser(clap::value_parser!(PathBuf))
                .default_value(".style-guide")
                .required(false)
                .help("Set of style rules"),
        )
        .get_matches();

    let args = matches
        .get_many::<PathBuf>("files")
        .unwrap_or_default()
        .filter(|p| is_text(p))
        .collect::<Vec<_>>();

    let config = matches.get_one::<PathBuf>("config").unwrap();
    let binding = fs::read_to_string(config).unwrap();
    let rules: Vec<&str> = binding.split("\n").collect();

    let mut errors = vec![];
    for f in args {
        let contents = fs::read_to_string(f).expect("can't read file");

        for rule in &rules {
            errors.extend(find_errors(rule, &contents));
        }
    }
    let aggregated = aggregate_errors(errors);

    println!("{:?}", aggregated);
}

fn find_errors<'a>(rule: &'a str, test_str: &'a str) -> Vec<StyleIssue> {
    let mut all_issues = HashSet::new();

    all_issues.extend(typo_errors(rule, test_str));
    all_issues.extend(check_for_missing_hyphens(rule, test_str));
    all_issues.extend(check_extra_space_typo(rule, test_str));
    all_issues.extend(check_hyphen_instead_of_space(rule, test_str));
    all_issues.extend(capitalisation(rule, test_str));
    all_issues.into_iter().collect()
}

fn capitalisation<'a>(rule: &'a str, test_str: &'a str) -> Vec<StyleIssue> {
    if rule.to_lowercase() == rule {
        return vec![];
    }
    let mut issues = vec![];
    // let sentences = test_str.split_terminator(".");
    let words = test_str.split_whitespace();
    let check = rule.to_lowercase();
    for (i, word) in words.clone().enumerate() {
        if word.to_lowercase() == check {
            if word != rule {
                let issue = StyleIssue {
                    contents: word.to_string(),
                    suggestion: rule.to_string(),
                    span: [i, i + word.len()],
                    error: ErrorKind::Capitalisation,
                };
                issues.push(issue);
            }
        }
    }

    issues
}

fn typo_errors<'a>(rule: &'a str, test_str: &'a str) -> Vec<StyleIssue> {
    if rule.contains("-") {
        return vec![];
    }
    let mut errors = vec![];

    let words: Vec<&str> = test_str.split(' ').collect();
    let mut word_pos = 0;

    for word in words {
        let word_start = word_pos;
        let word_end = word_start + word.len();
        word_pos = word_end + 1; // +1 for the space

        // Skip words that contain hyphens (they're handled by hyphen_errors)
        if word.contains("-") {
            continue;
        }

        if compare_to_rule(&rule.to_lowercase(), &word.to_lowercase()) {
            errors.push(StyleIssue {
                contents: word.to_string(),
                suggestion: rule.to_string(),
                span: [word_start, word_end],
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
            if compare_to_rule(rule, &contents) {
                // Calculate position of first word in window
                let start = sentence_offset
                    + word_offset
                    + words[..i].iter().map(|w| w.len() + 1).sum::<usize>();
                let end = start + contents.len();

                issues.push(StyleIssue {
                    contents,
                    suggestion: rule.to_string(),
                    span: [start, end],
                    error: ErrorKind::MissingHyphenation,
                });
            }
        }

        // find case where the hyphen is missing in one word e.g opensource
        word_offset = 0;
        for (i, contents) in words.iter().enumerate() {
            if !contents.contains("-") {
                if compare_to_rule(rule, contents) {
                    let start = sentence_offset + word_offset + (i * 1); // account for spaces
                    let end = start + contents.len();

                    issues.push(StyleIssue {
                        contents: contents.to_string(),
                        suggestion: rule.to_string(),
                        span: [start, end],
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
    let rule_with_hyphens = rule.replace(' ', "-");

    for sentence in test_str.split('.') {
        let words: Vec<&str> = sentence.split(' ').collect();

        // Check each word to see if it's hyphenated when it should have spaces
        for contents in words {
            if contents.contains('-') && compare_to_rule(&rule, contents) {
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
    let mut left = 0;
    let mut right = 0;
    for (l, r) in test_str.split(" ").tuple_windows() {
        let phrase = format!("{l} {r}");
        right += phrase.len();
        if compare_to_rule(&rule, &phrase) {
            issues.push(StyleIssue {
                contents: phrase,
                suggestion: rule.to_string(),
                span: [0, 1],
                error: ErrorKind::ExtraSpaceTypo,
            });
        }
        left += right + 1;
        right += 1
    }
    issues
}

fn compare_to_rule<'a>(rule: &'a str, test_str: &str) -> bool {
    // Determine max error based on length of the rule
    let max_error = match rule.len() {
        0..=4 => 1,  // 4 or fewer characters: 1 error
        5..=8 => 2,  // 5-8 characters: 2 errors
        9..=12 => 3, // 9-12 characters: 3 errors
        _ => 4,      // 13+ characters: 4 errors
    };
    let distance = levenshtein(rule, test_str);
    distance != 0 && distance <= max_error
}

#[cfg(test)]
mod tests {
    use super::*;
    use rstest::rstest;
    use std::collections::HashSet;

    #[rstest]
    #[case::well_known_hyphen_typo("well-known", "This is a well known fact.", 1)]
    #[case::open_source_hyphen_typo("open-source", "oopen sourcee", 1)]
    #[case::open_source_hyphen_typo("open source", "open-source", 0)]
    #[case::weird_aa("a-a", "a-aa", 0)]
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
    #[case::photodiode("photodiode", "photo diode", 1)]
    #[case::photodiode_in_sentence("photodiode", "this is a photo diode", 1)]
    #[case::photodiode_in_sentence(
        "photodiode",
        "this is a photo diode. Photodiode. Photo diode",
        2
    )]
    fn test_extra_space_typo(#[case] rule: &str, #[case] input: &str, #[case] expected: usize) {
        let issues: Vec<ErrorKind> = check_extra_space_typo(rule, input)
            .iter()
            .filter(|x| x.error == ErrorKind::ExtraSpaceTypo)
            .map(|x| x.error)
            .collect();
        assert_eq!(issues.len(), expected);
    }

    #[rstest]
    #[case::photodiode("photodiode", "photo diode", 1)]
    #[case::photodiode_in_sentence("photodiode", "this is a photo diode", 1)]
    fn test_extra_space_typo_span(
        #[case] rule: &str,
        #[case] input: &str,
        #[case] expected: usize,
    ) {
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
            .filter(|x| x.error == ErrorKind::HyphenInsteadOfSpace)
            .map(|x| x.error)
            .collect();
        assert_eq!(issues.len(), expected);
    }

    #[rstest]
    #[case::ffmpeg_lowercase("FFmpeg", "ffmpeg is software", vec!["ffmpeg"])]
    #[case::ffmpeg_single("FFmpeg", "ffmpeg", vec!["ffmpeg"])]
    #[case::backticks_exact_match("`physim`", "`physim`", vec![])]
    #[case::backticks_without("`physim`", "physim", vec!["physim"])]
    #[case::macos_lowercase("macOS", "macos", vec!["macos"])]
    #[case::macos_in_compound("macOS", "physim-macos", vec![])]
    #[case::hyphen_missing_two_letter("a-a", "aa", vec!["aa"])]
    #[case::hyphen_missing_three_letter("a-a", "aaa", vec!["aaa"])]
    #[case::hyphen_extra_letter("a-a", "a-aa", vec!["a-aa"])]
    #[case::simple_hyphen_missing("a-b", "ab", vec!["ab"])]
    #[case::multiple_occurrences("a-b", "ab ab ab ab", vec!["ab", "ab", "ab", "ab"])]
    #[case::three_part_hyphen("a-b-c", "abc", vec!["abc"])]
    #[case::correct_hyphenation("a-b", "a-b", vec![])]
    #[case::hyphen_in_sentence("a-b", "ab should be written like a-b", vec!["ab"])]
    #[case::similar_but_longer("a-b", "abba", vec![])]
    #[case::different_letters("a-b", "acab", vec![])]
    #[case::space_instead_hyphen("a-b", "a b", vec!["a b"])]
    #[case::partial_match_space("a-b", "a ba", vec![])]
    #[case::unrelated_phrase("a-b", "a banana", vec![])]
    #[case::space_then_wrong("a-b", "a ab", vec!["ab"])]
    #[case::dots_not_spaces("a-b", "a.a", vec![])]
    #[case::sentence_end("a-b", "a. a", vec![])]
    #[case::ingaas_lowercase("InGaAs", "ingaas", vec!["ingaas"])]
    #[case::ingaas_compound("InGaAs photodiode", "ingaas photo-diode", vec!["ingaas photo-diode"])]
    #[case::photodiode_capitalized("photodiode", "Photodiode", vec![])]
    #[case::photodiode_space("photodiode", "photo diode", vec!["photo diode"])]
    #[case::photodiode_hyphen("photodiode", "photo-diode", vec!["photo-diode"])]
    #[case::photo_diode_space("photo-diode", "photo diode", vec!["photo diode"])]
    #[case::open_source_space("open-source", "open source", vec!["open source"])]
    #[case::open_source_typo("open-source", "oopen sourcee", vec!["oopen sourcee"])]
    #[case::open_source_hyphen_typo("open-source", "oopen-sourcee", vec!["oopen-sourcee"])]
    fn test_error(#[case] rule: &str, #[case] input: &str, #[case] expected: Vec<&str>) {
        let issues: Vec<StyleIssue> = find_errors(rule, input);
        let aggregrated: Vec<StyleIssueAggregate> = aggregate_errors(issues);
        let result: Vec<String> = aggregrated.into_iter().map(|e| e.contents).collect();
        let expected: Vec<String> = expected.into_iter().map(String::from).collect();
        assert_eq!(result, expected);
    }

    #[rstest]
    #[case::ffmpeg_lowercase("FFmpeg", "ffmpeg is software", vec![HashSet::from([ErrorKind::Capitalisation])])]
    #[case::ffmpeg_single("FFmpeg", "ffmpeg", vec![HashSet::from([ErrorKind::Capitalisation])])]
    #[case::backticks_exact("`physim`", "`physim`", vec![])]
    #[case::backticks_without("`physim`", "physim", vec![HashSet::from([ErrorKind::Typo])])]
    #[case::macos_lowercase("macOS", "macos", vec![HashSet::from([ErrorKind::Capitalisation])])]
    #[case::macos_in_compound("macOS", "physim-macos", vec![])]
    #[case::hyphen_missing_simple("a-a", "aa", vec![HashSet::from([ErrorKind::MissingHyphenation])])]
    #[case::hyphen_missing_extra("a-a", "aaa", vec![HashSet::from([ErrorKind::MissingHyphenation])])]
    #[case::hyphen_typo("a-a", "a-aa", vec![HashSet::from([ErrorKind::Typo])])]
    #[case::simple_hyphen("a-b", "ab", vec![HashSet::from([ErrorKind::HyphenInsteadOfSpace])])]
    #[case::multiple_hyphen_errors("a-b", "ab ab ab ab", vec![
        HashSet::from([ErrorKind::HyphenInsteadOfSpace]),
        HashSet::from([ErrorKind::HyphenInsteadOfSpace]),
        HashSet::from([ErrorKind::HyphenInsteadOfSpace]),
        HashSet::from([ErrorKind::HyphenInsteadOfSpace])
    ])]
    #[case::three_part("a-b-c", "abc", vec![HashSet::from([ErrorKind::MissingHyphenation])])]
    #[case::correct("a-b", "a-b", vec![])]
    #[case::hyphen_in_context("a-b", "ab should be written like a-b", vec![HashSet::from([ErrorKind::MissingHyphenation])])]
    #[case::longer_word("a-b", "abba", vec![])]
    #[case::different_word("a-b", "acab", vec![])]
    #[case::space_version("a-b", "a b", vec![HashSet::from([ErrorKind::ExtraSpaceTypo, ErrorKind::HyphenInsteadOfSpace])])]
    #[case::partial_match("a-b", "a ba", vec![])]
    #[case::unrelated("a-b", "a banana", vec![])]
    #[case::mixed_errors("a-b", "a ab", vec![HashSet::from([ErrorKind::MissingHyphenation])])]
    #[case::dots("a-b", "a.a", vec![])]
    #[case::sentence("a-b", "a. a", vec![])]
    #[case::ingaas_cap("InGaAs", "ingaas", vec![HashSet::from([ErrorKind::Capitalisation])])]
    #[case::photodiode_cap_ok("photodiode", "Photodiode", vec![])]
    #[case::photodiode_space_error("photodiode", "photo diode", vec![HashSet::from([ErrorKind::ExtraSpaceTypo])])]
    #[case::photodiode_hyphen_error("photodiode", "photo-diode", vec![HashSet::from([ErrorKind::Typo])])]
    #[case::photo_diode_typo("photo-diode", "photo diode", vec![HashSet::from([ErrorKind::MissingHyphenation, ErrorKind::ExtraSpaceTypo])])]
    #[case::open_source_typo("open-source", "open source", vec![HashSet::from([ErrorKind::MissingHyphenation, ErrorKind::ExtraSpaceTypo])])]
    #[case::open_source_double_typo("open-source", "oopen sourcee", vec![HashSet::from([ErrorKind::MissingHyphenation, ErrorKind::ExtraSpaceTypo])])]
    #[case::open_source_hyphen_typo("open-source", "oopen-sourcee", vec![HashSet::from([ErrorKind::MissingHyphenation, ErrorKind::Typo])])]
    fn test_error_kind(
        #[case] rule: &str,
        #[case] input: &str,
        #[case] expected: Vec<HashSet<ErrorKind>>,
    ) {
        let issues: Vec<StyleIssue> = find_errors(rule, input);
        let aggregated: Vec<StyleIssueAggregate> = aggregate_errors(issues);
        let result: Vec<HashSet<ErrorKind>> = aggregated.into_iter().map(|e| e.errors).collect();
        assert_eq!(result, expected);
    }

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

#[cfg(test)]
mod e2e_tests {
    use crate::{ErrorKind, StyleIssueAggregate, aggregate_errors, find_errors};
    use rstest::rstest;
    use std::collections::HashSet;

    /// Helper function to run multiple rules against text
    fn check_style_guide(rules: &[&str], text: &str) -> Vec<StyleIssueAggregate> {
        let mut all_issues = vec![];
        for rule in rules {
            all_issues.extend(find_errors(rule, text));
        }
        aggregate_errors(all_issues)
    }

    #[rstest]
    #[case::simple_blog_post(
        &["macOS", "FFmpeg"],
        "I love using ffmpeg on my macos system to convert videos.",
        vec![
            ("ffmpeg", "FFmpeg", HashSet::from([ErrorKind::Capitalisation])),
            ("macos", "macOS", HashSet::from([ErrorKind::Capitalisation]))
        ]
    )]
    #[case::tech_documentation(
        &["open-source", "macOS", "FFmpeg"],
        "FFmpeg is an open source tool that works great on MacOS systems.",
        vec![
            ("open source", "open-source", HashSet::from([ErrorKind::HyphenInsteadOfSpace])),
            ("MacOS", "macOS", HashSet::from([ErrorKind::Capitalisation]))
        ]
    )]
    #[case::mixed_errors(
        &["real-time", "cross-platform"],
        "Our realtime cross platform solution provides the best experience.",
        vec![
            ("realtime", "real-time", HashSet::from([ErrorKind::HyphenInsteadOfSpace])),
            ("cross platform", "cross-platform", HashSet::from([ErrorKind::HyphenInsteadOfSpace]))
        ]
    )]
    #[case::typos_and_hyphenation(
        &["open-source", "photodiode"],
        "The oopen-sourcee photo diode sensor is amazing.",
        vec![
            ("oopen-sourcee", "open-source", HashSet::from([ErrorKind::HyphenInsteadOfSpace, ErrorKind::Typo])),
            ("photo diode", "photodiode", HashSet::from([ErrorKind::Typo]))
        ]
    )]
    #[case::scientific_paper(
        &["InGaAs", "photodiode", "real-time"],
        "We used an ingaas photo-diode for real time measurements in our experiment.",
        vec![
            ("ingaas", "InGaAs", HashSet::from([ErrorKind::Capitalisation])),
            ("photo-diode", "photodiode", HashSet::from([ErrorKind::Typo])),
            ("real time", "real-time", HashSet::from([ErrorKind::HyphenInsteadOfSpace]))
        ]
    )]
    #[case::complex_document(
        &["open-source", "FFmpeg", "macOS", "cross-platform", "real-time"],
        "FFmpeg is a powerful opensource multimedia framework. It provides realtime \
         processing and is cross platform, running on ffmpeg systems and MacOS. \
         The open source community actively maintains it.",
        vec![
            ("opensource", "open-source", HashSet::from([ErrorKind::HyphenInsteadOfSpace])),
            ("realtime", "real-time", HashSet::from([ErrorKind::HyphenInsteadOfSpace])),
            ("cross platform", "cross-platform", HashSet::from([ErrorKind::HyphenInsteadOfSpace])),
            ("ffmpeg", "FFmpeg", HashSet::from([ErrorKind::Capitalisation])),
            ("MacOS", "macOS", HashSet::from([ErrorKind::Capitalisation])),
            ("open source", "open-source", HashSet::from([ErrorKind::HyphenInsteadOfSpace]))
        ]
    )]
    #[case::no_errors(
        &["macOS", "FFmpeg", "open-source"],
        "FFmpeg is an open-source tool that works perfectly on macOS systems.",
        vec![]
    )]
    #[case::multiple_same_error(
        &["open-source"],
        "opensource software is great. I love opensource projects. opensource forever!",
        vec![
            ("opensource", "open-source", HashSet::from([ErrorKind::HyphenInsteadOfSpace])),
            ("opensource", "open-source", HashSet::from([ErrorKind::HyphenInsteadOfSpace])),
            ("opensource", "open-source", HashSet::from([ErrorKind::HyphenInsteadOfSpace]))
        ]
    )]
    #[case::marketing_copy(
        &["cloud-native", "state-of-the-art", "best-in-class"],
        "Our cloudnative, state of the art, best in class solution delivers results.",
        vec![
            ("cloudnative", "cloud-native", HashSet::from([ErrorKind::HyphenInsteadOfSpace])),
            ("state of the art", "state-of-the-art", HashSet::from([ErrorKind::HyphenInsteadOfSpace])),
            ("best in class", "best-in-class", HashSet::from([ErrorKind::HyphenInsteadOfSpace]))
        ]
    )]
    #[case::readme_file(
        &["macOS", "cross-platform", "command-line"],
        "# Installation\n\nThis cross platform command line tool works on macos, \
         Linux, and Windows. Download and run the commandline installer.",
        vec![
            ("cross platform", "cross-platform", HashSet::from([ErrorKind::HyphenInsteadOfSpace])),
            ("command line", "command-line", HashSet::from([ErrorKind::HyphenInsteadOfSpace])),
            ("macos", "macOS", HashSet::from([ErrorKind::Capitalisation])),
            ("commandline", "command-line", HashSet::from([ErrorKind::HyphenInsteadOfSpace]))
        ]
    )]
    fn test_style_guide_e2e(
        #[case] rules: &[&str],
        #[case] text: &str,
        #[case] expected: Vec<(&str, &str, HashSet<ErrorKind>)>,
    ) {
        let issues = check_style_guide(rules, text);

        // Extract just the relevant fields for comparison
        let result: Vec<(String, String, HashSet<ErrorKind>)> = issues
            .into_iter()
            .map(|issue| (issue.contents, issue.suggestion, issue.errors))
            .collect();

        let expected: Vec<(String, String, HashSet<ErrorKind>)> = expected
            .into_iter()
            .map(|(content, suggestion, errors)| {
                (content.to_string(), suggestion.to_string(), errors)
            })
            .collect();

        assert_eq!(result, expected);
    }
}
