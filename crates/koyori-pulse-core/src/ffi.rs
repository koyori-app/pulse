//! C から呼べる出口。Android(.NET の P/Invoke)と iOS(Swift)が使う。
//!
//! 受け渡しはどちらも UTF-8。結果は文書ツリーの JSON で、呼び出し側が [`pulse_free`] で返す。

use std::collections::HashMap;
use std::ffi::{c_char, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};

use serde::Deserialize;

use crate::document::MentionStatus;
use crate::parse::{parse, MentionedUser, Options};
use crate::to_json;

/// API の `MentionedUser` と同じ形。知らない `status` は、対応表に無い ID と同じ扱いにする
#[derive(Deserialize)]
struct MentionInput {
    status: String,
    name: Option<String>,
}

fn mentions_from_json(json: &[u8]) -> HashMap<String, MentionedUser> {
    let parsed: HashMap<String, MentionInput> = serde_json::from_slice(json).unwrap_or_default();
    parsed
        .into_iter()
        .map(|(id, user)| {
            let status = match user.status.as_str() {
                "member" => MentionStatus::Member,
                "outside" => MentionStatus::Outside,
                "gone" => MentionStatus::Gone,
                _ => MentionStatus::Unknown,
            };
            (
                id.to_ascii_lowercase(),
                MentionedUser {
                    status,
                    name: user.name,
                },
            )
        })
        .collect()
}

/// 本文を解釈し、文書ツリーの JSON(NUL 終端の UTF-8)を返す。
///
/// - `source` / `source_len`: 本文(UTF-8)。
/// - `mentions_json` / `mentions_len`: メンションの対応表(API の `mentions` の JSON。`{"<利用者ID>": {"status": "member", "name": "aoi"}}`)。
///   無ければ null と 0。読めない JSON は、対応表が空のときと同じ扱いにする。
///
/// 返したポインタは [`pulse_free`] で返すこと。本文が UTF-8 として読めないとき・内部で失敗したときは null を返す。
///
/// # Safety
/// `source` は `source_len` バイト、`mentions_json` は `mentions_len` バイトを読める場所を指すこと(長さが 0 なら null でよい)。
#[no_mangle]
pub unsafe extern "C" fn pulse_parse(
    source: *const u8,
    source_len: usize,
    mentions_json: *const u8,
    mentions_len: usize,
) -> *mut c_char {
    let result = catch_unwind(AssertUnwindSafe(|| {
        let source = std::str::from_utf8(bytes(source, source_len)).ok()?;
        let options = Options {
            mentions: mentions_from_json(bytes(mentions_json, mentions_len)),
        };
        // JSON の文字列は NUL を `\u0000` と書くので、CString にできる
        CString::new(to_json(&parse(source, &options), false)).ok()
    }));
    match result {
        Ok(Some(json)) => json.into_raw(),
        _ => std::ptr::null_mut(),
    }
}

/// [`pulse_parse`] が返した文字列を返す。null は何もしない。
///
/// # Safety
/// `json` は [`pulse_parse`] が返したポインタで、まだ返していないものであること。
#[no_mangle]
pub unsafe extern "C" fn pulse_free(json: *mut c_char) {
    if !json.is_null() {
        drop(CString::from_raw(json));
    }
}

unsafe fn bytes<'a>(pointer: *const u8, len: usize) -> &'a [u8] {
    if pointer.is_null() || len == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(pointer, len)
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::CStr;

    use super::*;

    fn call(source: &[u8], mentions: &[u8]) -> Option<String> {
        unsafe {
            let json = pulse_parse(
                source.as_ptr(),
                source.len(),
                mentions.as_ptr(),
                mentions.len(),
            );
            if json.is_null() {
                return None;
            }
            let text = CStr::from_ptr(json).to_str().unwrap().to_string();
            pulse_free(json);
            Some(text)
        }
    }

    #[test]
    fn returns_the_document_tree_as_json() {
        let json = call("**太字** ENG-1".as_bytes(), b"").unwrap();
        assert!(
            json.contains(r#""bold":true"#) && json.contains(r#""key":"ENG""#),
            "{json}"
        );
    }

    #[test]
    fn reads_the_mention_table_the_api_returns() {
        let id = "0123abcd-0123-4abc-8def-0123456789ab";
        let mentions =
            format!(r#"{{"{id}": {{"status": "outside", "name": "ren", "avatar_url": null}}}}"#);
        let json = call(format!("<@{id}>").as_bytes(), mentions.as_bytes()).unwrap();
        assert!(
            json.contains(r#""status":"outside""#) && json.contains(r#""name":"ren""#),
            "{json}"
        );
    }

    #[test]
    fn unreadable_mention_table_is_treated_as_empty() {
        let json = call(b"<@0123abcd-0123-4abc-8def-0123456789ab>", b"not json").unwrap();
        assert!(json.contains(r#""status":"unknown""#), "{json}");
    }

    #[test]
    fn source_that_is_not_utf8_returns_null() {
        assert_eq!(call(&[0xff, 0xfe], b""), None);
    }

    #[test]
    fn null_pointers_with_zero_length_are_an_empty_body() {
        let json = unsafe {
            let json = pulse_parse(std::ptr::null(), 0, std::ptr::null(), 0);
            let text = CStr::from_ptr(json).to_str().unwrap().to_string();
            pulse_free(json);
            text
        };
        assert_eq!(json, r#"{"blocks":[]}"#);
    }
}
