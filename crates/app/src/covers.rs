//! Busca de capas numa thread própria: o controle nunca espera a internet.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};

use rl_art::sgdb::{Candidate, Client};
use rl_art::ArtCache;
use rl_core::{Catalog, Game, GameKey, Launch};

pub enum Job {
    /// Todos os jogos sem capa.
    Missing,
    /// Opções para a troca manual, com miniaturas.
    Candidates {
        key: GameKey,
        steam_app: Option<u32>,
        title: String,
    },
    /// Capa escolhida na troca manual.
    Pick { key: GameKey, url: String },
}

pub enum Done {
    Saved {
        key: GameKey,
        path: PathBuf,
    },
    Progress {
        done: usize,
        total: usize,
    },
    Finished {
        saved: usize,
    },
    Candidates {
        key: GameKey,
        options: Vec<(Candidate, Vec<u8>)>,
    },
    Error(String),
}

pub struct Worker {
    tx: Sender<Job>,
    pub rx: Receiver<Done>,
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn steam_app(g: &Game) -> Option<u32> {
    match g.launch {
        Launch::Steam { app_id } => Some(app_id),
        _ => None,
    }
}

impl Worker {
    pub fn start(key: String, db: PathBuf, cache_dir: PathBuf) -> Self {
        let (tx, jobs) = mpsc::channel::<Job>();
        let (out, rx) = mpsc::channel::<Done>();
        std::thread::spawn(move || {
            let client = Client::new(key);
            let cache = ArtCache::new(cache_dir);
            let Ok(catalog) = Catalog::open(&db) else {
                return;
            };
            for job in jobs {
                let result = match job {
                    Job::Missing => missing(&client, &cache, &catalog, &out),
                    Job::Candidates {
                        key,
                        steam_app,
                        title,
                    } => client.covers(steam_app, &title).map(|list| {
                        // Miniaturas pequenas; seis bastam para escolher.
                        let options = list
                            .into_iter()
                            .take(6)
                            .filter_map(|c| client.download(&c.thumb).ok().map(|b| (c, b)))
                            .collect();
                        let _ = out.send(Done::Candidates { key, options });
                    }),
                    Job::Pick { key, url } => client
                        .download(&url)
                        .and_then(|bytes| cache.store(&key, &bytes, true))
                        .and_then(|path| {
                            catalog.set_cover(&key, &path, true, now())?;
                            let _ = out.send(Done::Saved { key, path });
                            Ok(())
                        }),
                };
                if let Err(e) = result {
                    let _ = out.send(Done::Error(friendly(&e)));
                }
            }
        });
        Self { tx, rx }
    }

    pub fn send(&self, job: Job) {
        let _ = self.tx.send(job);
    }
}

fn missing(
    client: &Client,
    cache: &ArtCache,
    catalog: &Catalog,
    out: &Sender<Done>,
) -> anyhow::Result<()> {
    let games = catalog.missing_covers()?;
    let total = games.len();
    let mut saved = 0;
    for (i, g) in games.iter().enumerate() {
        let _ = out.send(Done::Progress { done: i, total });
        let found = client.covers(steam_app(g), &g.title)?;
        let Some(first) = found.first() else { continue };
        // Uma imagem ruim não para a fila.
        let Ok(bytes) = client.download(&first.url) else {
            continue;
        };
        let Ok(path) = cache.store(&g.key, &bytes, false) else {
            continue;
        };
        if catalog.set_cover(&g.key, &path, false, now())? {
            saved += 1;
            let _ = out.send(Done::Saved {
                key: g.key.clone(),
                path,
            });
        }
    }
    let _ = out.send(Done::Finished { saved });
    Ok(())
}

fn friendly(e: &anyhow::Error) -> String {
    let s = e.to_string();
    if s.contains("Chave") {
        s
    } else if s.contains("dns")
        || s.contains("connect")
        || s.contains("timed out")
        || s.contains("Connection")
    {
        "Sem internet: as capas ficam para depois.".into()
    } else {
        format!("Capas: {s}")
    }
}
