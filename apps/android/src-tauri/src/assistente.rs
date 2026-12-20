//! The phone's assistant outside Tauri (docs/android.md, "Assistente do celular"): Assistente.kt's service, in the app's
//! process but with no page and no plugin (the app may be closed), calls this on a thread of its own, with the app's
//! folder and what the person said.
//! The computers are the ones the app keeps there (computadores.json, as `setup` reads it); the device's key is the
//! Keystore's, through AssistenteNativo's static methods; the answers go to the listener as they come, on the thread
//! that called.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use jni::objects::{GlobalRef, JByteArray, JClass, JObject, JString, JValue};
use jni::{JNIEnv, JavaVM};
use keep_android_nucleo::{Assinador, Conexao, Falha, Resposta};

/// The device's key through the Keystore, from any thread. The class is held from the call: a thread attached here
/// would not find the app's classes by their name.
struct Chaves {
    vm: JavaVM,
    classe: GlobalRef,
}

impl Chaves {
    fn chama(&self, metodo: &str, dados: &[u8]) -> Result<Vec<u8>, String> {
        let mut env = self.vm.attach_current_thread().map_err(|e| e.to_string())?;
        let classe: &JClass = self.classe.as_obj().into();
        let feito = (|| {
            let arg = env.byte_array_from_slice(dados)?;
            let r = env.call_static_method(classe, metodo, "([B)[B", &[JValue::Object(&arg)])?.l()?;
            env.convert_byte_array(JByteArray::from(r))
        })();
        feito.map_err(|e| {
            limpa(&mut env);
            format!("a chave deste aparelho falhou ({metodo}: {e})")
        })
    }
}

impl Assinador for Chaves {
    fn ponto_publico(&self) -> Result<Vec<u8>, String> {
        self.chama("ponto", &[])
    }

    fn assina(&self, dados: &[u8]) -> Result<Vec<u8>, String> {
        self.chama("assina", dados)
    }

    /// Only the pairing keeps a password, and it is the app's.
    fn sela(&self, _dados: &[u8]) -> Result<Vec<u8>, String> {
        Err("o assistente não guarda senhas".into())
    }

    fn abre(&self, selado: &[u8]) -> Result<Vec<u8>, String> {
        self.chama("abre", selado)
    }

    fn tailscale_sobe(&self) -> Duration {
        let Ok(mut env) = self.vm.attach_current_thread() else { return Duration::ZERO };
        let classe: &JClass = self.classe.as_obj().into();
        match env.call_static_method(classe, "tailscaleSobe", "()J", &[]).and_then(|v| v.j()) {
            Ok(ms) => Duration::from_millis(ms.max(0) as u64),
            Err(_) => {
                limpa(&mut env);
                Duration::ZERO
            }
        }
    }
}

/// A Java exception left by a call that failed, cleared: no other call may be made over it.
fn limpa(env: &mut JNIEnv) {
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
}

/// `AssistenteNativo.pede(pasta, pedido, ouvinte)`: until the command there ends, or the request fails. Each answer goes
/// to `ouvinte.resposta(texto, voz, audio)` as it comes (`audio` null when the command sent none); a failure to
/// `ouvinte.falha(fala, detalhe)`, `fala` null when the answers already spoken stand for it.
#[no_mangle]
pub extern "system" fn Java_br_ttwwnn_keep_AssistenteNativo_pede<'l>(
    mut env: JNIEnv<'l>,
    classe: JClass<'l>,
    pasta: JString<'l>,
    pedido: JString<'l>,
    ouvinte: JObject<'l>,
) {
    let feito = pede(&mut env, &classe, &pasta, &pedido, &ouvinte);
    if let Err(detalhe) = feito {
        limpa(&mut env);
        avisa_falha(&mut env, &ouvinte, &Falha { fala: Some("O assistente falhou neste celular.".into()), detalhe });
    }
}

fn pede(env: &mut JNIEnv, classe: &JClass, pasta: &JString, pedido: &JString, ouvinte: &JObject) -> Result<(), String> {
    let pasta: String = env.get_string(pasta).map_err(|e| e.to_string())?.into();
    let pedido: String = env.get_string(pedido).map_err(|e| e.to_string())?.into();
    let chaves = Chaves {
        vm: env.get_java_vm().map_err(|e| e.to_string())?,
        classe: env.new_global_ref(classe).map_err(|e| e.to_string())?,
    };
    let assinador: Arc<dyn Assinador> = Arc::new(chaves);
    let conexoes: Vec<Conexao> = crate::le_guardados(&Path::new(&pasta).join("computadores.json"))
        .into_iter()
        .map(|c| Conexao::nova(c, Arc::clone(&assinador)))
        .collect();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    // The answers are told here, on this thread (the one Java called on), as block_on polls the request on it.
    let feito = rt.block_on(keep_android_nucleo::assistente(&conexoes, &pedido, |r: Resposta| {
        let dita = (|| {
            let texto = env.new_string(&r.texto)?;
            let audio = match &r.audio {
                Some(a) => JObject::from(env.byte_array_from_slice(a)?),
                None => JObject::null(),
            };
            env.call_method(
                ouvinte,
                "resposta",
                "(Ljava/lang/String;Z[B)V",
                &[JValue::Object(&texto), JValue::Bool(r.voz.into()), JValue::Object(&audio)],
            )?;
            env.delete_local_ref(audio)?;
            env.delete_local_ref(texto)
        })();
        if dita.is_err() {
            limpa(env);
        }
    }));
    drop(conexoes);
    rt.shutdown_timeout(Duration::from_secs(1));
    if let Err(f) = feito {
        avisa_falha(env, ouvinte, &f);
    }
    Ok(())
}

fn avisa_falha(env: &mut JNIEnv, ouvinte: &JObject, f: &Falha) {
    let feito = (|| {
        let fala = match &f.fala {
            Some(fala) => JObject::from(env.new_string(fala)?),
            None => JObject::null(),
        };
        let detalhe = env.new_string(&f.detalhe)?;
        env.call_method(
            ouvinte,
            "falha",
            "(Ljava/lang/String;Ljava/lang/String;)V",
            &[JValue::Object(&fala), JValue::Object(&detalhe)],
        )
        .map(|_| ())
    })();
    if feito.is_err() {
        limpa(env);
    }
}
