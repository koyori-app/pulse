//! Pulse: Koyori の Markdown を、ネイティブのクライアント(Android・iOS・desktop)向けに解釈する。
//!
//! 本文を表示用の文書ツリー([`Document`])にして返す。各クライアントは、そのブロックを自分の UI 部品で描く。
//! Web 版(remark / rehype)とは別の実装で、Web 版の出力を正解として挙動を合わせる。

mod document;
mod embed;
pub mod ffi;
mod parse;
mod refs;

pub use document::{
    AlertKind, Align, Block, Document, DriveMedia, Inline, Link, ListItem, MediaKind, MentionStatus,
};
pub use embed::EmbedProvider;
pub use parse::{parse, MentionedUser, Options};

/// 文書ツリーを JSON にする。FFI 越しに渡すときと、目で確かめるときに使う
pub fn to_json(document: &Document, pretty: bool) -> String {
    let result = if pretty {
        serde_json::to_string_pretty(document)
    } else {
        serde_json::to_string(document)
    };
    result.expect("a document tree always serializes")
}
