//! Instala, confere e desinstala, sem deixar nada para trás.
//! `cargo run -p rl-system --example instalacao`

use rl_system::install;

fn main() -> anyhow::Result<()> {
    if install::startup_enabled() {
        anyhow::bail!("o RogLauncher já está instalado; desinstale antes de rodar este teste");
    }
    let me = std::env::current_exe()?;
    let r = install::install(&me, "0.0.0-teste")?;
    for s in &r.steps {
        println!("instalado: {s}");
    }
    let dir = install::install_dir().unwrap();
    let lnk = std::path::PathBuf::from(std::env::var("APPDATA")?)
        .join(r"Microsoft\Windows\Start Menu\Programs\RogLauncher.lnk");
    println!("programa copiado: {}", r.exe.exists());
    println!("atalho: {}", lnk.exists());
    println!("abre ao entrar: {}", install::startup_enabled());

    install::uninstall()?;
    println!(
        "depois de desinstalar -> atalho: {}, abre ao entrar: {}",
        lnk.exists(),
        install::startup_enabled()
    );
    std::fs::remove_dir_all(&dir)?;
    println!("pasta apagada: {}", !dir.exists());
    Ok(())
}
