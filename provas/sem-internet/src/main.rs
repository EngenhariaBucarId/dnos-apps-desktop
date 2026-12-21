//! App mínimo da prova: a MESMA tela de abertura (ui/), o MESMO lembrete (sem_internet.rs) e o motor de janela do
//! sistema. Só faz o que interessa aqui; a casca inteira compila nos outros passos. Ver prova.mjs.
#[path = "../../../src-tauri/src/sem_internet.rs"]
mod sem_internet;
use tauri::{WebviewUrl, WebviewWindowBuilder};

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let base = std::env::var("DNOS_URL")?;
            let script = format!(
                "window.__DNOS_URL__ = {};window.__DNOS_DOCS_SEM_INTERNET__ = {};",
                serde_json::to_string(&base)?,
                sem_internet::ate(app.handle(), &base)
            );
            sem_internet::instalar(app.handle(), base);
            WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("prova sem internet")
                .initialization_script(&script)
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("prova");
}
