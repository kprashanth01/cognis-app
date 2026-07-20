#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:4000").await?;

    axum::serve(listener, cognis_backend::app_from_env().await?).await?;

    Ok(())
}
