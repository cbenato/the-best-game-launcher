//! Streaming services offered on the home screen. They play in their own app or on their site:
//! their video is protected (DRM) and has no public API, so it cannot play inside the launcher.

use crate::xbox::Package;
use serde::Serialize;

struct Service {
    id: &'static str,
    name: &'static str,
    site: &'static str,
    /// Microsoft Store package names (the part before the version), in lower case.
    packages: &'static [&'static str],
    /// Other names the app shows in the Start menu.
    aliases: &'static [&'static str],
    /// Application id inside the package, for when Windows does not list it.
    app_id: &'static str,
}

const SERVICES: &[Service] = &[
    Service { id: "netflix", name: "Netflix", site: "https://www.netflix.com/browse", packages: &["4df9e0f8.netflix"], aliases: &[], app_id: "Netflix.App" },
    Service { id: "prime", name: "Prime Video", site: "https://www.primevideo.com", packages: &["amazonvideo.primevideo"], aliases: &["Amazon Prime Video", "Prime Video for Windows"], app_id: "App" },
    Service { id: "hbomax", name: "HBO Max", site: "https://play.hbomax.com", packages: &[], aliases: &["Max"], app_id: "App" },
    Service { id: "disney", name: "Disney+", site: "https://www.disneyplus.com", packages: &["disney.37853fc22b2ce"], aliases: &["Disney Plus"], app_id: "App" },
    Service { id: "youtube", name: "YouTube", site: "https://www.youtube.com", packages: &[], aliases: &[], app_id: "App" },
    Service { id: "twitch", name: "Twitch", site: "https://www.twitch.tv", packages: &[], aliases: &[], app_id: "App" },
];

/// A service as the home screen shows it: its Windows app when installed, otherwise its site.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Offer {
    pub id: String,
    pub name: String,
    pub target: String,
    pub site: String,
    /// The Windows app is installed; `target` opens it.
    pub app: bool,
}

/// Every service, with the installed app where there is one: a Store package, or a Start menu
/// shortcut with the service's name (apps installed from Chrome or Edge, among others).
pub fn offers(packages: &[Package], start_menu: &[std::path::PathBuf]) -> Vec<Offer> {
    SERVICES
        .iter()
        .map(|s| {
            let app = packages.iter().find(|p| {
                let identity = p.identity().to_lowercase();
                let name = p.name.trim();
                s.packages.contains(&identity.as_str())
                    || (!name.contains("ms-resource:")
                        && std::iter::once(s.name).chain(s.aliases.iter().copied()).any(|n| n.eq_ignore_ascii_case(name)))
            });
            let names = || std::iter::once(s.name).chain(s.aliases.iter().copied());
            let link = || {
                start_menu.iter().find(|l| l.file_stem().and_then(|n| n.to_str()).is_some_and(|n| names().any(|name| name.eq_ignore_ascii_case(n.trim()))))
            };
            // The package's own list first; some packages list nothing, or other entries before the app.
            let target = app.and_then(|p| {
                let listed = p.apps.iter().find(|a| a.eq_ignore_ascii_case(s.app_id)).or(p.apps.first());
                p.app_target(listed.map_or(s.app_id, String::as_str))
            }).or_else(|| link().map(|l| l.to_string_lossy().into_owned()));
            Offer { id: s.id.into(), name: s.name.into(), app: target.is_some(), target: target.unwrap_or_else(|| s.site.into()), site: s.site.into() }
        })
        .collect()
}

/// Origin of an address: `https://host`.
fn origin(url: &str) -> Option<&str> {
    let rest = url.find("://").map(|at| at + 3)?;
    let end = url[rest..].find(['/', '?', '#']).map_or(url.len(), |n| rest + n);
    (end > rest).then(|| &url[..end])
}

/// Address of `href`, as written in the page at `base`.
fn resolve(base: &str, href: &str) -> Option<String> {
    let href = href.trim().replace("&amp;", "&");
    if href.starts_with("https://") || href.starts_with("http://") {
        return Some(href);
    }
    if let Some(rest) = href.strip_prefix("//") {
        return Some(format!("https://{rest}"));
    }
    let origin = origin(base)?;
    if href.starts_with('/') {
        return Some(format!("{origin}{href}"));
    }
    if href.is_empty() || href.starts_with("data:") || href.contains(':') {
        return None;
    }
    // Relative to the page's folder.
    let path = &base[origin.len()..];
    let folder = path.rfind('/').map_or("/", |n| &path[..=n]);
    Some(format!("{origin}{folder}{href}"))
}

/// Value of an attribute in one HTML tag, with or without quotes.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(n) = lower[from..].find(name) {
        let at = from + n;
        from = at + name.len();
        let before = lower[..at].chars().last();
        if !before.is_some_and(|c| c.is_whitespace()) {
            continue;
        }
        let rest = lower[from..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else { continue };
        let value_at = tag.len() - rest.trim_start().len();
        let value = &tag[value_at..];
        return Some(match value.chars().next() {
            Some(q @ ('"' | '\'')) => value[1..].split(q).next().unwrap_or(""),
            _ => value.split(|c: char| c.is_whitespace() || c == '>').next().unwrap_or(""),
        });
    }
    None
}

/// Icons a page names, best first: the touch icons (large, made for home screens),
/// then the others by size. The site's `favicon.ico` comes last.
pub fn icon_links(base: &str, html: &str) -> Vec<String> {
    let mut found: Vec<(u32, String)> = Vec::new();
    for tag in html.split('<').filter(|t| t.get(..5).is_some_and(|start| start.eq_ignore_ascii_case("link "))) {
        let tag = &tag[..tag.find('>').unwrap_or(tag.len())];
        let Some(rel) = attribute(tag, "rel").map(str::to_ascii_lowercase) else { continue };
        if !rel.contains("icon") || rel.contains("mask-icon") {
            continue;
        }
        let Some(url) = attribute(tag, "href").and_then(|h| resolve(base, h)) else { continue };
        if url.to_ascii_lowercase().split('?').next().is_some_and(|p| p.ends_with(".svg")) {
            continue;
        }
        let size = attribute(tag, "sizes").and_then(|s| s.split(['x', 'X']).next()?.parse().ok()).unwrap_or(32);
        let score = if rel.contains("apple-touch-icon") { size.max(180) + 1000 } else { size };
        found.push((score, url));
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    // Large icons first; then the touch icon most sites keep at this address, even unnamed.
    let large = found.iter().take_while(|(score, _)| *score >= 150).count();
    let mut list: Vec<String> = found.into_iter().map(|(_, u)| u).collect();
    if let Some(origin) = origin(base) {
        list.insert(large, format!("{origin}/apple-touch-icon.png"));
        list.push(format!("{origin}/favicon.ico"));
    }
    list.dedup();
    list
}

/// The picture a page shows when shared (`og:image`, else `twitter:image`): usually a wide banner.
pub fn share_image(base: &str, html: &str) -> Option<String> {
    let mut twitter = None;
    for tag in html.split('<').filter(|t| t.get(..5).is_some_and(|start| start.eq_ignore_ascii_case("meta "))) {
        let tag = &tag[..tag.find('>').unwrap_or(tag.len())];
        let kind = attribute(tag, "property").or_else(|| attribute(tag, "name")).map(str::to_ascii_lowercase);
        let Some(url) = attribute(tag, "content").and_then(|c| resolve(base, c)) else { continue };
        match kind.as_deref() {
            Some("og:image" | "og:image:url" | "og:image:secure_url") => return Some(url),
            Some("twitter:image" | "twitter:image:src") => twitter = twitter.or(Some(url)),
            _ => {}
        }
    }
    twitter
}

/// Is the file an image the launcher can read (PNG, JPEG, WebP or ICO)?
fn is_image(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG")
        || bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        || bytes.starts_with(&[0, 0, 1, 0])
        || (bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"))
}

/// The site's own icon, read from its home page. Asks only the site itself.
pub fn site_icon(site: &str) -> Option<Vec<u8>> {
    let agent = crate::sgdb::agent_with(15);
    // Some sites send a bare page to clients they do not know.
    const BROWSER: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";
    let get = |url: &str, limit: u64| {
        agent.get(url).header("User-Agent", BROWSER).call().ok()?.body_mut().with_config().limit(limit).read_to_vec().ok()
    };
    let page = get(site, 4 * 1024 * 1024).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    icon_links(site, &page).iter().take(6).find_map(|url| get(url, 2 * 1024 * 1024).filter(|b| is_image(b)))
}

/// The site's own share picture, read from its home page. Asks only the site and the address it names.
pub fn site_art(site: &str) -> Option<Vec<u8>> {
    let agent = crate::sgdb::agent_with(20);
    const BROWSER: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";
    let get = |url: &str, limit: u64| {
        agent.get(url).header("User-Agent", BROWSER).call().ok()?.body_mut().with_config().limit(limit).read_to_vec().ok()
    };
    let page = String::from_utf8_lossy(&get(site, 4 * 1024 * 1024)?).into_owned();
    get(&share_image(site, &page)?, 8 * 1024 * 1024).filter(|b| is_image(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefers_the_installed_app() {
        let packages = [
            // Windows may list no applications for a package.
            Package { full_name: "4DF9E0F8.Netflix_6.99.5.0_x64__mcm4njqhnhss8".into(), name: "ms-resource:AppName".into(), apps: vec![], ..Package::default() },
            Package { full_name: "AmazonVideo.PrimeVideo_2.0.0.0_x64__pwbj9vvecjh7j".into(), name: "Prime Video for Windows".into(), apps: vec!["PWA".into()], ..Package::default() },
            Package { full_name: "Example.MaxApp_1.0.0.0_x64__abc123".into(), name: "Max".into(), apps: vec!["App".into()], ..Package::default() },
        ];
        let links = [std::path::PathBuf::from("/menu/Chrome Apps/YouTube.lnk"), std::path::PathBuf::from("/menu/YouTube Music.lnk")];
        let all = offers(&packages, &links);
        assert_eq!(all.iter().find(|o| o.id == "youtube").unwrap().target, "/menu/Chrome Apps/YouTube.lnk");
        assert!(!all.iter().find(|o| o.id == "twitch").unwrap().app);
        let netflix = all.iter().find(|o| o.id == "netflix").unwrap();
        assert!(netflix.app);
        assert_eq!(netflix.target, r"shell:AppsFolder\4DF9E0F8.Netflix_mcm4njqhnhss8!Netflix.App");
        assert_eq!(all.iter().find(|o| o.id == "prime").unwrap().target, r"shell:AppsFolder\AmazonVideo.PrimeVideo_pwbj9vvecjh7j!PWA");
        assert_eq!(all.iter().find(|o| o.id == "hbomax").unwrap().target, r"shell:AppsFolder\Example.MaxApp_abc123!App");
        let disney = all.iter().find(|o| o.id == "disney").unwrap();
        assert!(!disney.app);
        assert_eq!(disney.target, "https://www.disneyplus.com");
    }

    #[test]
    fn finds_the_best_icon() {
        let html = r#"<head><link rel="icon" href="/favicon-16.png" sizes="16x16">
            <LINK REL='shortcut icon' href=//cdn.example.com/f.ico>
            <link rel="mask-icon" href="/mask.svg"><link rel="icon" type="image/svg+xml" href="/i.svg">
            <link href="/touch.png?v=2&amp;x=1" rel="apple-touch-icon" sizes="152x152">
            <link rel="icon" href="img/big.png" sizes="192x192"><link rel="stylesheet" href="/a.css"><p>a—b<a href="/x">é</a>"#;
        assert_eq!(
            icon_links("https://www.example.com/browse/home", html),
            [
                "https://www.example.com/touch.png?v=2&x=1",
                "https://www.example.com/browse/img/big.png",
                "https://www.example.com/apple-touch-icon.png",
                "https://cdn.example.com/f.ico",
                "https://www.example.com/favicon-16.png",
                "https://www.example.com/favicon.ico",
            ]
        );
        assert_eq!(icon_links("https://site.tv", ""), ["https://site.tv/apple-touch-icon.png", "https://site.tv/favicon.ico"]);
    }

    #[test]
    fn finds_the_share_picture() {
        let html = r#"<meta name="twitter:image" content="/t.jpg"><meta property="og:image" content="https://cdn.site.tv/og.jpg?a=1&amp;b=2">"#;
        assert_eq!(share_image("https://site.tv/", html).as_deref(), Some("https://cdn.site.tv/og.jpg?a=1&b=2"));
        assert_eq!(share_image("https://site.tv/", r#"<meta name="twitter:image" content="/t.jpg">"#).as_deref(), Some("https://site.tv/t.jpg"));
        assert_eq!(share_image("https://site.tv/", "<p>nada</p>"), None);
    }

    #[test]
    fn knows_images() {
        assert!(is_image(b"\x89PNG\r\n"));
        assert!(is_image(&[0, 0, 1, 0, 1]));
        assert!(!is_image(b"<!doctype html>"));
    }
}
