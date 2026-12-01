use axum::Router;
use clap::Parser;
use std::{net::SocketAddr, path::PathBuf};
use tower_http::{cors::CorsLayer, services::ServeDir, trace::TraceLayer};

#[derive(Parser)]
#[command(
    name = "serve",
    version = env!("FULL_VERSION"),
    about = "Small ass local web server"
)]
struct Args {
    #[arg(default_value = ".")]
    dir: PathBuf,

    #[arg(short, long, default_value_t = 8080)]
    port: u16,

    #[arg(short, long, default_value = "0.0.0.0")]
    bind: String,

    #[arg(long)]
    cors: bool,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_target(false)
        .compact()
        .init();

    let args = Args::parse();
    let root = args.dir.canonicalize()?;

    let mut app = Router::new()
        .fallback_service(ServeDir::new(&root).append_index_html_on_directories(true))
        .layer(TraceLayer::new_for_http());

    if args.cors {
        app = app.layer(CorsLayer::permissive());
    }

    let addr: SocketAddr = format!("{}:{}", args.bind, args.port).parse()?;
    let listener = tokio::net::TcpListener::bind(addr).await?;

    println!("Serving {} on http://{}", root.display(), addr);
    axum::serve(listener, app).await?;
    Ok(())
}
