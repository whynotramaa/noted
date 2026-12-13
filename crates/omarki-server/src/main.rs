use clap::Parser;

#[derive(Parser)]
#[command(name = "omarki-server", about = "Sync server for Omarki files")]
struct Args {
    #[arg(long, default_value = "127.0.0.1:7417")]
    addr: String,
    #[arg(long, default_value = "./omarki-data")]
    data: std::path::PathBuf,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    std::fs::create_dir_all(&args.data)?;
    let app = omarki_server::Server::new(&args.data).router();
    let listener = tokio::net::TcpListener::bind(&args.addr).await?;
    eprintln!(
        "omarki-server on {} with data in {}",
        args.addr,
        args.data.display()
    );
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
