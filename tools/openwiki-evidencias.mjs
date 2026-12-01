#!/usr/bin/env node
// Confere, sem modelo e sem rede, se as evidências das Claims de openwiki/ ainda batem com o código.
// Uso: node tools/openwiki-evidencias.mjs   (sai com 1 se houver evidência desatualizada)
import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const raiz = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const hash = (texto) => createHash("sha256").update(texto).digest("hex");

export function divideLinhas(fonte) {
  return fonte.match(/[^\n]*\n|[^\n]+$/gu) ?? [];
}

export function versaoDoTrecho(fonte, inicio, fim) {
  const linhas = divideLinhas(fonte);
  if (inicio < 1 || fim < inicio || fim > linhas.length) return null;
  const de = inicio - 1;
  const antes = Math.max(0, de - 3);
  const depois = Math.min(linhas.length, fim + 3);
  const meta = {
    selectedLineCount: fim - de,
    firstSelectedLineHash: hash(linhas[de]),
    lastSelectedLineHash: hash(linhas[fim - 1]),
    precedingContextLineCount: de - antes,
    precedingContextHash: hash(linhas.slice(antes, de).join("")),
    followingContextLineCount: depois - fim,
    followingContextHash: hash(linhas.slice(fim, depois).join("")),
  };
  const corpo = Buffer.from(JSON.stringify(meta), "utf8").toString("base64url");
  return `repo-lines-v1:sha256:${hash(linhas.slice(de, fim).join(""))}:${corpo}`;
}

function arquivosClaims(dir) {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) =>
    e.isDirectory() ? arquivosClaims(join(dir, e.name)) : e.name.endsWith(".json") ? [join(dir, e.name)] : [],
  );
}

export function conferir() {
  const problemas = [];
  let total = 0;
  for (const arquivo of arquivosClaims(join(raiz, "openwiki", ".claims"))) {
    const pagina = relative(join(raiz, "openwiki", ".claims"), arquivo).replace(/\.json$/u, ".md");
    const dados = JSON.parse(readFileSync(arquivo, "utf8"));
    const md = join(raiz, "openwiki", pagina);
    if (dados.pageVersion !== `sha256:${hash(readFileSync(md))}`) {
      problemas.push({ pagina, claim: "-", motivo: "texto da página mudou depois das Claims (pageVersion)" });
    }
    for (const claim of dados.claims) {
      for (const ev of claim.evidence) {
        total += 1;
        const m = /^repo:\/\/(.+?)(?:#L(\d+)-L(\d+))?$/u.exec(ev.resource);
        if (!m?.[2]) {
          problemas.push({ pagina, claim: claim.id, motivo: `evidência sem intervalo de linhas (use repo://arquivo#Lx-Ly): ${ev.resource}` });
          continue;
        }
        let fonte;
        try {
          fonte = readFileSync(join(raiz, m[1]), "utf8");
        } catch {
          problemas.push({ pagina, claim: claim.id, motivo: `arquivo ausente: ${ev.resource}` });
          continue;
        }
        if (versaoDoTrecho(fonte, Number(m[2]), Number(m[3])) !== ev.version) {
          problemas.push({ pagina, claim: claim.id, motivo: `trecho mudou: ${ev.resource}` });
        }
      }
    }
  }
  return { total, problemas };
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const { total, problemas } = conferir();
  for (const p of problemas) console.log(`${p.pagina}  ${p.claim}  ${p.motivo}`);
  console.log(`${total} evidências conferidas, ${problemas.length} com problema.`);
  process.exit(problemas.length ? 1 : 0);
}
