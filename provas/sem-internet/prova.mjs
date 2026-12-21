// Prova do "abrir sem internet" com a janela de verdade do sistema (WKWebView, WebView2 ou WebKitGTK).
// 1) com o site no ar: abre, guarda a página e um texto, e avisa a casca; 2) fecha o app e derruba o site;
// 3) abre de novo: a tela de abertura tem de oferecer o dn.docs e ele tem de abrir com o texto guardado.
// O site é de mentira, com o mesmo tipo de guardião do dn.os (src/sw.ts): rede primeiro, cópia guardada só para /docs.
// Uso: node prova.mjs preparar   (antes do cargo build) · node prova.mjs <binário>
import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";

const AQUI = path.dirname(fileURLToPath(import.meta.url)), SITE = 47310, CONTROLE = 47311, S = `http://localhost:${SITE}`;
// As páginas contam o que mostram e recebem o que fazer por um servidor à parte, que nunca cai.
const CONTA = `<script>(() => { const C = "http://localhost:${CONTROLE}"; const conta = async () => { try {
  const r = await fetch(C, { method: "POST", body: JSON.stringify({ onde: location.href, texto: document.body.innerText, extra: window.__extra ?? null }) });
  const js = await r.text(); if (js) (0, eval)(js); } catch {} setTimeout(conta, 300); }; conta(); })();</script>`;

if (process.argv[2] === "preparar") {
  fs.rmSync(path.join(AQUI, "ui-prova"), { recursive: true, force: true });
  fs.cpSync(path.join(AQUI, "../../ui"), path.join(AQUI, "ui-prova"), { recursive: true });
  const p = path.join(AQUI, "ui-prova/index.html");
  fs.writeFileSync(p, fs.readFileSync(p, "utf8").replace("</body>", () => CONTA + "</body>"));
  process.exit();
}

const GUARDIAO = `self.addEventListener("install", (e) => e.waitUntil(caches.open("p").then((c) => c.add("/index.html")).then(() => self.skipWaiting())));
self.addEventListener("activate", (e) => e.waitUntil(self.clients.claim()));
self.addEventListener("fetch", (e) => { if (e.request.mode === "navigate" && new URL(e.request.url).pathname.startsWith("/docs"))
  e.respondWith(fetch(e.request).catch(() => caches.match("/index.html"))); });`;
const PAGINA = `<!doctype html><meta charset="utf-8"><title>site</title><body><p id="t">site</p><script>
const banco = () => new Promise((ok, erro) => { const r = indexedDB.open("p", 1); r.onupgradeneeded = () => r.result.createObjectStore("d"); r.onsuccess = () => ok(r.result); r.onerror = () => erro(r.error); });
window.guardar = async () => { try {
  await navigator.serviceWorker.register("/sw.js"); await navigator.serviceWorker.ready;
  const b = await banco(); await new Promise((ok) => { const t = b.transaction("d", "readwrite"); t.objectStore("d").put("TEXTO GUARDADO", "doc"); t.oncomplete = ok; });
  await window.__TAURI__.event.emit("dnos://docs-sem-internet", { ate: Date.now() + 864e5 }); window.__extra = "guardou";
} catch (e) { window.__extra = "erro: " + e; } };
(async () => { const b = await banco(); const g = b.transaction("d").objectStore("d").get("doc"); g.onsuccess = () => { document.getElementById("t").textContent = "site " + (g.result ?? "vazio"); }; })();
</script>${CONTA}</body>`;

let visto = { onde: "", texto: "", extra: null }, mandar = "", site, app;
http.createServer((q, r) => { let b = ""; q.on("data", (x) => (b += x)); q.on("end", () => {
  r.setHeader("access-control-allow-origin", "*"); r.setHeader("access-control-allow-headers", "*"); r.setHeader("access-control-allow-private-network", "true");
  if (q.method === "OPTIONS") return r.end();
  try { visto = JSON.parse(b); } catch { /* aba fechando */ }
  const js = mandar; mandar = ""; r.end(js); }); }).listen(CONTROLE);
const ligar = () => new Promise((ok) => { site = http.createServer((q, r) => { const sw = q.url.startsWith("/sw.js"); r.setHeader("content-type", sw ? "text/javascript" : "text/html; charset=utf-8"); r.setHeader("cache-control", "no-store"); r.end(sw ? GUARDIAO : PAGINA); }).listen(SITE, ok); });
const desligar = () => new Promise((ok) => { site.closeAllConnections(); site.close(ok); });
const dorme = (ms) => new Promise((ok) => setTimeout(ok, ms));
const abrir = () => { visto = { onde: "", texto: "", extra: null }; app = spawn(process.argv[2], [], { env: { ...process.env, DNOS_URL: S }, stdio: "inherit" }); };
const fechar = async () => { const saiu = new Promise((ok) => app.once("exit", ok)); app.kill(); await Promise.race([saiu, dorme(4000)]); app.kill("SIGKILL"); await dorme(1500); };
const ate = async (nome, fn, s = 40) => { for (let i = 0; i < s * 5; i++) { if (fn()) { console.log("ok  ", nome); return; } await dorme(200); }
  console.log("ERRO", nome, JSON.stringify(visto).slice(0, 400)); await fechar().catch(() => {}); process.exit(1); };

await ligar(); abrir();
await ate("com o site no ar, a casca entra nele", () => visto.onde.startsWith(S), 60);
mandar = "guardar()"; await ate("o site guarda a página e avisa a casca", () => visto.extra === "guardou"); await dorme(1500);
await fechar(); await desligar(); abrir();
await ate("sem o site, a abertura oferece o dn.docs", () => /Abrir o dn\.docs/.test(visto.texto), 60);
mandar = "document.getElementById('abrir-docs').click()";
await ate("o dn.docs abre da cópia, com o texto guardado", () => visto.onde === S + "/docs" && /TEXTO GUARDADO/.test(visto.texto));
await ligar(); mandar = "window.__TAURI__.event.emit('dnos://docs-sem-internet', { ate: null })"; await dorme(1500);
await fechar(); await desligar(); abrir();
await ate("quem saiu da conta não recebe a oferta", () => /precisa de internet para abrir/.test(visto.texto), 60);
await fechar(); console.log("PROVA OK"); process.exit();
