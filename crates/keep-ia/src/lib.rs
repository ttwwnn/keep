//! A IA no Keep: as contas do Claude e do GPT, o consumo de cada uma, a IA de
//! cada aba e as worktrees que uma conversa deixa — tudo do próprio Keep, no
//! macOS e no Windows. O desenho está em `docs/ia.md`.
//!
//! O app do macOS fala com isto pela linha de comando (`keep ia …`,
//! `keep worktrees …`, em JSON); o do Windows chama as funções direto.

pub mod aba;
pub mod abas;
pub mod ajustar_claude;
pub mod aprovacao;
pub mod assistente;
pub mod automacao;
pub mod caminhos;
pub mod cli;
pub mod codex_daemon;
pub mod codex_tema;
pub mod confiar;
pub mod confinar;
pub mod confinar_win;
pub mod conta_da_aba;
pub mod contas;
pub mod contexto;
pub mod daemon;
pub mod economia;
pub mod dono_da_conversa;
pub mod email;
pub mod excluir;
pub mod geral;
pub mod historico;
pub mod jev;
pub mod linha;
pub mod login;
pub mod modelos;
pub mod pausa;
pub mod processos;
pub mod ptax;
pub mod programas;
pub mod quente;
pub mod rede;
pub mod remote_control;
pub mod renovar;
pub mod rodar;
pub mod senha;
pub mod sessoes;
pub mod sincronizar;
pub mod statusline;
pub mod tela;
pub mod trocar;
pub mod uso;
pub mod vez;
pub mod vinculo;
pub mod worktrees;

/// Versão dos objetos JSON da linha de comando.
pub const VERSAO: u32 = 1;
