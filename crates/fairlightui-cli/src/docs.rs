//! The website, built from `mandocs/` and `botdocs/` by megaspace-pipeliner.
//!
//! `mandocs/` is the root of the site and holds the posts, which pipeliner
//! also publishes as `posts.xml` for readers and `posts.json` for
//! megaspace.dev to syndicate. `botdocs/` is published under `botdocs/`.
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
//! - `fui-demo` code blocks become live demos after the build: a canvas the
//!   web host draws the named document into, from a bundle of the files it
//!   reads. The module is `just web`'s, copied in.

use rmx::prelude::*;
use rmx::regex::{Captures, Regex};
use rmx::walkdir::WalkDir;
use rmx::serde_json;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use fairlightui_core::node::PathCmd;
use fairlightui_lang::Document;
use fairlightui_lang::files::prelude_path;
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

/// The scheme the demos draw in. The stylesheet is dark whatever the
/// reader's setting, so the demos are too, rather than light panels on a dark
/// page.
const DEMO_SCHEME: &str = "dark";

/// What the site publishes of `just web`'s output, under `web/`: the module,
/// its JavaScript, and the script that opens a page's demos.
const WEB_MODULE: &[&str] = &["fairlightui_web.js", "fairlightui_web_bg.wasm", "embed.js"];

/// Build the site from the repository at `root` into `output_dir`, with the
/// web module from `web_dir`.
///
/// A `production` build is the one deployed, and its pages carry the
/// analytics tracker, which their templates add.
///
/// `deployed_with` are directories deployed at the site's root beside it,
/// such as the API docs under `code/`, whose files links are checked against.
pub fn build(root: &Path, output_dir: &Path, web_dir: &Path, production: bool, deployed_with: &[&Path]) -> AnyResult<()> {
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
    let mut page_context: Vec<(&str, &str)> = icons.iter().map(|(k, v)| (*k, v.as_str())).collect();
    page_context.push(("production", if production { "true" } else { "false" }));

    let doc_sets = [
        DocSet {
            input_dir: &mandocs_dir,
            mount: "",
            static_assets: &["style.css"],
            extra_context: &page_context,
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
            mount: "botdocs",
            static_assets: &[],
            extra_context: &page_context,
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

    Site { output_dir, doc_sets: &doc_sets, deployed_with }.build()?;

    highlight_site(output_dir)?;
    demo_site(root, output_dir, web_dir)?;

    Ok(())
}

/// Copy in the web module, and make every page's `fui-demo` blocks live.
fn demo_site(root: &Path, out: &Path, web_dir: &Path) -> AnyResult<()> {
    let web = out.join("web");
    fs::create_dir_all(web.join("demos"))?;
    for name in WEB_MODULE {
        fs::copy(web_dir.join(name), web.join(name))
            .with_context(|| format!("{}: no web module; `just web` builds it", web_dir.join(name).display()))?;
    }

    let mut bundled = Vec::new();
    for entry in WalkDir::new(out) {
        let entry = entry?;
        let path = entry.path();
        if !entry.file_type().is_file() || path.extension().is_none_or(|e| e != "html") {
            continue;
        }
        let depth = path.strip_prefix(out)?.components().count() - 1;
        let html = fs::read_to_string(path)?;
        let (live, demos) = demo_html(&html, &"../".repeat(depth));
        if demos.is_empty() {
            continue;
        }
        fs::write(path, live)?;
        for doc in demos {
            if !bundled.contains(&doc) {
                let bundle = demo_bundle(root, &doc).with_context(|| format!("the demo of {doc}"))?;
                fs::write(web.join("demos").join(demo_name(&doc)), bundle)?;
                bundled.push(doc);
            }
        }
    }
    Ok(())
}

/// Replace a page's `fui-demo` blocks with canvases, and say which documents
/// they show.
///
/// A block holds one path, from the repository root. `prefix` is the way
/// from the page back up to the site's root. A page with a demo loads
/// `embed.js`, once, which opens them.
pub fn demo_html(html: &str, prefix: &str) -> (String, Vec<String>) {
    static BLOCK: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
        Regex::new(r#"(?s)<pre><code class="language-fui-demo">(.*?)</code></pre>"#).expect("valid regex")
    });
    let mut demos = Vec::new();
    let live = BLOCK.replace_all(html, |caps: &Captures| {
        let doc = unescape_html(caps[1].trim());
        let canvas = format!(
            "<canvas class=\"fui-demo\" data-fui-demo=\"{prefix}web/demos/{}\" data-fui-scheme=\"{DEMO_SCHEME}\" \
             style=\"display: block; width: 100%\"></canvas>",
            escape_html(&demo_name(&doc)),
        );
        demos.push(doc);
        canvas
    });
    if demos.is_empty() {
        return (html.to_string(), demos);
    }
    let script = format!("<script type=\"module\" src=\"{prefix}web/embed.js\"></script>\n</body>");
    (live.replacen("</body>", &script, 1), demos)
}

/// The bundle a demo's document is opened from: `{ path, files }`, every
/// file it reads but the prelude and the resources, which the module has, by
/// its path from the repository root.
///
/// Opened here, from disk, so a demo that will not load fails the build
/// rather than the page.
fn demo_bundle(root: &Path, doc: &str) -> AnyResult<String> {
    let opened = Document::open(root.join(doc)).map_err(|e| A!("{e}"))?;
    let prelude = prelude_path();
    let mut files = BTreeMap::new();
    for file in opened.files() {
        if Path::new(file) == prelude || Path::new(file).starts_with(fairlightui_lang::files::RES) {
            continue;
        }
        let file = fs::canonicalize(file)?;
        let rel = file.strip_prefix(root).with_context(|| format!("{} is outside the repository", file.display()))?;
        let rel = rel.to_str().context("a path that is not UTF-8")?.replace('\\', "/");
        files.insert(rel, fs::read_to_string(&file)?);
    }
    Ok(serde_json::to_string(&serde_json::json!({ "path": doc, "files": files }))?)
}

/// The bundle's file name: the document's path, flattened.
fn demo_name(doc: &str) -> String {
    format!("{}.json", doc.trim_end_matches(".fui").replace('/', "-"))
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

    /// Held by a test that builds the site, since every build stages its
    /// assets in the one directory, which the pages link to.
    static BUILDING: std::sync::Mutex<()> = std::sync::Mutex::new(());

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

    #[test]
    fn a_demo_block_becomes_a_canvas_and_its_page_loads_the_module() {
        let html = "<body><pre><code class=\"language-fui-demo\">swatches/library.fui\n</code></pre>\
                    <pre><code class=\"language-fui\">scene {}</code></pre></body>";
        let (live, demos) = demo_html(html, "../");
        assert_eq!(demos, ["swatches/library.fui"]);
        assert_eq!(
            live,
            "<body><canvas class=\"fui-demo\" data-fui-demo=\"../web/demos/swatches-library.json\" \
             data-fui-scheme=\"dark\" style=\"display: block; width: 100%\"></canvas>\
             <pre><code class=\"language-fui\">scene {}</code></pre>\
             <script type=\"module\" src=\"../web/embed.js\"></script>\n</body>",
        );
        assert_eq!(demo_html("<body></body>", ""), ("<body></body>".to_string(), vec![]));
    }

    /// The whole site builds, its links resolve, and its fonts are where the
    /// stylesheet looks for them.
    #[test]
    fn builds() {
        let _building = BUILDING.lock().unwrap_or_else(|e| e.into_inner());
        let root = repo_root().unwrap();
        let out = root.join("target/www-test");
        let code = stand_in_code(&root, "target/www-test-code");
        build(&root, &out, &stand_in_web(&root, "target/www-test-web"), false, &[&code]).unwrap();
        assert_eq!(tracked_pages(&out), (html_pages(&out), 0));
        for name in WEB_MODULE {
            assert!(out.join("web").join(name).exists(), "{name} is missing");
        }

        // The live demos page, its canvases, and their bundles: the document,
        // and the components it uses, by their paths from the root.
        let live = fs::read_to_string(out.join("botdocs/live.html")).unwrap();
        assert!(live.contains("data-fui-demo=\"../web/demos/swatches-library.json\""), "{live}");
        assert!(live.contains("src=\"../web/embed.js\""));
        let bundle: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(out.join("web/demos/swatches-library.json")).unwrap()).unwrap();
        assert_eq!(bundle["path"], "swatches/library.fui");
        assert!(bundle["files"]["swatches/library.fui"].is_string());
        let names: Vec<&String> = bundle["files"].as_object().unwrap().keys().collect();
        assert!(names.iter().all(|k| !k.starts_with("uilib/") && !k.starts_with("@res")), "{names:?}");

        assert!(out.join("index.html").exists());
        assert!(out.join("botdocs/index.html").exists());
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

        let language = fs::read_to_string(out.join("botdocs/fairlightui-language.html")).unwrap();
        assert!(language.contains("<span class=\"hl-element\">"));
    }

    /// The production build puts the tracker on every page, once.
    #[test]
    fn production_pages_are_tracked() {
        let _building = BUILDING.lock().unwrap_or_else(|e| e.into_inner());
        let root = repo_root().unwrap();
        let out = root.join("target/www-test-production");
        let code = stand_in_code(&root, "target/www-test-production-code");
        build(&root, &out, &stand_in_web(&root, "target/www-test-production-web"), true, &[&code]).unwrap();
        let pages = html_pages(&out);
        assert!(pages > 0);
        assert_eq!(tracked_pages(&out), (pages, pages));
    }

    /// A stand-in for `just web-module`'s output, which a test does not build.
    fn stand_in_web(root: &Path, dir: &str) -> PathBuf {
        let web = root.join(dir);
        fs::create_dir_all(&web).unwrap();
        for name in WEB_MODULE {
            fs::write(web.join(name), name).unwrap();
        }
        web
    }

    /// A stand-in for the API docs `just doc-code` builds, deployed at `code/`.
    fn stand_in_code(root: &Path, dir: &str) -> PathBuf {
        let deployed = root.join(dir);
        fs::create_dir_all(deployed.join("code")).unwrap();
        fs::write(deployed.join("code/index.html"), "<html><head></head><body></body></html>").unwrap();
        deployed
    }

    fn html_pages(out: &Path) -> usize {
        WalkDir::new(out)
            .into_iter()
            .map(Result::unwrap)
            .filter(|e| e.path().extension().is_some_and(|x| x == "html"))
            .count()
    }

    /// The pages, and the trackers across them, with no page tracked twice.
    fn tracked_pages(out: &Path) -> (usize, usize) {
        let mut pages = 0;
        let mut tracked = 0;
        for entry in WalkDir::new(out) {
            let path = entry.unwrap().into_path();
            if path.extension().is_some_and(|x| x == "html") {
                let n = fs::read_to_string(&path).unwrap().matches("fairlightui.goatcounter.com").count();
                assert!(n <= 1, "{} has {n} trackers", path.display());
                pages += 1;
                tracked += n;
            }
        }
        (pages, tracked)
    }
}
