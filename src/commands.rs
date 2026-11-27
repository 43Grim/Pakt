//! Turning action templates into real command lines.

use crate::backend::{ActionDef, Backend};
use crate::config::Config;

/// Values for the `{...}` placeholders in a template.
#[derive(Debug, Clone, Default)]
pub struct Vars {
    pub packages: Vec<String>,
    pub keep: u32,
    pub file: Option<String>,
    /// Any other `{name}` placeholders (inserted as-is, not quoted).
    pub extra: Vec<(String, String)>,
}

/// A command ready to run (or to show in the confirmation dialog).
#[derive(Debug, Clone)]
pub struct Prepared {
    /// Short title, e.g. "Install firefox".
    pub title: String,
    /// Plain-language explanation.
    pub explain: String,
    pub command: String,
    pub root: bool,
}

/// The template the user has configured for an action, or the default.
pub fn template(
    backend: &dyn Backend,
    config: &Config,
    id: &str,
) -> Option<(String, bool, ActionDef)> {
    let def = *backend.actions().iter().find(|a| a.id == id)?;
    Some(
        match config.overrides.get(&format!("{}.{id}", backend.name())) {
            Some(o) => (o.command.clone(), o.root, def),
            None => (def.command.to_string(), def.root, def),
        },
    )
}

/// Build the command for a built-in action. `None` if this backend
/// doesn't have that action.
pub fn prepare(backend: &dyn Backend, config: &Config, id: &str, vars: &Vars) -> Option<Prepared> {
    let (tpl, root, def) = template(backend, config, id)?;
    let mut vars = vars.clone();
    for (k, v) in backend.vars() {
        vars.extra.push((k.to_string(), v));
    }
    let vars = &vars;
    let title = if vars.packages.is_empty() {
        def.label.to_string()
    } else if vars.packages.len() <= 3 {
        format!("{}: {}", def.label, vars.packages.join(", "))
    } else {
        format!("{}: {} packages", def.label, vars.packages.len())
    };
    Some(Prepared {
        title,
        explain: def.help.to_string(),
        command: expand(&tpl, vars),
        root,
    })
}

/// Fill in `{packages}`, `{package}`, `{keep}` and `{file}`.
pub fn expand(template: &str, vars: &Vars) -> String {
    let packages = vars
        .packages
        .iter()
        .map(|p| quote(p))
        .collect::<Vec<_>>()
        .join(" ");
    let first = vars.packages.first().map(|p| quote(p)).unwrap_or_default();
    let mut out = template.to_string();
    for (k, v) in &vars.extra {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    out.replace("{packages}", &packages)
        .replace("{package}", &first)
        .replace("{keep}", &vars.keep.to_string())
        .replace(
            "{file}",
            &vars.file.as_deref().map(quote).unwrap_or_default(),
        )
}

/// Quote a value for the shell, only when needed.
pub fn quote(s: &str) -> String {
    let safe = !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.+/:@=,".contains(c));
    if safe {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

/// Split a simple command line into arguments. Returns `None` if it uses
/// shell features (pipes, `&&`, variables, ...) and needs a real shell.
pub fn split_simple(cmd: &str) -> Option<Vec<String>> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_word = false;
    let mut chars = cmd.chars();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                in_word = true;
                loop {
                    match chars.next()? {
                        '\'' => break,
                        c => cur.push(c),
                    }
                }
            }
            c if c.is_whitespace() => {
                if in_word {
                    args.push(std::mem::take(&mut cur));
                    in_word = false;
                }
            }
            '|' | '&' | ';' | '<' | '>' | '(' | ')' | '$' | '`' | '*' | '?' | '"' | '\\' | '~'
            | '{' | '}' => return None,
            c => {
                in_word = true;
                cur.push(c);
            }
        }
    }
    if in_word {
        args.push(cur);
    }
    (!args.is_empty()).then_some(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expanding() {
        let v = Vars {
            packages: vec!["vim".into(), "a b".into()],
            keep: 2,
            file: None,
            extra: vec![("helper".into(), "paru".into())],
        };
        assert_eq!(expand("{helper} -Sua", &v), "paru -Sua");
        assert_eq!(expand("pacman -S {packages}", &v), "pacman -S vim 'a b'");
        assert_eq!(expand("paccache -rk{keep}", &v), "paccache -rk2");
        assert_eq!(expand("pacman -Qi {package}", &v), "pacman -Qi vim");
    }

    #[test]
    fn splitting() {
        assert_eq!(
            split_simple("pacman -S 'a b' vim"),
            Some(vec![
                "pacman".into(),
                "-S".into(),
                "a b".into(),
                "vim".into()
            ])
        );
        assert_eq!(split_simple("pacman -Qtdq | pacman -Rns -"), None);
    }
}
