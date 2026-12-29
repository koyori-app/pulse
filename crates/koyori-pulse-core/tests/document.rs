//! 本文から文書ツリーへ。Koyori の規則が、コードやリンクの内側を避けて当たることを確かめる。

use std::collections::HashMap;

use koyori_pulse_core::{
    parse, AlertKind, Align, Block, Document, DriveMedia, EmbedProvider, Inline, Link, MediaKind,
    MentionStatus, MentionedUser, Options,
};

fn doc(source: &str) -> Document {
    parse(source, &Options::default())
}

fn text(value: &str) -> Inline {
    Inline::Text {
        text: value.into(),
        bold: false,
        italic: false,
        strike: false,
        code: false,
        link: None,
    }
}

fn task(key: &str, number: &str) -> Inline {
    Inline::Text {
        text: format!("{key}-{number}"),
        bold: false,
        italic: false,
        strike: false,
        code: false,
        link: Some(Link::Task {
            key: key.into(),
            number: number.into(),
        }),
    }
}

fn paragraph(source: &str) -> Vec<Inline> {
    match doc(source).blocks.as_slice() {
        [Block::Paragraph { content }] => content.clone(),
        other => panic!("expected one paragraph, got {other:?}"),
    }
}

#[test]
fn single_newline_stays_a_line_break() {
    assert_eq!(paragraph("一行目\n二行目"), [text("一行目\n二行目")]);
}

#[test]
fn nested_emphasis_becomes_flat_styled_runs() {
    let Inline::Text {
        bold,
        italic,
        strike,
        ..
    } = paragraph("**太字と*斜体*** ~~消す~~")[1].clone()
    else {
        panic!()
    };
    assert!(bold && italic && !strike);
    let Inline::Text {
        text, strike, bold, ..
    } = paragraph("**太字と*斜体*** ~~消す~~")[3].clone()
    else {
        panic!()
    };
    assert_eq!(text, "消す");
    assert!(strike && !bold);
}

#[test]
fn task_key_in_prose_links_to_the_task() {
    assert_eq!(
        paragraph("ENG-42 を見て"),
        [task("ENG", "42"), text(" を見て")]
    );
}

#[test]
fn task_key_inside_code_and_links_is_left_alone() {
    let inlines =
        paragraph("`ENG-1` と [ENG-2 の件](https://example.com) と <https://example.com/ENG-3>");
    let tasks = inlines
        .iter()
        .filter(|i| {
            matches!(
                i,
                Inline::Text {
                    link: Some(Link::Task { .. }),
                    ..
                }
            )
        })
        .count();
    assert_eq!(tasks, 0);
    assert_eq!(
        doc("```\nENG-4\n```").blocks,
        [Block::Code {
            lang: None,
            code: "ENG-4".into()
        }]
    );
}

#[test]
fn mention_carries_what_the_api_said_about_the_user() {
    let id = "0123abcd-0123-4abc-8def-0123456789ab";
    let mut mentions = HashMap::new();
    mentions.insert(
        id.to_string(),
        MentionedUser {
            status: MentionStatus::Member,
            name: Some("aoi".into()),
        },
    );
    let document = parse(
        &format!("<@{}> さん", id.to_uppercase()),
        &Options { mentions },
    );
    let Block::Paragraph { content } = &document.blocks[0] else {
        panic!()
    };
    assert_eq!(
        content[..],
        [
            Inline::Mention {
                user_id: id.into(),
                status: MentionStatus::Member,
                name: Some("aoi".into())
            },
            text(" さん")
        ]
    );
}

#[test]
fn mention_of_an_unlisted_user_is_unknown() {
    let inlines = paragraph("<@0123abcd-0123-4abc-8def-0123456789ab>");
    assert!(matches!(
        inlines[..],
        [Inline::Mention {
            status: MentionStatus::Unknown,
            name: None,
            ..
        }]
    ));
}

#[test]
fn checklist_items_point_at_the_character_to_rewrite() {
    let source = "- [ ] 買う\n- [x] 送る\n- ただの項目";
    let Block::List {
        ordered: false,
        items,
        ..
    } = &doc(source).blocks[0]
    else {
        panic!()
    };
    assert_eq!(
        items.iter().map(|i| i.checked).collect::<Vec<_>>(),
        [Some(false), Some(true), None]
    );
    assert_eq!(items[2].check_offset, None);
    for (item, mark) in items.iter().zip([" ", "x"]) {
        let at = item.check_offset.unwrap();
        assert_eq!(&source[at..at + 1], mark);
    }
}

#[test]
fn table_keeps_alignment_head_and_rows() {
    let Block::Table { align, head, rows } =
        &doc("| 名前 | 件数 |\n| :-- | --: |\n| ENG-1 | 3 |").blocks[0]
    else {
        panic!()
    };
    assert_eq!(align[..], [Align::Left, Align::Right]);
    assert_eq!(head[..], [vec![text("名前")], vec![text("件数")]]);
    assert_eq!(rows[..], [vec![vec![task("ENG", "1")], vec![text("3")]]]);
}

#[test]
fn blocks_keep_their_kind() {
    let blocks =
        doc("# 見出し\n\n> 引用\n\n1. 一\n2. 二\n\n---\n\n```mermaid\ngraph TD\n```").blocks;
    assert!(matches!(blocks[0], Block::Heading { level: 1, .. }));
    assert!(matches!(blocks[1], Block::Quote { .. }));
    assert!(matches!(
        blocks[2],
        Block::List {
            ordered: true,
            start: Some(1),
            ..
        }
    ));
    assert_eq!(blocks[3], Block::Rule);
    // mermaid は、いまはコードとして渡す
    assert_eq!(
        blocks[4],
        Block::Code {
            lang: Some("mermaid".into()),
            code: "graph TD".into()
        }
    );
}

#[test]
fn reference_links_resolve_and_definitions_are_not_shown() {
    let document = doc("[資料][doc]\n\n[doc]: https://example.com/doc");
    assert_eq!(document.blocks.len(), 1);
    let Block::Paragraph { content } = &document.blocks[0] else {
        panic!()
    };
    assert!(
        matches!(&content[0], Inline::Text { link: Some(Link::Url { url }), .. } if url == "https://example.com/doc")
    );
}

// ---- alerts(Web の remark-koyori-alerts と同じ境目)

fn body(text_value: &str) -> Vec<Block> {
    vec![Block::Paragraph {
        content: vec![text(text_value)],
    }]
}

#[test]
fn quote_that_starts_with_a_marker_line_becomes_an_alert() {
    assert_eq!(
        doc("> [!NOTE]\n> 本文").blocks,
        [Block::Alert {
            kind: AlertKind::Note,
            blocks: body("本文")
        }]
    );
    assert_eq!(
        doc("> [!warning]\n> 本文").blocks,
        [Block::Alert {
            kind: AlertKind::Warning,
            blocks: body("本文")
        }]
    );
}

#[test]
fn marker_followed_by_a_hard_break_still_counts_as_alone() {
    assert_eq!(
        doc("> [!TIP]  \n> 本文").blocks,
        [Block::Alert {
            kind: AlertKind::Tip,
            blocks: body("本文")
        }]
    );
}

#[test]
fn marker_only_alert_has_no_body() {
    assert_eq!(
        doc("> [!CAUTION]").blocks,
        [Block::Alert {
            kind: AlertKind::Caution,
            blocks: vec![]
        }]
    );
}

#[test]
fn these_stay_ordinary_quotes() {
    for source in [
        "> [!NOTE] 続き",
        "> [!NOTE] **強調**",
        "> [!HINT]\n> 本文",
        "> \\[!NOTE]\n> 本文",
        "> 本文\n> [!NOTE]",
    ] {
        assert!(
            matches!(doc(source).blocks[..], [Block::Quote { .. }]),
            "{source}"
        );
    }
}

#[test]
fn alerts_do_not_nest_in_either_direction() {
    // 素の引用の内側
    let Block::Quote { blocks } = &doc("> > [!NOTE]\n> > 本文").blocks[0] else {
        panic!()
    };
    assert!(matches!(blocks[..], [Block::Quote { .. }]));
    // alert の内側
    let Block::Alert {
        kind: AlertKind::Important,
        blocks,
    } = &doc("> [!IMPORTANT]\n> 外\n>\n> > [!NOTE]\n> > 内").blocks[0]
    else {
        panic!()
    };
    assert!(matches!(
        blocks[..],
        [Block::Paragraph { .. }, Block::Quote { .. }]
    ));
}

#[test]
fn alert_inside_a_list_item_is_still_an_alert() {
    let Block::List { items, .. } = &doc("- > [!NOTE]\n  > 本文").blocks[0] else {
        panic!()
    };
    assert!(matches!(
        items[0].blocks[..],
        [Block::Alert {
            kind: AlertKind::Note,
            ..
        }]
    ));
}

// ---- 埋め込み(Web の remark-kfm-embed と同じ境目)

const VIDEO: &str = "https://youtu.be/dQw4w9WgXcQ";

#[test]
fn paragraph_that_is_only_an_embeddable_url_becomes_an_embed() {
    let embed = Block::Embed {
        provider: EmbedProvider::Youtube,
        url: VIDEO.into(),
    };
    assert_eq!(doc(VIDEO).blocks, std::slice::from_ref(&embed));
    assert_eq!(doc(&format!("<{VIDEO}>")).blocks, [embed]);
}

#[test]
fn these_stay_links() {
    for source in [
        format!("[{VIDEO}]({VIDEO})"),
        format!("見て {VIDEO}"),
        format!("[動画]({VIDEO})"),
        "https://example.com/".to_string(),
    ] {
        assert!(
            matches!(doc(&source).blocks[..], [Block::Paragraph { .. }]),
            "{source}"
        );
    }
}

#[test]
fn first_paragraph_of_a_list_item_is_not_embedded_but_later_ones_are() {
    let Block::List { items, .. } = &doc(&format!("- {VIDEO}\n\n  {VIDEO}")).blocks[0] else {
        panic!()
    };
    assert!(matches!(
        items[0].blocks[..],
        [Block::Paragraph { .. }, Block::Embed { .. }]
    ));
}

// ---- Drive の URL(Web の rehype-kfm-drive-url と同じ境目)

const FILE: &str = "0123ABCD-0123-4abc-8def-0123456789ab";

#[test]
fn link_to_a_drive_file_carries_the_file_id() {
    let inlines = paragraph(&format!("[設計書.pdf](/v1/drive/files/{FILE}/content)"));
    assert!(
        matches!(&inlines[0], Inline::Text { link: Some(Link::DriveFile { file_id }), .. } if *file_id == FILE.to_lowercase())
    );
}

#[test]
fn drive_image_tells_images_videos_and_audio_apart_by_name() {
    for (name, kind) in [
        ("図.png", MediaKind::Image),
        ("demo.MP4", MediaKind::Video),
        ("memo.m4a", MediaKind::Audio),
        ("名前なし", MediaKind::Image),
    ] {
        let inlines = paragraph(&format!("![{name}](/v1/drive/files/{FILE}/content)"));
        let expected = Some(DriveMedia {
            file_id: FILE.to_lowercase(),
            kind,
        });
        assert!(
            matches!(&inlines[0], Inline::Image { drive, .. } if *drive == expected),
            "{name}"
        );
    }
}

#[test]
fn only_an_exact_drive_path_counts() {
    for url in [
        format!("/v1/drive/files/{FILE}/content?download=1"),
        format!("/v1/drive/files/{FILE}/content/extra"),
        format!("https://task.koyori.app/v1/drive/files/{FILE}/content"),
        "/v1/drive/files/not-a-uuid/content".to_string(),
    ] {
        assert!(
            matches!(
                &paragraph(&format!("![a.png]({url})"))[0],
                Inline::Image { drive: None, .. }
            ),
            "{url}"
        );
        assert!(
            matches!(
                &paragraph(&format!("[a]({url})"))[0],
                Inline::Text {
                    link: Some(Link::Url { .. }),
                    ..
                }
            ),
            "{url}"
        );
    }
}
