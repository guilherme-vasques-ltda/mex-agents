---
type: workflow
title: Rotinas, agenda e heartbeat
description: Criação e execução de rotinas no Hub, gatilhos e agendador, desfecho por report_routine_result, entrega de webhook e checagem silenciosa de heartbeat.
tags: [rotinas, agendamento, webhook, heartbeat, execucao]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T03:22:14.857Z
sources:
  - id: openwiki-source-978e80fedbeb62ef603949ed
    resource: repo://docs/features/heartbeat-rotinas.md
  - id: openwiki-source-b1655518c40e86b34a16be50
    resource: repo://docs/features/routines.md
  - id: openwiki-source-af561b341b58c72b79869478
    resource: repo://host/src/fork/heartbeat/mod.rs
  - id: openwiki-source-21081b85c18594a3a20bb9b5
    resource: repo://host/src/fork/routine_creation/mod.rs
  - id: openwiki-source-a021dbfc181839827d924b77
    resource: repo://host/src/routines/mod.rs
generated: { by: "coding-agent", at: "2026-11-30T03:22:14.857Z" }
---

# Rotinas, agenda e heartbeat

## Dono e criação

Rotinas pertencem a um bot agente e são criadas pelo MCP `routines` (ou pelo app, com autorização do dono). Toda criação pelo bot — inclusive a pedido do dono — gasta a cota de criações por bot em 24 horas móveis, 10 por padrão e ajustável pelo dono de 0 a 1000; criação direta no app não conta, cancellar não devolve crédito e a cota sobrevive ao reinício. A criação avisa o dono e abre um cartão Manter/Cancelar: silêncio mantém a rotina ativa, e o cartão não é aprovação nem fila de execução. Rotina criada a partir de conteúdo externo nasce pausada — a marca vem da sessão visível e da ACP lidas na mesma transação, nunca do texto do modelo — e só o dono a libera; o modelo recebe `routine_external_release` se tentar ligá-la. Filhas de rotina ou de pedido entre bots herdam a cadeia: até cinco níveis e 50 execuções, sem reiniciar o orçamento; sem prova persistida a criação é recusada.

## Gatilhos e execução

Um gatilho de rotina é uma lista OR de `interval`, `once`, `cron` (cinco campos com fuso IANA), `webhook` e `event`. O Hub verifica prazos a cada segundo mesmo sem cliente conectado; defenições, próximos prazos e execuções ficam em SQLite (`routines.v1`) sob uma trava exclusiva da pasta de dados. Gatilhos vencidos são agrupados numa execução por rotina, e só uma rotina por bot é despachada por vez: o ator serializa trabalho de rotina com conversas comuns. Cada execução fala no chat do bot em sessão própria (`routine-<run>`), com prazo configurável (padrão uma hora). Um limite de assinatura no meio da execução coloca-a em Aguardando, estado que persiste pelo reinício e retoma uma vez só; se aparecer antes da permissão durável, a execução falha. A pausa global impede novos disparos, mas não interrompe trabalho já reservado nem a publicação de resultados.

Webhooks e eventos não executam: um gancho no Hub recusa a execução até existir autoridade central de cadeia, com motivo no histórico da rotina. O endpoint público responde 503 com `Retry-After`, e um evento sem retry do remetente se perde. Entregas com a mesma chave de entrega são deduplicadas enquanto o registro da execução existe; um ACK perdido deixa o resultado incerto. A chave da rotina pode ser girada, e a antiga para de valer na hora.

## Desfecho

Cada execução tem ciclo de vida (`status`) e desfecho (`outcome`) separados, gravados na mesma transação que encerra a execução. A ferramenta `report_routine_result` só é oferecida na sessão daquela execução e só grava se o vínculo original continuar vivo: declarações válidas são `no_news`, `reported`, `needs_owner` e `failed`, com resumo curto. Uma falha observada pelo Hub vence a declaração do bot; sem declaração válida, duas declarações diferentes ou parada, o desfecho é `unconfirmed`. Publicar de novo não duplica aviso, e o desfecho sobrevive à limpeza da outbox e ao reinício. A declaração do bot é avaliação dele, não prova de efeito externo.

## Heartbeat

A checagem silenciosa reusa o agendador e o histórico das Rotinas — não há segundo agendador — e só chama o dono quando há decisão nova. Ela é declarada pelo dono no app com fonte, escopo, critério de estados e intervalo mínimo (60 s a 7 dias, padrão 300 s); campo desconhecido é recusado e a instrução da rotina é texto fixo, sem pedido de ação. A checagem lê a fonte por interface sem método de escrita, não chama IA, não executa efeitos e guarda só hashes do marcador e das pendências, não o conteúdo. Seus resultados são: sem mudança, mudança sem decisão, decisão pendente e fonte indisponível; uma pendência avisada não se repete, e a mesma pendência em várias checagens gera um aviso só. Cada chamada tem prazo de 30 s; estourado, a fonte é registrada como indisponível, nunca como sem mudança. Pausar, apagar ou editar a declaração no meio de uma leitura descarta o resultado: a linha de execução refaz a decisão contra uma época do estado antes de tocar a fonte.

## Lacunas

- Efeitos externos de uma rotina não são garantidos exatamente uma vez: confira o histórico antes de repetir. Este repositório não prova a execução real no provedor nem a filiação da conta a um pagador.
- A autoridade central de cadeia que habilitaria webhooks e eventos ainda não está integrada; a entrega pela nuvem e a aceitação local não provam autorização de origem.
- O Hub ainda não tem fonte real de heartbeat ligada: o registro de fontes nasce vazio e os testes usam fontes fictícias, então uma checagem que aponta para fonte sem concessão termina como indisponível.
- A barreira técnica contra agendamento fora das Rotinas é parcial: em alguns motores há negação de ferramentas verificada por leitura de código, mas em outros a regra é apenas instrução ao modelo. O CRC não prova o que um adaptador real aplica.
