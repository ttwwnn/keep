//! A shortcut in text, as docs/atalhos.md writes it and the two apps read it: the same reading and the same refusals,
//! proved against the same cases (`apps/windows/src/atalhos.cases.json`), whose commands and refused keys are also
//! the data read here, so the three readers never keep lists of their own.

use std::sync::OnceLock;

use serde_json::Value;

const CASOS: &str = include_str!("../../../../apps/windows/src/atalhos.cases.json");

fn dados() -> &'static Value {
    static DADOS: OnceLock<Value> = OnceLock::new();
    DADOS.get_or_init(|| serde_json::from_str(CASOS).expect("atalhos.cases.json is JSON"))
}

/// Whose keys: the two apps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plataforma {
    Mac,
    Windows,
}

impl Plataforma {
    /// This computer's, when it has an app.
    pub fn daqui() -> Option<Plataforma> {
        if cfg!(target_os = "macos") {
            Some(Plataforma::Mac)
        } else if cfg!(windows) {
            Some(Plataforma::Windows)
        } else {
            None
        }
    }

    fn chave(self) -> &'static str {
        match self {
            Plataforma::Mac => "mac",
            Plataforma::Windows => "windows",
        }
    }

    pub fn nome(self) -> &'static str {
        match self {
            Plataforma::Mac => "Mac",
            Plataforma::Windows => "Windows",
        }
    }

    fn de(chave: &str) -> Option<Plataforma> {
        [Plataforma::Mac, Plataforma::Windows].into_iter().find(|p| p.chave() == chave)
    }
}

/// The key a command has on `plataforma` when nobody chose one ("" for none), or `None` when the command does not
/// exist there.
pub fn padrao(plataforma: Plataforma, comando: &str) -> Option<&'static str> {
    dados()["comandos"][plataforma.chave()].get(comando)?.as_str()
}

/// What is wrong with a key in text, by the name the cases give it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Erro {
    SemTecla,
    Modificador,
    Repetido,
    Tecla,
}

impl Erro {
    #[cfg(test)]
    fn codigo(self) -> &'static str {
        match self {
            Erro::SemTecla => "sem-tecla",
            Erro::Modificador => "modificador",
            Erro::Repetido => "repetido",
            Erro::Tecla => "tecla",
        }
    }

    pub fn explica(self) -> &'static str {
        match self {
            Erro::SemTecla => "falta a tecla depois dos modificadores",
            Erro::Modificador => "antes da tecla só vão cmd, ctrl, alt (opt) e shift",
            Erro::Repetido => "um modificador repetido",
            Erro::Tecla => "não é uma tecla da lista (a–z, 0–9, símbolos, enter, tab, esc, setas, f1–f12…)",
        }
    }
}

const MODIFICADORES: [&str; 4] = ["ctrl", "alt", "shift", "cmd"];

fn modificador(parte: &str) -> Option<usize> {
    match parte {
        "ctrl" => Some(0),
        "alt" | "opt" | "option" => Some(1),
        "shift" => Some(2),
        "cmd" => Some(3),
        _ => None,
    }
}

fn funcao(tecla: &str) -> bool {
    matches!(tecla.strip_prefix('f'), Some(n) if !n.starts_with('0') && n.parse::<u8>().is_ok_and(|n| (1..=12).contains(&n)))
}

fn tecla_valida(tecla: &str) -> bool {
    const NOMES: [&str; 15] = [
        "plus", "enter", "tab", "esc", "space", "backspace", "delete", "up", "down", "left", "right", "home", "end",
        "pageup", "pagedown",
    ];
    let mut letras = tecla.chars();
    match (letras.next(), letras.next()) {
        (Some(c), None) => c.is_ascii_lowercase() || c.is_ascii_digit() || "[];',./\\-=`".contains(c),
        _ => NOMES.contains(&tecla) || funcao(tecla),
    }
}

/// The key as the apps write it — lowercase, `ctrl+alt+shift+cmd+key` — or "" for none.
pub fn le(texto: &str) -> Result<String, Erro> {
    let texto = texto.trim().to_lowercase();
    if texto.is_empty() {
        return Ok(String::new());
    }
    let mut partes: Vec<&str> = texto.split('+').map(str::trim).collect();
    // `cmd++` is the plus key.
    if partes.len() >= 3 && partes[partes.len() - 2..].iter().all(|p| p.is_empty()) {
        partes.truncate(partes.len() - 2);
        partes.push("plus");
    }
    let tecla = partes.pop().unwrap_or_default();
    if tecla.is_empty() || modificador(tecla).is_some() {
        return Err(Erro::SemTecla);
    }
    let mut tem = [false; 4];
    for parte in partes {
        let i = modificador(parte).ok_or(Erro::Modificador)?;
        if std::mem::replace(&mut tem[i], true) {
            return Err(Erro::Repetido);
        }
    }
    let tecla = match tecla {
        "return" => "enter",
        "escape" => "esc",
        t => t,
    };
    if !tecla_valida(tecla) {
        return Err(Erro::Tecla);
    }
    let mut saida: Vec<&str> = MODIFICADORES.iter().zip(tem).filter(|(_, sim)| *sim).map(|(m, _)| *m).collect();
    saida.push(tecla);
    Ok(saida.join("+"))
}

/// Why a key cannot be taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Por {
    Terminal,
    Sistema,
    Keep,
    Desligada,
}

impl Por {
    fn de(nome: &str) -> Option<Por> {
        match nome {
            "terminal" => Some(Por::Terminal),
            "sistema" => Some(Por::Sistema),
            "keep" => Some(Por::Keep),
            "desligada" => Some(Por::Desligada),
            _ => None,
        }
    }

    pub fn explica(self, plataforma: Plataforma) -> &'static str {
        match (self, plataforma) {
            (Por::Terminal, Plataforma::Mac) => "é do programa do terminal: no Mac todo atalho leva o cmd",
            (Por::Terminal, Plataforma::Windows) => {
                "é do programa do terminal: no Windows todo atalho leva o ctrl, e o ctrl sozinho só com f1–f12"
            }
            (Por::Sistema, _) => "é do sistema",
            (Por::Keep, _) => "é do Keep e não muda",
            (Por::Desligada, _) => "está desligada de propósito (cmd+w e cmd+z)",
        }
    }
}

/// Why a key (as `le` gives it) cannot be taken on `plataforma`, asked in the apps' order: turned off, the system's,
/// the Keep's own, the terminal program's. The system's and the Keep's are the cases' list; the other two are rules.
pub fn recusa(plataforma: Plataforma, tecla: &str) -> Option<Por> {
    let (mods, final_) = tecla.rsplit_once('+').unwrap_or(("", tecla));
    let tem = |m: &str| mods.split('+').any(|x| x == m);
    let listada = |por: Por| {
        dados()["recusas"].as_array().into_iter().flatten().any(|r| {
            Plataforma::de(r["plataforma"].as_str().unwrap_or_default()) == Some(plataforma)
                && Por::de(r["por"].as_str().unwrap_or_default()) == Some(por)
                && r["tecla"].as_str() == Some(tecla)
        })
    };
    match plataforma {
        Plataforma::Mac => {
            if tem("cmd") && matches!(final_, "w" | "z") {
                Some(Por::Desligada)
            } else if listada(Por::Sistema) {
                Some(Por::Sistema)
            } else if listada(Por::Keep) {
                Some(Por::Keep)
            } else if !tem("cmd") {
                Some(Por::Terminal)
            } else {
                None
            }
        }
        Plataforma::Windows => {
            if tem("cmd") || listada(Por::Sistema) {
                Some(Por::Sistema)
            } else if listada(Por::Keep) {
                Some(Por::Keep)
            } else if !tem("ctrl") || (mods == "ctrl" && !funcao(final_)) {
                Some(Por::Terminal)
            } else {
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texto(v: &Value) -> &str {
        v.as_str().expect("a string")
    }

    fn plataforma(v: &Value) -> Plataforma {
        Plataforma::de(texto(v)).expect("mac or windows")
    }

    #[test]
    fn the_cases_read_as_the_apps_read_them() {
        let casos = dados()["leitura"].as_array().expect("leitura");
        assert!(casos.len() > 20);
        for caso in casos {
            let lido = le(texto(&caso["texto"]));
            match caso.get("tecla") {
                Some(tecla) => assert_eq!(lido, Ok(texto(tecla).to_string()), "{caso}"),
                None => assert_eq!(lido.map_err(Erro::codigo), Err(texto(&caso["erro"])), "{caso}"),
            }
        }
    }

    #[test]
    fn the_refused_keys_are_refused_for_the_cases_reason_and_the_taken_ones_are_not() {
        let recusas = dados()["recusas"].as_array().expect("recusas");
        for caso in recusas {
            let por = recusa(plataforma(&caso["plataforma"]), texto(&caso["tecla"]));
            assert_eq!(por, Por::de(texto(&caso["por"])), "{caso}");
        }
        for caso in dados()["aceitas"].as_array().expect("aceitas") {
            assert_eq!(recusa(plataforma(&caso["plataforma"]), texto(&caso["tecla"])), None, "{caso}");
        }
    }

    /// Every default is a key the reading gives back as it is: the apps write the defaults in this form.
    #[test]
    fn the_defaults_are_written_as_the_reading_writes_them() {
        for p in [Plataforma::Mac, Plataforma::Windows] {
            let comandos = dados()["comandos"][p.chave()].as_object().expect("comandos");
            assert!(comandos.len() > 20);
            for (comando, tecla) in comandos {
                assert_eq!(le(texto(tecla)).as_deref(), Ok(texto(tecla)), "{comando} on {p:?}");
                assert_eq!(padrao(p, comando), Some(texto(tecla)));
            }
        }
        assert_eq!(padrao(Plataforma::Mac, "settings"), None, "a Windows command is not the Mac's");
        assert_eq!(padrao(Plataforma::Windows, "settings"), Some("ctrl+,"));
    }
}
