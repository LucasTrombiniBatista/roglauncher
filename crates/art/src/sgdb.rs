//! Cliente mínimo da API v2 do SteamGridDB.
//! Só o nome do jogo (ou o AppID da Steam) sai da máquina.

use std::io::Read as _;
use std::time::Duration;

use serde::Deserialize;

const BASE: &str = "https://www.steamgriddb.com/api/v2";
/// Capas verticais 2:3.
const GRID_QUERY: &str = "dimensions=600x900,342x482,660x930&types=static&nsfw=false";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub url: String,
    pub thumb: String,
}

#[derive(Deserialize)]
struct Resp<T> {
    success: bool,
    #[serde(default = "Vec::new")]
    data: Vec<T>,
}

#[derive(Deserialize)]
struct SearchItem {
    id: u64,
}

#[derive(Deserialize)]
struct GridItem {
    url: String,
    thumb: String,
}

pub fn parse_search(json: &str) -> anyhow::Result<Option<u64>> {
    let r: Resp<SearchItem> = serde_json::from_str(json)?;
    anyhow::ensure!(r.success, "SteamGridDB recusou a busca");
    Ok(r.data.first().map(|d| d.id))
}

pub fn parse_grids(json: &str) -> anyhow::Result<Vec<Candidate>> {
    let r: Resp<GridItem> = serde_json::from_str(json)?;
    anyhow::ensure!(r.success, "SteamGridDB recusou a busca");
    Ok(r.data
        .into_iter()
        .map(|g| Candidate {
            url: g.url,
            thumb: g.thumb,
        })
        .collect())
}

/// Só baixa imagens do próprio SteamGridDB.
pub fn is_trusted_url(url: &str) -> bool {
    url.starts_with("https://cdn2.steamgriddb.com/")
        || url.starts_with("https://cdn.steamgriddb.com/")
}

/// Trecho seguro para ir na URL.
fn encode(term: &str) -> String {
    let mut out = String::new();
    for b in term.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub struct Client {
    agent: ureq::Agent,
    key: String,
}

impl Client {
    pub fn new(key: impl Into<String>) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(5))
            .timeout(Duration::from_secs(20))
            .user_agent("roglauncher")
            .build();
        Self {
            agent,
            key: key.into(),
        }
    }

    fn get(&self, url: &str) -> anyhow::Result<String> {
        match self
            .agent
            .get(url)
            .set("Authorization", &format!("Bearer {}", self.key))
            .call()
        {
            Ok(r) => Ok(r.into_string()?),
            Err(ureq::Error::Status(401, _)) => anyhow::bail!("Chave do SteamGridDB inválida"),
            Err(ureq::Error::Status(404, _)) => Ok(r#"{"success":true,"data":[]}"#.into()),
            Err(e) => Err(e.into()),
        }
    }

    /// Capas para um jogo da Steam (pelo AppID) ou pelo nome.
    pub fn covers(&self, steam_app: Option<u32>, title: &str) -> anyhow::Result<Vec<Candidate>> {
        if let Some(id) = steam_app {
            let found = parse_grids(&self.get(&format!("{BASE}/grids/steam/{id}?{GRID_QUERY}"))?)?;
            if !found.is_empty() {
                return Ok(found);
            }
        }
        let Some(game) =
            parse_search(&self.get(&format!("{BASE}/search/autocomplete/{}", encode(title)))?)?
        else {
            return Ok(Vec::new());
        };
        parse_grids(&self.get(&format!("{BASE}/grids/game/{game}?{GRID_QUERY}"))?)
    }

    pub fn download(&self, url: &str) -> anyhow::Result<Vec<u8>> {
        anyhow::ensure!(is_trusted_url(url), "Endereço de imagem não aceito");
        let r = self.agent.get(url).call()?;
        let mut buf = Vec::new();
        r.into_reader()
            .take(15 * 1024 * 1024)
            .read_to_end(&mut buf)?;
        Ok(buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_responses() {
        assert_eq!(
            parse_search(r#"{"success":true,"data":[{"id":42,"name":"X"},{"id":7}]}"#).unwrap(),
            Some(42)
        );
        assert_eq!(parse_search(r#"{"success":true,"data":[]}"#).unwrap(), None);
        assert!(parse_search(r#"{"success":false,"errors":["bad"]}"#).is_err());
        let g = parse_grids(
            r#"{"success":true,"data":[{"id":1,"url":"https://cdn2.steamgriddb.com/grid/a.png","thumb":"https://cdn2.steamgriddb.com/thumb/a.jpg","width":600}]}"#,
        )
        .unwrap();
        assert_eq!(g[0].url, "https://cdn2.steamgriddb.com/grid/a.png");
    }

    #[test]
    fn encodes_titles_and_checks_hosts() {
        assert_eq!(
            encode("Shadow of the Colossus: HD/2"),
            "Shadow%20of%20the%20Colossus%3A%20HD%2F2"
        );
        assert_eq!(encode("Pokémon"), "Pok%C3%A9mon");
        assert!(is_trusted_url("https://cdn2.steamgriddb.com/grid/a.png"));
        assert!(!is_trusted_url("http://cdn2.steamgriddb.com/grid/a.png"));
        assert!(!is_trusted_url("https://evil.example/a.png"));
    }
}
