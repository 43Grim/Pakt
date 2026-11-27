//! Arch Linux news (https://archlinux.org/news/).
//!
//! Some updates need manual steps, and they're announced here. Pakt shows
//! news you haven't read yet before you update.

pub const FEED: &str = "https://archlinux.org/feeds/news/";

#[derive(Debug, Clone)]
pub struct NewsItem {
    pub title: String,
    pub link: String,
    /// Unix timestamp.
    pub date: i64,
    /// Plain-text summary.
    pub summary: String,
}

/// Download the feed with `curl` (installed on every Arch system), so we
/// don't need an HTTP library.
pub fn fetch() -> Result<Vec<NewsItem>, String> {
    let out = std::process::Command::new("curl")
        .args(["-fsSL", "--max-time", "15", FEED])
        .output()
        .map_err(|e| format!("could not run curl: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "couldn't download Arch News: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(parse(&String::from_utf8_lossy(&out.stdout)))
}

pub fn parse(xml: &str) -> Vec<NewsItem> {
    let mut items = Vec::new();
    for chunk in xml.split("<item>").skip(1) {
        let chunk = chunk.split("</item>").next().unwrap_or("");
        let tag = |name: &str| -> String {
            let open = format!("<{name}>");
            let close = format!("</{name}>");
            chunk
                .split_once(&open)
                .and_then(|(_, r)| r.split_once(&close))
                .map(|(v, _)| v.to_string())
                .unwrap_or_default()
        };
        let summary = strip_html(&unescape(&tag("description")));
        let summary: String = summary.chars().take(400).collect();
        items.push(NewsItem {
            title: unescape(&tag("title")),
            link: tag("link").trim().to_string(),
            date: parse_rfc2822(&tag("pubDate")).unwrap_or(0),
            summary,
        });
    }
    items.sort_by_key(|i| std::cmp::Reverse(i.date));
    items
}

fn unescape(s: &str) -> String {
    let s = s
        .trim()
        .trim_start_matches("<![CDATA[")
        .trim_end_matches("]]>");
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&amp;", "&")
}

fn strip_html(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in s.chars() {
        match c {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// "Mon, 21 Oct 2024 12:00:00 +0000" -> unix timestamp.
pub fn parse_rfc2822(s: &str) -> Option<i64> {
    let s = s.trim();
    let s = s.split_once(", ").map(|(_, r)| r).unwrap_or(s);
    let mut it = s.split_whitespace();
    let day: i64 = it.next()?.parse().ok()?;
    let month = match it.next()? {
        "Jan" => 1,
        "Feb" => 2,
        "Mar" => 3,
        "Apr" => 4,
        "May" => 5,
        "Jun" => 6,
        "Jul" => 7,
        "Aug" => 8,
        "Sep" => 9,
        "Oct" => 10,
        "Nov" => 11,
        "Dec" => 12,
        _ => return None,
    };
    let year: i64 = it.next()?.parse().ok()?;
    let mut hms = it.next()?.split(':').map(|x| x.parse::<i64>().unwrap_or(0));
    let (h, m, sec) = (
        hms.next()?,
        hms.next().unwrap_or(0),
        hms.next().unwrap_or(0),
    );
    let tz = it.next().unwrap_or("+0000");
    let offset = if tz.len() == 5 {
        let sign = if tz.starts_with('-') { -1 } else { 1 };
        let hh: i64 = tz[1..3].parse().unwrap_or(0);
        let mm: i64 = tz[3..5].parse().unwrap_or(0);
        sign * (hh * 3600 + mm * 60)
    } else {
        0
    };
    Some(days_from_civil(year, month, day) * 86_400 + h * 3600 + m * 60 + sec - offset)
}

/// "2024-11-26 10:15" (as in pacman.log, local time) -> approximate unix
/// timestamp. Only used to compare with news dates, so a few hours of
/// time-zone difference don't matter.
pub fn parse_log_time(s: &str) -> Option<i64> {
    let (date, time) = s.split_once(' ')?;
    let mut d = date.split('-').map(|x| x.parse::<i64>().ok());
    let (y, mo, da) = (d.next()??, d.next()??, d.next()??);
    let mut t = time.split(':').map(|x| x.parse::<i64>().ok());
    let (h, mi) = (t.next()??, t.next().flatten().unwrap_or(0));
    Some(days_from_civil(y, mo, da) * 86_400 + h * 3600 + mi * 60)
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(
            parse_rfc2822("Tue, 26 Nov 2024 00:00:00 +0000"),
            Some(1_732_579_200)
        );
        assert_eq!(
            parse_rfc2822("Tue, 26 Nov 2024 01:00:00 +0100"),
            Some(1_732_579_200)
        );
        assert_eq!(parse_log_time("2024-11-26 00:00"), Some(1_732_579_200));
    }

    #[test]
    fn feed() {
        let xml = r#"<rss><channel><title>Arch Linux: Recent news updates</title>
<item><title>Manual intervention for pacman 7.0.0 &amp; more</title><link>https://archlinux.org/news/manual/</link>
<description>&lt;p&gt;Update &lt;code&gt;pacman&lt;/code&gt; first.&lt;/p&gt;</description>
<pubDate>Sat, 14 Sep 2024 12:00:00 +0000</pubDate></item>
<item><title>Older</title><link>https://archlinux.org/news/old/</link><description></description>
<pubDate>Mon, 01 Jan 2024 12:00:00 +0000</pubDate></item></channel></rss>"#;
        let n = parse(xml);
        assert_eq!(n.len(), 2);
        assert_eq!(n[0].title, "Manual intervention for pacman 7.0.0 & more");
        assert_eq!(n[0].summary, "Update pacman first.");
        assert!(n[0].date > n[1].date);
    }
}
