# The website

`just doc` builds the site into `docs/` (`--out DIR` elsewhere; the
directory is cleared first), and the web module its demos run on, with
[megaspace-pipeliner](https://github.com/brson/megaspace-one/tree/master/crates/megaspace-pipeliner),
as datalove's is. The generator is `fairlightui docs`, in
`crates/fairlightui-cli/src/docs.rs`.

## Deployment

The site is deployed on Netlify as fairlightui.netlify.app, which runs
`scripts/netlify-build.sh` and publishes `docs/`. The script builds with
`just doc-production` for the production deploy and `just doc` for deploy
previews. The production build, `fairlightui docs --production`, adds the
goatcounter tracker to every page, from the `{% if production == "true" %}`
block in each template; the pages under `code/` get it from a `sed` in the
recipe, since rustmax writes them. The other megaspace sites, datalove among
them, are built the same way.

## API docs and source browser

`just doc-code` builds them with `rustmax rmxdoc-browse` into
`target/site-code/code/`, which the site is deployed with at `code/`, so the
links into it are checked without copying it. It is slow, indexing the
workspace with rust-analyzer, and needs rustmax-cli, rust-analyzer and the
nightly rustmax reads rustdoc JSON with, which the Netlify script installs
for the production build. `just doc-full` and `just doc-production` build
it; `just doc` publishes a stub page in its place.

## Layout

| source | published at | what |
|---|---|---|
| `mandocs/` | `/` | hand-written docs, the posts, `style.css` |
| `botdocs/` | `/botdocs/` | docs maintained by Claude sessions |
| `target/www-staging/` | `/assets/` | fonts and the font and icon licences, staged by the build |
| `target/site-code/code/` | `/code/` | API docs and source browser, from `just doc-code` |

Each of `mandocs/` and `botdocs/` has a `template.html` and a `nav.md`, the
sidebar's contents; `mandocs/` also has `posts-template.html` and `post-template.html`.
`botdocs/` uses `mandocs/style.css`. A `README.md` is published as the
directory's `index.html`.

The layout follows datalove's and synth4's: no header bar, only a sidebar,
collapsed to its icon (Lucide's `sun`, `icon_logo`) until it is clicked. Opened,
it shows the doc set's `nav.md` and, below it, the links every page has --
docs, bot docs, posts and RSS -- which the templates write, so `nav.md` does
not repeat them.

Links in the markdown are written as they read on GitHub, against the source
files, and pipeliner rewrites them to the published pages. The templates' link
variables (`stylesheet`, `home_link`, the licence URLs) are source paths too,
set per doc set in `docs.rs`. Every link is
checked, and a broken one fails the build. Published paths must be
lowercase.

Heading ids are bare slugs, so a link to a heading is written `#<slug>`, as
the long botdocs' contents lists are. GitHub prefixes its ids with
`user-content-` but resolves bare fragments with script, so the same link
works on both; a `#user-content-<slug>` link fails the build here. The checker
catches a contents entry whose heading was renamed, but not a heading missing
from one.

## Posts

There are none yet. Posts are `mandocs/posts/YYYYMMDDx-{slug}.md`, where `x` is a lowercase
letter ordering same-day posts, with frontmatter:

```text
---
title: A title
summary: One line, shown in feeds
category: devlog
---
```

The categories are `design`, `devlog` and `milestone`, set in `docs.rs`.
Each post gets a page under `posts/`, an excerpt on `posts.html`, and an
entry in `posts.xml`, the RSS feed, and `posts.json`.

## Syndication

`posts.json` is a JSON Feed with pipeliner's `_megaspace` extension, which
megaspace.dev reads to republish every post, linking back here as canonical.
Hooking this site up is a `Source` in megaspace-one's syndication config,
pointing at `{BASE_URL}/posts.json`. `BASE_URL` is in `docs.rs` and gives the
feeds their absolute URLs; it has to be the domain the site is deployed at.

This site syndicates nothing in. To do so, set `PostsConfig::syndication` and run
pipeliner's `sync` to snapshot the sources before building.

## Live demos

A fenced block of language `fui-demo` holding a document's path, from the
repository root, is a live demo:

````text
```fui-demo
swatches/library.fui
```
````

After pipeliner has built the pages, the block becomes a canvas the
[web host](web.md) draws the document into, and the page loads
`web/embed.js`, once, which opens every canvas on it. Like highlighting, this
is a rewrite of the built pages, so the feeds carry the block as written.
[Live demos](live.md) is the page of them.

Each demo's document is opened from disk while the site is built, and one
that will not load fails the build. Its bundle -- every file it reads but the
prelude, by path from the root -- is written to `web/demos/`, named for the
document's path. A demo can show only a document that runs by itself: one
whose controllers are Rust has none here.

The module comes from `just web-module`'s output, `target/web` unless
`fairlightui docs --web DIR` says otherwise, and is copied into `web/`; a
build without it fails. The demos draw dark, `DEMO_SCHEME` in `docs.rs`,
since the stylesheet is.

The demos need the site served over HTTP, as `just doc-serve` does: a page
opened as a file cannot load a module. A server that does not send `.wasm`
as `application/wasm` still works, more slowly: the loader falls back from
streaming compilation.

## Fonts and icons

The site is set in the toolkit's own faces, Roboto and Roboto Mono, taken from
`fairlightui_text::bundled` as bytes with their licences, and staged under
`assets/`. They are the full variable fonts, about 1 MB together, not a web
subset.

Icons are Lucide, from `fairlightui-icons`' table, drawn as inline SVG in
`currentColor`. The templates get them as `icon_*` variables; `ICONS` in
`docs.rs` lists them, by Lucide name.

## Highlighting

`fui` code blocks are highlighted by `fairlightui_lang::highlight`, which lexes
with bcts as the parser does and classifies words by their neighbours, much as
`fairlightui-mode.el` does. Each run becomes a `hl-<class>` span, coloured in
`style.css`.

Pipeliner has no hook for highlighting, so the built pages are rewritten after
the build: every `<pre><code class="language-fui">` comrak wrote is replaced.
The feeds, and so megaspace.dev's copies, carry the code plain. Other
languages are not highlighted.
