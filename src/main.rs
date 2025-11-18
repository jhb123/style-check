use std::{
    fs,
    path::{Path, PathBuf},
};

use clap::{Arg, ArgAction, command};
use style_check::{StyleIssueAggregate, find_error_spans, is_text};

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

    let files = matches
        .get_many::<PathBuf>("files")
        .unwrap_or_default()
        .filter(|p| is_text(p))
        .collect::<Vec<_>>();

    let config = matches.get_one::<PathBuf>("config").unwrap();
    let rules = parse_rules_file(config);
    let mut errors = vec![];
    for file in files {
        errors.extend(get_errors_in_file(file, &rules));
    }
    println!("{:?}", errors);
}

fn parse_rules_file(config: &PathBuf) -> Vec<String> {
    let rule_file_contents = fs::read_to_string(config).unwrap();
    rule_file_contents.lines().map(|s| s.to_string()).collect()
}

fn get_errors_in_file(file: &Path, rules: &[String]) -> Vec<StyleIssueAggregate> {
    let contents = fs::read_to_string(file).expect("can't read file");
    find_error_spans(&contents, rules)
}
