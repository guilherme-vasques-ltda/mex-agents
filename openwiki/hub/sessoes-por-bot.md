---
type: system
title: Sessões por bot
description: O catálogo de sessões de cada bot, como a sessão principal nasce, o título e a admissão de um turno na mesma transação do permit.
tags: [sessoes, bots, admissao, catalogo]
---

# Sessões por bot

Cada conversa de bot, grupo ou Space tem uma sessão principal, com o id da própria conversa, e pode ter outras sessões. Todas ficam no catálogo `donna_bot_sessions`. Toda sessão nasce por uma única função (`create`) e a principal por `ensure_principal`; nenhum outro módulo escreve na tabela. O título tem no máximo 60 caracteres.

A escolha de motor das conversas de bot do Pessoal (efetiva e próxima) e a promoção no início do turno estão em [Contas de motor](contas-de-motor.md).

## Admissão de um turno

A admissão de sessões entra como consumidor no encaixe de claim do porteiro do bot. Ela roda na mesma conexão da transação do permit, antes de o claim passar de enfileirado para enviado, de forma síncrona e sem rede, sem Store nem Hub. Se falhar, desfaz junto a classificação, o recibo, a escolha, o claim e a permissão. Todo erro de retomada falha fechado.

Cada conversa do Pessoal tem uma seleção de motor efetiva, a que os turnos executam, e, se o dono trocou, uma próxima. A próxima só vira efetiva no início de um turno novo; durante o turno, na espera e na retomada, a efetiva não muda. Editar o bot depois do setup não muda o turno já admitido, e conta revogada falha fechado.

## Lacunas

- Como cada cliente mostra e troca de sessão fica fora desta página; ela cobre só o catálogo e a admissão no Hub.
