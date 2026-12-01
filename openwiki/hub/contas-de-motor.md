---
type: system
title: Contas de motor
description: O registro de contas de motor do Hub, a leitura pelo app, a sondagem nativa do Codex, a cópia selada do login do Codex e a escolha de motor por conversa.
tags: [contas, motor, codex, sondagem, sessoes]
---

# Contas de motor

Uma conta de motor é um login de Claude, Codex ou Grok que o Hub conhece por um registro único, guardado no slot `fork.engine-accounts.v1`. O registro não tem credencial por bot e não escolhe nem executa motor: ele descreve as contas e o estado de cada uma. Quem resolve a conta de um bot é `resolve_for_bot`, lendo o registro na hora de usar.

## Leitura pelo app

O método `donnaEngineAccounts` é despachado pela API do Hub. Na tabela de métodos fixos ele tem acesso Leitura, e na matriz de sessão Clerk tem acesso Admin.

Na edição Open, a consulta só aceita chamador local e devolve apenas as contas marcadas como da própria edição Open. Fora dela, a consulta sonda os motores, aceita `refresh` booleano opcional para repetir a sondagem, e confere a autoridade de novo antes de responder. Se a sondagem falha, a resposta é `accounts_unavailable` e a configuração fica como estava.

## Sondagem

A sondagem roda sem prompt, sem login e sem ler arquivo de autenticação. Para o Codex, o Hub sobe o `app-server` e conversa por protocolo para ler a conta. Se a resposta não traz o campo `account`, o estado vira `Unavailable`; se ele vem nulo, vira `Disconnected`.

## Cópia selada do Codex

Em Unix, uma conta do Codex que usa o perfil de CLI deste computador pode ter o login copiado para uma pasta própria do Hub. A cópia só vale para conta sem gerenciamento e que não seja migração legada; fora de Unix, o login deste computador não é copiado.

A publicação da cópia é a parte que prova a conta. Ela recusa quando o motor está configurado com executável separado. Em seguida grava o login numa pasta de prova, pede ao Codex a identidade desse login e só grava a cópia se o estado for conectado e a identidade for a mesma conta do registro. Se a prova falha, nada é gravado e a mensagem manda conferir em Contas de IA.

Uma tarefa de fundo com Codex só segue se a conta passa por `applies`. Caso contrário, a seleção recusa com o problema do Codex e não roda a tarefa.

## Escolha de motor por conversa

Cada conversa tem uma escolha de motor efetiva, a que os turnos executam, e uma próxima, gravada só quando o dono troca de motor. A próxima vira efetiva somente no início de um turno novo, nunca durante um turno em andamento.

A promoção é uma atualização condicionada: troca a próxima pela efetiva só se a próxima ainda é a mesma lida antes. Quando o motor é uma assinatura pessoal do Claude, a promoção também limpa a sobreposição antiga de conta.

## Lacunas

- A sondagem de Claude e de Grok não é detalhada aqui; só o Codex tem o protocolo descrito.
- A instalação e a atualização do motor (`engine_setup`) ficam fora desta página.
- O comportamento da troca de modelo sem troca de motor não está provado neste recorte.
