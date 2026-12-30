//! Abrir jogos e apps externos. Sem shell e sem privilégio de administrador.

use std::path::{Path, PathBuf};
use std::process::Command;

use rl_core::{EmulatorConfig, Game, Launch, SteamMode};

pub mod device;
pub mod install;
pub mod secrets;
pub mod session;
pub mod window;

/// O que será executado, já resolvido. Separado da execução para poder testar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    Run {
        program: PathBuf,
        args: Vec<String>,
    },
    /// Links abertos em ordem pelo Windows.
    Open {
        targets: Vec<String>,
    },
}

pub fn plan(game: &Game, emus: &EmulatorConfig, steam: SteamMode) -> anyhow::Result<Plan> {
    Ok(match &game.launch {
        Launch::Steam { app_id } => {
            let run = format!("steam://rungameid/{app_id}");
            let targets = match steam {
                // Abre o Big Picture primeiro; o jogo abre dentro dele.
                SteamMode::BigPicture => vec!["steam://open/bigpicture".to_string(), run],
                SteamMode::Normal => vec![run],
            };
            Plan::Open { targets }
        }
        Launch::Link { url } => Plan::Open {
            targets: vec![url.clone()],
        },
        Launch::Exe { path, args } => Plan::Run {
            program: path.clone(),
            args: args.clone(),
        },
        Launch::Rom { path } => {
            let sys = emus.systems.get(&game.system).ok_or_else(|| {
                anyhow::anyhow!("Nenhum emulador cadastrado para {}", game.system)
            })?;
            if !sys.executable.is_file() {
                anyhow::bail!("Emulador não encontrado: {}", sys.executable.display());
            }
            Plan::Run {
                program: sys.executable.clone(),
                args: sys.args_for(path),
            }
        }
    })
}

/// Executa o plano e devolve como acompanhar o jogo.
pub fn execute(p: &Plan, steam_app: Option<u32>) -> anyhow::Result<session::Session> {
    use session::Session;
    match p {
        Plan::Run { program, args } => {
            let mut cmd = Command::new(program);
            cmd.args(args);
            if let Some(dir) = program.parent() {
                cmd.current_dir(dir);
            }
            let child = cmd.spawn()?;
            Ok(Session::Process {
                child,
                started: std::time::Instant::now(),
            })
        }
        Plan::Open { targets } => {
            for (i, t) in targets.iter().enumerate() {
                if i > 0 {
                    // Dá tempo ao Big Picture de abrir antes de pedir o jogo.
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                }
                open_uri(t)?;
            }
            Ok(match steam_app {
                Some(id) => Session::Steam(session::SteamWatch::new(id, std::time::Instant::now())),
                None => Session::Untracked,
            })
        }
    }
}

/// Protocolos aceitos para abrir pelo Windows.
const ALLOWED: &[&str] = &[
    "steam://",
    "com.epicgames.launcher://",
    "xbox://",
    "ms-xbl-",
    "https://",
    "asusac://",
];

pub fn is_allowed_uri(target: &str) -> bool {
    ALLOWED
        .iter()
        .any(|p| target.to_ascii_lowercase().starts_with(p))
}

/// Abre o teclado virtual do Windows para os campos de texto.
pub fn open_touch_keyboard() {
    #[cfg(windows)]
    {
        let tabtip = r"C:\Program Files\Common Files\microsoft shared\ink\TabTip.exe";
        let _ = Command::new(tabtip).spawn();
    }
}

fn open_uri(target: &str) -> anyhow::Result<()> {
    if !is_allowed_uri(target) {
        anyhow::bail!("Link não permitido: {target}");
    }
    #[cfg(windows)]
    {
        // explorer.exe recebe o link como um único argumento; não há interpretação de shell.
        Command::new("explorer.exe").arg(target).spawn()?;
    }
    #[cfg(not(windows))]
    {
        Command::new("xdg-open").arg(target).spawn()?;
    }
    Ok(())
}

/// Abre o Armoury Crate. Ajustes de hardware ficam com ele.
pub fn open_armoury_crate() -> anyhow::Result<()> {
    // App da Microsoft Store: abre pelo AppUserModelID via shell:AppsFolder.
    #[cfg(windows)]
    {
        Command::new("explorer.exe")
            .arg(r"shell:AppsFolder\B9ECED6F.ArmouryCrate_qmba6cd70vzyy!App")
            .spawn()?;
        return Ok(());
    }
    #[allow(unreachable_code)]
    {
        anyhow::bail!("Armoury Crate só existe no Windows")
    }
}

pub fn exists(p: &Path) -> bool {
    p.exists()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rl_core::{Origin, SystemConfig};

    #[test]
    fn steam_and_rom_plans() {
        let g = Game::new(
            Origin::Steam,
            "steam",
            "HK",
            Launch::Steam { app_id: 367520 },
        );
        assert_eq!(
            plan(&g, &EmulatorConfig::default(), SteamMode::BigPicture).unwrap(),
            Plan::Open {
                targets: vec![
                    "steam://open/bigpicture".into(),
                    "steam://rungameid/367520".into()
                ]
            }
        );
        assert_eq!(
            plan(&g, &EmulatorConfig::default(), SteamMode::Normal).unwrap(),
            Plan::Open {
                targets: vec!["steam://rungameid/367520".into()]
            }
        );

        let exe = std::env::current_exe().unwrap();
        let mut emus = EmulatorConfig::default();
        emus.systems.insert(
            "snes".into(),
            SystemConfig {
                name: "SNES".into(),
                executable: exe.clone(),
                args: vec!["-f".into(), "{rom}".into()],
                roms: ".".into(),
                extensions: vec!["sfc".into()],
            },
        );
        let rom = Game::new(
            Origin::Rom,
            "snes",
            "Z",
            Launch::Rom {
                path: r"D:\r\a b.sfc".into(),
            },
        );
        assert_eq!(
            plan(&rom, &emus, SteamMode::Normal).unwrap(),
            Plan::Run {
                program: exe,
                args: vec!["-f".into(), r"D:\r\a b.sfc".into()]
            }
        );
    }

    #[test]
    fn missing_emulator_is_an_error() {
        let rom = Game::new(
            Origin::Rom,
            "gc",
            "X",
            Launch::Rom {
                path: "x.iso".into(),
            },
        );
        assert!(plan(&rom, &EmulatorConfig::default(), SteamMode::Normal).is_err());
    }

    #[test]
    fn blocks_unknown_protocols() {
        assert!(open_uri("file:///C:/Windows/System32/cmd.exe").is_err());
    }
}
