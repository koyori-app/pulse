//! 文中の `KEY-N`(タスクへの参照)と `<@利用者ID>`(メンション)を見つける。
//!
//! 規則は Web の remark-kfm-task-ref、iOS の `renderReferences`、backend の `payload::mentions` と同じ:
//! - タスク: `(?<![A-Za-z0-9_/-])([A-Z][A-Z0-9]{1,9})-([0-9]+)(?![A-Za-z0-9_-])`
//! - メンション: `<@` + ハイフン付きの UUID + `>`
//!
//! コードやリンクの内側は呼び出し側が渡さないので、ここでは気にしない。

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece<'a> {
    Plain(&'a str),
    Task {
        key: &'a str,
        number: &'a str,
        text: &'a str,
    },
    Mention {
        user_id: &'a str,
    },
}

pub fn split(text: &str) -> Vec<Piece<'_>> {
    let bytes = text.as_bytes();
    let mut pieces = Vec::new();
    let mut plain_from = 0;
    let mut i = 0;
    let mut prev: Option<char> = None;

    while i < bytes.len() {
        // 探すものはすべて ASCII で始まる。それ以外の文字は 1 文字ずつ送る
        let c = text[i..].chars().next().expect("i is on a char boundary");
        let found = match c {
            '<' => mention_at(text, i).map(|end| {
                (
                    end,
                    Piece::Mention {
                        user_id: &text[i + 2..end - 1],
                    },
                )
            }),
            'A'..='Z' if !prev.is_some_and(blocks_task_before) => task_at(text, i),
            _ => None,
        };
        match found {
            Some((end, piece)) => {
                if plain_from < i {
                    pieces.push(Piece::Plain(&text[plain_from..i]));
                }
                pieces.push(piece);
                prev = text[..end].chars().next_back();
                i = end;
                plain_from = end;
            }
            None => {
                prev = Some(c);
                i += c.len_utf8();
            }
        }
    }
    if plain_from < bytes.len() {
        pieces.push(Piece::Plain(&text[plain_from..]));
    }
    pieces
}

/// `KEY-N` の直前にあってはいけない文字(単語の途中や、パス・ハイフンつなぎの途中を拾わない)
fn blocks_task_before(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '/' | '-')
}

fn blocks_task_after(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-')
}

/// `at` から始まる `KEY-N` の(終わりの位置, 中身)
fn task_at(text: &str, at: usize) -> Option<(usize, Piece<'_>)> {
    let bytes = text.as_bytes();
    let key_len = bytes[at..]
        .iter()
        .take_while(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        .count();
    if !(2..=10).contains(&key_len) || bytes.get(at + key_len) != Some(&b'-') {
        return None;
    }
    let number_from = at + key_len + 1;
    let number_len = bytes[number_from..]
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .count();
    if number_len == 0 {
        return None;
    }
    let end = number_from + number_len;
    if text[end..].chars().next().is_some_and(blocks_task_after) {
        return None;
    }
    Some((
        end,
        Piece::Task {
            key: &text[at..at + key_len],
            number: &text[number_from..end],
            text: &text[at..end],
        },
    ))
}

/// `at` から始まる `<@UUID>` の終わりの位置
fn mention_at(text: &str, at: usize) -> Option<usize> {
    const UUID_LEN: usize = 36;
    let bytes = text.as_bytes();
    let end = at + 2 + UUID_LEN + 1;
    if bytes.len() < end || bytes[at + 1] != b'@' || bytes[end - 1] != b'>' {
        return None;
    }
    let is_uuid = bytes[at + 2..end - 1].iter().enumerate().all(|(i, b)| {
        if matches!(i, 8 | 13 | 18 | 23) {
            *b == b'-'
        } else {
            b.is_ascii_hexdigit()
        }
    });
    is_uuid.then_some(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tasks(text: &str) -> Vec<&str> {
        split(text)
            .into_iter()
            .filter_map(|p| {
                if let Piece::Task { text, .. } = p {
                    Some(text)
                } else {
                    None
                }
            })
            .collect()
    }

    #[test]
    fn finds_task_keys_with_japanese_around_them() {
        assert_eq!(tasks("ENG-42を直す。TASK-7 も"), ["ENG-42", "TASK-7"]);
    }

    #[test]
    fn ignores_keys_inside_words_paths_and_hyphen_chains() {
        assert_eq!(
            tasks("xENG-42 a/ENG-42 pre-ENG-42 ENG-42x ENG-42-1 ENG-42_a"),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn key_needs_two_to_ten_characters_and_a_number() {
        assert_eq!(
            tasks("A-1 AB-1 ABCDEFGHIJ-1 ABCDEFGHIJK-1 AB- 1AB-2"),
            ["AB-1", "ABCDEFGHIJ-1"]
        );
    }

    #[test]
    fn splits_plain_text_around_a_mention() {
        let id = "0123abcd-0123-4abc-8def-0123456789ab";
        let text = format!("to <@{id}> です");
        assert_eq!(
            split(&text),
            [
                Piece::Plain("to "),
                Piece::Mention { user_id: id },
                Piece::Plain(" です")
            ]
        );
    }

    #[test]
    fn leaves_things_that_only_look_like_mentions() {
        for text in [
            "<@not-a-uuid>",
            "<@0123abcd01234abc8def0123456789ab0000>",
            "<@0123abcd-0123-4abc-8def-0123456789ab",
        ] {
            assert_eq!(split(text), [Piece::Plain(text)]);
        }
    }
}
