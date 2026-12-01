---
type: operations
title: Verificação e testes
description: Comandos por componente, jobs do CI e o selo ci-ok, testes de isolamento Open e o roteiro de verificação em ambiente isolado.
tags: [testes, ci, verificacao, isolamento]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T03:22:14.857Z
sources:
  - id: openwiki-source-8037e2358a2c4f9b2c722a11
    resource: repo://AGENTS.md
  - id: openwiki-source-bd419873501c28f93dc23d21
    resource: repo://apps/desktop/package.json
  - id: openwiki-source-1a4b9de5d467b5d47c118ca6
    resource: repo://docs/guides/ci.md
  - id: openwiki-source-10e6b94887b82fd06a43d8ca
    resource: repo://docs/verification/README.md
  - id: openwiki-source-bcf99d63c7f34575d78fc21d
    resource: repo://host/Cargo.toml
  - id: openwiki-source-35ae216bbd9024eb8d9d4784
    resource: repo://motor/package.json
  - id: openwiki-source-ec32f788ae0feb6fbfac70c8
    resource: repo://tools/openwiki-evidencias.mjs
  - id: openwiki-source-2144c2cc3f60bda747abea00
    resource: repo://tools/ci-workflow.test.mjs
generated: { by: "coding-agent", at: "2026-11-30T03:22:14.857Z" }
---

# Verificação e testes

## Comandos por componente

Cada parte tem seu próprio laço: no motor, `npm ci`, `npm run typecheck` e `npm test` cobrem o Pi vendorizado e o Motor Mexerica; no app, `npm ci`, `npm run typecheck` e `npm test` incluem o gate de textos e os testes de avisos. No Hub, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` e `cargo test` com `--workspace` cobrem também a crate de memória e a de mail-read. O app acrescenta `test:open` (isolamento do build Open, assinatura e processo do Hub, empacotamento do helper de tela) e os testes de interface `test:e2e:web` e `test:e2e:demo` com Playwright. Rodar só build e mock não prova comportamento.

## CI

O workflow de CI roda nos pull requests e publica o check `ci-ok`, que quem faz o merge confere: o GitHub não o impõe, porque um PR pode redefinir o próprio workflow. Em quais máquinas cada job roda, e como trocá-las por variáveis do repositório, está em [docs/guides/ci.md](../../docs/guides/ci.md); esta página não repete essa tabela. A seleção compara a `main` com o merge do PR e liga só os jobs afetados: rascunho e PR empilhado não ligam Hub nem Desktop.

Os jobs leves rodam primeiro checagens que vêm da `main` — seleção, Gitleaks com binário de hash fixo, Semgrep com regras fixadas e executores de CI — e só depois código do PR; auditorias de dependências são aviso. No passo de testes das ferramentas de CI, um teste confere sem rede as evidências das Claims de `openwiki/`: se um trecho citado mudou, o PR reprova até a página e a Claim serem atualizadas. O job de vazamento é o único com segredo e confere linhas, nomes e mensagens contra regras públicas e termos privados, falhando fechado se o segredo faltar. O job do Hub roda typecheck e testes do motor, formatação, Clippy com `-D warnings`, suíte com nextest de hash fixo e doctests, com `MEXERICA_EXIGIR_BWRAP=1` para exigir isolamento real. O job do Desktop garante `/usr/bin/ssh`, roda `npm ci`, typecheck, `npm test` e `test:open`. O workflow macOS e o de Release não entram no `ci-ok`: o primeiro ainda estabiliza, e o segundo cria só rascunho manual, sem publicar sozinho.

## Verificação em ambiente isolado

Antes de afirmar que uma mudança funciona, use Hub de teste em pasta temporária (`MEXERICA_HOME` com `mktemp`) e porta própria (por exemplo 19500), sem `--bind`, para escutar só no computador. Nunca verifique contra o Hub instalado, o app de uso diário nem dados reais; nada de chave verdadeira em arquivo, log ou captura. Prove o caminho pedido como quem usa, o caminho de falha (nega ou avisa, nunca libera sozinho), a persistência depois de parar e subir o Hub de novo, a compatibilidade quando o formato de dados muda e, para mudanças de tela, prints de antes e depois. Registre só o pedaço de saída que prova o fato — nunca o JSON completo de informações do Hub nem o ambiente inteiro — e diga no PR o que não foi provado e por quê. Ao terminar, pare o Hub de teste e apague a pasta temporária.

## Lacunas

- O selo `ci-ok` é conferido por quem faz o merge, não imposto pelo GitHub, e um PR pode alterar o próprio workflow: é regra de processo documentada, não garantia executável no código.
- A verificação completa de uma mudança pode exigir Mac, conta real ou outra plataforma; essas condições não são fornecidas por este repositório e devem ser declaradas como não provadas no PR.
