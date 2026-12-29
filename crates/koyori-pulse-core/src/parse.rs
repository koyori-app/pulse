//! 本文(Koyori の Markdown)を表示用の文書ツリーにする。
//!
//! 解釈は markdown-rs に任せる。Web 版の remark と同じ形の構文木(mdast)を返すので、挙動を揃えやすい。
//! その上に Koyori の規則を載せる: 1 つの改行もそのまま改行、文中の `KEY-N`、`<@利用者ID>`。

use std::collections::HashMap;

use markdown::mdast::{AlignKind, Blockquote, Node, Paragraph};
use markdown::ParseOptions;

use crate::document::{
    AlertKind, Align, Block, Document, DriveMedia, Inline, Link, ListItem, MediaKind, MentionStatus,
};
use crate::embed;
use crate::refs::{self, Piece};

/// メンションの対応表の 1 件(API の `MentionedUser`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MentionedUser {
    pub status: MentionStatus,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    /// 本文の `<@利用者ID>` から引く表示情報。キーは小文字の UUID
    pub mentions: HashMap<String, MentionedUser>,
}

pub fn parse(source: &str, options: &Options) -> Document {
    // GFM の構文だけを使う限り、解釈は失敗しない。失敗したら本文をそのまま 1 段落で出す
    let Ok(root) = markdown::to_mdast(source, &ParseOptions::gfm()) else {
        return Document {
            blocks: vec![Block::Paragraph {
                content: vec![plain(source, Style::default(), None)],
            }],
        };
    };
    let mut definitions = HashMap::new();
    collect_definitions(&root, &mut definitions);
    let cx = Context {
        source,
        options,
        definitions,
    };
    Document {
        blocks: cx.blocks(
            root.children().map(Vec::as_slice).unwrap_or_default(),
            Place::default(),
        ),
    }
}

/// `[id]: url` の定義を先に集める(参照形式のリンクを引くため)
fn collect_definitions(node: &Node, out: &mut HashMap<String, String>) {
    if let Node::Definition(definition) = node {
        out.entry(definition.identifier.clone())
            .or_insert_with(|| definition.url.clone());
    }
    for child in node.children().into_iter().flatten() {
        collect_definitions(child, out);
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Style {
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
}

fn plain(text: &str, style: Style, link: Option<&Link>) -> Inline {
    Inline::Text {
        text: text.to_string(),
        bold: style.bold,
        italic: style.italic,
        strike: style.strike,
        code: style.code,
        link: link.cloned(),
    }
}

/// ブロックが置かれている場所。alerts と埋め込みは、場所によって変換しない
#[derive(Debug, Clone, Copy, Default)]
struct Place {
    /// 引用(alerts を含む)の内側。ここでは alerts にしない(入れ子は認めない)
    in_quote: bool,
    /// リストの項目の直下。先頭の段落は埋め込みにしない
    in_list_item: bool,
}

struct Context<'a> {
    source: &'a str,
    options: &'a Options,
    definitions: HashMap<String, String>,
}

impl Context<'_> {
    fn blocks(&self, nodes: &[Node], place: Place) -> Vec<Block> {
        nodes
            .iter()
            .enumerate()
            .filter_map(|(index, node)| self.block(node, place, index))
            .collect()
    }

    fn block(&self, node: &Node, place: Place, index: usize) -> Option<Block> {
        let inside = Place {
            in_list_item: false,
            ..place
        };
        Some(match node {
            Node::Paragraph(n) => match self.embed(n, place, index) {
                Some(embed) => embed,
                None => Block::Paragraph {
                    content: self.inlines(&n.children),
                },
            },
            Node::Heading(n) => Block::Heading {
                level: n.depth,
                content: self.inlines(&n.children),
            },
            Node::Code(n) => Block::Code {
                lang: n
                    .lang
                    .as_deref()
                    .and_then(|lang| lang.split_whitespace().next())
                    .map(str::to_string),
                code: n.value.clone(),
            },
            Node::Blockquote(n) => match (!place.in_quote).then(|| self.alert(n)).flatten() {
                Some(alert) => alert,
                None => Block::Quote {
                    blocks: self.blocks(
                        &n.children,
                        Place {
                            in_quote: true,
                            in_list_item: false,
                        },
                    ),
                },
            },
            Node::List(n) => Block::List {
                ordered: n.ordered,
                start: n.start,
                items: n
                    .children
                    .iter()
                    .filter_map(|item| self.list_item(item, inside))
                    .collect(),
            },
            Node::Table(n) => {
                let mut rows = n.children.iter().map(|row| self.table_row(row));
                Block::Table {
                    align: n.align.iter().map(align).collect(),
                    head: rows.next().unwrap_or_default(),
                    rows: rows.collect(),
                }
            }
            Node::ThematicBreak(_) => Block::Rule,
            // HTML は解釈せず、書かれたとおりの文字で出す
            Node::Html(n) => Block::Paragraph {
                content: vec![plain(&n.value, Style::default(), None)],
            },
            // 定義そのものは表示しない。脚注などの未対応のものは、中身があればそれを出す
            Node::Definition(_) => return None,
            other => {
                let blocks = self.blocks(
                    other.children().map(Vec::as_slice).unwrap_or_default(),
                    inside,
                );
                match blocks.len() {
                    0 => return None,
                    1 => blocks.into_iter().next()?,
                    _ => Block::Quote { blocks },
                }
            }
        })
    }

    /// 埋め込める URL だけの段落なら、埋め込みにする。規則は Web の remark-kfm-embed と同じ:
    /// 素の URL か `<URL>` だけの段落が対象。`[文字](URL)` と、リストの項目の先頭の段落はリンクのまま
    fn embed(&self, paragraph: &Paragraph, place: Place, index: usize) -> Option<Block> {
        if place.in_list_item && index == 0 {
            return None;
        }
        let [Node::Link(link)] = paragraph.children.as_slice() else {
            return None;
        };
        let [Node::Text(text)] = link.children.as_slice() else {
            return None;
        };
        if text.value != link.url {
            return None;
        }
        // `[URL](URL)` は文字が URL と同じでも、書き手が選んだリンク
        let start = link.position.as_ref()?.start.offset;
        if self.source.as_bytes().get(start) == Some(&b'[') {
            return None;
        }
        let provider = embed::provider(&link.url)?;
        Some(Block::Embed {
            provider,
            url: link.url.clone(),
        })
    }

    /// GitHub の alerts。規則は Web の remark-koyori-alerts と同じ:
    /// 引用の最初の行が `[!NOTE]` などの印だけのとき。同じ行に文字が続けば普通の引用のまま
    fn alert(&self, quote: &Blockquote) -> Option<Block> {
        let Some(Node::Paragraph(first)) = quote.children.first() else {
            return None;
        };
        let Some(Node::Text(lead)) = first.children.first() else {
            return None;
        };
        let (marker_line, after_marker) = match lead.value.split_once('\n') {
            Some((line, rest)) => (line, Some(rest)),
            None => (lead.value.as_str(), None),
        };
        let kind = alert_marker(marker_line)?;
        // 印と同じ行に強調などが続くなら変換しない。行末の空白 2 つ(強制改行)は、印だけの行として扱う
        if after_marker.is_none()
            && first
                .children
                .get(1)
                .is_some_and(|next| !matches!(next, Node::Break(_)))
        {
            return None;
        }
        // `\[!NOTE]` は印ではない。解釈のあとでは区別できないので、元の本文のその行を確かめる。
        // 文字のノードの位置は `\` のあとから始まることがあるので、段落の先頭から見る(先頭の子がこの文字なので同じ行になる)
        let offset = first.position.as_ref()?.start.offset;
        let source_line = self.source.get(offset..)?.split('\n').next()?;
        alert_marker(source_line)?;

        // 印(と、続く強制改行)を除いた残りが本文
        let mut content = Vec::new();
        let rest = match after_marker {
            Some(text) => {
                self.text_with_references(text, Style::default(), &mut content);
                &first.children[1..]
            }
            None => match first.children.get(1) {
                Some(Node::Break(_)) => &first.children[2..],
                _ => &first.children[1..],
            },
        };
        for node in rest {
            self.inline(node, Style::default(), None, &mut content);
        }
        let inside = Place {
            in_quote: true,
            in_list_item: false,
        };
        let mut blocks = Vec::new();
        if !content.is_empty() {
            blocks.push(Block::Paragraph { content });
        }
        blocks.extend(self.blocks(&quote.children[1..], inside));
        Some(Block::Alert { kind, blocks })
    }

    fn list_item(&self, node: &Node, place: Place) -> Option<ListItem> {
        let Node::ListItem(item) = node else {
            return None;
        };
        let check_offset = item
            .checked
            .and(item.position.as_ref())
            .and_then(|position| {
                // 項目の先頭からその行の終わりまでで、最初の `[` の次の 1 文字がチェックの印
                let head = &self.source[position.start.offset..position.end.offset];
                let line = head.lines().next().unwrap_or(head);
                line.find('[').map(|at| position.start.offset + at + 1)
            });
        let blocks = self.blocks(
            &item.children,
            Place {
                in_list_item: true,
                ..place
            },
        );
        Some(ListItem {
            checked: item.checked,
            check_offset,
            blocks,
        })
    }

    fn table_row(&self, node: &Node) -> Vec<Vec<Inline>> {
        let cells = node.children().map(Vec::as_slice).unwrap_or_default();
        cells
            .iter()
            .map(|cell| self.inlines(cell.children().map(Vec::as_slice).unwrap_or_default()))
            .collect()
    }

    fn inlines(&self, nodes: &[Node]) -> Vec<Inline> {
        let mut out = Vec::new();
        for node in nodes {
            self.inline(node, Style::default(), None, &mut out);
        }
        out
    }

    fn inline(&self, node: &Node, style: Style, link: Option<&Link>, out: &mut Vec<Inline>) {
        let children = |style: Style, link: Option<&Link>, out: &mut Vec<Inline>| {
            for child in node.children().into_iter().flatten() {
                self.inline(child, style, link, out);
            }
        };
        match node {
            // リンクの中の文字は、参照を探さずそのまま出す
            Node::Text(n) if link.is_some() => push_text(out, &n.value, style, link),
            Node::Text(n) => self.text_with_references(&n.value, style, out),
            Node::Break(_) => push_text(out, "\n", style, link),
            Node::InlineCode(n) => push_text(
                out,
                &n.value,
                Style {
                    code: true,
                    ..style
                },
                link,
            ),
            Node::Emphasis(_) => children(
                Style {
                    italic: true,
                    ..style
                },
                link,
                out,
            ),
            Node::Strong(_) => children(
                Style {
                    bold: true,
                    ..style
                },
                link,
                out,
            ),
            Node::Delete(_) => children(
                Style {
                    strike: true,
                    ..style
                },
                link,
                out,
            ),
            Node::Link(n) => children(style, Some(&link_to(&n.url)), out),
            Node::LinkReference(n) => match self.definitions.get(&n.identifier) {
                Some(url) => children(style, Some(&link_to(url)), out),
                None => children(style, link, out),
            },
            Node::Image(n) => out.push(image(&n.url, &n.alt)),
            Node::ImageReference(n) => match self.definitions.get(&n.identifier) {
                Some(url) => out.push(image(url, &n.alt)),
                None => push_text(out, &n.alt, style, link),
            },
            Node::Html(n) => push_text(out, &n.value, style, link),
            Node::FootnoteReference(n) => {
                push_text(out, &format!("[^{}]", n.identifier), style, link)
            }
            _ => children(style, link, out),
        }
    }

    /// リンクやコードの外の文字。`KEY-N` をタスクへのリンクに、`<@利用者ID>` をメンションにする
    fn text_with_references(&self, text: &str, style: Style, out: &mut Vec<Inline>) {
        for piece in refs::split(text) {
            match piece {
                Piece::Plain(text) => push_text(out, text, style, None),
                Piece::Task { key, number, text } => {
                    let link = Link::Task {
                        key: key.to_string(),
                        number: number.to_string(),
                    };
                    push_text(out, text, style, Some(&link));
                }
                Piece::Mention { user_id } => {
                    let user_id = user_id.to_ascii_lowercase();
                    let known = self.options.mentions.get(&user_id);
                    out.push(Inline::Mention {
                        status: known.map_or(MentionStatus::Unknown, |user| user.status),
                        name: known.and_then(|user| user.name.clone()),
                        user_id,
                    });
                }
            }
        }
    }
}

/// 文字を足す。直前と装飾もリンクも同じなら、1 つにまとめる
fn push_text(out: &mut Vec<Inline>, text: &str, style: Style, link: Option<&Link>) {
    if text.is_empty() {
        return;
    }
    if let Some(Inline::Text {
        text: last,
        bold,
        italic,
        strike,
        code,
        link: last_link,
    }) = out.last_mut()
    {
        let same = Style {
            bold: *bold,
            italic: *italic,
            strike: *strike,
            code: *code,
        } == style
            && last_link.as_ref() == link;
        if same {
            last.push_str(text);
            return;
        }
    }
    out.push(plain(text, style, link));
}

/// 印だけの行(`^\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\][ \t]*$`、大文字小文字は問わない)
fn alert_marker(line: &str) -> Option<AlertKind> {
    let name = line
        .trim_end_matches([' ', '\t'])
        .strip_prefix("[!")?
        .strip_suffix(']')?;
    [
        ("NOTE", AlertKind::Note),
        ("TIP", AlertKind::Tip),
        ("IMPORTANT", AlertKind::Important),
        ("WARNING", AlertKind::Warning),
        ("CAUTION", AlertKind::Caution),
    ]
    .into_iter()
    .find_map(|(word, kind)| name.eq_ignore_ascii_case(word).then_some(kind))
}

/// Drive のファイルの URL(`/v1/drive/files/{UUID}/content` に完全一致。大文字小文字は問わない)なら、その ID。
/// 後ろにパスやクエリが付いたもの、絶対 URL は対象にしない(Web の rehype-kfm-drive-url と同じ)
fn drive_file_id(url: &str) -> Option<String> {
    const PREFIX: &str = "/v1/drive/files/";
    const SUFFIX: &str = "/content";
    const UUID_LEN: usize = 36;
    if url.len() != PREFIX.len() + UUID_LEN + SUFFIX.len() || !url.is_ascii() {
        return None;
    }
    let (prefix, rest) = url.split_at(PREFIX.len());
    let (id, suffix) = rest.split_at(UUID_LEN);
    let is_uuid = id.bytes().enumerate().all(|(i, b)| {
        if matches!(i, 8 | 13 | 18 | 23) {
            b == b'-'
        } else {
            b.is_ascii_hexdigit()
        }
    });
    (prefix.eq_ignore_ascii_case(PREFIX) && suffix.eq_ignore_ascii_case(SUFFIX) && is_uuid)
        .then(|| id.to_ascii_lowercase())
}

fn link_to(url: &str) -> Link {
    match drive_file_id(url) {
        Some(file_id) => Link::DriveFile { file_id },
        None => Link::Url {
            url: url.to_string(),
        },
    }
}

/// 画像。Drive のファイルなら、名前(alt)の拡張子で動画・音声を描き分けられるようにする
fn image(url: &str, alt: &str) -> Inline {
    let drive = drive_file_id(url).map(|file_id| {
        let extension = alt
            .rsplit_once('.')
            .map(|(_, extension)| extension.to_ascii_lowercase());
        let kind = match extension.as_deref() {
            Some("mp4" | "mov" | "webm" | "m4v") => MediaKind::Video,
            Some("mp3" | "wav" | "m4a" | "ogg" | "caf" | "aac") => MediaKind::Audio,
            _ => MediaKind::Image,
        };
        DriveMedia { file_id, kind }
    });
    Inline::Image {
        url: url.to_string(),
        alt: alt.to_string(),
        drive,
    }
}

fn align(kind: &AlignKind) -> Align {
    match kind {
        AlignKind::Left => Align::Left,
        AlignKind::Right => Align::Right,
        AlignKind::Center => Align::Center,
        AlignKind::None => Align::None,
    }
}
