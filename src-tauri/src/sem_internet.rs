//! Abrir o dn.docs sem internet (0.8.34, 21/12, etapa 4 do dn.docs sem internet).
//!
//! O site guarda neste computador a página e os documentos (service worker e IndexedDB da WebView) e conta para a
//! casca, por `dnos://docs-sem-internet {ate}`, até quando esta pessoa pode abri-los sem internet; `ate: null` retira
//! (saiu da conta). A tela de abertura (`ui/index.html`) lê isso em `window.__DNOS_DOCS_SEM_INTERNET__` e, sem conexão,
//! oferece o dn.docs. Quem confere a pessoa é o site, na entrada: aqui é só um lembrete, sem nome nem conteúdo.
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Listener, Manager, Runtime};

const ARQUIVO: &str = "docs-sem-internet.json";

fn arquivo<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join(ARQUIVO))
}

/// Milissegundos (época) até quando dá para abrir sem internet; 0 = não dá. Vale só para a instância que avisou.
fn ler(caminho: &Path, instancia: &str) -> u64 {
    std::fs::read_to_string(caminho)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .filter(|v| v.get("instancia").and_then(|i| i.as_str()) == Some(instancia))
        .and_then(|v| v.get("ate").and_then(|a| a.as_u64()))
        .unwrap_or(0)
}

/// Grava o que a página mandou. Qualquer coisa que não seja uma data retira o lembrete.
fn gravar(caminho: &Path, instancia: &str, carga: &str) {
    let ate = serde_json::from_str::<serde_json::Value>(carga).ok().and_then(|v| v.get("ate").and_then(|a| a.as_u64())).unwrap_or(0);
    if ate == 0 {
        let _ = std::fs::remove_file(caminho);
        return;
    }
    if let Some(pasta) = caminho.parent() { let _ = std::fs::create_dir_all(pasta); }
    let _ = std::fs::write(caminho, serde_json::json!({ "instancia": instancia, "ate": ate }).to_string());
}

pub fn ate<R: Runtime>(app: &AppHandle<R>, instancia: &str) -> u64 {
    arquivo(app).map(|a| ler(&a, instancia)).unwrap_or(0)
}

pub fn instalar<R: Runtime>(app: &AppHandle<R>, instancia: String) {
    let Some(caminho) = arquivo(app) else { return };
    app.listen_any("dnos://docs-sem-internet", move |ev| gravar(&caminho, &instancia, ev.payload()));
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn guarda_le_e_esquece_o_lembrete() {
        let pasta = std::env::temp_dir().join(format!("dnos-sem-internet-{}", std::process::id()));
        let a = pasta.join(ARQUIVO);
        assert_eq!(ler(&a, "https://dnos.dnia.ai"), 0, "sem aviso do site, a abertura só oferece tentar de novo");
        gravar(&a, "https://dnos.dnia.ai", r#"{"ate":1797900000000}"#);
        assert_eq!(ler(&a, "https://dnos.dnia.ai"), 1797900000000);
        assert_eq!(ler(&a, "https://outra.exemplo"), 0, "o lembrete é da instância que avisou");
        gravar(&a, "https://dnos.dnia.ai", r#"{"ate":null}"#);
        assert_eq!(ler(&a, "https://dnos.dnia.ai"), 0, "saiu da conta: some");
        gravar(&a, "https://dnos.dnia.ai", "lixo");
        assert_eq!(ler(&a, "https://dnos.dnia.ai"), 0);
        let _ = std::fs::remove_dir_all(pasta);
    }
}
