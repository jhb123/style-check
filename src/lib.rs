mod aggregation;
mod rules;

use std::{fs::File, io::Read, path::Path};

use crate::{aggregation::aggregate_errors, rules::find_errors};

pub use crate::aggregation::StyleIssueAggregate;

const MAX_PEEK_SIZE: u64 = 1024;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    Capitalisation,
    HyphenInsteadOfSpace,
    MissingHyphenation,
    ExtraSpaceTypo,
    ExtraHyphenTypo,
    Typo,
    ExtraAbbreviation,
    MissingAbbreviation,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct StyleIssue {
    contents: String,
    suggestion: String,
    span: [usize; 2],
    error: ErrorKind,
}

pub fn style_check(contents: &str, rules: &[String]) -> Vec<StyleIssueAggregate> {
    let mut errors = vec![];
    for rule in rules {
        errors.extend(find_errors(rule, contents));
    }
    aggregate_errors(errors)
}

pub fn is_text(path: &Path) -> bool {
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
    content_type.is_text()
}

#[cfg(test)]
mod style_guide_tests {
    use super::*;
    use rstest::rstest;
    use std::collections::HashSet;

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
    #[case::nasa_lower_case("NASA", "nasa", vec!["nasa"])]
    #[case::nasa_missing_dots("N.A.S.A", "nasa", vec!["nasa"])]
    #[case::nasa_extra_dots("NASA", "N.A.S.A", vec!["N.A.S.A"])]
    #[case::nasa_lower_case_missing_dots("N.A.S.A", "nasa", vec!["nasa"])]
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
    #[case::hyphen_missing_simple("a-a", "aa", vec![HashSet::from([ErrorKind::MissingHyphenation, ErrorKind::Typo])])]
    #[case::hyphen_missing_extra("a-a", "aaa", vec![HashSet::from([ErrorKind::MissingHyphenation, ErrorKind::Typo])])]
    #[case::hyphen_typo("a-a", "a-aa", vec![HashSet::from([ErrorKind::Typo])])]
    #[case::simple_hyphen("a-b", "ab", vec![HashSet::from([ErrorKind::MissingHyphenation, ErrorKind::Typo])])]
    #[case::multiple_hyphen_errors("a-b", "ab ab ab ab", vec![
        HashSet::from([ErrorKind::MissingHyphenation, ErrorKind::Typo]),
        HashSet::from([ErrorKind::MissingHyphenation, ErrorKind::Typo]),
        HashSet::from([ErrorKind::MissingHyphenation, ErrorKind::Typo]),
        HashSet::from([ErrorKind::MissingHyphenation, ErrorKind::Typo])
    ])]
    #[case::three_part("a-b-c", "abc", vec![HashSet::from([ErrorKind::MissingHyphenation, ErrorKind::Typo])])]
    #[case::correct("a-b", "a-b", vec![])]
    #[case::hyphen_in_context("a-b", "ab should be written like a-b", vec![HashSet::from([ErrorKind::MissingHyphenation, ErrorKind::Typo])])]
    #[case::longer_word("a-b", "abba", vec![])]
    #[case::different_word("a-b", "acab", vec![])]
    #[case::space_version("a-b", "a b", vec![HashSet::from([ErrorKind::MissingHyphenation])])]
    #[case::partial_match("a-b", "a ba", vec![])]
    #[case::unrelated("a-b", "a banana", vec![])]
    #[case::mixed_errors("a-b", "a ab", vec![HashSet::from([ErrorKind::MissingHyphenation, ErrorKind::Typo])])]
    #[case::dots("a-b", "a.a", vec![])]
    #[case::sentence("a-b", "a. a", vec![])]
    #[case::ingaas_cap("InGaAs", "ingaas", vec![HashSet::from([ErrorKind::Capitalisation])])]
    #[case::photodiode_cap_ok("photodiode", "Photodiode", vec![])]
    #[case::ingaas_compound("InGaAs photodiode", "ingaas photo-diode", vec![HashSet::from([ErrorKind::ExtraHyphenTypo])])]
    #[case::photodiode_space_error("photodiode", "photo diode", vec![HashSet::from([ErrorKind::ExtraSpaceTypo])])]
    #[case::photodiode_hyphen_error("photodiode", "photo-diode", vec![HashSet::from([ErrorKind::Typo])])]
    #[case::photo_diode_typo("photo-diode", "photo diode", vec![HashSet::from([ErrorKind::MissingHyphenation])])]
    #[case::open_source_typo("open-source", "open source", vec![HashSet::from([ErrorKind::MissingHyphenation])])]
    #[case::open_source_double_typo("open-source", "oopen sourcee", vec![HashSet::from([ErrorKind::MissingHyphenation])])]
    #[case::open_source_hyphen_typo("open-source", "oopen-sourcee", vec![HashSet::from([ErrorKind::Typo])])]
    #[case::command_line("command-line", "command line", vec![HashSet::from([ErrorKind::MissingHyphenation])])]
    #[case::full_stack_hyphen("full stack", "Developing a full-stack video processing application", vec![HashSet::from([ErrorKind::HyphenInsteadOfSpace, ErrorKind::Typo, ErrorKind::ExtraHyphenTypo])])]
    #[case::full_stack_space("full stack", "Developing a fullstack video processing application", vec![HashSet::from([ErrorKind::Typo])])]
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
            ("open source", "open-source", HashSet::from([ErrorKind::MissingHyphenation])),
            ("MacOS", "macOS", HashSet::from([ErrorKind::Capitalisation]))
        ]
    )]
    #[case::mixed_errors(
        &["real-time", "cross-platform"],
        "Our realtime cross platform solution provides the best experience.",
        vec![
            ("realtime", "real-time", HashSet::from([ErrorKind::MissingHyphenation, ErrorKind::Typo])),
            ("cross platform", "cross-platform", HashSet::from([ErrorKind::MissingHyphenation]))
        ]
    )]
    #[case::typos_and_hyphenation(
        &["open-source", "photodiode"],
        "The oopen-sourcee photo diode sensor is amazing.",
        vec![
            ("oopen-sourcee", "open-source", HashSet::from([ErrorKind::Typo])),
            ("photo diode", "photodiode", HashSet::from([ErrorKind::ExtraSpaceTypo]))
        ]
    )]
    #[case::scientific_paper(
        &["InGaAs", "photodiode", "real-time"],
        "We used an ingaas photo-diode for real time measurements in our experiment.",
        vec![
            ("ingaas", "InGaAs", HashSet::from([ErrorKind::Capitalisation])),
            ("photo-diode", "photodiode", HashSet::from([ErrorKind::Typo])),
            ("real time", "real-time", HashSet::from([ErrorKind::MissingHyphenation]))
        ]
    )]
    #[case::complex_document(
        &["open-source", "FFmpeg", "macOS", "cross-platform", "real-time"],
        "FFmpeg is a powerful opensource multimedia framework. It provides realtime \
         processing and is cross platform, running on ffmpeg systems and MacOS. \
         The open source community actively maintains it.",
        vec![
            ("opensource", "open-source", HashSet::from([ErrorKind::MissingHyphenation, ErrorKind::Typo])),
            ("realtime", "real-time", HashSet::from([ErrorKind::MissingHyphenation, ErrorKind::Typo])),
            ("cross platform", "cross-platform", HashSet::from([ErrorKind::MissingHyphenation])),
            ("ffmpeg", "FFmpeg", HashSet::from([ErrorKind::Capitalisation])),
            ("MacOS", "macOS", HashSet::from([ErrorKind::Capitalisation])),
            ("open source", "open-source", HashSet::from([ErrorKind::MissingHyphenation]))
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
            ("opensource", "open-source", HashSet::from([ErrorKind::Typo, ErrorKind::MissingHyphenation])),
            ("opensource", "open-source", HashSet::from([ErrorKind::Typo, ErrorKind::MissingHyphenation])),
            ("opensource", "open-source", HashSet::from([ErrorKind::Typo, ErrorKind::MissingHyphenation]))
        ]
    )]
    #[case::marketing_copy(
        &["cloud-native", "state-of-the-art", "best-in-class"],
        "Our cloudnative, state of the art, best in class solution delivers results.",
        vec![
            ("cloudnative", "cloud-native", HashSet::from([ErrorKind::MissingHyphenation, ErrorKind::Typo])),
            ("state of the art", "state-of-the-art", HashSet::from([ErrorKind::MissingHyphenation])),
            ("best in class", "best-in-class", HashSet::from([ErrorKind::MissingHyphenation]))
        ]
    )]
    #[case::readme_file(
        &["macOS", "cross-platform", "command-line"],
        "# Installation\n\nThis cross platform command line tool works on macos, \
         Linux, and Windows. Download and run the commandline installer.",
        vec![
            ("cross platform", "cross-platform", HashSet::from([ErrorKind::MissingHyphenation])),
            ("command line", "command-line", HashSet::from([ErrorKind::MissingHyphenation])),
            ("macos", "macOS", HashSet::from([ErrorKind::Capitalisation])),
            ("commandline", "command-line", HashSet::from([ErrorKind::MissingHyphenation, ErrorKind::Typo]))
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
