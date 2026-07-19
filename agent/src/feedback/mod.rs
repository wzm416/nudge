//! File Transfer reply parser — Chinese + English commands.

use crate::types::ParsedFeedback;

/// Parse a File Transfer user reply into a structured command.
pub fn parse_file_transfer_reply(raw: &str) -> ParsedFeedback {
    let text = raw.trim();
    let lower = text.to_lowercase();

    if let Some(rest) = strip_why_miss_prefix(&lower, text) {
        return ParsedFeedback::WhyMiss { text: rest };
    }

    match text {
        "1" | "１" => ParsedFeedback::Choice1,
        "2" | "２" => ParsedFeedback::Choice2,
        "3" | "３" => ParsedFeedback::Choice3,
        _ => {
            // Allow "1 useful" style
            let first = lower.split_whitespace().next().unwrap_or("");
            match first {
                "1" | "useful" | "confirm" | "确认" | "有用" => ParsedFeedback::Choice1,
                "2" | "not" | "change" | "改时间" | "没用" => ParsedFeedback::Choice2,
                "3" | "skip" | "edit" | "跳过" | "编辑" => ParsedFeedback::Choice3,
                _ => ParsedFeedback::FreeText {
                    text: text.to_string(),
                },
            }
        }
    }
}

fn strip_why_miss_prefix(lower: &str, original: &str) -> Option<String> {
    let prefixes = [
        "why miss:",
        "why miss：",
        "why miss ",
        "为什么漏了:",
        "为什么漏了：",
        "为什么漏了",
        "为啥漏了:",
        "为啥漏了：",
        "为啥漏了",
    ];
    for p in prefixes {
        if lower.starts_with(p) {
            let rest = original[p.len()..].trim();
            if !rest.is_empty() {
                return Some(rest.to_string());
            }
        }
    }
    None
}

pub fn format_created_prompt(title: &str, when: Option<&str>, source_chat: &str, snippet: &str) -> String {
    let when_s = when.unwrap_or("unscheduled");
    format!(
        "[Nudge] Created reminder: {title} · {when_s}\nSource ({source_chat}): {snippet}\n\nReply: 1 useful · 2 not useful · 3 edit"
    )
}

pub fn format_ask_prompt(title: &str, when: Option<&str>, source_chat: &str, snippet: &str) -> String {
    let when_s = when.unwrap_or("suggested soon");
    format!(
        "[Nudge] Create reminder?\n{title} · suggested {when_s}\nSource ({source_chat}): {snippet}\n\nReply: 1 confirm · 2 change time · 3 skip"
    )
}

pub fn format_edit_prompt() -> String {
    "[Nudge] Send a new time or title (e.g. Friday afternoon / 周五下午提交材料).".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_numeric_choices() {
        assert_eq!(parse_file_transfer_reply("1"), ParsedFeedback::Choice1);
        assert_eq!(parse_file_transfer_reply(" 2 "), ParsedFeedback::Choice2);
        assert_eq!(parse_file_transfer_reply("3"), ParsedFeedback::Choice3);
    }

    #[test]
    fn parses_why_miss_en_and_zh() {
        match parse_file_transfer_reply("why miss: remember the article") {
            ParsedFeedback::WhyMiss { text } => assert!(text.contains("article")),
            other => panic!("unexpected {other:?}"),
        }
        match parse_file_transfer_reply("为什么漏了：记得买牛奶") {
            ParsedFeedback::WhyMiss { text } => assert!(text.contains("牛奶")),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn parses_word_aliases() {
        assert_eq!(parse_file_transfer_reply("confirm"), ParsedFeedback::Choice1);
        assert_eq!(parse_file_transfer_reply("skip"), ParsedFeedback::Choice3);
    }
}
