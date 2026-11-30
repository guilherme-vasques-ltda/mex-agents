---
type: architecture
title: Memória dos bots
description: Duas camadas de memória em SQLite, escopo por bot e Space, abertura com teto e ranking, checks e redação, notas longas, compactação e recibos.
tags: [memoria, sqlite, contexto, compactacao, seguranca]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T03:22:14.857Z
sources:
  - id: openwiki-source-4452ecc8268cc8bf94af3620
    resource: repo://docs/features/context-and-memory.md
  - id: openwiki-source-70997b15a3855bf9ce813de6
    resource: repo://host/crates/memory/src/check.rs
  - id: openwiki-source-dea0d46d25e2b93f81e2fe8c
    resource: repo://host/crates/memory/src/compaction.rs
  - id: openwiki-source-3fd558317731b4dc6417e407
    resource: repo://host/crates/memory/src/files.rs
  - id: openwiki-source-f20ad8249bf7bb063a1375f1
    resource: repo://host/crates/memory/src/opening.rs
  - id: openwiki-source-f82346c05f183f107bd2fe6b
    resource: repo://host/crates/memory/src/rank.rs
  - id: openwiki-source-9b17cb0253b5b0fe17bb684f
    resource: repo://host/crates/memory/src/redact.rs
  - id: openwiki-source-01017eb3c07a3add1f678742
    resource: repo://host/crates/memory/src/schema.rs
  - id: openwiki-source-cf1febf5a5a5fc09b51b9998
    resource: repo://host/crates/memory/src/store.rs
  - id: openwiki-source-efafa7d66c14118eed363538
    resource: repo://host/crates/memory/src/tokens.rs
  - id: openwiki-source-361083c4f2790e5a7f4febf6
    resource: repo://host/src/agent/bot/turn.rs
  - id: openwiki-source-4bc0da35f0efadbabc6d1d73
    resource: repo://host/src/chat/memory/file_directory.rs
  - id: openwiki-source-79993ff52747e6098f387951
    resource: repo://host/src/chat/memory/file_tools.rs
  - id: openwiki-source-fe7d217182c3705649299734
    resource: repo://host/src/chat/memory/files.rs
  - id: openwiki-source-62a2e5085b90370502ca7b2d
    resource: repo://host/src/chat/memory/injecao_gate.rs
  - id: openwiki-source-0e393a50044edf72a035a250
    resource: repo://host/src/chat/memory/mod.rs
  - id: openwiki-source-d110d4f672e1356dae4cfb3c
    resource: repo://host/src/chat/memory/omitted.rs
  - id: openwiki-source-6882cd62b2e834eb86f01958
    resource: repo://host/src/chat/memory/tools.rs
  - id: openwiki-source-e96f795c7153272793e70086
    resource: repo://host/src/fork/memory_auto/apply.rs
  - id: openwiki-source-7d474271a8827661df45aafd
    resource: repo://host/src/fork/memory_auto/queue.rs
  - id: openwiki-source-0ed9439b5df6c4b6c83944a3
    resource: repo://host/src/fork/memory_auto/worker.rs
  - id: openwiki-source-895df71fc57867c119ec5ccd
    resource: repo://host/src/fork/spaces/scope.rs
generated: { by: "coding-agent", at: "2026-11-30T03:22:14.857Z" }
---

# Memória dos bots

## O que é memória

O transcrito fica em `entries`; o contexto do modelo fica na sessão ACP; a memória de longo prazo fica nas tabelas `memory_*` do SQLite do Hub. A memória registra fatos extraídos, não a conversa inteira, e sobrevive a sessões e compactações. O Hub nunca reenvia o transcrito para a sessão: cada turno leva só as mensagens novas.

## Camadas e escopo

Há duas camadas em `memory_entries`: "Sobre você", compartilhada pelos bots que a usam, e uma por bot. A compartilhada só existe no Space Pessoal; bot em outro Space vê apenas a própria camada, e memória de um Space não atravessa para outro. O teto é de 400 tokens para a compartilhada, 1.200 por bot e 150 por entrada, com um caractere CJK contando como um token e quatro caracteres comuns como um.

O espaço de nomes da conversa adicional do Pessoal é o da identidade original; compartilhamento, captura e revogação seguem a conversa principal. Conversa `foreign` mantém namespace separado e não recebe MCPs nem a Alma pessoal.

## Abertura e ranking

A abertura entrega ao bot todas as entradas ativas que cabem, fixadas primeiro, com ids para revisar ou arquivar. Quando uma camada passa do teto, um ranking local e determinístico (BM25 sobre termos sem acento, sem modelo e sem rede) escolhe quais entradas cabem; a consulta é a fala do dono no turno. Rotina, grupo, pedido bot a bot, canal e turno oculto não ranqueiam. O que ficou de fora é registrado sem conteúdo, com motivo `overBudget` ou `pinnedLimit`.

A abertura não muda a cada alteração: cada sessão recebe a memória inteira como `<memory_update>` na mensagem seguinte, e a sessão que fez a alteração não é avisada. Um livro em `kv` guarda a revisão vista e a revisão ouvida por sessão.

## Escrita

Mudanças de memória são preparadas durante um pedido humano elegível e confirmadas só no fechamento bem-sucedido. Rotina, webhook, canal e execução bot a bot não gravam memória do dono. No Codex, ferramentas de escrita não são oferecidas: a extração usa o Bot de fundo depois do turno. A aplicação revalida escopo e revisões e grava memória, recibo e estado na mesma transação.

Toda escrita automática passa por checks determinísticos: caracteres ocultos, links que carregam prompt, instruções plantadas, segredos, dados esquecidos, duplicatas e teto. Segredo é recusado sempre, inclusive em edição humana; a redação protege o material enviado ao extrator. Recusa por conteúdo externo é fail-closed e gera recibo sem texto; só o dono pode liberar, em dois passos, preso à revisão exata.

## Notas longas

Notas Markdown ficam em `shared-memory/` e `bots/<id>/bot-memory/`, uma por tópico, com frontmatter cujo `description:` vira a linha do índice. Cada arquivo tem teto de 2.000 tokens e cada pasta admite 20 arquivos, marcados no índice quando passam. O bot lê pelas ferramentas ou `read_memory` e grava só por `edit_memory`; pastas de memória não entram como diretório gravável do motor. O Hub restaura alterações diretas a partir das versões registradas e recusa links, arquivos ocultos e segredos.

## Compactação

O harness escreve o resumo, porque conhece o trabalho; o Hub decide quando, porque conhece o uso do contexto, a presença do usuário e o cache. No fim de um turno, compacta passando de três quartos da janela ou de 200 mil tokens, o que for menor. Compactação ociosa e rollover só valem acima de 100 mil tokens, com guardas de no máximo três compactações do host por dia, sem ficar acima de 60% do gatilho e sem repetir em cinco turnos. Só a conversa principal do bot é compactada adiantada; salas, rotinas e pedidos de outros bots ficam de fora.
