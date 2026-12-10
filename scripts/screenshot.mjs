// Gera screenshots do Flathub com dados mockados (VITE_MOCK=1 no vite).
// Uso: node scripts/screenshot.mjs   (vite mock rodando em localhost:1420)
import { chromium } from "playwright";

const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 1280, height: 800 }, deviceScaleFactor: 2 });
await page.goto("http://localhost:1420/", { waitUntil: "networkidle" });

await page.getByText("(raiz)", { exact: false }).first().waitFor();
// expande a raiz para mostrar a árvore
await page.locator('button[title="Expandir subpastas"]').first().click();
await page.getByText("gdrive-bkp").waitFor();
await page.getByText("47.01 GiB").waitFor(); // tamanhos chegaram
await page.screenshot({ path: "docs/screenshots/main.png" });

// seleção em lote com somatório
await page.getByText("Selecionar todas (raiz)").click();
await page.getByText("Aplicar a", { exact: false }).waitFor();
await page.waitForTimeout(300);
await page.screenshot({ path: "docs/screenshots/bulk.png" });

await browser.close();
console.log("screenshots gerados em docs/screenshots/");