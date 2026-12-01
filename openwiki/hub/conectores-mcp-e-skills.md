---
type: architecture
title: Conectores, MCP e catálogo de skills
description: Servidores MCP e conectores com credenciais no cofre, escopo por bot e Space, skills de catálogo fixado com recibo de integridade e servidores internos do Hub.
tags: [conectores, mcp, skills, cofre, catalogo]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T03:22:14.857Z
sources:
  - id: openwiki-source-fb42b3332b6ace112daf064e
    resource: repo://host/src/agent/bot/session.rs
  - id: openwiki-source-5964617ac3ef37d0190e83d9
    resource: repo://host/src/fork/conectores/mod.rs
  - id: openwiki-source-7da910a4898e0353c53e7e3a
    resource: repo://host/src/fork/skill_catalog/mod.rs
  - id: openwiki-source-b71bd79fe6b140d028b20642
    resource: repo://host/src/fork/skill_catalog/registry.rs
  - id: openwiki-source-0df4004c1b2c27194a2556c4
    resource: repo://host/src/market/mod.rs
  - id: openwiki-source-400762ab7ac5a9cc49986767
    resource: repo://host/src/market/skills.rs
  - id: openwiki-source-4d376c5c6a23dac5472c97fe
    resource: repo://host/src/market/vault.rs
  - id: openwiki-source-4c6eb3defcc6b026f504e9be
    resource: repo://host/src/mcp.rs
  - id: openwiki-source-c051b017777633b3e14300c5
    resource: repo://host/src/store/model.rs
generated: { by: "coding-agent", at: "2026-11-30T03:22:14.857Z" }
---

# Conectores, MCP e catálogo de skills

## Conectores e MCP

Um conector é um servidor MCP configurado por URL, comando ou JSON importado, instalado uma vez por computador e habilitado por bot em `BotConfig.connectors`. Ao abrir a sessão, o Hub monta `mcpServers` com apenas os conectores habilitados daquele bot, e a conta do conector precisa ser do mesmo Space. Conector de outro Space nunca vira servidor MCP, mesmo citado na lista.

Servidores stdio rodam pelo próprio binário do Hub (`mcp local`); servidores remotos passam pelo proxy do Hub (`mcp remote`), que mantém o login e funciona com motores que só falam stdio. Conta remota sem credencial, login pendente ou OAuth com escopo retido não é entregue ao motor: o Hub não chama o fornecedor sem credencial. A conta `composio.propria` não tem URL nem comando: a sessão MCP é servida pelo próprio Hub e só existe nas conversas do motor Mexerica; nos outros motores ela fica fora de `mcpServers` com um aviso no log.

O Hub também oferece servidores internos (`chat`, `team`, `manage`, `computer`, `computers`, `routines`, `memory`, `tasks`) por stdio autenticado em loopback. Cada definição leva o bot e a sessão, e cada chamada passa pela Ponte com binding. O servidor `memory` anuncia a mudança de catálogo uma vez quando o navegador é negociado.

A lista pública do conector esconde valores de segredo, mostra apenas os nomes das chaves configuradas e remove usuário, senha, query e fragmento da URL. O valor em si fica no cofre.

## Cofre

Segredos são selados com chave do cofre do sistema: Keychain no macOS, Secret Service no Linux e Credential Manager no Windows. O valor selado fica no KV do banco, mas nunca em texto plano; cofre trancado ou indisponível faz a leitura falhar, não cair para texto plano. Chaves antigas em texto plano são migradas antes do uso.

## Skills

O catálogo é um bundle fixado no repositório (`host/catalogo/skills`), sem downloader nem executor de conteúdo externo. Cada pacote valida origem, revisão, caminho, digest e arquivos; `SKILL.md` tem limite de 32 KiB, cada arquivo 1 MiB e o pacote 5 MiB. A instalação exige `catalogId` e `expectedDigest`, recusa arquivo extra, link simbólico e arquivo executável.

O Hub grava um recibo com schema, catálogo, digest, origem, adaptação, licença, arquivos, resultado, cobertura e limitações. A cobertura declarada é "texto passivo fixado": integridade e proveniência, sem scanner completo nem runtime. O diretório de skills é privado (`0700`), com trava de catálogo e verificação do conteúdo antes de entregar o caminho ao bot.

Cada bot recebe só os ids de skill habilitados no próprio perfil; o bloco entregue ao motor diz para que serve cada skill e onde ler o arquivo. Skill alterada fora do app ou ilegível não entra.

## Fronteira

Conectores curados dependem do contrato canônico de fonte do Hub. A função `source` retorna `conector_fonte_indisponivel` quando essa fonte está ausente, sem presumir seleção, conta ou orçamento de motor. A importação de JSON e o registro histórico do MCP são tratados como entrada não confiável: nomes viram slugs seguros e o registro é proveniência passiva, nunca descoberta ou atualização automática.

## Lacunas

- A lista de conectores curados disponíveis e o comportamento de cada fornecedor dependem de catálogo e contratos externos ao repositório; o código prova o consumo estrito e as recusas, não a cobertura comercial.
