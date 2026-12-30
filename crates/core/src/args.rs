//! Argumentos digitados numa linha só, com aspas para espaços.

/// `-L "cores\a b.dll" {rom}` -> ["-L", "cores\a b.dll", "{rom}"]
pub fn split(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut has = false;
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                has = true;
            }
            c if c.is_whitespace() && !quoted => {
                if has {
                    out.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            c => {
                cur.push(c);
                has = true;
            }
        }
    }
    if has {
        out.push(cur);
    }
    out
}

pub fn join(args: &[String]) -> String {
    args.iter()
        .map(|a| {
            if a.is_empty() || a.contains(char::is_whitespace) {
                format!("\"{a}\"")
            } else {
                a.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_with_spaces() {
        let v = split(r#"-L "cores\a b.dll"   {rom} """#);
        assert_eq!(v, vec!["-L", r"cores\a b.dll", "{rom}", ""]);
        assert_eq!(split(&join(&v)), v);
        assert!(split("   ").is_empty());
    }
}
