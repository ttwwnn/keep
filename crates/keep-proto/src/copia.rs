//! A copy to another computer as `keep cp` makes it (docs/remoto.md, "Copiar"), shared with the Android app, which
//! sends a file the same way: a tar stream that `RECEBE` unpacks in a folder beside where it goes, and that `CONFIRMA`
//! puts in place only once the sending side sent all of it. Nothing half-copied is ever seen there.

use crate::aspas;

/// Run by the shell on the receiving side, with the destination as given and the name of what arrives: a folder
/// beside the destination (the same disk, so the rename into place is one step), the tar stream unpacked into it,
/// and its path and the destination's written back. A folder already at the destination stops it (3) before anything
/// moves.
pub const RECEBE: &str = r#"d=$1; n=$2
case $d in "" | "~") d=$HOME ;; "~/"*) d=$HOME/${d#??} ;; esac
if [ -d "$d" ]; then a=$d/$n; else a=$d; fi
if [ -d "$a" ] && [ ! -L "$a" ]; then echo "keep cp: $a já existe e é uma pasta; nada foi trocado" >&2; exit 3; fi
t=$(mktemp -d "$(dirname "$a")/.keep-cp.XXXXXX") || exit 1
if tar -xf - -C "$t"; then printf "%s\n%s\n" "$t" "$a"; else rm -rf "$t"; exit 1; fi"#;

/// Put what `RECEBE` unpacked into place, once the sending side said it sent all of it; the folder goes either way.
pub const CONFIRMA: &str = r#"t=$1; n=$2; a=$3
case $t in */.keep-cp.??????) ;; *) exit 1 ;; esac
if [ -d "$a" ] && [ ! -L "$a" ]; then echo "keep cp: $a já existe e é uma pasta; nada foi trocado" >&2; rm -rf "$t"; exit 3; fi
mv -f "$t/$n" "$a"; s=$?; rm -rf "$t"; exit $s"#;

/// Throw away what `RECEBE` unpacked, when the sending side could not send all of it.
pub const DESCARTA: &str = r#"case $1 in */.keep-cp.??????) rm -rf "$1" ;; esac"#;

/// `sh -c '<texto>' keep-cp <args>`: a script for the shell there, on one line (a csh will not take a quote across
/// lines), its arguments quoted for it.
pub fn script(texto: &str, args: &[&str]) -> String {
    debug_assert!(!texto.contains('\''));
    let mut linha = format!("sh -c '{}' keep-cp", texto.lines().collect::<Vec<_>>().join("; "));
    for a in args {
        linha.push(' ');
        linha.push_str(&aspas(a));
    }
    linha
}
