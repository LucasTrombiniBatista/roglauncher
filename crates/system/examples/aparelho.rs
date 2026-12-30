//! Mostra as leituras do aparelho: `cargo run -p rl-system --example aparelho`.

fn main() {
    #[cfg(windows)]
    {
        use rl_system::device::*;
        println!("bateria: {}", battery().label());
        println!("volume: {:?}", volume());
        println!("brilho: {:?}", brightness());
        println!("tela: {:?}", display());
        println!("disco C: {:?} GB livres", free_disk_gb("C:\\"));
    }
}
