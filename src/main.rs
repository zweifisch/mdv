use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use anyhow::{Context, Result};
use axum::{
    extract::{Path as AxPath, State},
    http::{header, HeaderValue, StatusCode},
    response::{
        sse::{Event, Sse},
        Html, IntoResponse,
    },
    routing::get,
    Router,
};
use clap::{ArgAction, Parser, ValueEnum};
use futures::{Stream, StreamExt};
//
use pulldown_cmark::{html, Options, Parser as MdParser};
use std::time::SystemTime;
use tokio::{
    net::TcpListener,
    select,
    sync::{broadcast, RwLock},
    time::{interval, sleep},
};
use tokio_stream::wrappers::BroadcastStream;

#[derive(ValueEnum, Clone, Debug)]
enum Theme {
    #[clap(name = "auto", alias = "system")]
    Auto,
    Minimal,
    Light,
    Dark,
    #[clap(name = "solarized")]
    Solarized,
    #[clap(name = "solarized-light", alias = "sol-light")]
    SolarizedLight,
    #[clap(name = "solarized-dark", alias = "sol-dark")]
    SolarizedDark,
    Sepia,
    #[clap(name = "github")]
    Github,
    #[clap(name = "github-light")]
    GithubLight,
    #[clap(name = "github-dark")]
    GithubDark,
    #[clap(name = "nord")]
    Nord,
    #[clap(name = "dracula")]
    Dracula,
    #[clap(name = "gruvbox")]
    Gruvbox,
    #[clap(name = "gruvbox-light")]
    GruvboxLight,
    #[clap(name = "gruvbox-dark")]
    GruvboxDark,
    #[clap(name = "catppuccin")]
    Catppuccin,
    #[clap(name = "catppuccin-latte")]
    CatppuccinLatte,
    #[clap(name = "catppuccin-mocha")]
    CatppuccinMocha,
    #[clap(name = "high-contrast", alias = "contrast")]
    HighContrast,
    #[clap(name = "paper")]
    Paper,
    #[clap(name = "slate")]
    Slate,
}

#[derive(Parser, Debug)]
#[command(author, version, about = "Markdown viewer: mdv <file.md> [-w]")]
struct Cli {
    /// Watch file for changes and live-reload in browser
    #[arg(short = 'w', long = "watch", action = ArgAction::SetTrue)]
    watch: bool,

    /// Theme for built-in styles
    #[arg(short = 't', long = "theme", value_enum, default_value_t = Theme::Auto)]
    theme: Theme,

    /// Markdown file to view
    file: PathBuf,
}

const BASE_CSS: &str = r#"
* { box-sizing: border-box; }
:root {
  --bg: transparent;
  --bg-soft: rgba(127,127,127,0.08);
  --bg-strong: rgba(127,127,127,0.13);
  --fg: inherit;
  --muted: color-mix(in srgb, currentColor 68%, transparent);
  --border: rgba(127,127,127,0.35);
  --border-strong: rgba(127,127,127,0.5);
  --accent: #0b57d0;
  --accent-strong: #0842a0;
  --code-bg: rgba(127,127,127,0.12);
  --pre-bg: rgba(127,127,127,0.08);
  --quote-bg: rgba(127,127,127,0.08);
  --table-stripe: rgba(127,127,127,0.06);
  --mark-bg: #fff3a3;
  --shadow: 0 16px 50px rgba(0,0,0,0.08);
}
html { font-size: 16px; text-size-adjust: 100%; }
body {
  margin: 0;
  min-height: 100vh;
  color: var(--fg);
  background:
    radial-gradient(circle at top left, var(--bg-soft), transparent 34rem),
    var(--bg);
  line-height: 1.68;
  font-family: -apple-system, BlinkMacSystemFont, Segoe UI, Roboto, Helvetica, Arial, Noto Sans, "Apple Color Emoji", "Segoe UI Emoji";
  font-kerning: normal;
}
.markdown-body {
  width: min(100% - 2rem, 920px);
  margin: 0 auto;
  padding: clamp(1.5rem, 4vw, 4rem) 0;
}
.markdown-body > :first-child { margin-top: 0; }
.markdown-body > :last-child { margin-bottom: 0; }
p, ul, ol, dl, blockquote, pre, table, figure { margin: 1rem 0; }
h1,h2,h3,h4,h5,h6 {
  margin: 2rem 0 .75rem;
  color: var(--heading, var(--fg));
  line-height: 1.2;
  letter-spacing: 0;
  scroll-margin-top: 1.25rem;
}
h1 {
  margin-top: 0;
  padding-bottom: .7rem;
  border-bottom: 1px solid var(--border);
  font-size: clamp(2rem, 7vw, 3.25rem);
  line-height: 1.05;
}
h2 {
  padding-bottom: .35rem;
  border-bottom: 1px solid var(--border);
  font-size: 1.65rem;
}
h3 { font-size: 1.28rem; }
h4 { font-size: 1.08rem; }
h5, h6 {
  color: var(--muted);
  font-size: .95rem;
  text-transform: uppercase;
}
a {
  color: var(--accent);
  text-decoration: underline;
  text-decoration-thickness: .08em;
  text-underline-offset: .18em;
}
a:hover { color: var(--accent-strong); }
strong { color: var(--heading, var(--fg)); }
small, figcaption { color: var(--muted); }
pre, code, kbd, samp {
  font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", "Courier New", monospace;
  font-size: .92em;
}
pre {
  padding: 1rem;
  border: 1px solid var(--border);
  border-radius: 8px;
  overflow: auto;
  background: var(--pre-bg);
  box-shadow: var(--code-shadow, none);
}
pre code {
  padding: 0;
  border: 0;
  background: transparent;
  color: inherit;
  white-space: pre;
}
code {
  padding: .18em .42em;
  border: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
  border-radius: 5px;
  background: var(--code-bg);
}
kbd {
  padding: .15rem .35rem;
  border: 1px solid var(--border-strong);
  border-bottom-width: 2px;
  border-radius: 5px;
  background: var(--bg-strong);
}
blockquote {
  margin: 1.25rem 0;
  padding: .8rem 1rem;
  border-left: 4px solid var(--accent);
  border-radius: 0 8px 8px 0;
  color: var(--quote-fg, var(--fg));
  background: var(--quote-bg);
}
blockquote > :first-child { margin-top: 0; }
blockquote > :last-child { margin-bottom: 0; }
table {
  display: block;
  width: 100%;
  overflow-x: auto;
  border-collapse: collapse;
  border-spacing: 0;
}
th, td {
  border: 1px solid var(--border);
  padding: .55rem .75rem;
  vertical-align: top;
}
th {
  color: var(--heading, var(--fg));
  background: var(--bg-strong);
  font-weight: 650;
  text-align: left;
}
tr:nth-child(even) td { background: var(--table-stripe); }
img {
  display: block;
  max-width: 100%;
  height: auto;
  margin: 1.25rem auto;
  border-radius: 8px;
  box-shadow: var(--image-shadow, none);
}
.mermaid {
  margin: 1.25rem 0;
  overflow-x: auto;
  text-align: center;
}
.mermaid svg {
  display: block;
  max-width: 100%;
  height: auto;
  margin: 0 auto;
}
.mermaid-error {
  padding: 1rem;
  border: 1px solid var(--border);
  border-radius: 8px;
  color: var(--muted);
  background: var(--pre-bg);
  text-align: left;
}
hr {
  height: 1px;
  margin: 2.5rem 0;
  border: none;
  background: linear-gradient(to right, transparent, var(--border-strong), transparent);
}
ul, ol { padding-left: 1.5rem; }
li + li { margin-top: .25rem; }
li > ul, li > ol { margin: .35rem 0; }
input[type="checkbox"] { margin-right: .45rem; accent-color: var(--accent); }
mark {
  padding: .05em .2em;
  border-radius: 3px;
  color: #1f2328;
  background: var(--mark-bg);
}
::selection { color: var(--selection-fg, var(--bg)); background: var(--selection-bg, var(--accent)); }
@media (max-width: 680px) {
  .markdown-body { width: min(100% - 1.25rem, 920px); padding: 1.25rem 0 2.5rem; }
  h1 { font-size: 2rem; }
  h2 { font-size: 1.35rem; }
  pre { padding: .85rem; }
  th, td { padding: .45rem .55rem; }
}
"#;

fn theme_css(theme: &Theme) -> &'static str {
    match theme {
        Theme::Auto => {
            r#":root { color-scheme: light dark; --bg: #ffffff; --fg: #20242a; --heading: #111827; --muted: #5f6b7a; --border: #d9dee7; --border-strong: #b7c0cf; --bg-soft: #f6f8fb; --bg-strong: #edf1f7; --pre-bg: #f6f8fb; --code-bg: #eef2f7; --quote-bg: #f6f8fb; --table-stripe: #fafbfc; --accent: #0b57d0; --accent-strong: #063f9e; --image-shadow: 0 16px 42px rgba(31,41,55,.12); }
@media (prefers-color-scheme: dark) {
  :root { --bg: #0d1117; --fg: #c9d1d9; --heading: #f0f6fc; --muted: #8b949e; --border: #30363d; --border-strong: #484f58; --bg-soft: #161b22; --bg-strong: #1f242c; --pre-bg: #161b22; --code-bg: #1f242c; --quote-bg: #161b22; --quote-fg: #b8c1cc; --table-stripe: rgba(110,118,129,.1); --accent: #58a6ff; --accent-strong: #79c0ff; --shadow: 0 18px 56px rgba(0,0,0,.32); --selection-fg: #0d1117; }
}"#
        }
        Theme::Minimal => r#":root { color-scheme: light dark; }"#,
        Theme::Light => {
            r#":root { color-scheme: light; --bg: #ffffff; --fg: #20242a; --heading: #111827; --muted: #5f6b7a; --border: #d9dee7; --border-strong: #b7c0cf; --bg-soft: #f6f8fb; --bg-strong: #edf1f7; --pre-bg: #f6f8fb; --code-bg: #eef2f7; --quote-bg: #f6f8fb; --table-stripe: #fafbfc; --accent: #0b57d0; --accent-strong: #063f9e; --image-shadow: 0 16px 42px rgba(31,41,55,.12); }"#
        }
        Theme::Dark => {
            r#":root { color-scheme: dark; --bg: #0d1117; --fg: #c9d1d9; --heading: #f0f6fc; --muted: #8b949e; --border: #30363d; --border-strong: #484f58; --bg-soft: #161b22; --bg-strong: #1f242c; --pre-bg: #161b22; --code-bg: #1f242c; --quote-bg: #161b22; --quote-fg: #b8c1cc; --table-stripe: rgba(110,118,129,.1); --accent: #58a6ff; --accent-strong: #79c0ff; --shadow: 0 18px 56px rgba(0,0,0,.32); --selection-fg: #0d1117; }"#
        }
        Theme::Solarized => {
            r#":root { color-scheme: light dark; --bg: #fdf6e3; --fg: #657b83; --heading: #586e75; --muted: #839496; --border: #d8cfb8; --border-strong: #b8ac92; --bg-soft: #eee8d5; --bg-strong: #e8dfc8; --pre-bg: #eee8d5; --code-bg: #eee8d5; --quote-bg: #f4edda; --table-stripe: rgba(147,161,161,.13); --accent: #268bd2; --accent-strong: #00629d; --selection-fg: #fdf6e3; }
@media (prefers-color-scheme: dark) {
  :root { --bg: #002b36; --fg: #93a1a1; --heading: #eee8d5; --muted: #839496; --border: #174652; --border-strong: #2a6673; --bg-soft: #073642; --bg-strong: #0b4250; --pre-bg: #073642; --code-bg: #073642; --quote-bg: #06323d; --table-stripe: rgba(131,148,150,.1); --accent: #2aa198; --accent-strong: #268bd2; --selection-fg: #002b36; }
}"#
        }
        Theme::Sepia => {
            r#":root { color-scheme: light; --bg: #f6efdf; --fg: #514131; --heading: #342719; --muted: #7f6a55; --border: #d8c6aa; --border-strong: #bfa787; --bg-soft: #fbf7ee; --bg-strong: #ecdfca; --pre-bg: #eee2cf; --code-bg: #eadcc5; --quote-bg: #f0e5d3; --table-stripe: rgba(145,111,73,.08); --accent: #a45518; --accent-strong: #733910; --mark-bg: #ffe08a; --image-shadow: 0 16px 44px rgba(87,64,41,.16); }"#
        }
        Theme::SolarizedLight => {
            r#":root { color-scheme: light; --bg: #fdf6e3; --fg: #657b83; --heading: #586e75; --muted: #839496; --border: #d8cfb8; --border-strong: #b8ac92; --bg-soft: #eee8d5; --bg-strong: #e8dfc8; --pre-bg: #eee8d5; --code-bg: #eee8d5; --quote-bg: #f4edda; --table-stripe: rgba(147,161,161,.13); --accent: #268bd2; --accent-strong: #00629d; --selection-fg: #fdf6e3; }"#
        }
        Theme::SolarizedDark => {
            r#":root { color-scheme: dark; --bg: #002b36; --fg: #93a1a1; --heading: #eee8d5; --muted: #839496; --border: #174652; --border-strong: #2a6673; --bg-soft: #073642; --bg-strong: #0b4250; --pre-bg: #073642; --code-bg: #073642; --quote-bg: #06323d; --table-stripe: rgba(131,148,150,.1); --accent: #2aa198; --accent-strong: #268bd2; --selection-fg: #002b36; }"#
        }
        Theme::Github => {
            r#":root { color-scheme: light dark; --bg: #ffffff; --fg: #24292f; --heading: #1f2328; --muted: #57606a; --border: #d0d7de; --border-strong: #afb8c1; --bg-soft: #f6f8fa; --bg-strong: #eaeef2; --pre-bg: #f6f8fa; --code-bg: rgba(175,184,193,.2); --quote-bg: #f6f8fa; --table-stripe: #f6f8fa; --accent: #0969da; --accent-strong: #0550ae; }
@media (prefers-color-scheme: dark) {
  :root { --bg: #0d1117; --fg: #c9d1d9; --heading: #f0f6fc; --muted: #8b949e; --border: #30363d; --border-strong: #484f58; --bg-soft: #161b22; --bg-strong: #21262d; --pre-bg: #161b22; --code-bg: rgba(110,118,129,.4); --quote-bg: #161b22; --quote-fg: #b8c1cc; --table-stripe: rgba(110,118,129,.1); --accent: #58a6ff; --accent-strong: #79c0ff; --shadow: 0 18px 56px rgba(0,0,0,.32); --selection-fg: #0d1117; }
}"#
        }
        Theme::GithubLight => {
            r#":root { color-scheme: light; --bg: #ffffff; --fg: #24292f; --heading: #1f2328; --muted: #57606a; --border: #d0d7de; --border-strong: #afb8c1; --bg-soft: #f6f8fa; --bg-strong: #eaeef2; --pre-bg: #f6f8fa; --code-bg: rgba(175,184,193,.2); --quote-bg: #f6f8fa; --table-stripe: #f6f8fa; --accent: #0969da; --accent-strong: #0550ae; }"#
        }
        Theme::GithubDark => {
            r#":root { color-scheme: dark; --bg: #0d1117; --fg: #c9d1d9; --heading: #f0f6fc; --muted: #8b949e; --border: #30363d; --border-strong: #484f58; --bg-soft: #161b22; --bg-strong: #21262d; --pre-bg: #161b22; --code-bg: rgba(110,118,129,.4); --quote-bg: #161b22; --quote-fg: #b8c1cc; --table-stripe: rgba(110,118,129,.1); --accent: #58a6ff; --accent-strong: #79c0ff; --shadow: 0 18px 56px rgba(0,0,0,.32); --selection-fg: #0d1117; }"#
        }
        Theme::Nord => {
            r#":root { color-scheme: dark; --bg: #2e3440; --fg: #d8dee9; --heading: #eceff4; --muted: #a9b3c1; --border: #4c566a; --border-strong: #66738a; --bg-soft: #3b4252; --bg-strong: #434c5e; --pre-bg: #242933; --code-bg: #3b4252; --quote-bg: #333b4a; --table-stripe: rgba(216,222,233,.06); --accent: #88c0d0; --accent-strong: #8fbcbb; --mark-bg: #ebcb8b; --selection-fg: #2e3440; --selection-bg: #88c0d0; --shadow: 0 20px 56px rgba(0,0,0,.28); }"#
        }
        Theme::Dracula => {
            r#":root { color-scheme: dark; --bg: #282a36; --fg: #f8f8f2; --heading: #ffffff; --muted: #b6b6c8; --border: #4a4d62; --border-strong: #62677f; --bg-soft: #343746; --bg-strong: #3d4051; --pre-bg: #1f212b; --code-bg: #3a3d4d; --quote-bg: #313442; --table-stripe: rgba(248,248,242,.06); --accent: #8be9fd; --accent-strong: #ff79c6; --mark-bg: #f1fa8c; --selection-fg: #282a36; --selection-bg: #8be9fd; --shadow: 0 20px 60px rgba(0,0,0,.34); }"#
        }
        Theme::Gruvbox => {
            r#":root { color-scheme: light dark; --bg: #fbf1c7; --fg: #3c3836; --heading: #282828; --muted: #7c6f64; --border: #d5c4a1; --border-strong: #bdae93; --bg-soft: #f2e5bc; --bg-strong: #ebdbb2; --pre-bg: #f2e5bc; --code-bg: #ebdbb2; --quote-bg: #f2e5bc; --table-stripe: rgba(60,56,54,.05); --accent: #076678; --accent-strong: #9d0006; --mark-bg: #fabd2f; --selection-fg: #282828; --selection-bg: #d79921; --image-shadow: 0 18px 48px rgba(60,56,54,.14); }
@media (prefers-color-scheme: dark) {
  :root { --bg: #282828; --fg: #ebdbb2; --heading: #fbf1c7; --muted: #bdae93; --border: #504945; --border-strong: #665c54; --bg-soft: #32302f; --bg-strong: #3c3836; --pre-bg: #1d2021; --code-bg: #3c3836; --quote-bg: #32302f; --table-stripe: rgba(235,219,178,.06); --accent: #83a598; --accent-strong: #fabd2f; --mark-bg: #d79921; --selection-fg: #282828; --selection-bg: #fabd2f; --shadow: 0 18px 56px rgba(0,0,0,.3); }
}"#
        }
        Theme::GruvboxLight => {
            r#":root { color-scheme: light; --bg: #fbf1c7; --fg: #3c3836; --heading: #282828; --muted: #7c6f64; --border: #d5c4a1; --border-strong: #bdae93; --bg-soft: #f2e5bc; --bg-strong: #ebdbb2; --pre-bg: #f2e5bc; --code-bg: #ebdbb2; --quote-bg: #f2e5bc; --table-stripe: rgba(60,56,54,.05); --accent: #076678; --accent-strong: #9d0006; --mark-bg: #fabd2f; --selection-fg: #282828; --selection-bg: #d79921; --image-shadow: 0 18px 48px rgba(60,56,54,.14); }"#
        }
        Theme::GruvboxDark => {
            r#":root { color-scheme: dark; --bg: #282828; --fg: #ebdbb2; --heading: #fbf1c7; --muted: #bdae93; --border: #504945; --border-strong: #665c54; --bg-soft: #32302f; --bg-strong: #3c3836; --pre-bg: #1d2021; --code-bg: #3c3836; --quote-bg: #32302f; --table-stripe: rgba(235,219,178,.06); --accent: #83a598; --accent-strong: #fabd2f; --mark-bg: #d79921; --selection-fg: #282828; --selection-bg: #fabd2f; --shadow: 0 18px 56px rgba(0,0,0,.3); }"#
        }
        Theme::Catppuccin => {
            r#":root { color-scheme: light dark; --bg: #eff1f5; --fg: #4c4f69; --heading: #3c3f58; --muted: #6c6f85; --border: #bcc0cc; --border-strong: #9ca0b0; --bg-soft: #e6e9ef; --bg-strong: #dce0e8; --pre-bg: #e6e9ef; --code-bg: #dce0e8; --quote-bg: #e6e9ef; --table-stripe: rgba(76,79,105,.05); --accent: #1e66f5; --accent-strong: #8839ef; --mark-bg: #df8e1d; --selection-fg: #eff1f5; --selection-bg: #1e66f5; --image-shadow: 0 18px 48px rgba(76,79,105,.14); }
@media (prefers-color-scheme: dark) {
  :root { --bg: #1e1e2e; --fg: #cdd6f4; --heading: #f5e0dc; --muted: #a6adc8; --border: #45475a; --border-strong: #585b70; --bg-soft: #313244; --bg-strong: #383a4f; --pre-bg: #181825; --code-bg: #313244; --quote-bg: #262738; --table-stripe: rgba(205,214,244,.06); --accent: #89b4fa; --accent-strong: #f5c2e7; --mark-bg: #f9e2af; --selection-fg: #1e1e2e; --selection-bg: #89b4fa; --shadow: 0 20px 60px rgba(0,0,0,.34); }
}"#
        }
        Theme::CatppuccinLatte => {
            r#":root { color-scheme: light; --bg: #eff1f5; --fg: #4c4f69; --heading: #3c3f58; --muted: #6c6f85; --border: #bcc0cc; --border-strong: #9ca0b0; --bg-soft: #e6e9ef; --bg-strong: #dce0e8; --pre-bg: #e6e9ef; --code-bg: #dce0e8; --quote-bg: #e6e9ef; --table-stripe: rgba(76,79,105,.05); --accent: #1e66f5; --accent-strong: #8839ef; --mark-bg: #df8e1d; --selection-fg: #eff1f5; --selection-bg: #1e66f5; --image-shadow: 0 18px 48px rgba(76,79,105,.14); }"#
        }
        Theme::CatppuccinMocha => {
            r#":root { color-scheme: dark; --bg: #1e1e2e; --fg: #cdd6f4; --heading: #f5e0dc; --muted: #a6adc8; --border: #45475a; --border-strong: #585b70; --bg-soft: #313244; --bg-strong: #383a4f; --pre-bg: #181825; --code-bg: #313244; --quote-bg: #262738; --table-stripe: rgba(205,214,244,.06); --accent: #89b4fa; --accent-strong: #f5c2e7; --mark-bg: #f9e2af; --selection-fg: #1e1e2e; --selection-bg: #89b4fa; --shadow: 0 20px 60px rgba(0,0,0,.34); }"#
        }
        Theme::HighContrast => {
            r#":root { color-scheme: dark; --bg: #000000; --fg: #ffffff; --heading: #ffffff; --muted: #d7d7d7; --border: #9a9a9a; --border-strong: #ffffff; --bg-soft: #111111; --bg-strong: #1f1f1f; --pre-bg: #080808; --code-bg: #1a1a1a; --quote-bg: #101010; --table-stripe: #111111; --accent: #7dd3fc; --accent-strong: #fef08a; --mark-bg: #fef08a; --selection-fg: #000000; --selection-bg: #fef08a; --code-shadow: inset 0 0 0 1px #ffffff; }"#
        }
        Theme::Paper => {
            r#":root { color-scheme: light; --bg: #fbfaf7; --fg: #24211d; --heading: #151310; --muted: #686159; --border: #ded8cc; --border-strong: #bfb6a6; --bg-soft: #f4f1eb; --bg-strong: #ebe6dc; --pre-bg: #f1eee7; --code-bg: #eee9df; --quote-bg: #f6f2ea; --table-stripe: rgba(49,44,38,.04); --accent: #2f6f73; --accent-strong: #8a4b25; --mark-bg: #fde68a; --image-shadow: 0 20px 50px rgba(37,32,26,.13); }"#
        }
        Theme::Slate => {
            r#":root { color-scheme: dark; --bg: #111827; --fg: #d7dde7; --heading: #f8fafc; --muted: #9aa6b6; --border: #334155; --border-strong: #475569; --bg-soft: #1f2937; --bg-strong: #273449; --pre-bg: #0f172a; --code-bg: #1e293b; --quote-bg: #182235; --table-stripe: rgba(148,163,184,.08); --accent: #38bdf8; --accent-strong: #a7f3d0; --mark-bg: #fde68a; --selection-fg: #111827; --selection-bg: #38bdf8; --shadow: 0 22px 60px rgba(0,0,0,.34); }"#
        }
    }
}

fn mermaid_theme(theme: &Theme) -> &'static str {
    match theme {
        Theme::Auto
        | Theme::Minimal
        | Theme::Solarized
        | Theme::Github
        | Theme::Gruvbox
        | Theme::Catppuccin => "auto",
        Theme::Dark
        | Theme::SolarizedDark
        | Theme::Nord
        | Theme::Dracula
        | Theme::GithubDark
        | Theme::GruvboxDark
        | Theme::CatppuccinMocha
        | Theme::HighContrast
        | Theme::Slate => "dark",
        Theme::Light
        | Theme::SolarizedLight
        | Theme::Sepia
        | Theme::GithubLight
        | Theme::GruvboxLight
        | Theme::CatppuccinLatte
        | Theme::Paper => "default",
    }
}

const MERMAID_SCRIPT: &str = r#"<script type="module">
  const blocks = document.querySelectorAll('pre > code.language-mermaid');
  const diagrams = [];
  for (const code of blocks) {
    const diagram = document.createElement('div');
    diagram.className = 'mermaid';
    diagram.textContent = code.textContent;
    code.parentElement.replaceWith(diagram);
    diagrams.push({ element: diagram, source: code.textContent });
  }

  if (diagrams.length > 0) {
    const showErrors = (error) => {
      console.error('Unable to render Mermaid diagram', error);
      for (const { element, source } of diagrams) {
        if (!element.hasAttribute('data-processed')) {
          element.classList.add('mermaid-error');
          element.setAttribute('role', 'alert');
          element.textContent = `Unable to render Mermaid diagram:\n${source}`;
        }
      }
    };

    try {
      const { default: mermaid } = await import(
        'https://cdn.jsdelivr.net/npm/mermaid@11/dist/mermaid.esm.min.mjs'
      );
      const configuredTheme = document.documentElement.dataset.mermaidTheme;
      const prefersDark = window.matchMedia('(prefers-color-scheme: dark)');

      const renderDiagrams = async () => {
        for (const { element, source } of diagrams) {
          element.classList.remove('mermaid-error');
          element.removeAttribute('data-processed');
          element.removeAttribute('role');
          element.textContent = source;
        }

        const theme = configuredTheme === 'auto'
          ? (prefersDark.matches ? 'dark' : 'default')
          : configuredTheme;
        mermaid.initialize({ startOnLoad: false, securityLevel: 'strict', theme });
        await mermaid.run({
          nodes: diagrams.map(({ element }) => element),
          suppressErrors: true,
        });
      };

      await renderDiagrams();
      if (configuredTheme === 'auto') {
        prefersDark.addEventListener('change', () => {
          void renderDiagrams().catch(showErrors);
        });
      }
    } catch (error) {
      showErrors(error);
    }
  }
</script>"#;

fn render_markdown_to_html(md: &str, title: &str, with_live_reload: bool, theme: &Theme) -> String {
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_FOOTNOTES);
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    opts.insert(Options::ENABLE_TASKLISTS);
    opts.insert(Options::ENABLE_HEADING_ATTRIBUTES);
    let parser = MdParser::new_ext(md, opts);
    let mut body = String::new();
    html::push_html(&mut body, parser);

    let live = if with_live_reload {
        r#"
<script>
  (function(){
    const es = new EventSource('/events');
    es.addEventListener('message', function(ev){
      if(ev.data === 'reload'){ location.reload(); }
    });
    es.onerror = function(){ /* quietly retry */ };
  })();
  // Preserve scroll on reload
  window.addEventListener('beforeunload', function(){ sessionStorage.setItem('mdv_scroll', window.scrollY); });
  window.addEventListener('load', function(){ const y = sessionStorage.getItem('mdv_scroll'); if(y) window.scrollTo(0, +y); });
</script>
"#
    } else {
        ""
    };

    let style = format!("{}{}", BASE_CSS, theme_css(theme));
    format!(
        r#"<!doctype html>
<html lang="en" data-mermaid-theme="{}">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>{}</title>
  <style>{}</style>
</head>
<body>
  <main class="markdown-body">
  {}
  </main>
  {}
  {}
</body>
</html>
"#,
        mermaid_theme(theme),
        html_escape::encode_text(title),
        style,
        body,
        MERMAID_SCRIPT,
        live
    )
}

#[derive(Clone)]
struct AppState {
    html: Arc<RwLock<String>>,           // current rendered HTML
    tx: broadcast::Sender<&'static str>, // for reload notifications
    base_dir: PathBuf,                   // directory of the markdown file
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let md_path = cli.file;
    let theme = cli.theme.clone();
    if !md_path.exists() {
        anyhow::bail!("File not found: {}", md_path.display());
    }

    if cli.watch {
        run_watch_mode(md_path, theme).await
    } else {
        run_once(md_path, theme)
    }
}

fn read_file(path: &Path) -> Result<String> {
    let content =
        fs::read_to_string(path).with_context(|| format!("Failed to read {}", path.display()))?;
    Ok(content)
}

fn run_once(path: PathBuf, theme: Theme) -> Result<()> {
    let md = read_file(&path)?;
    let title = path.file_name().and_then(|s| s.to_str()).unwrap_or("mdv");
    let html = render_markdown_to_html(&md, title, /*with_live_reload=*/ false, &theme);

    let tmp_dir = std::env::temp_dir();
    let file_name = format!(
        "mdv-{}.html",
        time::OffsetDateTime::now_utc().unix_timestamp()
    );
    let out = tmp_dir.join(file_name);
    fs::write(&out, html).with_context(|| format!("Failed to write {}", out.display()))?;

    let url = format!("file://{}", out.display());
    let _ = webbrowser::open(&url);
    println!("Opened {} in your browser.", url);
    Ok(())
}

async fn run_watch_mode(path: PathBuf, theme: Theme) -> Result<()> {
    let initial_md = read_file(&path)?;
    let title = path.file_name().and_then(|s| s.to_str()).unwrap_or("mdv");
    let initial_html = render_markdown_to_html(&initial_md, title, true, &theme);
    let base_dir = path.parent().unwrap_or(Path::new(".")).to_path_buf();

    let (tx, _rx) = broadcast::channel::<&'static str>(10);
    let state = AppState {
        html: Arc::new(RwLock::new(initial_html)),
        tx,
        base_dir,
    };

    let app = Router::new()
        .route("/", get(index))
        .route("/events", get(events))
        .route("/{*path}", get(static_file))
        .with_state(state.clone());

    // Bind to a random local port
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let addr = listener.local_addr()?;
    let url = format!("http://{}:{}/", addr.ip(), addr.port());

    // Spawn server task
    let server = axum::serve(listener, app.into_make_service());

    println!("Watching {}", path.display());
    println!("Open: {}", url);
    let _ = webbrowser::open(&url);

    let html_ref = state.html.clone();
    let title_string = title.to_string();
    let theme_clone = theme.clone();
    let path_clone = path.clone();

    // Async task: poll the file periodically for changes and re-render
    let reloader = async move {
        let mut last_mod: Option<SystemTime> = None;
        let mut tick = interval(Duration::from_millis(300));
        loop {
            tick.tick().await;
            // Check metadata; skip if unchanged
            match fs::metadata(&path_clone) {
                Ok(md) => {
                    let modified = md.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                    if last_mod.map(|m| m == modified).unwrap_or(false) {
                        continue;
                    }
                    last_mod = Some(modified);
                }
                Err(e) => {
                    if e.kind() == std::io::ErrorKind::NotFound {
                        // file temporarily missing (atomic save); try next tick
                        continue;
                    } else {
                        eprintln!("Watch stat error: {}", e);
                        continue;
                    }
                }
            }

            // small delay to coalesce rapid writes
            sleep(Duration::from_millis(40)).await;
            // Retry read on NotFound a few times
            let read_attempt = || fs::read_to_string(&path_clone);
            let new_md = {
                let mut res = read_attempt();
                if let Err(ref e) = res {
                    if e.kind() == std::io::ErrorKind::NotFound {
                        let mut tries = 0;
                        while tries < 8 {
                            sleep(Duration::from_millis(50)).await;
                            match read_attempt() {
                                Ok(s) => {
                                    res = Ok(s);
                                    break;
                                }
                                Err(e2) if e2.kind() == std::io::ErrorKind::NotFound => {
                                    tries += 1;
                                    continue;
                                }
                                Err(e2) => {
                                    res = Err(e2);
                                    break;
                                }
                            }
                        }
                    }
                }
                res
            };
            match new_md {
                Ok(new_md) => {
                    let new_html =
                        render_markdown_to_html(&new_md, &title_string, true, &theme_clone);
                    {
                        let mut locked = html_ref.write().await;
                        *locked = new_html;
                    }
                    let _ = state.tx.send("reload");
                }
                Err(e) => {
                    eprintln!("Watch read error: {}", e);
                }
            }
        }
    };

    // Run server and reloader concurrently; allow Ctrl-C to stop
    select! {
        _ = tokio::signal::ctrl_c() => {
            println!("Stopping mdv...");
        }
        _ = server => {
            // server ended unexpectedly
        }
        _ = reloader => {}
    }

    Ok(())
}

async fn index(State(state): State<AppState>) -> Html<String> {
    let html = state.html.read().await.clone();
    Html(html)
}

async fn events(
    State(state): State<AppState>,
) -> Sse<impl Stream<Item = Result<Event, std::convert::Infallible>>> {
    let rx = state.tx.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|msg| async move {
        match msg {
            Ok("reload") => Some(Ok(Event::default().data("reload"))),
            _ => None,
        }
    });
    Sse::new(stream)
}

async fn static_file(
    State(state): State<AppState>,
    AxPath(req_path): AxPath<String>,
) -> impl IntoResponse {
    // sanitize: keep only normal components
    let mut clean = PathBuf::new();
    for comp in Path::new(&req_path).components() {
        if let std::path::Component::Normal(p) = comp {
            clean.push(p);
        }
    }
    if clean.as_os_str().is_empty() {
        return (StatusCode::NOT_FOUND, "").into_response();
    }
    let candidate = state.base_dir.join(clean);
    // Best-effort traversal guard: ensure path is within base_dir when canonicalized
    let canonical = match candidate.canonicalize() {
        Ok(p) => p,
        Err(_) => return (StatusCode::NOT_FOUND, "").into_response(),
    };
    let base_canon = match state.base_dir.canonicalize() {
        Ok(p) => p,
        Err(_) => state.base_dir.clone(),
    };
    if !canonical.starts_with(&base_canon) {
        return (StatusCode::FORBIDDEN, "").into_response();
    }
    match fs::read(&canonical) {
        Ok(bytes) => {
            let mime = mime_guess::from_path(&canonical).first_or_octet_stream();
            let mut resp = bytes.into_response();
            resp.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_str(mime.as_ref())
                    .unwrap_or(HeaderValue::from_static("application/octet-stream")),
            );
            resp
        }
        Err(_) => (StatusCode::NOT_FOUND, "").into_response(),
    }
}

mod html_escape {
    // Minimal escaping for <title/attrs>
    pub fn encode_text(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&#39;")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_mermaid_fences_for_client_side_conversion() {
        let rendered = render_markdown_to_html(
            "```mermaid\ngraph TD\n  A --> B\n```",
            "diagram.md",
            false,
            &Theme::Auto,
        );

        assert!(rendered.contains("<code class=\"language-mermaid\">graph TD"));
        assert!(rendered.contains("code.language-mermaid"));
        assert!(rendered.contains("data-mermaid-theme=\"auto\""));
        assert!(rendered.contains("mermaid@11/dist/mermaid.esm.min.mjs"));
        assert!(rendered.contains("prefersDark.addEventListener('change'"));
        assert!(rendered.contains("element.textContent = source"));
    }

    #[test]
    fn selects_a_mermaid_theme_that_matches_the_page_theme() {
        assert_eq!(mermaid_theme(&Theme::Light), "default");
        assert_eq!(mermaid_theme(&Theme::Dark), "dark");
        assert_eq!(mermaid_theme(&Theme::Auto), "auto");
        assert_eq!(mermaid_theme(&Theme::Solarized), "auto");
        assert_eq!(mermaid_theme(&Theme::Gruvbox), "auto");
        assert_eq!(mermaid_theme(&Theme::GruvboxLight), "default");
        assert_eq!(mermaid_theme(&Theme::Github), "auto");
        assert_eq!(mermaid_theme(&Theme::GithubDark), "dark");
        assert_eq!(mermaid_theme(&Theme::Catppuccin), "auto");
        assert_eq!(mermaid_theme(&Theme::CatppuccinLatte), "default");
    }

    #[test]
    fn paired_themes_follow_the_system_color_scheme() {
        for theme in [
            Theme::Auto,
            Theme::Solarized,
            Theme::Github,
            Theme::Gruvbox,
            Theme::Catppuccin,
        ] {
            assert!(theme_css(&theme).contains("@media (prefers-color-scheme: dark)"));
        }
    }
}

// end
