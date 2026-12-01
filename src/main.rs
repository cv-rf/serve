use axum::{
    Router,
    extract::State,
    http::{StatusCode, Uri},
    response::{Html, IntoResponse, Response},
};
use clap::Parser;
use std::{
    net::{SocketAddr, UdpSocket},
    path::{Path, PathBuf},
    sync::Arc,
};
use tower::ServiceExt;
use tower_http::{cors::CorsLayer, services::ServeDir, trace::TraceLayer};

#[derive(Parser)]
#[command(
    name = "serve",
    version = env!("FULL_VERSION"),
    about = "Instant zero-config static HTTP file server"
)]
struct Args {
    /// Directory to serve
    #[arg(default_value = ".")]
    dir: PathBuf,

    /// Port to listen on
    #[arg(short, long, default_value_t = 8080)]
    port: u16,

    /// Address to bind to
    #[arg(short, long, default_value = "0.0.0.0")]
    bind: String,

    /// Enable permissive CORS headers
    #[arg(long)]
    cors: bool,
}

fn local_lan_ip() -> Option<String> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("1.1.1.1:80").ok()?;
    Some(socket.local_addr().ok()?.ip().to_string())
}

async fn handle_request(
    State(root): State<Arc<PathBuf>>,
    uri: Uri,
    req: axum::extract::Request,
) -> Response {
    let rel_path = uri.path().trim_start_matches('/');
    let target = root.join(rel_path);

    // Prevent path traversal outside root
    if let Ok(canonical) = target.canonicalize() {
        if !canonical.starts_with(&*root) {
            return (StatusCode::FORBIDDEN, "Forbidden").into_response();
        }
        if canonical.is_dir() && !canonical.join("index.html").exists() {
            return render_dir(&canonical, uri.path()).into_response();
        }
    }

    match ServeDir::new(&*root)
        .append_index_html_on_directories(true)
        .oneshot(req)
        .await
    {
        Ok(res) => res.into_response(),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "Server error").into_response(),
    }
}

fn render_dir(dir: &Path, url_path: &str) -> Html<String> {
    let mut entries = Vec::new();
    if let Ok(read_dir) = std::fs::read_dir(dir) {
        for entry in read_dir.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            entries.push((is_dir, name, size));
        }
    }
    entries.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
    });

    let base = if url_path.ends_with('/') {
        url_path.to_string()
    } else {
        format!("{url_path}/")
    };

    let mut rows = String::new();
    if url_path != "/" {
        rows.push_str(r#"<tr><td><a href="../">../</a></td><td>-</td></tr>"#);
    }
    for (is_dir, name, size) in entries {
        let display = if is_dir {
            format!("{name}/")
        } else {
            name.clone()
        };
        let size_str = if is_dir {
            "-".into()
        } else {
            format_bytes(size)
        };
        rows.push_str(&format!(
            r#"<tr><td><a href="{base}{display}">{display}</a></td><td>{size_str}</td></tr>"#
        ));
    }

    Html(format!(
        r#"<!doctype html>
<html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale">
<title>Index of {url_path}</title>
<style>
  body {{ font-family: ui-monospace, monospace; background: #111; color: #eee; max-width: 820px; margin: 2rem auto; padding: 0 1rem; }}
  table {{ width: 100%; border-collapse: collapse; }}
  td, th {{ text-align: left; padding: .45rem .5rem; border-bottom: 1px solid #262626; }}
  a {{ color: #8b5cf6; text-decoration: none; }}
  a:hover {{ text-decoration: underline; }}
</style></head>
<body><h3>Index of {url_path}</h3><table><tr><th>Name</th><th>Size</th></tr>{rows}</table></body></html>"#
    ))
}

fn format_bytes(b: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB"];
    let mut val = b as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx < UNITS.len() - 1 {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{b} B")
    } else {
        format!("{val:.1} {}", UNITS[idx])
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_target(false)
        .compact()
        .init();

    let args = Args::parse();
    let root = Arc::new(args.dir.canonicalize()?);

    let mut app = Router::new()
        .fallback(handle_request)
        .with_state(root.clone())
        .layer(TraceLayer::new_for_http());

    if args.cors {
        app = app.layer(CorsLayer::permissive());
    }

    let addr: SocketAddr = format!("{}:{}", args.bind, args.port).parse()?;
    let listener = tokio::net::TcpListener::bind(addr).await?;

    println!("Serving {} ({})", root.display(), env!("FULL_VERSION"));
    println!("  Local:   http://127.0.0.1:{}", args.port);
    if args.bind == "0.0.0.0" {
        if let Some(ip) = local_lan_ip() {
            println!("  Network: http://{ip}:{}", args.port);
        }
    }

    axum::serve(listener, app).await?;
    Ok(())
}
