// Gera docs/captura.png para o README: abre a interface no Chromium com o IPC
// do Tauri simulado e dados genéricos (nenhum caminho nem música real).
// Uso: make captura   (precisa de um Chromium; defina CHROMIUM se não estiver no PATH)
import { spawn, execFileSync } from "node:child_process";
import { chromium } from "playwright-core";

const PORTA = 1420;
const URL = `http://localhost:${PORTA}`;
const navegador = process.env.CHROMIUM ?? execFileSync("which", ["chromium"]).toString().trim();

const ARQUIVOS = [
  "Artista Exemplo - Primeira Faixa.mp3",
  "Artista Exemplo - Segunda Faixa.mp3",
  "Banda Teste - Faixa Repetida.mp3",
  "Banda Teste - Terceira Faixa.mp3",
  "Coral Modelo - Quarta Faixa.mp3",
  "Coral Modelo - Quinta Faixa.mp3",
].map((nome) => `/home/usuario/Musicas/${nome}`);
const DESTINO = "/media/usuario/PENDRIVE";

// Roda dentro da página, antes do app carregar.
function simularTauri({ arquivos, destino }) {
  const callbacks = {};
  let proximoId = 1;
  window.__TAURI_INTERNALS__ = {
    transformCallback(cb) {
      const id = proximoId++;
      callbacks[id] = cb;
      return id;
    },
    unregisterCallback(id) {
      delete callbacks[id];
    },
    async invoke(cmd, args) {
      switch (cmd) {
        case "verificar_ffmpeg":
          return "ffmpeg version 7.1 Copyright (c) the FFmpeg developers";
        case "plugin:dialog|open":
          return args.options?.directory ? destino : arquivos;
        case "analisar_destino":
          return {
            proximaPasta: 8,
            duplicadas: [{ indice: 2, motivo: "já existe no destino (mesmo artista e título)" }],
          };
        case "converter": {
          const enviar = (index, message) => callbacks[args.progresso.id]?.({ index, message });
          [
            { tipo: "convertendo", indice: 0 },
            { tipo: "concluido", indice: 0, saida: "" },
            { tipo: "convertendo", indice: 1 },
            { tipo: "concluido", indice: 1, saida: "" },
            { tipo: "convertendo", indice: 2 },
            { tipo: "convertendo", indice: 3 },
          ].forEach((evento, i) => enviar(i, evento));
          return new Promise(() => {}); // fica "em andamento" para a captura
        }
        default:
          throw new Error(`comando não simulado: ${cmd}`);
      }
    },
  };
}

const vite = spawn("pnpm", ["exec", "vite", "--port", String(PORTA), "--strictPort"], { stdio: "ignore" });
try {
  for (let i = 0; i < 50; i++) {
    if (await fetch(URL).then((r) => r.ok).catch(() => false)) break;
    await new Promise((r) => setTimeout(r, 200));
  }
  const browser = await chromium.launch({ executablePath: navegador, args: ["--no-sandbox"] });
  const page = await browser.newPage({ viewport: { width: 880, height: 700 }, deviceScaleFactor: 2 });
  await page.addInitScript(simularTauri, { arquivos: ARQUIVOS, destino: DESTINO });
  await page.goto(URL);

  await page.getByTestId("conversor-adicionar-arquivos-button").click();
  await page.getByTestId("conversor-destino-button").click();
  await page.getByTestId("conversor-proxima-pasta").waitFor();
  await page.getByTestId("conversor-lista-duplicada").waitFor();
  await page.getByTestId("conversor-converter-button").click();
  await page.getByTestId("conversor-cancelar-button").waitFor();
  await page.waitForTimeout(300);

  await page.screenshot({ path: "docs/captura.png" });
  await browser.close();
  console.log("docs/captura.png gerado");
} finally {
  vite.kill();
}
