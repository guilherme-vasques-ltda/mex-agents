---
type: concept
title: Bots e o Berga fixo
description: Modelo de bot do Hub, criação do Berga como principal em Hub novo, campos travados e do dono, reserva do nome e regra de gestão de equipe.
tags: [bots, berga, primary-bot, team, permissions]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T03:22:14.857Z
sources:
  - id: openwiki-source-af213607f1bd260c646d2538
    resource: repo://host/src/agent/new_bot.rs
  - id: openwiki-source-565a4e8d2c8230c338bdd475
    resource: repo://host/src/fork/donna_fixa/mod.rs
  - id: openwiki-source-5bb9a096e452b5c8a80d7eb4
    resource: repo://host/src/store/bots.rs
  - id: openwiki-source-cc5791c81d379254c9897fba
    resource: repo://host/src/store/fork_donna.rs
  - id: openwiki-source-c051b017777633b3e14300c5
    resource: repo://host/src/store/model.rs
  - id: openwiki-source-02a7a137a474ae1cdb1b47b1
    resource: repo://host/src/store/team.rs
generated: { by: "coding-agent", at: "2026-11-30T03:22:14.857Z" }
---

# Bots e o Berga fixo

No Hub, bot é uma configuração durável (`bots.config`) com identidade, Space, motor, permissão, ferramentas e aparência. Um caso especial é o **Berga**, o bot principal: num Hub novo ele é criado pelo próprio Hub e passa a ser a principal fixa.

## O que é um bot

O perfil guarda o `id`, o `spaceId`, o `kind` (`agent` ou `group`), nome, instruções e o motor. Bot de grupo não tem agente próprio; ele reúne membros e um líder de canal, e o Hub entrega aos bots do grupo. A permissão é `ask` ou `auto`, e o perfil registra se a escolha foi explícita do usuário (`permissionChosenByUser`).

Bots criados por outro bot herdam a autonomia mais restritiva entre o criador e a configuração geral, a menos que o usuário tenha escolhido a permissão, e copiam as skills do criador. Bot criado pelo dono pelo app não recebe conectores, logins nem skills por padrão: essas escolhas são explícitas (D91/D166), e a criação por RPC grava `createdBy` nulo. O motor padrão é Codex quando disponível e com login; senão Claude, depois outro agente curado disponível.

## Berga em Hub novo e Hub preservado

Na primeira abertura, se não há bots, entradas nem `team.settings.v1`, o Hub cria o Berga com nome fixo, base do Hub, backend Codex, permissão `ask`, `manageTeam: true` e avatar principal, grava `primaryBotId` e publica um aviso de configuração. Se o Hub já tem dados, ele grava o marcador `donna.defaultBot.v1 = "preserved"` e não cria nem reabre a escolha da principal.

A RPC `setTeamSettings` não escolhe uma principal nova: ela aceita a principal viva atual ou, num Hub sem principal viva, o Berga que o próprio Hub semeou — e o marcador `preserved`, gravado em Hub já usado, fica fora dessa escolha. Trocar ou desmarcar uma principal viva é recusado pela RPC e por gatilhos de SQLite que repetem a recusa em qualquer caminho de escrita (RPC, editor, ferramenta de bot, rotina, nuvem ou SQL direto).

## Três grupos de campos

O perfil do Berga é classificado em listas fechadas, e cada campo está em exatamente uma delas:

- **Travados:** identidade, `spaceId`, `kind`, instruções base, função de líder, poder de gestão, ocultar/arquivar, origem e data. Ninguém altera, nem o dono.
- **Do dono, pelo app:** motor, conta de IA, comando, modelo, opções, modo rápido, pasta, Pedir/Liberar, skills, conectores, logins, computador, memória e `ownerPreferences`. A escrita só vale pelo caminho autorizado do dono.
- **Aparência:** cor/forma antigas, `avatarConfig`, Mexeriquinha, fixar, posição na lista e notificações. Livre.

As instruções base vêm sempre do Hub (`donna_fixa::BASE`), não do texto salvo no perfil. As "Suas preferências para o Berga" são um texto do dono, limitado a 4.000 caracteres, que entra depois da base como dado JSON e não pode abrir ou fechar blocos de instrução. Num Space de trabalho o principal usa `BASE_SPACE`, com a mesma persona sem a promessa de coordenar outros bots.

## Nome reservado e recusa estável

Com o Berga vivo, nenhum outro bot pode ser criado ou renomeado como "Berga" (`donna_reserved`). A comparação ignora caixa, acentos, espaços, pontuação e trata homóglifos comuns do cirílico e do grego como letras latinas; "Bergamota" e "Iceberga" passam. Um bot antigo que já tinha o nome continua salvo. Dentro de um Space que não é o Pessoal, "Berga" é o nome do principal daquele Space.

Apagar o Berga ou tentar mudar o que é fixo devolve `donna_fixed` ("O Berga é fixo; só a aparência muda.") sem ecoar o pedido. O editor do dono só oferece os campos de aparência e do dono.

## Gestão de equipe

`manageTeam` só sobrevive na principal configurada. Se um bot salvo tenta manter o poder sem ser a principal, o Hub registra e zera a flag. As ferramentas de equipe (`list_team`, `create_bot`, `update_bot`) são do Berga; criar ou alterar exige turno iniciado pelo usuário, e rotina, webhook ou outro bot não autorizam. Só o usuário muda a principal, o modelo, o harness, a aparência, o poder de gestão e exclui bots.

## Lacunas

- O repositório não prova o serviço de conta nem uma política comercial de quantos bots uma conta pode ter; o código só aplica as regras locais do Hub.
