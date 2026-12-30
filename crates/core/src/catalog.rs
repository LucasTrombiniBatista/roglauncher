use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension};

use crate::model::{Game, GameKey, Launch, Origin};

/// Migrações em ordem. `PRAGMA user_version` guarda quantas já rodaram.
/// Nunca altere uma migração publicada: acrescente outra no fim.
const MIGRATIONS: &[&str] = &[
    // 1: jogos e sessões
    r#"
CREATE TABLE IF NOT EXISTS game (
    key        TEXT PRIMARY KEY,
    origin     TEXT NOT NULL,
    system     TEXT NOT NULL,
    title      TEXT NOT NULL,
    launch     TEXT NOT NULL,
    target     TEXT NOT NULL,
    args       TEXT NOT NULL DEFAULT '',
    favorite   INTEGER NOT NULL DEFAULT 0,
    available  INTEGER NOT NULL DEFAULT 1,
    manual     INTEGER NOT NULL DEFAULT 0,
    hidden     INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS play (
    key        TEXT NOT NULL REFERENCES game(key) ON DELETE CASCADE,
    started_at INTEGER NOT NULL,
    seconds    INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS play_key ON play(key);
"#,
    // 2: capas (preenchida na etapa 3)
    r#"
CREATE TABLE art (
    key        TEXT NOT NULL REFERENCES game(key) ON DELETE CASCADE,
    kind       TEXT NOT NULL,
    path       TEXT NOT NULL,
    source     TEXT NOT NULL,
    fetched_at INTEGER NOT NULL,
    PRIMARY KEY (key, kind)
);
"#,
];

/// Catálogo local de jogos.
pub struct Catalog {
    db: Connection,
}

impl Catalog {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Self::init(Connection::open(path)?)
    }

    pub fn in_memory() -> anyhow::Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(db: Connection) -> anyhow::Result<Self> {
        db.execute_batch(
            "PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL; PRAGMA busy_timeout = 3000;",
        )?;
        let mut c = Self { db };
        c.migrate()?;
        Ok(c)
    }

    fn migrate(&mut self) -> anyhow::Result<()> {
        let done: usize = self.db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(done) {
            let tx = self.db.transaction()?;
            tx.execute_batch(sql)?;
            tx.execute_batch(&format!("PRAGMA user_version = {}", i + 1))?;
            tx.commit()?;
        }
        Ok(())
    }

    pub fn schema_version(&self) -> anyhow::Result<usize> {
        Ok(self.db.query_row("PRAGMA user_version", [], |r| r.get(0))?)
    }

    /// Junta o resultado de uma varredura de uma origem.
    /// Jogos que sumiram ficam indisponíveis; jogos manuais nunca são tocados.
    pub fn merge_scan(&mut self, origin: Origin, found: &[Game]) -> anyhow::Result<()> {
        let tx = self.db.transaction()?;
        tx.execute(
            "UPDATE game SET available = 0 WHERE origin = ?1 AND manual = 0",
            params![origin.as_str()],
        )?;
        for g in found {
            let (kind, target, args) = encode_launch(&g.launch);
            tx.execute(
                "INSERT INTO game (key, origin, system, title, launch, target, args, available)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1)
                 ON CONFLICT(key) DO UPDATE SET
                    system = excluded.system, title = excluded.title,
                    launch = excluded.launch, target = excluded.target,
                    args = excluded.args, available = 1
                 WHERE game.manual = 0",
                params![
                    g.key.0,
                    origin.as_str(),
                    g.system,
                    g.title,
                    kind,
                    target,
                    args
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Cadastra ou edita um jogo à mão.
    pub fn upsert_manual(&self, g: &Game) -> anyhow::Result<()> {
        let (kind, target, args) = encode_launch(&g.launch);
        self.db.execute(
            "INSERT INTO game (key, origin, system, title, launch, target, args, favorite, available, manual, hidden)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 1, 1, ?9)
             ON CONFLICT(key) DO UPDATE SET
                system = excluded.system, title = excluded.title, launch = excluded.launch,
                target = excluded.target, args = excluded.args, favorite = excluded.favorite,
                manual = 1, hidden = excluded.hidden",
            params![g.key.0, g.origin.as_str(), g.system, g.title, kind, target, args, g.favorite, g.hidden],
        )?;
        Ok(())
    }

    pub fn set_hidden(&self, key: &GameKey, hidden: bool) -> anyhow::Result<()> {
        self.db.execute(
            "UPDATE game SET hidden = ?2 WHERE key = ?1",
            params![key.0, hidden],
        )?;
        Ok(())
    }

    pub fn set_favorite(&self, key: &GameKey, favorite: bool) -> anyhow::Result<()> {
        self.db.execute(
            "UPDATE game SET favorite = ?2 WHERE key = ?1",
            params![key.0, favorite],
        )?;
        Ok(())
    }

    pub fn remove_manual(&self, key: &GameKey) -> anyhow::Result<()> {
        self.db.execute(
            "DELETE FROM game WHERE key = ?1 AND manual = 1",
            params![key.0],
        )?;
        Ok(())
    }

    pub fn get(&self, key: &GameKey) -> anyhow::Result<Option<Game>> {
        Ok(self
            .db
            .query_row(
                &format!("{SELECT} WHERE key = ?1"),
                params![key.0],
                row_to_game,
            )
            .optional()?)
    }

    /// Jogos para a estante: disponíveis e não ocultos, por sistema e título.
    pub fn shelf(&self) -> anyhow::Result<Vec<Game>> {
        self.query(&format!(
            "{SELECT} WHERE available = 1 AND hidden = 0 ORDER BY system, title COLLATE NOCASE"
        ))
    }

    /// Todos os jogos, para a aba de cadastro.
    pub fn all(&self) -> anyhow::Result<Vec<Game>> {
        self.query(&format!("{SELECT} ORDER BY title COLLATE NOCASE"))
    }

    pub fn record_play(&self, key: &GameKey, started_at: i64, seconds: i64) -> anyhow::Result<()> {
        self.db.execute(
            "INSERT INTO play (key, started_at, seconds) VALUES (?1, ?2, ?3)",
            params![key.0, started_at, seconds],
        )?;
        Ok(())
    }

    /// Últimos jogos abertos, sem repetir.
    pub fn recent(&self, limit: usize) -> anyhow::Result<Vec<Game>> {
        let sql = format!(
            "{SELECT} JOIN (SELECT key AS k, MAX(started_at) AS last FROM play GROUP BY key) p
             ON p.k = game.key WHERE available = 1 AND hidden = 0 ORDER BY p.last DESC LIMIT {limit}"
        );
        self.query(&sql)
    }

    /// Capa gravada: caminho e se foi escolhida à mão.
    pub fn cover(&self, key: &GameKey) -> anyhow::Result<Option<(PathBuf, bool)>> {
        Ok(self
            .db
            .query_row(
                "SELECT path, source FROM art WHERE key = ?1 AND kind = 'capa'",
                params![key.0],
                |r| {
                    Ok((
                        PathBuf::from(r.get::<_, String>(0)?),
                        r.get::<_, String>(1)? == "manual",
                    ))
                },
            )
            .optional()?)
    }

    /// Todas as capas, para montar o mapa na abertura.
    pub fn covers(&self) -> anyhow::Result<Vec<(GameKey, PathBuf)>> {
        let mut stmt = self
            .db
            .prepare("SELECT key, path FROM art WHERE kind = 'capa'")?;
        let rows = stmt.query_map([], |r| {
            Ok((GameKey(r.get(0)?), PathBuf::from(r.get::<_, String>(1)?)))
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Grava a capa. Uma capa automática nunca substitui uma escolhida à mão.
    pub fn set_cover(
        &self,
        key: &GameKey,
        path: &Path,
        manual: bool,
        now: i64,
    ) -> anyhow::Result<bool> {
        let source = if manual { "manual" } else { "sgdb" };
        let n = self.db.execute(
            "INSERT INTO art (key, kind, path, source, fetched_at) VALUES (?1, 'capa', ?2, ?3, ?4)
             ON CONFLICT(key, kind) DO UPDATE SET path = excluded.path, source = excluded.source,
                fetched_at = excluded.fetched_at
             WHERE art.source != 'manual' OR excluded.source = 'manual'",
            params![key.0, path.to_string_lossy(), source, now],
        )?;
        Ok(n > 0)
    }

    /// Jogos sem nenhuma capa, para a busca automática.
    pub fn missing_covers(&self) -> anyhow::Result<Vec<Game>> {
        self.query(&format!(
            "{SELECT} WHERE available = 1 AND NOT EXISTS
                (SELECT 1 FROM art WHERE art.key = game.key AND art.kind = 'capa')"
        ))
    }

    /// Apaga as capas automáticas e devolve os arquivos para remover. As manuais ficam.
    pub fn clear_auto_covers(&self) -> anyhow::Result<Vec<PathBuf>> {
        let mut stmt = self
            .db
            .prepare("SELECT path FROM art WHERE source != 'manual'")?;
        let paths = stmt
            .query_map([], |r| Ok(PathBuf::from(r.get::<_, String>(0)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        self.db
            .execute("DELETE FROM art WHERE source != 'manual'", [])?;
        Ok(paths)
    }

    fn query(&self, sql: &str) -> anyhow::Result<Vec<Game>> {
        let mut stmt = self.db.prepare(sql)?;
        let rows = stmt.query_map([], row_to_game)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}

const SELECT: &str = "SELECT game.key, origin, system, title, launch, target, args, favorite, available, hidden FROM game";

fn encode_launch(l: &Launch) -> (&'static str, String, String) {
    match l {
        Launch::Steam { app_id } => ("steam", app_id.to_string(), String::new()),
        Launch::Rom { path } => ("rom", path.to_string_lossy().into_owned(), String::new()),
        Launch::Exe { path, args } => {
            ("exe", path.to_string_lossy().into_owned(), serde_args(args))
        }
        Launch::Link { url } => ("link", url.clone(), String::new()),
    }
}

/// Argumentos guardados um por linha: sem parsing de shell.
fn serde_args(args: &[String]) -> String {
    args.join("\n")
}

fn row_to_game(r: &rusqlite::Row) -> rusqlite::Result<Game> {
    let kind: String = r.get(4)?;
    let target: String = r.get(5)?;
    let args: String = r.get(6)?;
    let launch = match kind.as_str() {
        "steam" => Launch::Steam {
            app_id: target.parse().unwrap_or(0),
        },
        "rom" => Launch::Rom {
            path: PathBuf::from(target),
        },
        "exe" => Launch::Exe {
            path: PathBuf::from(target),
            args: args
                .lines()
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect(),
        },
        _ => Launch::Link { url: target },
    };
    let origin: String = r.get(1)?;
    Ok(Game {
        key: GameKey(r.get(0)?),
        origin: Origin::parse(&origin).unwrap_or(Origin::Manual),
        system: r.get(2)?,
        title: r.get(3)?,
        launch,
        favorite: r.get(7)?,
        available: r.get(8)?,
        hidden: r.get(9)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steam(id: u32, title: &str) -> Game {
        Game::new(Origin::Steam, "steam", title, Launch::Steam { app_id: id })
    }

    #[test]
    fn migrations_run_once_and_upgrade_old_files() {
        let dir = std::env::temp_dir().join(format!("rl-mig-{}", std::process::id()));
        let path = dir.join("c.db");
        let _ = std::fs::remove_dir_all(&dir);
        {
            // Banco da versão anterior: só a migração 1, sem user_version.
            std::fs::create_dir_all(&dir).unwrap();
            let db = Connection::open(&path).unwrap();
            db.execute_batch(MIGRATIONS[0]).unwrap();
        }
        let c = Catalog::open(&path).unwrap();
        assert_eq!(c.schema_version().unwrap(), MIGRATIONS.len());
        drop(c);
        let c = Catalog::open(&path).unwrap();
        assert_eq!(c.schema_version().unwrap(), MIGRATIONS.len());
        drop(c);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scan_marks_missing_as_unavailable() {
        let mut c = Catalog::in_memory().unwrap();
        c.merge_scan(Origin::Steam, &[steam(1, "A"), steam(2, "B")])
            .unwrap();
        c.merge_scan(Origin::Steam, &[steam(1, "A")]).unwrap();
        let shelf = c.shelf().unwrap();
        assert_eq!(shelf.len(), 1);
        assert_eq!(c.all().unwrap().len(), 2);
    }

    #[test]
    fn manual_game_survives_scan() {
        let mut c = Catalog::in_memory().unwrap();
        let mc = Game::new(
            Origin::Manual,
            "pc",
            "Minecraft",
            Launch::Exe {
                path: r"C:\Games\mc.exe".into(),
                args: vec!["--fast".into(), "a b".into()],
            },
        );
        c.upsert_manual(&mc).unwrap();
        c.merge_scan(Origin::Manual, &[]).unwrap();
        let got = c.get(&mc.key).unwrap().unwrap();
        assert!(got.available);
        assert_eq!(got.launch, mc.launch);
    }

    #[test]
    fn covers_manual_wins() {
        let mut c = Catalog::in_memory().unwrap();
        c.merge_scan(Origin::Steam, &[steam(1, "A"), steam(2, "B")])
            .unwrap();
        let a = steam(1, "A").key;
        assert_eq!(c.missing_covers().unwrap().len(), 2);
        assert!(c.set_cover(&a, Path::new("auto.jpg"), false, 1).unwrap());
        assert!(c.set_cover(&a, Path::new("mao.jpg"), true, 2).unwrap());
        assert!(!c.set_cover(&a, Path::new("auto2.jpg"), false, 3).unwrap());
        assert_eq!(c.cover(&a).unwrap(), Some((PathBuf::from("mao.jpg"), true)));
        assert_eq!(c.missing_covers().unwrap().len(), 1);
        c.set_cover(&steam(2, "B").key, Path::new("b.jpg"), false, 4)
            .unwrap();
        assert_eq!(c.clear_auto_covers().unwrap(), vec![PathBuf::from("b.jpg")]);
        assert_eq!(c.covers().unwrap().len(), 1);
    }

    #[test]
    fn hidden_and_recent() {
        let mut c = Catalog::in_memory().unwrap();
        c.merge_scan(Origin::Steam, &[steam(1, "A"), steam(2, "B")])
            .unwrap();
        let a = steam(1, "A").key;
        let b = steam(2, "B").key;
        c.set_hidden(&a, true).unwrap();
        assert_eq!(c.shelf().unwrap().len(), 1);
        c.set_hidden(&a, false).unwrap();
        c.record_play(&a, 10, 60).unwrap();
        c.record_play(&b, 20, 60).unwrap();
        c.record_play(&a, 30, 60).unwrap();
        let r: Vec<_> = c.recent(5).unwrap().into_iter().map(|g| g.title).collect();
        assert_eq!(r, vec!["A", "B"]);
    }
}
