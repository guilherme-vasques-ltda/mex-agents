---
type: navigation
title: Comece por aqui
description: Mapa de navegação da memória técnica por tarefa, com apontamentos para domínio, Hub, motor, apps, operação e segurança.
tags: [indice, navegacao, arquitetura]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T03:22:14.857Z
sources:
  - id: openwiki-source-8037e2358a2c4f9b2c722a11
    resource: repo://AGENTS.md
  - id: openwiki-source-10e6b94887b82fd06a43d8ca
    resource: repo://docs/verification/README.md
  - id: openwiki-source-23775c3de52f3ab95a13cb8b
    resource: repo://README.md
generated: { by: "coding-agent", at: "2026-11-30T03:22:14.857Z" }
---

# Comece por aqui

Esta wiki é memória técnica para agentes de código, com afirmações ligadas a evidência do repositório. A documentação oficial para pessoas é `docs/`, e a regra do repositório é `AGENTS.md`; em caso de conflito, valem os fontes e os testes. Toda afirmação material aqui tem Claim com evidência `repo://`; o que não tem prova fica em **Lacunas** na página correspondente.

## Wiki ou documentação oficial

| Pergunta | Onde olhar |
|---|---|
| Como o código funciona, onde mudar, o que não quebrar | Esta wiki, sempre com prova no código |
| Como uma pessoa instala e usa | [docs/usuarios](../docs/usuarios), [docs/features](../docs/features) e [docs/guides](../docs/guides) |
| Desenho do sistema e referência técnica | [docs/architecture](../docs/architecture) e [docs/reference](../docs/reference), na aba Developers do Mintlify |
| Como provar uma mudança | [docs/verification](../docs/verification/README.md) |
| Regras do repositório | `AGENTS.md` |

## Entender o modelo de domínio
- Conta, Hub, Berga, bots, computadores, dispositivos e Spaces: [Hubs e contas](dominio/hubs-e-contas.md), [Bots e Berga](dominio/bots-e-berga.md), [Spaces](dominio/spaces.md).

## Entender a arquitetura e um fluxo ponta a ponta
- Mapa de componentes e fronteiras: [Visão geral dos sistemas](sistemas/visao-geral.md), [Arquitetura e processo do Hub](hub/arquitetura-e-processo.md).
- Da intenção do cliente à resposta do agente: [API local e autorização](hub/api-local-e-autorizacao.md), [Execução de conversas](hub/execucao-de-conversas.md), [Canal remoto e pareamento](hub/canal-remoto-e-pareamento.md).
- Estado e reconstrução: [Persistência, revisão e migrações](hub/persistencia-e-revisao.md).

## Mudar comportamento do Hub
- Memória de longo prazo: [Memória dos bots](hub/memoria.md).
- Modelos, custo e teto: [Modelos, roteamento e consumo](hub/roteamento-e-consumo.md).
- Agendamento e checagem silenciosa: [Rotinas, agenda e heartbeat](hub/rotinas-e-heartbeat.md).
- Extensões: [Conectores, MCP e skills](hub/conectores-mcp-e-skills.md), [Composio](hub/composio.md).
- E-mail, anexos e sessões: [Mail Manager e anexos](hub/mail-manager-e-anexos.md), [Sessões por bot](hub/sessoes-por-bot.md).
- Telemetria e PostHog: [Telemetria](hub/telemetria.md).

## Mudar clientes e motor
- App desktop e Web local: [App desktop](apps/app-desktop.md), [Web local e clientes](apps/web-local-e-clientes.md).
- Laço do agente e fornecedores: [Motor Mexerica](motor/motor-mexerica.md).

## Operar, verificar e proteger
- Empacotar, instalar, atualizar e fazer backup: [Empacotamento, instalação e atualização](operacao/empacotamento-e-atualizacao.md).
- Provar uma mudança: [Verificação e testes](operacao/verificacao-e-testes.md) — sempre em ambiente isolado.
- Fronteiras, autoridade e segredos: [Fronteiras de segurança e guardas](seguranca/fronteiras-e-guardas.md).
