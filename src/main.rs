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
    response::{Html, IntoResponse, sse::{Event, Sse}},
    routing::get,
    Router,
};
use clap::{ArgAction, Parser, ValueEnum};
use futures::{Stream, StreamExt};
//
use std::time::SystemTime;
use pulldown_cmark::{Options, Parser as MdParser, html};
use tokio::{select, sync::{broadcast, RwLock}, time::{sleep, interval}, net::TcpListener};
use tokio_stream::wrappers::BroadcastStream;

#[derive(ValueEnum, Clone, Debug)]
enum Theme {
    Minimal,
    Light,
    Dark,
    #[clap(name = "solarized-light", alias = "sol-light")]
    SolarizedLight,
    #[clap(name = "solarized-dark", alias = "sol-dark")]
    SolarizedDark,
    Sepia,
    Github,
}

#[derive(Parser, Debug)]
#[command(author, version, about = "Markdown viewer: mdv <file.md> [-w]")]
struct Cli {
    /// Watch file for changes and live-reload in browser
    #[arg(short = 'w', long = "watch", action = ArgAction::SetTrue)]
    watch: bool,

    /// Theme for built-in styles
    #[arg(short = 't', long = "theme", value_enum, default_value_t = Theme::Minimal)]
    theme: Theme,

    /// Markdown file to view
    file: PathBuf,
}

const BASE_CSS: &str = r#"
html { font-size: 16px; }
body { margin: 2rem auto; padding: 0 1rem; max-width: 860px; line-height: 1.6; font-family: -apple-system, BlinkMacSystemFont, Segoe UI, Roboto, Helvetica, Arial, Noto Sans, "Apple Color Emoji", "Segoe UI Emoji"; }
h1,h2,h3 { line-height: 1.25; }
pre, code { font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", "Courier New", monospace; }
pre { padding: 0.75rem; border-radius: 6px; overflow: auto; }
code { padding: .2em .4em; border-radius: 4px; }
a { text-decoration: none; }
a:hover { text-decoration: underline; }
blockquote { margin: 1rem 0; padding: .5rem 1rem; border-left: 4px solid; }
table { border-collapse: collapse; }
th, td { border: 1px solid; padding: .4rem .6rem; }
img { max-width: 100%; height: auto; }
hr { border: none; border-top: 1px solid; margin: 2rem 0; }
"#;

fn theme_css(theme: &Theme) -> &'static str {
    match theme {
        Theme::Minimal => r#":root { color-scheme: light dark; } body { color: inherit; background: transparent; } pre { background: rgba(127,127,127,0.08);} code { background: rgba(127,127,127,0.12);} a { color: #0b57d0;} blockquote { border-color: rgba(127,127,127,0.35); background: rgba(127,127,127,0.08);} th, td, hr { border-color: rgba(127,127,127,0.35);} "#,
        Theme::Light => r#":root { color-scheme: light; } body { color: #1f2328; background: #ffffff; } pre { background: #f6f8fa;} code { background: #f2f4f8;} a { color: #0b57d0;} blockquote { border-color: #d0d7de; background: #f6f8fa;} th, td, hr { border-color: #d0d7de;} "#,
        Theme::Dark => r#":root { color-scheme: dark; } body { color: #c9d1d9; background: #0d1117; } pre { background: #161b22;} code { background: #1f242c;} a { color: #58a6ff;} blockquote { border-color: #30363d; background: #161b22;} th, td, hr { border-color: #30363d;} "#,
        Theme::Sepia => r#":root { color-scheme: light; } body { color: #5b4636; background: #f4ecd8; } pre { background: #efe6d6;} code { background: #efe6d6;} a { color: #b75e00;} blockquote { border-color: #d8c8ad; background: #efe6d6;} th, td, hr { border-color: #d8c8ad;} "#,
        Theme::SolarizedLight => r#":root { color-scheme: light; } body { color: #657b83; background: #fdf6e3; } pre { background: #eee8d5;} code { background: #eee8d5;} a { color: #268bd2;} blockquote { border-color: #93a1a1; background: #eee8d5;} th, td, hr { border-color: #93a1a1;} "#,
        Theme::SolarizedDark => r#":root { color-scheme: dark; } body { color: #93a1a1; background: #002b36; } pre { background: #073642;} code { background: #073642;} a { color: #268bd2;} blockquote { border-color: #0a5365; background: #073642;} th, td, hr { border-color: #0a5365;} "#,
        Theme::Github => r#":root { color-scheme: light; } body { color: #24292e; background: #ffffff; } pre { background: #f6f8fa;} code { background: #f6f8fa;} a { color: #0969da;} blockquote { border-color: #d0d7de; background: #f6f8fa;} th, td, hr { border-color: #d0d7de;} "#,
    }
}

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

    let live = if with_live_reload { r#"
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
"# } else { "" };

    let style = format!("{}{}", BASE_CSS, theme_css(theme));
    format!(r#"<!doctype html>
<html lang="en">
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
</body>
</html>
"#, html_escape::encode_text(title), style, body, live)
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
    let content = fs::read_to_string(path)
        .with_context(|| format!("Failed to read {}", path.display()))?;
    Ok(content)
}

fn run_once(path: PathBuf, theme: Theme) -> Result<()> {
    let md = read_file(&path)?;
    let title = path.file_name().and_then(|s| s.to_str()).unwrap_or("mdv");
    let html = render_markdown_to_html(&md, title, /*with_live_reload=*/false, &theme);

    let tmp_dir = std::env::temp_dir();
    let file_name = format!("mdv-{}.html", time::OffsetDateTime::now_utc().unix_timestamp());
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
    let state = AppState { html: Arc::new(RwLock::new(initial_html)), tx, base_dir };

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
                                Ok(s) => { res = Ok(s); break; }
                                Err(e2) if e2.kind() == std::io::ErrorKind::NotFound => { tries += 1; continue; }
                                Err(e2) => { res = Err(e2); break; }
                            }
                        }
                    }
                }
                res
            };
            match new_md {
                Ok(new_md) => {
                    let new_html = render_markdown_to_html(&new_md, &title_string, true, &theme_clone);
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

async fn events(State(state): State<AppState>) -> Sse<impl Stream<Item = Result<Event, std::convert::Infallible>>> {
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
        if let std::path::Component::Normal(p) = comp { clean.push(p); }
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
                HeaderValue::from_str(mime.as_ref()).unwrap_or(HeaderValue::from_static("application/octet-stream")),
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

// end
