//! dn.os Desktop — a casca.
//!
//! O que ela faz, e só isso:
//! - abre a instância web do dn.os (por padrão `https://dnos.dnia.ai`; um remix
//!   define `DNOS_URL`) numa janela nativa, com ícone, menu e instância única;
//! - entrega notificação nativa e deep link `dnos://…` para a página;
//! - abre links externos no navegador do sistema, não dentro da casca;
//! - baixa e instala atualização da própria casca em segundo plano.
//!
//! O conteúdo é o app web: quando o dn.os publica, a casca mostra a versão
//! nova sem reinstalar. A casca só volta a ser distribuída quando ela mesma muda.

use tauri::{Emitter, Listener, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_deep_link::DeepLinkExt;

mod barra;
// Buddy fora do dn.os (09/11): janela por cima de tudo quando a pessoa está em outro app.
mod buddy;
mod barra_posicao;
mod gravador;
mod maquina;
mod olhar;
mod exploracao;
mod icone;
#[cfg(target_os = "macos")]
mod icone_dock;
#[cfg(test)]
mod olhar_acl;
mod copias;
mod oauth_retorno;
#[cfg(test)]
mod copias_acl;
#[cfg(test)]
mod salvar_acl;
mod salvar;
mod sem_internet;
#[cfg(test)]
mod oauth_acl;
mod meu_chrome;
mod reuniao;
mod reuniao_meet;
mod roteiro;
mod roteiro_confirmacao;
mod voz;
mod voz_dsp;

const URL_PADRAO: &str = "https://dnos.dnia.ai";

/// URL da instância: `DNOS_URL` no ambiente vence o padrão da dn.ia.
pub(crate) fn url_da_instancia() -> String {
    std::env::var("DNOS_URL")
        .ok()
        .map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| URL_PADRAO.to_string())
}

/// Domínios que podem carregar DENTRO da casca. Tudo o mais abre no navegador.
fn navegacao_interna(url: &url::Url, host_da_instancia: &str) -> bool {
    let host = url.host_str().unwrap_or("");
    if url.scheme() == "tauri" || url.scheme() == "asset" || host == "tauri.localhost" {
        return true; // a página local (carregando / sem conexão)
    }
    // O filtro roda para TODO quadro, não só a janela (wry no macOS não separa
    // iframe de página). O artefato do dn.os é um iframe `srcdoc` — URL
    // `about:srcdoc`, sem host — e era cancelado aqui: o painel abria vazio
    // (06/09). Esquemas internos do próprio documento passam sempre.
    if matches!(url.scheme(), "about" | "blob" | "data" | "javascript") {
        return true;
    }
    // Produtos da Suite dn.ia embutidos no chat (02/10 dn.slides; 09/10 todos
    // em *.dnia.ai, ex.: a dash do dn.dash): sem isto o quadro ficava branco e
    // cada mensagem abria o link no navegador sozinha. O sufixo ".dnia.ai"
    // (com o ponto) não deixa passar "dnia.ai.evil.com".
    host == host_da_instancia
        || host.ends_with(".dnia.ai")
        || host.ends_with(".supabase.co")
        || host.ends_with(".lovable.app")
        || host.ends_with(".lovableproject.com")
        || host == "accounts.google.com"
        // O vídeo do exercício na ficha do Treino (0.8.27): só o player sem
        // cookies. Clicar em "assistir no YouTube" sai de www.youtube.com e
        // continua indo para o navegador.
        || host == "www.youtube-nocookie.com"
        // O post do Instagram mostrado na Arena (0.8.35, 21/12): só o player embutido (/p|reel|tv/<código>/embed).
        // Sem isto o quadro ficava branco e o app abria o post no navegador sozinho. O resto do Instagram vai para o navegador.
        || (host == "www.instagram.com" && player_do_instagram(url.path()))
        || host == "localhost"
}

fn player_do_instagram(caminho: &str) -> bool {
    let partes: Vec<&str> = caminho.trim_end_matches('/').split('/').collect();
    // "", tipo, código, "embed" [, "captioned"]
    (partes.len() == 4 || (partes.len() == 5 && partes[4] == "captioned"))
        && partes[0].is_empty()
        && matches!(partes[1], "p" | "reel" | "tv")
        && !partes[2].is_empty()
        && partes[2].len() <= 40
        && partes[2].chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        && partes[3] == "embed"
}

/// Injetado em toda página (local e remota) antes de qualquer script dela.
/// 1) diz à página qual é a instância; 2) manda links `target=_blank` e
/// `window.open` para o navegador do sistema, pela ponte do Tauri.
const SCRIPT_INICIAL: &str = r#"
(() => {
  // Abertura contínua (0.5.13): a roda dos agentes da casca continua NA PÁGINA
  // do app até o React montar (#root com filhos). Antes, a casca navegava e a
  // pessoa via a tela branca/azul do bundle carregando por alguns segundos.
  // Injetado no início do documento, então é a primeira pintura da página.
  try {
    if (location.protocol.startsWith("http") && !window.__DNOS_ABRINDO__) {
      window.__DNOS_ABRINDO__ = true;
      const F = window.__DNOS_FOTOS__ || {};
      const AG = ["lia", "milo", "kira", "malu", "radar", "rock", "sigma", "koringa"];
      const montarOverlay = () => {
        const raizDoc = document.documentElement; if (!raizDoc) return false;
        if (document.getElementById("dnos-abrindo")) return true;
        const st = document.createElement("style");
        st.textContent = `#dnos-abrindo{position:fixed;inset:0;z-index:2147483646;background:#0B0F1A;color:#8A90A6;display:grid;place-items:center;transition:opacity .45s;font:14px Inter,-apple-system,system-ui,sans-serif;-webkit-user-select:none;user-select:none}
#dnos-abrindo .palco{position:relative;width:312px;height:312px}
#dnos-abrindo .anel{position:absolute;inset:0;animation:dnos-orbita 40s linear infinite}
#dnos-abrindo .anel::before{content:"";position:absolute;inset:34px;border-radius:50%;border:1px solid rgba(61,97,255,.14);box-shadow:0 0 60px rgba(61,97,255,.1) inset,0 0 48px rgba(61,97,255,.06)}
#dnos-abrindo .agente{position:absolute;top:50%;left:50%;width:54px;height:54px;margin:-27px 0 0 -27px;transform:rotate(var(--a)) translate(122px) rotate(calc(-1 * var(--a)))}
#dnos-abrindo .agente img{display:block;width:100%;height:100%;border-radius:50%;filter:drop-shadow(0 6px 14px rgba(0,0,0,.55)) drop-shadow(0 0 10px rgba(61,97,255,.18));animation:dnos-contra 40s linear infinite}
#dnos-abrindo .marca{position:absolute;inset:0;display:grid;place-items:center}
#dnos-abrindo .marca img{width:96px;height:96px;display:block;filter:drop-shadow(0 8px 22px rgba(0,0,0,.6)) drop-shadow(0 0 18px rgba(61,97,255,.28))}
#dnos-abrindo .pulso{position:absolute;left:50%;top:calc(50% + 66px);width:8px;height:8px;margin-left:-4px;border-radius:50%;background:#3D61FF;animation:dnos-p 1.2s ease-in-out infinite}
#dnos-abrindo p{margin:.75rem 0 0;text-align:center}
@keyframes dnos-orbita{to{transform:rotate(360deg)}}@keyframes dnos-contra{to{transform:rotate(-360deg)}}@keyframes dnos-p{50%{opacity:.25;transform:scale(.7)}}
@media (prefers-reduced-motion:reduce){#dnos-abrindo .pulso,#dnos-abrindo .anel,#dnos-abrindo .agente img{animation:none}}`;
        const el = document.createElement("div"); el.id = "dnos-abrindo"; el.setAttribute("aria-hidden", "true");
        const caixa = document.createElement("div");
        const palco = document.createElement("div"); palco.className = "palco";
        const anel = document.createElement("div"); anel.className = "anel";
        AG.forEach((n, i) => {
          if (!F[n]) return;
          const ag = document.createElement("div"); ag.className = "agente";
          ag.style.setProperty("--a", (i * 360 / AG.length - 90) + "deg");
          const img = document.createElement("img"); img.src = F[n]; img.alt = ""; img.draggable = false;
          ag.appendChild(img); anel.appendChild(ag);
        });
        const marca = document.createElement("div"); marca.className = "marca";
        if (F.icone) { const ic = document.createElement("img"); ic.src = F.icone; ic.alt = "dn.os"; ic.draggable = false; marca.appendChild(ic); }
        const pulso = document.createElement("span"); pulso.className = "pulso"; marca.appendChild(pulso);
        palco.appendChild(anel); palco.appendChild(marca);
        const txt = document.createElement("p"); txt.textContent = "Abrindo o seu dn.os…";
        caixa.appendChild(palco); caixa.appendChild(txt);
        el.appendChild(st); el.appendChild(caixa);
        raizDoc.appendChild(el);
        return true;
      };
      const tirar = () => { const el = document.getElementById("dnos-abrindo"); if (!el) return; el.style.opacity = "0"; setTimeout(() => el.remove(), 500); };
      const montou = () => { const r = document.getElementById("root"); return !!(r && r.childElementCount); };
      const t0 = Date.now();
      // documentElement pode ainda não existir no início do documento: insiste por 2 s.
      const tenta = setInterval(() => { if (montarOverlay() || Date.now() - t0 > 2000) clearInterval(tenta); }, 5);
      const vigia = setInterval(() => {
        if (montou() || Date.now() - t0 > 15000) { clearInterval(vigia); setTimeout(tirar, montou() ? 250 : 0); }
      }, 100);
    }
  } catch {}
  // Abre no navegador do sistema por três caminhos, do mais direto ao mais
  // robusto: API do plugin (quando injetada), invoke do core (sempre existe
  // com withGlobalTauri), evento que o Rust ouve (dnos://abrir-url). Cada
  // tentativa vai para o diário (meu-chrome.log) — em 08/09 os links não
  // abriam e não havia rastro de qual degrau falhou.
  const diario = (o) => { try { window.__TAURI__.event.emit("dnos://diario", o); } catch {} };
  // Rastro de erro da página no diário (08/09: a casca 0.5.7 abriu em branco e
  // não havia como saber o que o WKWebView recusou). Erro de script, promessa
  // rejeitada e recurso que não carregou vão para meu-chrome.log.
  window.addEventListener("error", (e) => {
    const alvo = e && e.target && e.target !== window && e.target.tagName ? (e.target.tagName + " " + (e.target.src || e.target.href || "")) : null;
    diario({ erroPagina: alvo ? ("recurso não carregou: " + alvo) : String(e && e.message || e), onde: e && e.filename ? (e.filename + ":" + e.lineno) : undefined });
  }, true);
  window.addEventListener("unhandledrejection", (e) => { diario({ promessaRejeitada: String(e && e.reason && (e.reason.message || e.reason) || e) }); });
  const abrirFora = (url) => {
    const t = window.__TAURI__;
    // Primeiro o Rust (evento ouvido em lib.rs): o `open_url` nativo não passa
    // pelo escopo de URLs da capability — a 0.5.7 morria aqui com "Not allowed
    // to open url", rejeição assíncrona que o script não via (diário 08/09).
    try { if (t && t.event && t.event.emit) { t.event.emit("dnos://abrir-url", url); diario({ link: url, via: "evento" }); return true; } } catch (e) { diario({ link: url, via: "evento", erro: String(e) }); }
    try { if (t && t.opener && t.opener.openUrl) { t.opener.openUrl(url).catch((e) => diario({ link: url, via: "opener", erro: String(e) })); diario({ link: url, via: "opener" }); return true; } } catch (e) { diario({ link: url, via: "opener", erro: String(e) }); }
    try { if (t && t.core && t.core.invoke) { t.core.invoke("plugin:opener|open_url", { url }).catch((e) => diario({ link: url, via: "invoke", erro: String(e) })); diario({ link: url, via: "invoke" }); return true; } } catch (e) { diario({ link: url, via: "invoke", erro: String(e) }); }
    // Último recurso: navega nesta janela; o on_navigation do Rust cancela e
    // abre no navegador. Nunca fica no vazio como o target=_blank do WKWebView.
    try { location.assign(url); diario({ link: url, via: "navegacao" }); return true; } catch {}
    return false;
  };
  const externo = (href) => {
    try {
      const u = new URL(href, location.href);
      if (u.origin === location.origin) return false;
      if (!/^https?:$|^mailto:$|^tel:$/.test(u.protocol)) return false;
      return abrirFora(u.toString());
    } catch {}
    return false;
  };
  const abrirOriginal = window.open;
  window.open = function (href, alvo, feats) {
    if (href && externo(String(href))) return null;
    return abrirOriginal.call(window, href, alvo, feats);
  };
  document.addEventListener("click", (e) => {
    const a = e.target && e.target.closest ? e.target.closest("a[href]") : null;
    if (!a) return;
    const alvoNovaAba = a.target === "_blank" || e.metaKey || e.ctrlKey;
    if (alvoNovaAba && externo(a.href)) { e.preventDefault(); e.stopPropagation(); }
  }, true);
  window.__DNOS_DESKTOP__ = { versao: "__DNOS_VERSAO__", meuChrome: true, gravador: true, roteiro: true, reuniao: true, reuniaoMeet: true, reabrir: true, iconeDoApp: true, iconeAnimado: true, apresentacaoEmbutida: true, produtosEmbutidos: true, copiasEstudio: true, copiasPartes: true, copiasEndereco: true, oauthRetorno: true, salvarVideo: true, salvarArquivo: true, buddyFora: true, videosDoYoutube: true, videosDoInstagram: true, aprendaVisao: !!window.__DNOS_GRAVADOR_MAC__, exploracao: !!window.__DNOS_COMPUTADOR__, exploracaoApps: !!window.__DNOS_COMPUTADOR__, gravadorMac: !!window.__DNOS_GRAVADOR_MAC__, roteiroMac: !!window.__DNOS_COMPUTADOR__, sistema: window.__DNOS_COMPUTADOR__ || "" };
})();
"#;

/// Rodado ao fim de cada carga de página (ver `on_page_load`).
/// De quanto em quanto tempo a casca pede à página que confira as não lidas (selo do ícone).
const INTERVALO_DA_CONFERENCIA_S: u64 = 30;

const SCRIPT_APRESENTACAO: &str = r#"
(() => {
  // O script inicial rodou nesta página? E a ponte do Tauri chegou?
  const tinhaFlag = !!window.__DNOS_DESKTOP__, temTauri = !!window.__TAURI__;
  window.__DNOS_DESKTOP__ = Object.assign({ versao: "__DNOS_VERSAO__", meuChrome: true, gravador: true, roteiro: true, reuniao: true, reuniaoMeet: true }, window.__DNOS_DESKTOP__ || {}, { meuChrome: true, gravador: true, roteiro: true, reuniao: true, reuniaoMeet: true, reabrir: true, iconeDoApp: true, iconeAnimado: true, apresentacaoEmbutida: true, produtosEmbutidos: true, copiasEstudio: true, copiasPartes: true, copiasEndereco: true, oauthRetorno: true, salvarVideo: true, salvarArquivo: true, buddyFora: true, videosDoYoutube: true, videosDoInstagram: true, aprendaVisao: !!window.__DNOS_GRAVADOR_MAC__, exploracao: !!window.__DNOS_COMPUTADOR__, exploracaoApps: !!window.__DNOS_COMPUTADOR__, gravadorMac: !!window.__DNOS_GRAVADOR_MAC__, roteiroMac: !!window.__DNOS_COMPUTADOR__, sistema: window.__DNOS_COMPUTADOR__ || "" });
  try { window.dispatchEvent(new CustomEvent("dnos-desktop", { detail: window.__DNOS_DESKTOP__ })); } catch {}
  let recarregou = false;
  if ((!tinhaFlag || !temTauri) && location.protocol.startsWith("http")) {
    try {
      if (!sessionStorage.getItem("dnos-recarregou")) { sessionStorage.setItem("dnos-recarregou", "1"); recarregou = true; }
    } catch {}
  }
  try { if (temTauri) window.__TAURI__.event.emit("dnos://diario", { pagina: location.pathname, tinhaFlag, temTauri, recarregou }); } catch {}
  // 4 s depois: o app montou? (#root com filhos). Se não, o diário diz quantos
  // scripts a página tem e o que o WKWebView contou — é o rastro do "abriu em branco".
  if (temTauri && location.protocol.startsWith("http")) setTimeout(() => {
    try {
      const raiz = document.getElementById("root");
      const scripts = [...document.scripts].map((s) => (s.src || "inline").replace(location.origin, "")).slice(0, 6);
      const montou = !!(raiz && raiz.childElementCount);
      window.__TAURI__.event.emit("dnos://diario", { montou, filhosDoRoot: raiz ? raiz.childElementCount : -1, scripts, titulo: document.title, ua: navigator.userAgent.slice(0, 80) });
      // Não montou: recarrega sem cache até 2 vezes (um service worker ou um
      // bundle pela metade não pode deixar a casca em branco para sempre).
      if (!montou) {
        const n = Number(sessionStorage.getItem("dnos-tentativas") || "0");
        if (n < 2) { sessionStorage.setItem("dnos-tentativas", String(n + 1)); window.__TAURI__.event.emit("dnos://diario", { recarregandoPorVazio: n + 1 }); setTimeout(() => location.replace(location.pathname + "?_r=" + Date.now()), 300); }
      } else { sessionStorage.removeItem("dnos-tentativas"); }
    } catch {}
  }, 4000);
  if (recarregou) setTimeout(() => location.reload(), 50);
})();
"#;

/// As 8 fotos (56 px, as mesmas da barra) e o ícone do app como data URIs, para a
/// roda de abertura continuar na página do app (ver SCRIPT_INICIAL). ~45 KB.
fn fotos_da_abertura() -> String {
    use base64::Engine;
    let b64 = |bytes: &[u8]| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes));
    let mut m = serde_json::Map::new();
    for (nome, bytes) in barra::FOTOS_EMBUTIDAS.iter() {
        m.insert((*nome).to_string(), serde_json::Value::String(b64(bytes)));
    }
    m.insert("icone".to_string(), serde_json::Value::String(b64(include_bytes!("../../ui/icone.png"))));
    serde_json::Value::Object(m).to_string()
}

/// `dnos://chat/lia` → `https://<instância>/chat/lia`. Sem caminho, abre a raiz.
fn destino_do_deep_link(base: &str, link: &str) -> Option<String> {
    let u = url::Url::parse(link).ok()?;
    if u.scheme() != "dnos" {
        return None;
    }
    let mut caminho = String::new();
    if let Some(h) = u.host_str() {
        caminho.push('/');
        caminho.push_str(h);
    }
    caminho.push_str(u.path());
    let mut alvo = format!("{}{}", base, if caminho.is_empty() { "/" } else { &caminho });
    if let Some(q) = u.query() {
        alvo.push('?');
        alvo.push_str(q);
    }
    Some(alvo)
}

/// O que o X da janela principal faz (0.8.29, 23/11).
#[derive(Debug, PartialEq)]
enum AoFechar {
    /// Windows e Linux: o app inteiro fecha, com a janela do buddy junto.
    Sair,
    /// Mac: a janela some e o app segue no Dock, como os outros apps do sistema.
    Esconder,
}

/// 23/11 (Rodrigo, Windows): com o buddy de fora ligado, fechar o dn.os destruía a janela principal
/// mas a janela do buddy segurava o processo; o buddy seguia na tela e o ícone não abria mais nada,
/// porque a segunda abertura só sabia mostrar uma janela que não existia mais.
fn ao_fechar_a_principal(mac: bool) -> AoFechar {
    if mac { AoFechar::Esconder } else { AoFechar::Sair }
}

/// Traz a janela principal para a frente. `false` quando ela não existe.
fn mostrar_principal(app: &tauri::AppHandle) -> bool {
    let Some(janela) = app.get_webview_window("main") else { return false };
    let _ = janela.show();
    let _ = janela.unminimize();
    let _ = janela.set_focus();
    true
}

/// Rede de segurança: pediram para abrir e não há janela principal (não deveria acontecer depois da
/// 0.8.29). Recomeça o app: solta antes a trava de instância única, senão o processo novo acharia
/// este ainda vivo e sairia sem abrir nada.
fn recomecar_sem_principal(app: &tauri::AppHandle) -> ! {
    eprintln!("[dnos-desktop] sem janela principal: recomeçando o app");
    tauri_plugin_single_instance::destroy(app);
    app.restart()
}

fn tratar_deep_links(app: &tauri::AppHandle, links: Vec<String>) {
    let base = url_da_instancia();
    let _ = app.emit("dnos://deep-link", links.clone());
    if !mostrar_principal(app) { recomecar_sem_principal(app); }
    if let Some(janela) = app.get_webview_window("main") {
        if let Some(alvo) = links.iter().find_map(|l| destino_do_deep_link(&base, l)) {
            if let Ok(u) = url::Url::parse(&alvo) {
                let _ = janela.navigate(u);
            }
        }
    }
}

#[cfg(desktop)]
fn atualizar_em_segundo_plano(app: tauri::AppHandle) {
    use tauri_plugin_updater::UpdaterExt;
    tauri::async_runtime::spawn(async move {
        let updater = match app.updater() {
            Ok(u) => u,
            Err(_) => return,
        };
        match updater.check().await {
            Ok(Some(atualizacao)) => {
                let versao = atualizacao.version.clone();
                // Baixa e instala em silêncio; a versão nova entra na próxima abertura.
                // A página recebe o evento e pode oferecer "reiniciar agora".
                if atualizacao.download_and_install(|_, _| {}, || {}).await.is_ok() {
                    let _ = app.emit("dnos://atualizacao-pronta", versao);
                }
            }
            Ok(None) => {}
            Err(e) => eprintln!("[dnos-desktop] verificação de atualização falhou: {e}"),
        }
    });
}

fn contexto<R: tauri::Runtime>() -> tauri::Context<R> { tauri::generate_context!() }

pub fn run() {
    let mut builder = tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![olhar::olhar_computador, exploracao::explorar_computador,
            copias::copias_estado, copias::copias_escolher_pasta, copias::copias_voltar, copias::copias_listar, copias::copias_ler, copias::copias_gravar, copias::copias_apagar,
            copias::copias_gravar_parte, copias::copias_gravar_fim, copias::copias_ler_parte, copias::copias_endereco, oauth_retorno::oauth_ouvir, salvar::salvar_video, salvar::salvar_arquivo, salvar::salvar_mostrar])
        // 0.8.16: a prévia do dn.estudio toca o vídeo direto da pasta (Range), fora da thread da janela
        .register_asynchronous_uri_scheme_protocol("dnoscopia", |ctx, req, responder| {
            let app = ctx.app_handle().clone();
            std::thread::spawn(move || responder.respond(copias::responder_protocolo(&app, &req)));
        })
        // Segunda instância (clicar no ícone de novo, ou deep link com o app
        // aberto no Windows/Linux): traz a janela e repassa os links.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            let links: Vec<String> = argv.into_iter().filter(|a| a.starts_with("dnos://")).collect();
            if links.is_empty() {
                if !mostrar_principal(app) { recomecar_sem_principal(app); }
            } else {
                tratar_deep_links(app, links);
            }
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_os::init())
        // Cópias da prévia do dn.estudio (0.8.14): o seletor de pasta nativo é aberto pela casca (comando copias_escolher_pasta)
        .plugin(tauri_plugin_dialog::init());

    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    }

    builder
        .setup(|app| {
            // No Windows e Linux o esquema `dnos://` precisa ser registrado em runtime
            // (no macOS o instalador já registra pelo Info.plist).
            #[cfg(any(windows, target_os = "linux"))]
            {
                let _ = app.deep_link().register_all();
            }

            let base = url_da_instancia();
            let host = url::Url::parse(&base)
                .ok()
                .and_then(|u| u.host_str().map(|h| h.to_string()))
                .unwrap_or_default();
            // A versão vem do Cargo.toml (13/09: estava fixa em "0.7.1" e a abertura mostrava a versão errada).
            let script = format!("window.__DNOS_URL__ = {};window.__DNOS_FOTOS__ = {};window.__DNOS_GRAVADOR_MAC__ = {};window.__DNOS_COMPUTADOR__ = {};window.__DNOS_DOCS_SEM_INTERNET__ = {};{}", serde_json::to_string(&base)?, fotos_da_abertura(), maquina::disponivel(), serde_json::to_string(maquina::sistema())?, sem_internet::ate(app.handle(), &base), SCRIPT_INICIAL.replace("__DNOS_VERSAO__", env!("CARGO_PKG_VERSION")));

            let handle_nav = app.handle().clone();
            let host_nav = host.clone();
            let principal = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("dn.os")
                .inner_size(1360.0, 860.0)
                .min_inner_size(900.0, 600.0)
                // Arrastar arquivo para o chat (07/09): por padrão a casca
                // captura o drop e o transforma em evento próprio, e a página
                // nunca recebe o `drop` do HTML5 — no web funcionava, no app
                // não. Desligado, o drop chega à página como no navegador.
                .disable_drag_drop_handler()
                // 0.8.32: com a janela escondida ou minimizada o navegador embutido segurava os relógios
                // da página e derrubava a conexão ao vivo; o selo de não lidas do ícone só mudava ao
                // voltar para o app. Vale no macOS 14+; nos outros, a conferência abaixo cobre.
                .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
                .initialization_script(&script)
                // Rede de segurança (05/09): na primeira carga da instância a
                // página às vezes não enxergou __DNOS_DESKTOP__ (o botão Meu
                // Chrome só aparecia depois de um deep link). Ao terminar de
                // carregar qualquer página, a casca se apresenta de novo por
                // eval e avisa a página; se nem o __TAURI__ chegou, recarrega
                // uma vez.
                .on_page_load(|webview, payload| {
                    if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished) {
                        let _ = webview.eval(&SCRIPT_APRESENTACAO.replace("__DNOS_VERSAO__", env!("CARGO_PKG_VERSION")));
                    }
                })
                .on_navigation(move |url| {
                    if navegacao_interna(url, &host_nav) {
                        return true;
                    }
                    // Fora da instância: abre no navegador do sistema e não navega aqui.
                    if let Err(e) = tauri_plugin_opener::open_url(url.to_string(), None::<&str>) {
                        eprintln!("[dnos-desktop] não abriu {url}: {e}");
                    }
                    let _ = &handle_nav;
                    false
                })
                .build()?;

            // 0.8.29: o X da janela principal. No Windows e no Linux o app inteiro fecha (a janela do
            // buddy de fora não segura mais o processo); no Mac a janela some e o Dock a traz de volta.
            let handle_fechar = app.handle().clone();
            principal.on_window_event(move |ev| {
                if let tauri::WindowEvent::CloseRequested { api, .. } = ev {
                    match ao_fechar_a_principal(cfg!(target_os = "macos")) {
                        AoFechar::Esconder => {
                            api.prevent_close();
                            if let Some(w) = handle_fechar.get_webview_window("main") { let _ = w.hide(); }
                        }
                        AoFechar::Sair => handle_fechar.exit(0),
                    }
                }
            });

            // Badge de não lidas no ícone: a página emite `dnos://badge` com o
            // número e a casca marca o dock / barra de tarefas. Feito aqui, em
            // Rust, porque o caminho pela API JavaScript dependia de versão e
            // permissão e não apareceu (05/09).
            let handle_badge = app.handle().clone();
            app.listen_any("dnos://badge", move |evento| {
                let n: u64 = serde_json::from_str::<serde_json::Value>(evento.payload())
                    .ok()
                    .and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))
                    .unwrap_or(0);
                if let Some(w) = handle_badge.get_webview_window("main") {
                    let _ = w.set_badge_count(if n > 0 { Some(n as i64) } else { None });
                }
            });

            // 0.8.32: a casca pede à página que confira as não lidas de 30 em 30 s (`dnos://conferir`).
            // O relógio é daqui, do Rust, porque o da página para quando a janela some (Mac antigo,
            // Windows minimizado). A página relê o banco e manda o número de volta por `dnos://badge`.
            let handle_conferir = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(INTERVALO_DA_CONFERENCIA_S));
                let _ = handle_conferir.emit_to("main", "dnos://conferir", ());
            });

            // Meu Chrome (fase 2): a página liga/desliga por evento; a casca
            // abre o Chrome com perfil próprio e mantém a ponte com a VPS.
            meu_chrome::instalar(app.handle());
            // Aprenda comigo (fase 3a): gravador de demonstrações no Chrome do dn.os.
            gravador::instalar(app.handle());
            // Aprenda comigo, fase 1 (13/09): gravador da máquina toda (só macOS).
            maquina::instalar(app.handle());
            icone::instalar(app.handle());
            sem_internet::instalar(app.handle(), base.clone());
            olhar::instalar(app.handle());
            exploracao::instalar(app.handle());
            // Barra dentro do Chrome da pessoa e voz para notas.
            barra::instalar(app.handle());
            reuniao::instalar(app.handle());
            reuniao_meet::instalar(app.handle());
            voz::instalar(app.handle());
            // Roteiro: executa os passos mecânicos de uma habilidade direto no Chrome da pessoa.
            roteiro::instalar(app.handle());
            // Buddy fora do dn.os (fase 4, 09/11): depois da janela principal (ouve o foco dela).
            buddy::instalar(app.handle());

            // Diário: a página conta como cada carga chegou (script inicial
            // rodou? ponte do Tauri presente?) — vai para meu-chrome.log.
            let handle_diario = app.handle().clone();
            app.listen_any("dnos://diario", move |evento| {
                meu_chrome::registrar(&handle_diario, &format!("carga: {}", evento.payload()));
            });

            // Link externo pedido pela página (terceiro caminho do script inicial,
            // quando a API JS do opener não está disponível na página remota).
            app.listen_any("dnos://abrir-url", move |evento| {
                let url = serde_json::from_str::<serde_json::Value>(evento.payload())
                    .ok()
                    .and_then(|v| v.as_str().map(|s| s.to_string()))
                    .unwrap_or_else(|| evento.payload().trim_matches('"').to_string());
                if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("mailto:") || url.starts_with("tel:") {
                    if let Err(e) = tauri_plugin_opener::open_url(url.clone(), None::<&str>) {
                        eprintln!("[dnos-desktop] não abriu {url}: {e}");
                    }
                }
            });

            // Deep link com o app já aberto (macOS entrega por aqui).
            let handle = app.handle().clone();
            app.deep_link().on_open_url(move |evento| {
                let links: Vec<String> = evento.urls().iter().map(|u| u.to_string()).collect();
                tratar_deep_links(&handle, links);
            });
            // Deep link que ABRIU o app.
            if let Ok(Some(urls)) = app.deep_link().get_current() {
                let links: Vec<String> = urls.iter().map(|u| u.to_string()).collect();
                if !links.is_empty() {
                    tratar_deep_links(app.handle(), links);
                }
            }

            #[cfg(desktop)]
            atualizar_em_segundo_plano(app.handle().clone());

            Ok(())
        })
        .build(contexto())
        .expect("erro ao iniciar o dn.os Desktop")
        .run(|app, evento| {
            match &evento {
                // Fechou o app: o Chrome do dn.os fecha junto e a ponte cai.
                tauri::RunEvent::Exit => {
                    if let Some(estado) = app.try_state::<meu_chrome::Compartilhado>() {
                        meu_chrome::parar(app, &estado, "o dn.os fechou");
                    }
                }
                // 0.8.29 (Mac): clique no ícone do Dock com a janela escondida pelo X.
                #[cfg(target_os = "macos")]
                tauri::RunEvent::Reopen { .. } => { let _ = mostrar_principal(app); }
                _ => {}
            }
        });
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn o_x_fecha_tudo_fora_do_mac_e_esconde_no_mac() {
        assert_eq!(ao_fechar_a_principal(false), AoFechar::Sair, "Windows e Linux: o buddy de fora não segura o app");
        assert_eq!(ao_fechar_a_principal(true), AoFechar::Esconder, "Mac: a janela some e o Dock a traz de volta");
    }

    #[test]
    fn deep_link_vira_rota_da_instancia() {
        assert_eq!(
            destino_do_deep_link("https://dnos.dnia.ai", "dnos://chat/lia").as_deref(),
            Some("https://dnos.dnia.ai/chat/lia")
        );
        assert_eq!(
            destino_do_deep_link("https://dnos.dnia.ai", "dnos://settings?tab=documentation").as_deref(),
            Some("https://dnos.dnia.ai/settings?tab=documentation")
        );
        assert_eq!(destino_do_deep_link("https://dnos.dnia.ai", "https://outro.com"), None);
    }

    #[test]
    fn so_a_instancia_e_o_login_carregam_dentro() {
        let h = "dnos.dnia.ai";
        assert!(navegacao_interna(&url::Url::parse("https://dnos.dnia.ai/chat").unwrap(), h));
        assert!(navegacao_interna(&url::Url::parse("https://zozy.supabase.co/auth/v1/verify").unwrap(), h));
        assert!(navegacao_interna(&url::Url::parse("https://accounts.google.com/o/oauth2").unwrap(), h));
        assert!(!navegacao_interna(&url::Url::parse("https://www.capcut.com/").unwrap(), h));
        // Apresentação do dn.slides embutida no chat (02/10).
        assert!(navegacao_interna(&url::Url::parse("https://dnslides.dnia.ai/p/abc?embed=1").unwrap(), h));
        assert!(!navegacao_interna(&url::Url::parse("https://dnslides.dnia.ai.evil.com/p/abc").unwrap(), h));
        // Todo produto da Suite dn.ia (09/10): a dash do dn.dash no chat.
        assert!(navegacao_interna(&url::Url::parse("https://dndash.dnia.ai/v/dnv_abc?embed=1").unwrap(), h));
        assert!(!navegacao_interna(&url::Url::parse("https://dndash.dnia.ai.evil.com/v/x").unwrap(), h));
        assert!(!navegacao_interna(&url::Url::parse("https://evil-dnia.ai/v/x").unwrap(), h));
        assert!(navegacao_interna(&url::Url::parse("https://www.youtube-nocookie.com/embed/abc?rel=0").unwrap(), h));
        assert!(navegacao_interna(&url::Url::parse("https://www.instagram.com/p/DgN49xOsSxA/embed/").unwrap(), h));
        assert!(navegacao_interna(&url::Url::parse("https://www.instagram.com/reel/Dg8MyJwT2Eo/embed/captioned/").unwrap(), h));
        assert!(!navegacao_interna(&url::Url::parse("https://www.instagram.com/p/DgN49xOsSxA/").unwrap(), h));
        assert!(!navegacao_interna(&url::Url::parse("https://www.instagram.com/accounts/login/").unwrap(), h));
        assert!(!navegacao_interna(&url::Url::parse("https://www.instagram.com/squadcom_br/").unwrap(), h));
        assert!(!navegacao_interna(&url::Url::parse("https://instagram.com.evil.com/p/x/embed/").unwrap(), h));
        assert!(!navegacao_interna(&url::Url::parse("https://www.youtube.com/watch?v=abc").unwrap(), h));
    }
}
