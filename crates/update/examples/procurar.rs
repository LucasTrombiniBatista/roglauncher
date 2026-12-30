//! Procura a última release como se o launcher estivesse na versão dada, baixa e confere.
//! `cargo run -p rl-update --example procurar -- 0.0.1`

fn main() -> anyhow::Result<()> {
    let current = std::env::args()
        .nth(1)
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").into());
    let up = rl_update::Updater::new();
    match up.check(&current)? {
        None => println!("{current}: em dia"),
        Some(rel) => {
            println!("{current}: nova versão {}", rel.tag);
            let dir = std::env::temp_dir().join("rl-update-teste");
            std::fs::create_dir_all(&dir)?;
            let path = up.download(&rel, &dir)?;
            let size = std::fs::metadata(&path)?.len();
            println!("baixada e conferida: {} ({size} bytes)", path.display());
            std::fs::remove_dir_all(&dir)?;
        }
    }
    Ok(())
}
