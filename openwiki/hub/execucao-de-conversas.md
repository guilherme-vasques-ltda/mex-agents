---
type: architecture
title: Execução de conversas e turnos
description: Um ator por bot, fila serial de turnos, sessões ACP retomáveis, lotes de mensagens, canais de grupo, cartões de permissão e resultados de rotina.
tags: [conversas, turnos, acp, fila, grupos]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T03:22:14.857Z
sources:
  - id: openwiki-source-f1277ca4126318b14654a8c6
    resource: repo://docs/architecture/conversation-runtime.md
  - id: openwiki-source-4b930fe7c75992d3452e4a49
    resource: repo://docs/features/groups-and-replies.md
  - id: openwiki-source-fe9cee2f7b0464f2f988e494
    resource: repo://host/src/agent/bot/lifecycle.rs
  - id: openwiki-source-08a0cf389d4badf962bd0ad9
    resource: repo://host/src/agent/bot/queue.rs
  - id: openwiki-source-361083c4f2790e5a7f4febf6
    resource: repo://host/src/agent/bot/turn.rs
  - id: openwiki-source-d84d69f459870a76452d04f2
    resource: repo://host/src/agent/bot/waiting.rs
  - id: openwiki-source-34524beaf9e8f34d792724a2
    resource: repo://host/src/chat/group.rs
  - id: openwiki-source-3ace8995c6ab234d85720486
    resource: repo://host/src/hub.rs
  - id: openwiki-source-017208d9c987abe3ba5a373d
    resource: repo://host/src/fork/gaveta.rs
  - id: openwiki-source-7f46bc78fb36de6b5e86a674
    resource: repo://host/src/agent/bot/fork_gaveta.rs
  - id: openwiki-source-4cd8dd94b2fa308012b5b182
    resource: repo://host/src/api/bots.rs
generated: { by: "coding-agent", at: "2026-11-30T03:22:14.857Z" }
---

# Execução de conversas e turnos

## Chat e sessão

O chat é um transcrito contínuo em SQLite, ordenado por `seq`; a sessão ACP por baixo pode ser retomada com `session/load` ou trocada por uma sessão nova. O chat não anuncia a troca de sessão, exceto pelo cartão de passagem de uma conversa nova. O processo do motor começa na primeira mensagem, mantém sessões carregadas entre mensagens e fecha uma sessão ociosa após 30 minutos; quando todas ficam ociosas, o agente e seu grupo de processos param, exceto no Windows, em agentes que não sabem carregar sessão e em agentes com trabalho destacado numa sessão própria. Nada é liberado no meio de um turno, de uma fila, de uma aprovação ou de um pedido pendente.

## Um turno por vez

Cada bot tem um ator e um canal de comandos no ambiente completo: na variante Open nenhum ator é criado, e grupo, que é elenco e não bot comum, também não ganha ator. O ator processa um turno por vez e mantém a fila; mensagens do usuário que chegam enquanto o motor trabalha saem juntas no turno seguinte, na mesma lane, sem atravessar pedido de outro bot ou outra lane, e cada uma conserva sua própria resposta. Mensagem de outro Space ou fora da admissão fica estacionada, não vira prompt da conversa principal.

A fila distingue mensagens do usuário, execuções de rotina, pedidos de outro bot, turnos de grupo e compactação. Rotina e pedido de bot não passam à frente de conversa pausada por efeito incerto; as demais lanes seguem. O `start_turn` revalida autoridade, admissão, Space e conta, aplica fallback de conta e captura o cartão da sessão antes de chamar o motor.

## Sessão e resultado

O turno grava a sessão, o binding e o token de execução; a conclusão carrega o token do Hub e a cerca da tentativa, sem liberar sucessor. Uma falha interna sem categoria do agente fecha a sessão depois do turno, quando o agente sabe fechar e recarregar; a próxima mensagem recarrega a conversa. Espera de assinatura pertence ao host: o pedido fica em `Waiting`, com retry limitado e o mesmo consumidor por bot; turno oculto ou transitório não entra nessa espera.

## Canais

Um grupo é uma linha de elenco com vários bots e o usuário, sem agente nem pasta próprios. A mensagem do usuário abre uma rodada de até 3 rodadas e 10 respostas. Respondem os membros mencionados (`@nome`, `@all`, `@everyone`) ou respondidos desde a última mensagem; sem menção, todos. Cada membro fala uma vez por rodada, em sessão própria daquele canal, e `(pass)` não publica nada. Nova mensagem no canal ou Stop avança o epoch e encerra a rodada antes do próximo falante.

O Hub, não o cliente, roteia menções, monta a citação de resposta e entrega o turno. A conversa do canal não vaza para a conversa privada do membro nem o contrário.

## Parar um turno

O x da gaveta para só a resposta de uma conversa e de uma aba. O pedido `stop` traz `chatId` e, numa aba extra, `sessionId`; sem `chatId` vale a parada antiga, pelo caminho legado do bot. Tipo errado de campo, ou aba sem conversa, é recusado com `invalid_reply_selector` em vez de virar uma parada mais ampla. Antes do pedido o Hub confere o alvo: a conversa precisa estar aberta e ser deste bot e, numa aba extra, a aba precisa estar aberta e ser da conversa principal dele. Num canal, que não tem abas, o x para a sala.

O app também manda o `startedAt` do turno que ele via na tela, e essa proteção vale só para um bot fora da variante Open, onde o pedido passa pelo ator do bot, que confere o alvo de novo. Se o turno em curso na aba tem outro início, o ator não o interrompe: só cancela as mensagens que estavam na fila daquela aba até o instante do pedido, e as do turno mais novo ficam de fora. Um cliente antigo, sem `startedAt`, continua parando o que estiver rodando na aba. Na variante Open, o x chama `stop_lane` sem `startedAt` nem corte de tempo, então a proteção não existe ali; no canal, fora da Open, o pedido segue para a entrega do grupo e também não leva `startedAt`.

## Permissão e rotina

Cartões de permissão são duráveis. `respondPermission` confere o cartão pendente e encaminha a resposta com a autoridade original de quem respondeu, reconferida na mesma transação que grava o cartão; aparelho revogado ou concessão alterada não grava nada. Sem ator do autor, uma recusa encerra o cartão como cancelado sob a mesma autoridade.

Uma rotina entra na mesma fila, com `active_routine`, prazo e tentativa próprios; recuperação de rotina interrompida é retomada antes de novo turno, e o resultado registra sucesso, falha ou timeout. O turno automático do Hub entra como chamador local e carimba a origem automática, que nenhum corpo de pedido define sozinho.
