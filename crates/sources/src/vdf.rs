//! Leitor mínimo do formato KeyValues da Steam (.vdf / .acf, texto).

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Str(String),
    Obj(BTreeMap<String, Value>),
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Obj(m) => m
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v),
            Value::Str(_) => None,
        }
    }

    pub fn str(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Value::Str(s) => Some(s),
            Value::Obj(_) => None,
        }
    }

    pub fn entries(&self) -> impl Iterator<Item = (&String, &Value)> {
        let map = match self {
            Value::Obj(m) => Some(m),
            Value::Str(_) => None,
        };
        map.into_iter().flat_map(|m| m.iter())
    }
}

pub fn parse(text: &str) -> anyhow::Result<Value> {
    let tokens = tokenize(text)?;
    let mut pos = 0;
    let root = parse_obj(&tokens, &mut pos, true)?;
    Ok(Value::Obj(root))
}

#[derive(Debug, PartialEq)]
enum Tok {
    Str(String),
    Open,
    Close,
}

fn tokenize(text: &str) -> anyhow::Result<Vec<Tok>> {
    let mut out = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' => out.push(Tok::Open),
            '}' => out.push(Tok::Close),
            '"' => {
                let mut s = String::new();
                loop {
                    match chars.next() {
                        Some('\\') => match chars.next() {
                            Some('n') => s.push('\n'),
                            Some('t') => s.push('\t'),
                            Some(o) => s.push(o),
                            None => anyhow::bail!("vdf: escape no fim do arquivo"),
                        },
                        Some('"') => break,
                        Some(o) => s.push(o),
                        None => anyhow::bail!("vdf: aspas sem fechar"),
                    }
                }
                out.push(Tok::Str(s));
            }
            '/' if chars.peek() == Some(&'/') => {
                for o in chars.by_ref() {
                    if o == '\n' {
                        break;
                    }
                }
            }
            c if c.is_whitespace() => {}
            other => anyhow::bail!("vdf: caractere inesperado {other:?}"),
        }
    }
    Ok(out)
}

fn parse_obj(t: &[Tok], pos: &mut usize, root: bool) -> anyhow::Result<BTreeMap<String, Value>> {
    let mut m = BTreeMap::new();
    while *pos < t.len() {
        match &t[*pos] {
            Tok::Close if !root => {
                *pos += 1;
                return Ok(m);
            }
            Tok::Str(k) => {
                *pos += 1;
                let v = match t.get(*pos) {
                    Some(Tok::Str(v)) => {
                        *pos += 1;
                        Value::Str(v.clone())
                    }
                    Some(Tok::Open) => {
                        *pos += 1;
                        Value::Obj(parse_obj(t, pos, false)?)
                    }
                    _ => anyhow::bail!("vdf: valor ausente para {k:?}"),
                };
                m.insert(k.clone(), v);
            }
            _ => anyhow::bail!("vdf: estrutura inválida"),
        }
    }
    if root {
        Ok(m)
    } else {
        anyhow::bail!("vdf: chave sem fechar")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_and_escapes() {
        let v = parse(r#""a" { "path" "C:\\Steam" "x" { "1" "2" } } // c"#).unwrap();
        let a = v.get("A").unwrap();
        assert_eq!(a.str("path"), Some(r"C:\Steam"));
        assert_eq!(a.get("x").unwrap().str("1"), Some("2"));
    }

    #[test]
    fn rejects_unclosed() {
        assert!(parse(r#""a" { "b" "c""#).is_err());
    }
}
