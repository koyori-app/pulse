//! 埋め込める URL かどうかを判定する。規則は Web の `remark-kfm-embed/_parse.ts`(`parseEmbed`)と同じ。
//!
//! Web 版はここから iframe の src を組むが、ネイティブのクライアントは iframe を持たない。
//! そこで判定だけを移し、どのサービスかを返す。クライアントはサービス名の付いたカードとして描く。

use serde::Serialize;
use url::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EmbedProvider {
    Youtube,
    Vimeo,
    X,
    Figma,
    GoogleMaps,
    Spotify,
    Codepen,
}

/// 埋め込める URL なら、そのサービス
pub fn provider(href: &str) -> Option<EmbedProvider> {
    let url = Url::parse(href).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    if !url.username().is_empty() || url.password().is_some() || url.port().is_some() {
        return None;
    }
    let host = url.host_str()?.to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let segments: Vec<String> = url
        .path()
        .split('/')
        .filter(|s| !s.is_empty())
        .map(decode_segment)
        .collect::<Option<_>>()?;
    let segment = |i: usize| segments.get(i).map(String::as_str);

    // Web 版と同じ順に試す
    let figma = host == "figma.com"
        && matches!(
            segment(0),
            Some("file" | "design" | "proto" | "board" | "slides")
        )
        && segment(1).is_some();
    let checks = [
        (youtube(&url, host, &segments), EmbedProvider::Youtube),
        (vimeo(host, &segments), EmbedProvider::Vimeo),
        (x(host, &segments), EmbedProvider::X),
        (figma, EmbedProvider::Figma),
        (
            google_maps(&url, host, &segments),
            EmbedProvider::GoogleMaps,
        ),
        (spotify(host, &segments), EmbedProvider::Spotify),
        (codepen(host, &segments), EmbedProvider::Codepen),
    ];
    checks
        .into_iter()
        .find_map(|(matched, provider)| matched.then_some(provider))
}

/// JS の `\w`(ASCII の英数字と `_`)
fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn all(text: &str, test: impl Fn(char) -> bool) -> bool {
    !text.is_empty() && text.chars().all(test)
}

/// クエリの最初の値(JS の `searchParams.get`)。キーが無ければ `None`、値が空なら `Some("")`
fn query(url: &Url, key: &str) -> Option<String> {
    url.query_pairs()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.into_owned())
}

fn youtube(url: &Url, host: &str, segments: &[String]) -> bool {
    let first = segments.first().map(String::as_str);
    let id = if host == "youtu.be" {
        segments.first().cloned()
    } else if matches!(host, "youtube.com" | "m.youtube.com" | "music.youtube.com") {
        if first == Some("watch") && segments.len() == 1 {
            Some(query(url, "v").unwrap_or_default())
        } else if matches!(first, Some("shorts" | "embed" | "live")) {
            segments.get(1).cloned()
        } else {
            None
        }
    } else {
        None
    };
    id.is_some_and(|id| id.len() == 11 && id.chars().all(|c| is_word(c) || c == '-'))
}

fn vimeo(host: &str, segments: &[String]) -> bool {
    if host != "vimeo.com" || segments.len() > 2 {
        return false;
    }
    let Some(id) = segments.first() else {
        return false;
    };
    if !all(id, |c| c.is_ascii_digit()) {
        return false;
    }
    segments
        .get(1)
        .is_none_or(|hash| all(hash, |c| c.is_ascii_digit() || ('a'..='f').contains(&c)))
}

fn x(host: &str, segments: &[String]) -> bool {
    matches!(
        host,
        "x.com" | "twitter.com" | "mobile.twitter.com" | "mobile.x.com"
    ) && !segments.is_empty()
        && segments.get(1).map(String::as_str) == Some("status")
        && segments
            .get(2)
            .is_some_and(|id| all(id, |c| c.is_ascii_digit()))
}

/// `google.com`・`google.co.jp` など(`^google\.[a-z]{2,3}(?:\.[a-z]{2})?$`)
fn is_google_host(host: &str) -> bool {
    let Some(rest) = host.strip_prefix("google.") else {
        return false;
    };
    let mut parts = rest.split('.');
    let lower = |part: &str, sizes: std::ops::RangeInclusive<usize>| {
        sizes.contains(&part.len()) && part.chars().all(|c| c.is_ascii_lowercase())
    };
    match (parts.next(), parts.next(), parts.next()) {
        (Some(tld), None, _) => lower(tld, 2..=3),
        (Some(tld), Some(country), None) => lower(tld, 2..=3) && lower(country, 2..=2),
        _ => false,
    }
}

/// `@35.68,139.76,15z` の形で始まる(`^@(-?\d+(?:\.\d+)?),(-?\d+(?:\.\d+)?)`)
fn starts_with_coordinates(segment: &str) -> bool {
    /// 先頭の数(`-?\d+(?:\.\d+)?`)を読み飛ばした残り
    fn number(text: &str) -> Option<&str> {
        let text = text.strip_prefix('-').unwrap_or(text);
        let digits = text.chars().take_while(char::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        let rest = &text[digits..];
        if let Some(fraction) = rest.strip_prefix('.') {
            let digits = fraction.chars().take_while(char::is_ascii_digit).count();
            if digits > 0 {
                return Some(&fraction[digits..]);
            }
        }
        Some(rest)
    }
    let Some(rest) = segment.strip_prefix('@') else {
        return false;
    };
    number(rest)
        .and_then(|rest| rest.strip_prefix(','))
        .and_then(number)
        .is_some()
}

fn google_maps(url: &Url, host: &str, segments: &[String]) -> bool {
    let is_maps_host = host == "maps.google.com";
    if !is_maps_host && !is_google_host(host) {
        return false;
    }
    if !is_maps_host && segments.first().map(String::as_str) != Some("maps") {
        return false;
    }
    let rest = if is_maps_host {
        segments
    } else {
        &segments[1..]
    };
    // 場所を表すものが 1 つでもあれば埋め込める。クエリは、空でも「ある」ものとして先に採る(JS の `??` と同じ)
    let mut place = query(url, "q").or_else(|| query(url, "query"));
    if place.is_none() && rest.first().map(String::as_str) == Some("place") {
        place = rest.get(1).cloned();
    }
    if place.is_none() && rest.iter().any(|segment| starts_with_coordinates(segment)) {
        place = Some("@".into());
    }
    place.is_some_and(|place| !place.is_empty())
}

fn spotify(host: &str, segments: &[String]) -> bool {
    if host != "open.spotify.com" {
        return false;
    }
    // 先頭の `intl-ja` などは読み飛ばす(`^intl-[a-z-]+$`、大文字小文字は問わない)
    let is_locale = |segment: &String| {
        segment.len() > 5
            && segment[..5].eq_ignore_ascii_case("intl-")
            && all(&segment[5..], |c| c.is_ascii_alphabetic() || c == '-')
    };
    let parts = if segments.first().is_some_and(is_locale) {
        &segments[1..]
    } else {
        segments
    };
    matches!(
        parts.first().map(String::as_str),
        Some("track" | "album" | "playlist" | "episode" | "show" | "artist")
    ) && parts
        .get(1)
        .is_some_and(|id| id.len() == 22 && id.chars().all(|c| c.is_ascii_alphanumeric()))
}

fn codepen(host: &str, segments: &[String]) -> bool {
    host == "codepen.io"
        && segments
            .first()
            .is_some_and(|user| all(user, |c| is_word(c) || c == '-'))
        && matches!(
            segments.get(1).map(String::as_str),
            Some("pen" | "full" | "details")
        )
        && segments.get(2).is_some_and(|id| all(id, is_word))
}

/// JS の `decodeURIComponent`。`%` のあとが 16 進 2 桁でない・UTF-8 として読めないときは `None`
fn decode_segment(segment: &str) -> Option<String> {
    let bytes = segment.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = segment.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_each_service() {
        let cases = [
            (
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
                EmbedProvider::Youtube,
            ),
            ("https://youtu.be/dQw4w9WgXcQ?t=90", EmbedProvider::Youtube),
            (
                "https://www.youtube.com/shorts/dQw4w9WgXcQ",
                EmbedProvider::Youtube,
            ),
            ("https://vimeo.com/76979871", EmbedProvider::Vimeo),
            ("https://vimeo.com/76979871/0a1b2c", EmbedProvider::Vimeo),
            ("https://x.com/koyori/status/1234567890", EmbedProvider::X),
            (
                "https://twitter.com/koyori/status/1234567890/photo/1",
                EmbedProvider::X,
            ),
            (
                "https://www.figma.com/design/abc123/Name",
                EmbedProvider::Figma,
            ),
            (
                "https://www.google.com/maps/place/Tokyo+Tower",
                EmbedProvider::GoogleMaps,
            ),
            (
                "https://www.google.co.jp/maps/@35.68,139.76,15z",
                EmbedProvider::GoogleMaps,
            ),
            (
                "https://maps.google.com/?q=Tokyo",
                EmbedProvider::GoogleMaps,
            ),
            (
                "https://open.spotify.com/intl-ja/track/4uLU6hMCjMI75M1A2tKUQC",
                EmbedProvider::Spotify,
            ),
            (
                "https://codepen.io/koyori/pen/abcDEF",
                EmbedProvider::Codepen,
            ),
        ];
        for (url, expected) in cases {
            assert_eq!(provider(url), Some(expected), "{url}");
        }
    }

    #[test]
    fn rejects_urls_that_only_look_embeddable() {
        let cases = [
            "ftp://youtu.be/dQw4w9WgXcQ",
            "https://user@youtu.be/dQw4w9WgXcQ",
            "https://youtu.be:8443/dQw4w9WgXcQ",
            "https://youtu.be/short",
            "https://www.youtube.com/watch/extra?v=dQw4w9WgXcQ",
            "https://www.youtube.com/playlist?list=PL123",
            "https://vimeo.com/channels/staffpicks/76979871",
            "https://vimeo.com/76979871/XYZ",
            "https://x.com/koyori",
            "https://x.com/koyori/status/abc",
            "https://www.figma.com/community/file",
            "https://www.google.com/search?q=Tokyo",
            "https://www.google.com/maps",
            "https://maps.google.com/?q=",
            "https://open.spotify.com/track/short",
            "https://open.spotify.com/user/4uLU6hMCjMI75M1A2tKUQC",
            "https://codepen.io/koyori/collection/abc",
            "https://example.com/watch?v=dQw4w9WgXcQ",
            "https://youtu.be/%zz",
            "not a url",
        ];
        for url in cases {
            assert_eq!(provider(url), None, "{url}");
        }
    }
}
