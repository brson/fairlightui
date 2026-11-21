//! The website, built from `mandocs/` and `botdocs/` by megaspace-pipeliner.
//!
//! `mandocs/` is the root of the site and holds the posts, which pipeliner
//! also publishes as `posts.xml` for readers and `posts.json` for
//! megaspace.dev to syndicate. `botdocs/` is published under `bot/`.
//!
//! What pipeliner does not do is done here, around it:
//!
//! - The toolkit's own fonts and its licences are staged as a third doc set,
//!   published at `assets/`, so the site is set in what the toolkit draws.
//! - Lucide icons, from the toolkit's own table, are drawn as inline SVG and
//!   handed to the templates as `icon_*` variables.
//! - `fui` code blocks are highlighted after the build, by
//!   [`fairlightui_lang::highlight`], since pipeliner has no hook for it.
//!   Only the pages are; the feeds carry the code plain.

use rmx::prelude::*;
use rmx::regex::{Captures, Regex};
use rmx::walkdir::WalkDir;
use std::fs;
use std::path::{Path, PathBuf};

use fairlightui_core::node::PathCmd;
use fairlightui_lang::highlight::highlight;
use megaspace_pipeliner::{DocSet, PostsConfig, Site};

/// Where the site is served from, for the feeds' absolute URLs.
pub const BASE_URL: &str = "https://fairlightui.net";

/// Post categories, as declared in each post's frontmatter.
const CATEGORIES: &[&str] = &["design", "devlog", "milestone"];

/// The icons the templates draw, by template variable and Lucide name.
const ICONS: &[(&str, &str)] = &[
    ("icon_home", "house"),
    ("icon_bot", "bot"),
    ("icon_book", "book-open"),
    ("icon_posts", "newspaper"),
    ("icon_rss", "rss"),
    ("icon_code", "code"),
];

/// The staged assets, each a file name and its contents.
fn assets() -> Vec<(&'static str, &'static [u8])> {
    use fairlightui_text::bundled;
    vec![
        ("roboto.ttf", bundled::SANS_BYTES),
        ("roboto-mono.ttf", bundled::MONO_BYTES),
        ("roboto-ofl.txt", bundled::SANS_LICENSE.as_bytes()),
        ("roboto-mono-ofl.txt", bundled::MONO_LICENSE.as_bytes()),
        ("lucide-license.txt", fairlightui_icons::LICENSE.as_bytes()),
    ]
}

/// Build the site from the repository at `root` into `output_dir`.
pub fn build(root: &Path, output_dir: &Path) -> AnyResult<()> {
    let mandocs_dir = root.join("mandocs");
    let botdocs_dir = root.join("botdocs");
    // Under `target/` so that it is ignored, and apart from the output, which
    // pipeliner clears.
    let staging_dir = root.join("target/www-staging");

    let assets = assets();
    if staging_dir.exists() {
        fs::remove_dir_all(&staging_dir)?;
    }
    fs::create_dir_all(&staging_dir)?;
    for (name, bytes) in &assets {
        fs::write(staging_dir.join(name), bytes)?;
    }
    let asset_names: Vec<&str> = assets.iter().map(|(name, _)| *name).collect();

    let icons: Vec<(&str, String)> = ICONS.iter().map(|(key, name)| (*key, icon_svg(name))).collect();
    let icons: Vec<(&str, &str)> = icons.iter().map(|(k, v)| (*k, v.as_str())).collect();

    let doc_sets = [
        DocSet {
            input_dir: &mandocs_dir,
            mount: "",
            static_assets: &["style.css"],
            extra_context: &icons,
            link_context: &[
                ("stylesheet", "style.css"),
                ("home_link", "README.md"),
                ("posts_link", "posts"),
                ("botdocs_link", "../botdocs/README.md"),
                ("fonts_license_url", "../target/www-staging/roboto-ofl.txt"),
                ("icons_license_url", "../target/www-staging/lucide-license.txt"),
            ],
            posts: Some(PostsConfig {
                site_title: "Fairlight UI",
                site_description: "Updates from Fairlight UI",
                author: "Brian Anderson",
                language: "en",
                base_url: BASE_URL,
                categories: CATEGORIES,
                excerpt_bytes: 600,
                posts_dir: None,
                syndication: None,
            }),
        },
        DocSet {
            input_dir: &botdocs_dir,
            mount: "bot",
            static_assets: &[],
            extra_context: &icons,
            link_context: &[
                ("stylesheet", "../mandocs/style.css"),
                ("home_link", "../mandocs/README.md"),
                ("posts_link", "../mandocs/posts"),
                ("botdocs_link", "README.md"),
                ("fonts_license_url", "../target/www-staging/roboto-ofl.txt"),
                ("icons_license_url", "../target/www-staging/lucide-license.txt"),
            ],
            posts: None,
        },
        DocSet {
            input_dir: &staging_dir,
            mount: "assets",
            static_assets: &asset_names,
            extra_context: &[],
            link_context: &[],
            posts: None,
        },
    ];

    Site { output_dir, doc_sets: &doc_sets, deployed_with: &[] }.build()?;

    highlight_site(output_dir)?;

    Ok(())
}

/// Highlight the `fui` code blocks of every page under `dir`.
fn highlight_site(dir: &Path) -> AnyResult<()> {
    for entry in WalkDir::new(dir) {
        let entry = entry?;
        let path = entry.path();
        if !entry.file_type().is_file() || path.extension().is_none_or(|e| e != "html") {
            continue;
        }
        let html = fs::read_to_string(path)?;
        let highlighted = highlight_html(&html);
        if highlighted != html {
            fs::write(path, highlighted)?;
        }
    }
    Ok(())
}

/// Highlight the `fui` code blocks in a page, as comrak writes them.
pub fn highlight_html(html: &str) -> String {
    static BLOCK: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
        Regex::new(r#"(?s)<pre><code class="language-fui">(.*?)</code></pre>"#).expect("valid regex")
    });
    BLOCK.replace_all(html, |caps: &Captures| {
        let src = unescape_html(&caps[1]);
        format!("<pre class=\"fui\"><code class=\"language-fui\">{}</code></pre>", highlight_fui(&src))
    }).into_owned()
}

/// `src` as HTML, each classified run in a `span` with a `hl-` class.
fn highlight_fui(src: &str) -> String {
    let mut out = String::new();
    let mut at = 0;
    for h in highlight(src) {
        out.push_str(&escape_html(&src[at..h.span.start]));
        out.push_str(&format!("<span class=\"hl-{}\">{}</span>", h.class.name(), escape_html(&src[h.span.clone()])));
        at = h.span.end;
    }
    out.push_str(&escape_html(&src[at..]));
    out
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Undo the escaping comrak does in code, which is [`escape_html`]'s.
fn unescape_html(s: &str) -> String {
    s.replace("&quot;", "\"").replace("&gt;", ">").replace("&lt;", "<").replace("&amp;", "&")
}

/// A Lucide icon as inline SVG, drawn in `currentColor` so CSS can colour it.
pub fn icon_svg(name: &str) -> String {
    let icon = fairlightui_icons::icon(name);
    let mut svg = format!(
        "<svg class=\"icon icon-{name}\" viewBox=\"0 0 24 24\" aria-hidden=\"true\">\
         <path d=\"{}\"/>",
        svg_path(&icon.stroke),
    );
    if let Some(fill) = &icon.fill {
        svg.push_str(&format!("<path class=\"filled\" d=\"{}\"/>", svg_path(fill)));
    }
    svg.push_str("</svg>");
    svg
}

/// Path commands in the 0-to-1 viewbox as SVG path data on Lucide's 24-unit grid.
fn svg_path(cmds: &[PathCmd]) -> String {
    let n = |v: f32| {
        let s = format!("{:.2}", v * fairlightui_icons::GRID);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    let mut d = Vec::new();
    for cmd in cmds {
        d.push(match *cmd {
            PathCmd::MoveTo(x, y) => format!("M{} {}", n(x), n(y)),
            PathCmd::LineTo(x, y) => format!("L{} {}", n(x), n(y)),
            PathCmd::QuadTo(x1, y1, x, y) => format!("Q{} {} {} {}", n(x1), n(y1), n(x), n(y)),
            PathCmd::CubicTo(x1, y1, x2, y2, x, y) => {
                format!("C{} {} {} {} {} {}", n(x1), n(y1), n(x2), n(y2), n(x), n(y))
            }
            PathCmd::Close => "Z".to_string(),
        });
    }
    d.join(" ")
}

/// The repository root, from this crate's manifest.
///
/// Canonical, since pipeliner resolves links lexically and a `..` left in
/// the root would never match.
pub fn repo_root() -> AnyResult<PathBuf> {
    Ok(fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn highlights_fui_blocks_only() {
        let html = "<pre><code class=\"language-fui\">row { label = &quot;a &lt; b&quot; }\n</code></pre>\
                    <pre><code class=\"language-rust\">fn x() {}</code></pre>";
        assert_eq!(
            highlight_html(html),
            "<pre class=\"fui\"><code class=\"language-fui\"><span class=\"hl-element\">row</span> { \
             <span class=\"hl-property\">label</span> = <span class=\"hl-string\">&quot;a &lt; b&quot;</span> }\n\
             </code></pre><pre><code class=\"language-rust\">fn x() {}</code></pre>",
        );
    }

    #[test]
    fn icon_paths() {
        let svg = icon_svg("house");
        assert!(svg.starts_with("<svg class=\"icon icon-house\" viewBox=\"0 0 24 24\""), "{svg}");
        assert!(svg.contains("d=\"M"), "{svg}");
    }

    /// The whole site builds, its links resolve, and its fonts are where the
    /// stylesheet looks for them.
    #[test]
    fn builds() {
        let root = repo_root().unwrap();
        let out = root.join("target/www-test");
        build(&root, &out).unwrap();

        assert!(out.join("index.html").exists());
        assert!(out.join("bot/index.html").exists());
        assert!(out.join("posts.html").exists());
        assert!(out.join("posts.json").exists());

        let css = fs::read_to_string(out.join("style.css")).unwrap();
        let url = Regex::new(r"url\(([^)]+)\)").unwrap();
        let mut fonts = 0;
        for caps in url.captures_iter(&css) {
            assert!(out.join(&caps[1]).exists(), "{} is missing", &caps[1]);
            fonts += 1;
        }
        assert!(fonts >= 2);

        let language = fs::read_to_string(out.join("bot/fairlightui-language.html")).unwrap();
        assert!(language.contains("<span class=\"hl-element\">"));
    }
}
