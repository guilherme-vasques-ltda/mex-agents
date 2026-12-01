---
type: "Referência"
title: "Spaces"
openwiki_generated: true
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T03:22:14.857Z
sources:
  - id: openwiki-source-21ffd26422532d94486a4047
    resource: repo://docs/features/spaces.md
  - id: openwiki-source-5e3f1b4ea4b656f476aa27f5
    resource: repo://docs/reference/spaces.md
  - id: openwiki-source-9fca2601d6ad9aec7cf70fb7
    resource: repo://host/src/fork/bot_deletion/store.rs
  - id: openwiki-source-565a4e8d2c8230c338bdd475
    resource: repo://host/src/fork/donna_fixa/mod.rs
  - id: openwiki-source-34ae776c325fddec3a039f34
    resource: repo://host/src/fork/spaces/birth.rs
  - id: openwiki-source-0b8d2e2f3973fd598d5bd59c
    resource: repo://host/src/fork/spaces/delete.rs
  - id: openwiki-source-2ddfbc80192645d9b75509f5
    resource: repo://host/src/fork/spaces/model.rs
  - id: openwiki-source-895df71fc57867c119ec5ccd
    resource: repo://host/src/fork/spaces/scope.rs
  - id: openwiki-source-3d5c8bb8692c2949143b31d4
    resource: repo://host/src/fork/spaces/store.rs
generated: { by: "coding-agent", at: "2026-11-30T03:22:14.857Z" }
---


# Spaces

Um Space é um contexto persistido do mesmo dono, não outro Hub. A lista fica em `donna.spaces.v1`, com **Pessoal** sempre na primeira posição, criado uma vez e imutável em nome, posição e tipo. As RPCs contextuais do despacho geral carregam `hubId`, conferido contra o `host_id`, e um `spaceId` nunca redireciona a intenção para outro destino. Na [via dedicada do Composio](../hub/canal-remoto-e-pareamento.md#modo-de-atestado-do-composio-gerenciado), o handshake cifrado identifica o Hub e o desafio confere o Space local.

## Nascimento

`donnaSpaceBirth` só aceita origem Pessoal (`space_birth_source_must_be_personal`) e exige autoridade de conta capturada antes da fila, revisão esperada, `clientNonce`, nome, tile e um principal com backend e conta de motor. O Hub cria o Space e o bot principal dentro da mesma transação, grava um recibo por `hubId`+nonce para repetir a resposta sem duplicar e só publica/sobe o ator depois do commit.

O principal do Space nasce de uma allowlist própria (`principal::config`): não clona o bot pessoal nem passa pelos defaults globais. Por isso "criar um Space" não copia conectores, contas, logins, memória ou rotinas do Pessoal.

## Escopo e isolamento

A guarda de Space exige `require_space` para `spaceId` informado; ausência no protocolo legado significa Pessoal. Para criar bot fora do Pessoal, a conta de motor precisa ser escolhida explicitamente (`space_account_selection_required`). Um bot de outro Space não herda memória compartilhada nem poder de gestão (`cross_space_inheritance_refused`), e memória compartilhada é exclusiva de Pessoal (`shared_memory_is_personal`).

Conversas adicionais e a conversa canônica vivem em `donna_space_conversations`, com `space_id` e `bot_id`. A migração do legado copia bots e conversas para Pessoal preservando IDs; reabrir o banco não duplica dados. Memória explícita da mesma identidade pode atender conversas do Space, mas não atravessa Spaces. O Berga do Pessoal chamado a um Space estrangeiro atua sem Alma, conectores, skills, logins, computador, gestão, memória pessoal ou ferramentas.

O Hub grava o vínculo local do Composio gerenciado só depois de validar o atestado do Space no canal dedicado. A associação é exclusiva e não liga conta nem ferramenta.

## Principal do Space

O Space de trabalho pode ganhar um **Berga** próprio, com nome e persona fixos (`BASE_SPACE`), aparência do Space e conta de IA escolhida no Hub. Gatilhos de SQLite protegem esse vínculo: o principal do Space não pode ser apagado, renomeado, trocar de Space, deixar de ser agente nem ser removido do snapshot, salvo pelo caminho da exclusão inteira do Space. O nome "Berga" fica reservado ao principal daquele Space.

## Exclusão

`donnaSpaceDelete` existe só no app do computador (a plataforma do dispositivo é macos, linux ou windows) e recusa o Pessoal. Exige a mesma autoridade do nascimento, revisão esperada e confirmação com o nome exato do Space, sem trim.

Se algum bot ou conversa do Space estiver trabalhando, a resposta é `space_busy` e traz apenas `{botId, name}`; nada é apagado. Sem trabalho vivo, uma transação apaga bots, conversas, uploads, dados do Space, rotinas e vínculos, reindexa a posição dos Spaces restantes e só depois encerra atores e emite eventos. O vínculo local do Composio gerenciado sai na mesma transação, sem chamada ao Worker. Contas de IA, logins do cofre e outros Spaces ficam intactos.

## Lacunas

- O que a interface mostra como "indisponível neste Space" (Equipes, Rotinas, Sessões, Conectores/cofre, Projetos e Skills) é uma regra de produto descrita em `docs/features/spaces.md`; o código prova o escopo de autorização e memória, não a lista completa de telas.
