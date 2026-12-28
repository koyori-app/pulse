# koyori-pulse 仕様書

Koyori の Markdown(KFM)を、ネイティブのクライアント向けに解釈する Rust のライブラリ。
本文を「表示用の文書ツリー」にして返し、各クライアントはそれを自分の UI 部品で描く。

## ねらいと範囲

- 対象は Android・iOS・desktop の 3 つ。どれも WebView を使わずに本文を描く。
- Web 版(remark / rehype)は対象にしない。Web 版はいまの実装のまま使い続け、その出力を **正解** として Pulse の挙動を合わせる。
- 解釈(本文 → 文書ツリー)を共有する。描画は共有しない。文書ツリーを、ブロックごとに各クライアントの部品へ 1 対 1 で写す。

arc が「計算は Rust、描画は単純な命令にして各クライアントへ」と分けているのと同じ分け方である。

## パッケージ構成

| パッケージ | 役割 | 状態 |
|---|---|---|
| `koyori-pulse-core` (crate) | 本文を解釈して文書ツリーを返す。確認用のコマンド `pulse` を含む | 実装済み(下の「解釈の規則」の範囲) |
| C から呼べる出口(FFI) | Android(.NET の P/Invoke)と iOS(Swift)から呼ぶための関数。`koyori-pulse-core` の中(`src/ffi.rs`) | 実装済み |
| Android の描画 | 文書ツリーを Android の部品に写す。置き場所は `koyori-app/task-android`(`Koyori/Markdown`) | 実装済み(タスクの説明とコメント) |
| iOS・desktop の描画 | 同上。desktop は Rust なので、クレートを直接使える | **未着手** |
| Wasm / npm の配布物 | Web 版は対象外なので作らない | 予定なし |

## ライセンス

MPL-2.0 OR GPL-2.0-or-later(デュアルライセンス。arc と同じ)。ライセンス全文は `LICENSE-MPL-2.0` / `LICENSE-GPL-2.0-or-later`。

## 入力

```rust
pub fn parse(source: &str, options: &Options) -> Document

pub struct Options {
    /// 本文の `<@利用者ID>` から引く表示情報。キーは小文字の UUID
    pub mentions: HashMap<String, MentionedUser>,
}

pub struct MentionedUser {
    pub status: MentionStatus,  // API の MentionedUser.status
    pub name: Option<String>,   // API の MentionedUser.name
}
```

- `source`: タスクの説明やコメントの本文(UTF-8)。
- `mentions`: task の API がタスク詳細やコメントの応答に付けて返す対応表(`mentions`)をそのまま渡す。

## API

### Rust

```rust
pub fn parse(source: &str, options: &Options) -> Document
pub fn to_json(document: &Document, pretty: bool) -> String
```

`parse` は失敗しない。解釈できなかったときは、本文をそのまま 1 つの段落にして返す。

### コマンド

```sh
pulse body.md      # ファイルから
pulse < body.md    # 標準入力から
```

文書ツリーを整形した JSON で標準出力に出す。メンションの対応表は渡せない(すべて `unknown` になる)。

### FFI

```c
char *pulse_parse(const uint8_t *source, size_t source_len,
                  const uint8_t *mentions_json, size_t mentions_len);
void pulse_free(char *json);
```

- `source`: 本文(UTF-8)。長さを別に渡すので、NUL 終端でなくてよい。
- `mentions_json`: メンションの対応表。API が返す `mentions` の JSON をそのまま渡す(`{"<利用者ID>": {"status": "member", "name": "aoi"}}`。ほかの項目は読み飛ばす)。無ければ null と 0。読めない JSON は、対応表が空のときと同じ扱いにする。
- 返り値: 文書ツリーの JSON(NUL 終端の UTF-8)。呼び出し側が `pulse_free` で返す。
- 本文が UTF-8 として読めないとき・内部で失敗したときは null を返す。クライアントは本文を素の文字で出す。

### Android 向けのビルド

```sh
cargo ndk -t x86_64 -t arm64-v8a -o <出力先> build --release -p koyori-pulse-core --lib
```

`<出力先>/<ABI>/libkoyori_pulse_core.so` ができる。Android 15 以降の端末に合わせて、16 KB のページに揃えて作る(`.cargo/config.toml`)。
task-android では `scripts/build-pulse.ps1` がこれを実行し、`Koyori/libs` に置く。

## 文書ツリー

### ブロック

| `type` | 項目 | 意味 |
|---|---|---|
| `paragraph` | `content` | 段落 |
| `heading` | `level`(1〜6)、`content` | 見出し |
| `code` | `lang`(無ければ `null`)、`code` | コードブロック。`lang` は情報文字列の最初の語 |
| `quote` | `blocks` | 引用。中はブロックの並び |
| `alert` | `kind`、`blocks` | GitHub の alerts。`kind` は `note` / `tip` / `important` / `warning` / `caution` |
| `embed` | `provider`、`url` | 埋め込める URL だけの段落。`provider` は `youtube` / `vimeo` / `x` / `figma` / `google_maps` / `spotify` / `codepen` |
| `list` | `ordered`、`start`、`items` | リスト。`start` は番号付きリストの最初の番号 |
| `table` | `align`、`head`、`rows` | 表。`head` は見出し行のセルの並び、`rows` は行の並び。セルは文中の要素の並び |
| `rule` | なし | 区切り線 |

リストの項目(`items` の要素):

| 項目 | 意味 |
|---|---|
| `checked` | チェックリストなら `true` / `false`。普通の項目は `null` |
| `check_offset` | チェックリストの `[ ]` の中の 1 文字の位置。普通の項目は `null` |
| `blocks` | 項目の中身。ブロックの並び |

`align` の値は `none` / `left` / `center` / `right`。

### 文中の要素

装飾は入れ子にしない。装飾の付いた文字の並びに平らにしてある(隣り合う文字は、装飾とリンクが同じなら 1 つにまとめる)。

| `type` | 項目 | 意味 |
|---|---|---|
| `text` | `text`、`bold`、`italic`、`strike`、`code`、`link` | 文字。改行は `text` の中の `\n` |
| `mention` | `user_id`、`status`、`name` | メンション |
| `image` | `url`、`alt`、`drive` | 画像。Drive のファイルなら `drive` に `file_id` と `kind`(`image` / `video` / `audio`)が入る |

`link` の値:

| `type` | 項目 | 意味 |
|---|---|---|
| `url` | `url` | 普通のリンク |
| `task` | `key`、`number` | 本文中の `KEY-N`。同じテナントのそのタスクを開く |
| `drive_file` | `file_id` | Drive のファイル |

`status` の値は `member`(プロジェクトのメンバー)/ `outside`(プロジェクトの外の人)/ `gone`(退会した人)/ `unknown`(対応表に無い ID)。

### JSON の形

- 種類は `type` に、小文字とアンダースコアで入る。
- `text` の `bold` / `italic` / `strike` / `code` は、`false` のとき項目ごと省く。`link`、`mention` の `name`、`image` の `drive` は、無いとき省く。
- それ以外の「無い」は `null` で出す(`lang`、`start`、`checked`、`check_offset`)。

```json
{
  "blocks": [
    {
      "type": "paragraph",
      "content": [
        { "type": "text", "text": "次のリリースで " },
        { "type": "text", "text": "利用者に見える", "bold": true },
        { "type": "text", "text": " 変更をまとめる。\n" },
        { "type": "text", "text": "TASK-131", "link": { "type": "task", "key": "TASK", "number": "131" } }
      ]
    },
    {
      "type": "list",
      "ordered": false,
      "start": null,
      "items": [
        { "checked": true, "check_offset": 111, "blocks": [ { "type": "paragraph", "content": [ { "type": "text", "text": "追加した機能" } ] } ] }
      ]
    }
  ]
}
```

## 解釈の規則

### 土台

[markdown-rs](https://github.com/wooorm/markdown-rs) の GFM の設定で読む。Web 版の remark と同じ形の構文木(mdast)を返すので、挙動を揃えやすい。
CommonMark に加えて、表・チェックリスト・取り消し線・URL の自動リンク・脚注が有効になる。

### Koyori の規則

| 規則 | 内容 | 合わせた先 |
|---|---|---|
| 改行 | 段落の中の 1 つの改行を、そのまま改行にする | Web の `remark-breaks` |
| タスクへの参照 | 文中の `KEY-N` を `task` のリンクにする | Web の remark-kfm-task-ref、iOS の `renderReferences` |
| メンション | 文中の `<@利用者ID>` を `mention` にする | backend の `payload::mentions`、iOS の `renderReferences` |

タスクへの参照の形(正規表現で書くと):

```
(?<![A-Za-z0-9_/-])([A-Z][A-Z0-9]{1,9})-([0-9]+)(?![A-Za-z0-9_-])
```

- キーは大文字で始まる 2〜10 文字(大文字と数字)。
- 直前が英数字・`_`・`/`・`-` のとき、直後が英数字・`_`・`-` のときは拾わない(単語の途中、パス、ハイフンつなぎを避ける)。
- 前後が日本語の文字なら拾う(`ENG-42を直す` の `ENG-42`)。

メンションの形は `<@` + ハイフン付きの UUID(36 文字)+ `>`。UUID は小文字にそろえて対応表を引く。

タスクへの参照とメンションは、**コード(ブロックと文中)とリンクの内側では探さない**。

### alerts

Web の `remark-koyori-alerts` と同じ(GitHub の alerts と同じ境目)。

- 引用の最初の行が、印だけのとき。印は `[!NOTE]` / `[!TIP]` / `[!IMPORTANT]` / `[!WARNING]` / `[!CAUTION]` の 5 つで、大文字小文字は問わない。
- 印と同じ行に文字や強調が続くときは、普通の引用のまま。行末の空白 2 つ(強制改行)は、印だけの行として扱う。
- 5 つ以外(`[!HINT]` など)と、エスケープした `\[!NOTE]` は、普通の引用のまま。
- 入れ子にしない。引用の内側の印も、alert の内側の印も、alert にしない。リストの項目の中の引用は alert になる。
- 印(と、続く強制改行)は本文から除く。見出しの文字(Web 版は Note / Tip / Important / Warning / Caution)とアイコン・色は、クライアントが `kind` から決める。

### 埋め込み

Web の `remark-kfm-embed` と同じ。

- 段落が、埋め込める URL **だけ** のとき(素の URL と `<URL>`)。`[文字](URL)` は、文字が URL と同じでもリンクのまま。文中の URL もリンクのまま。
- リストの項目の先頭の段落は、リンクのまま。
- 埋め込める URL かどうかの判定は、Web の `parseEmbed` と同じ(YouTube・Vimeo・X・Figma・Google マップ・Spotify・CodePen)。

Web 版はここから iframe を組むが、ネイティブのクライアントは iframe を持たない。Pulse は判定だけを行い、どのサービスかと URL を返す。クライアントはサービス名の付いたカードとして描き、押すとそのアプリかブラウザで開く。

### Drive の URL

Web の `rehype-kfm-drive-url` と同じ。

- リンクと画像の URL が `/v1/drive/files/{UUID}/content` に **完全一致** するとき(大文字小文字は問わない)。後ろにパスやクエリが付いたもの、絶対 URL は対象にしない。
- リンクは `drive_file` になる。画像は `drive` が付き、名前(`alt`)の拡張子で種類が決まる: `mp4` / `mov` / `webm` / `m4v` は動画、`mp3` / `wav` / `m4a` / `ogg` / `caf` / `aac` は音声、それ以外は画像。
- Web 版は描画時に `/api` を足すが、それは Web の中継の都合である。ネイティブのクライアントは、自分の API の場所から `file_id` で取りに行く。

### そのほかの扱い

| 書き方 | 扱い |
|---|---|
| 参照形式のリンク・画像(`[文字][id]`) | 定義(`[id]: url`)を引いて、普通のリンク・画像にする。定義そのものは表示しない |
| HTML | 解釈しない。書かれたとおりの文字で出す(Web の `remark-kfm-raw-html` と同じ) |
| 脚注の参照 | `[^id]` という文字で出す(脚注の本体は、中身をそのままブロックとして出す) |
| `mermaid` のコード | `lang` が `mermaid` の `code` として出す(図にはしない) |

### 既知の差

- タスクへの参照の「直前の文字」は、同じ装飾の文字の中だけで見る。`**A**BC-1` のように装飾の境目をまたぐ場合、Web 版・iOS 版と結果が違いうる。
- markdown-rs と remark の細かい挙動の一致は、まだ突き合わせていない。見つかっている違いが 1 つある: エスケープした文字(`\[`)で始まる文字のノードの位置が、remark では `\` から、markdown-rs ではそのあとから始まる。alerts の印の確認は、段落の先頭から見ることでこの違いを避けている。

## クライアントの受け持ち

| こと | やること |
|---|---|
| メンションの表示 | `member` と `outside` で `name` があれば `@名前`(メンバーは太字)。`name` が無い・`gone`・`unknown` のときは、伏せた文言を各クライアントの言葉で出す |
| タスクへのリンク | `key` と `number` から、同じテナントのタスクを開く |
| チェックの切り替え | 本文の `check_offset` の位置の 1 文字を、`x` か空白に書き換えて保存する |
| 画像・コードの色分け | 各クライアントで読み込み・描画する(色分けは将来 Pulse 側に寄せる) |

`check_offset` は **UTF-8 のバイト位置** である。文字列を UTF-16 で持つクライアント(.NET、Swift の一部の API)は、位置を換算するか、本文を UTF-8 のバイト列として書き換える。

## Web 版の拡張との対応

Web 版(`koyori-app/task` の `apps/frontend/src/lib`)にある拡張と、Pulse の状態。

| Web 版 | 内容 | Pulse |
|---|---|---|
| `remark-gfm` | GFM | 対応 |
| `remark-breaks` | 1 つの改行をそのまま改行 | 対応 |
| remark-kfm-task-ref | `KEY-N` | 対応 |
| `remark-kfm-mention` | メンション | 対応 |
| `rehype-kfm-task-offset` | チェックリストの位置 | 対応(`check_offset`) |
| `remark-kfm-raw-html` | 生の HTML を解釈せず、書かれたとおりの字で出す | 対応(同じ扱い) |
| `remark-koyori-alerts` | GitHub の alerts(`> [!NOTE]` など 5 種)を囲みにする | 対応(`alert`) |
| `rehype-starry-night`、`rehype-kfm-code` | コードの色分けと表示 | 未対応(`code` として渡すだけ) |
| `remark-kfm-embed` | 埋め込める URL(YouTube・X など)だけの段落を、埋め込みにする | 対応(判定のみ。`embed` として渡し、クライアントはカードで描く) |
| `remark-kfm-permalink` | GitHub・Forgejo・GitLab のパーマリンクだけの段落を、コードの抜粋にする | 未対応(普通のリンクになる)。抜粋をバックエンドから取る仕組みが要る |
| `rehype-kfm-drive-url` | 本文の Drive の URL(`/v1/drive/files/{id}/content`)を、読める URL に替えて描く | 対応(`drive_file` と `image` の `drive`) |
| `rehype-kfm-link-favicon` | リンクの favicon | 未対応(クライアント側の表示の話) |
| `remark-kfm-mermaid` | mermaid の図 | 未対応(コードとして渡す) |

## テスト

```sh
cargo test
```

- `src/refs.rs`: タスクへの参照とメンションの検出(境目の文字、キーの長さ、UUID の形)。
- `src/ffi.rs`: C の出口(JSON が返ること、API の形の対応表を読めること、読めない入力の扱い)。
- `src/embed.rs`: 埋め込める URL の判定(7 つのサービスの通る形と、似ているが通らない形)。
- `tests/document.rs`: 本文から文書ツリーへ(改行、装飾の平ら化、コードとリンクの内側を避けること、メンションの対応表、チェックリストの位置、表、ブロックの種類、参照形式のリンク、alerts の境目、埋め込みの境目、Drive の URL の境目)。

期待値はこのリポジトリで書いたものである。Web 版の出力と突き合わせる検査は、まだ無い。

## 既知の未実装・将来課題

### P1

- 共有ライブラリの配り方。いまは task-android の手元でビルドして置いている(リポジトリには入れていない)。リリースの成果物にするか、パッケージにするかを決める。
- 実機(arm64)での確認。エミュレーター(x86_64)でしか動かしていない。
- task-android の画像の表示(いまは代わりの文字をリンクにして出している)。

### P2

- Web 版の出力を正解にした検査(同じ入力を Web 版と Pulse に通し、結果を比べる)。
- コードの色分け(色の付いた文字の並びとして渡す)。
- パーマリンク(「段落がその URL だけ」のときに、専用のブロックとして渡す。抜粋はクライアントがバックエンドから取る)。
- task-android の Drive のファイルの表示(いまは押しても開かない。画像・動画・音声は代わりの文字で出る)。
- iOS・desktop への組み込み。

### P3

- mermaid。JavaScript とブラウザの描画に依存するので、Pulse では解決しない。サーバーで画像にするか、ネイティブでは図を出さないかを決める。
