// usage: iroh-client <ticket-file> '<opts-json>'
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let ticket = std::fs::read_to_string(&a[1])?;
    let o: remote_iroh::net::ClientOpts = serde_json::from_str(&a[2])?;
    let r = remote_iroh::net::client(ticket.trim(), o).await?;
    println!("{}", serde_json::to_string(&r)?);
    Ok(())
}
