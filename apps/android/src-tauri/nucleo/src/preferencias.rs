//! The phone's preferences (the notifications' switch, the bar's keys, the font, the theme, the order and the folded
//! workspaces of each computer), in a file written before the change is answered. The page reads them in its
//! localStorage, at once; but Chromium writes localStorage to the disk in batches, seconds apart, and the process
//! ends with the activity (docs/android.md): a change made just before the app was taken off the recents was lost.
//! The page puts the file's back into its localStorage when it opens.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

pub struct Preferencias {
    arquivo: PathBuf,
    /// None while the file was never written: the page then hands over what its localStorage has (an app updated
    /// from a version without the file).
    lidas: Mutex<Option<BTreeMap<String, String>>>,
}

impl Preferencias {
    pub fn abre(arquivo: PathBuf) -> Preferencias {
        // A file that does not read is as none: the page hands over its localStorage again.
        let lidas = std::fs::read(&arquivo).ok().and_then(|texto| serde_json::from_slice(&texto).ok());
        Preferencias { arquivo, lidas: Mutex::new(lidas) }
    }

    /// All of them; None when none was ever written on this phone.
    pub fn todas(&self) -> Option<BTreeMap<String, String>> {
        self.lidas.lock().unwrap().clone()
    }

    /// Some changed at once (None takes one out): on the disk when this returns, or not changed at all.
    pub fn muda(&self, mudancas: Vec<(String, Option<String>)>) -> Result<(), String> {
        let mut lidas = self.lidas.lock().unwrap();
        let mut novas = lidas.clone().unwrap_or_default();
        for (chave, valor) in mudancas {
            match valor {
                Some(valor) => novas.insert(chave, valor),
                None => novas.remove(&chave),
            };
        }
        let texto = serde_json::to_vec(&novas).map_err(|e| e.to_string())?;
        // A new file put in the old one's place: a write cut in the middle leaves the old one whole.
        let novo = self.arquivo.with_extension("novo");
        std::fs::File::create(&novo)
            .and_then(|mut f| f.write_all(&texto).and_then(|_| f.sync_all()))
            .and_then(|_| std::fs::rename(&novo, &self.arquivo))
            .map_err(|e| format!("as preferências não foram gravadas: {e}"))?;
        *lidas = Some(novas);
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pasta() -> PathBuf {
        let p = std::env::temp_dir().join(format!("keep-preferencias-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn par(chave: &str, valor: Option<&str>) -> (String, Option<String>) {
        (chave.to_string(), valor.map(str::to_string))
    }

    #[test]
    fn sem_arquivo_nao_ha_nenhuma() {
        let p = pasta();
        assert_eq!(Preferencias::abre(p.join("preferencias.json")).todas(), None);
    }

    #[test]
    fn a_mudanca_esta_no_disco_quando_volta() {
        let p = pasta();
        let arquivo = p.join("preferencias.json");
        let prefs = Preferencias::abre(arquivo.clone());
        prefs.muda(vec![par("keep.fonte", Some("17")), par("keep.tema", Some("Dracula"))]).unwrap();
        prefs.muda(vec![par("keep.tema", None), par("keep.teclas", Some("Esc git"))]).unwrap();
        // Read again as the next opening of the app reads it.
        let lidas = Preferencias::abre(arquivo).todas().unwrap();
        assert_eq!(lidas.len(), 2);
        assert_eq!(lidas["keep.fonte"], "17");
        assert_eq!(lidas["keep.teclas"], "Esc git");
        assert!(!p.join("preferencias.novo").exists());
    }

    #[test]
    fn todas_tiradas_ainda_e_um_arquivo() {
        // Taken out one by one, the file says there are none: the page must not hand its old localStorage over again.
        let p = pasta();
        let arquivo = p.join("preferencias.json");
        let prefs = Preferencias::abre(arquivo.clone());
        prefs.muda(vec![par("keep.avisos", Some("1"))]).unwrap();
        prefs.muda(vec![par("keep.avisos", None)]).unwrap();
        assert_eq!(Preferencias::abre(arquivo).todas(), Some(BTreeMap::new()));
    }

    #[test]
    fn sem_gravar_nada_muda() {
        // A folder where the file cannot go: the change is refused, and what was read stays.
        let p = pasta();
        let prefs = Preferencias::abre(p.join("nao-ha").join("preferencias.json"));
        assert!(prefs.muda(vec![par("keep.fonte", Some("20"))]).is_err());
        assert_eq!(prefs.todas(), None);
    }

    #[test]
    fn um_arquivo_estragado_e_como_nenhum() {
        let p = pasta();
        let arquivo = p.join("preferencias.json");
        std::fs::write(&arquivo, b"{nao e json").unwrap();
        assert_eq!(Preferencias::abre(arquivo).todas(), None);
    }
}
