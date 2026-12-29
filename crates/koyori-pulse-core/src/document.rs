//! 表示用の文書ツリー。各クライアントは、これを自分の UI 部品に 1 対 1 で写す。
//!
//! 構文木(mdast)をそのまま渡さないのは、ネイティブの UI が描きやすい形にするため:
//! 文中の装飾は入れ子ではなく、装飾の付いた文字の並び([`Inline`])に平らにしてある。

use serde::Serialize;

use crate::embed::EmbedProvider;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Document {
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Block {
    Paragraph {
        content: Vec<Inline>,
    },
    Heading {
        /// 1〜6
        level: u8,
        content: Vec<Inline>,
    },
    /// フェンスや字下げのコード。`lang` は情報文字列の最初の語(`mermaid` もここに来る)
    Code {
        lang: Option<String>,
        code: String,
    },
    Quote {
        blocks: Vec<Block>,
    },
    /// GitHub の alerts(`> [!NOTE]` など)。見出し(Note など)とアイコン・色はクライアントが `kind` から決める
    Alert {
        kind: AlertKind,
        blocks: Vec<Block>,
    },
    /// 埋め込める URL(YouTube・X など)だけの段落。ネイティブでは、サービス名の付いたカードとして描く
    Embed {
        provider: EmbedProvider,
        url: String,
    },
    List {
        ordered: bool,
        /// 番号付きリストの最初の番号
        start: Option<u32>,
        items: Vec<ListItem>,
    },
    Table {
        /// 列ごとの寄せ
        align: Vec<Align>,
        head: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
    },
    /// 区切り線
    Rule,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ListItem {
    /// チェックリストなら、チェック済みかどうか。普通の項目は `None`
    pub checked: Option<bool>,
    /// チェックリストの `[ ]` の中の 1 文字の位置(元の本文のバイト位置)。
    /// クライアントはここを `x` か空白に書き換えて保存すれば、チェックを切り替えられる
    pub check_offset: Option<usize>,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertKind {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    None,
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Inline {
    /// 装飾の付いた文字。改行は `\n` として `text` に入る(1 つの改行もそのまま改行。Web の remark-breaks と同じ)
    Text {
        text: String,
        #[serde(skip_serializing_if = "is_false")]
        bold: bool,
        #[serde(skip_serializing_if = "is_false")]
        italic: bool,
        #[serde(skip_serializing_if = "is_false")]
        strike: bool,
        #[serde(skip_serializing_if = "is_false")]
        code: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        link: Option<Link>,
    },
    /// `<@利用者ID>`。表示する文字(`@名前`、伏せるときの文言)はクライアントが決める
    Mention {
        user_id: String,
        status: MentionStatus,
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    Image {
        url: String,
        alt: String,
        /// Drive のファイルなら、その ID と種類。`url` は本文に書かれた API の相対パスのまま
        #[serde(skip_serializing_if = "Option::is_none")]
        drive: Option<DriveMedia>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DriveMedia {
    pub file_id: String,
    pub kind: MediaKind,
}

/// Drive のファイルの描き分け。名前(`alt`)の拡張子で決める
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    Image,
    Video,
    Audio,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Link {
    Url {
        url: String,
    },
    /// 本文中の `KEY-N`。同じテナントのそのタスクを開く
    Task {
        key: String,
        number: String,
    },
    /// Drive のファイル(`/v1/drive/files/{id}/content`)。クライアントが自分の API の場所から取りに行く
    DriveFile {
        file_id: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MentionStatus {
    /// プロジェクトのメンバー
    Member,
    /// プロジェクトの外の人
    Outside,
    /// 退会した人
    Gone,
    /// 対応表に無い ID
    Unknown,
}

fn is_false(value: &bool) -> bool {
    !*value
}
