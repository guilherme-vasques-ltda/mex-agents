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

Na edição Open, a consulta só aceita chamador local e devolve apenas as contas marcadas como da própria edição Open. Fora dela, a consulta sonda os motores, aceita `refresh` booleano opcional para repetir a sondagem, e confere a autoridade de novo antes de responder. Se a leitura autorizada falha, a resposta é `accounts_unavailable` e a configuração fica como estava. Dentro da sondagem, a falha de um motor não derruba a lista: aquele motor vira `Unavailable`, sem modelos.

## Sondagem

A sondagem roda sem prompt, sem login e sem ler arquivo de autenticação. Para o Codex, o Hub sobe o `app-server` e conversa por protocolo para ler a conta. Se a resposta não traz o campo `account`, o estado vira `Unavailable`; se ele vem nulo, vira `Disconnected`.

## Cópia selada do Codex

Em Unix, uma conta do Codex que usa o perfil de CLI deste computador pode ter o login copiado para uma pasta própria do Hub. A cópia só vale para conta sem gerenciamento e que não seja migração legada; fora de Unix, o login deste computador não é copiado.

A publicação da cópia é a parte que prova a conta. Ela recusa quando o modo de motor separado está configurado nesta máquina. Em seguida grava o login numa pasta de prova, pede ao Codex a identidade desse login e só grava a cópia definitiva se o estado for conectado e a identidade for a mesma conta do registro. Se a prova falha, a cópia definitiva não é gravada; o Hub tenta apagar a pasta de prova ao sair, e falha ao apagá-la só gera aviso. Se a cópia definitiva já tem os mesmos bytes, a publicação confere o cadastro e devolve essa cópia antes de criar a pasta de prova, sem nova sondagem.

Uma tarefa de fundo com Codex só segue se a conta passa por `applies`. Caso contrário, a seleção recusa com o problema do Codex e não roda a tarefa.

## Escolha de motor por conversa

Cada conversa de bot do Pessoal tem uma escolha de motor efetiva, a que os turnos executam, e uma próxima, gravada quando o dono pede a troca. Grupos, canais e Spaces ficam fora: `personal_bot` só aceita bot não-grupo do Space Pessoal. A próxima vira efetiva somente no início de um turno novo, nunca durante um turno em andamento.

A promoção é uma atualização condicionada: troca a próxima pela efetiva só se a próxima ainda é a mesma lida antes. Quando o motor é uma assinatura pessoal do Claude, a promoção também limpa a sobreposição antiga de conta.

## Lacunas

- A sondagem de Claude e de Grok não é detalhada aqui; só o Codex tem o protocolo descrito.
- A instalação e a atualização do motor (`engine_setup`) ficam fora desta página.
