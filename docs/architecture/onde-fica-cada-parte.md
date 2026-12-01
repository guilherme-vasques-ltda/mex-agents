---
title: "Onde fica cada parte"
description: "Mapa simples dos repositórios da Mexerica e de onde mora cada peça."
---

# Onde fica cada parte

A Mexerica é feita de três partes: o app (este repositório), o site e o serviço gerenciado.

| Parte | Onde fica |
| --- | --- |
| Hub (guarda conversas e regras) | `host/`, neste repositório |
| Motor (laço do agente) | `motor/`, neste repositório |
| App do Mac | `apps/desktop/` e `apps/screen-macos/`, neste repositório |
| Plugins no desktop | A lista fica em `apps/desktop/src/renderer/views/fork/plugins/`; as telas e os testes de cada plugin ficam em sua subpasta: `whatsapp/` ou `mail-manager/`. O Gerente de e-mail não tem rota no app |
| App para iOS e Android | `apps/mobile/`, neste repositório |
| Lado do app do Composio | neste repositório |
| Esta documentação | `docs/`, neste repositório |
| Marca e arte (nome, logos, ícones e as imagens das Mexeriquinhas no desktop e no iPhone) | `brand/` e as pastas de arte do app, neste repositório, com direitos reservados (veja `brand/LICENCA-DA-ARTE.md` e `TRADEMARK.md`) |
| Licença dos futuros recursos de organização (login SSO da empresa, admin de organização, assentos, auditoria, teto de gasto por organização e marca branca) | `enterprise/`, neste repositório, sob a Elastic License 2.0 (veja `LICENSING.md`). Ainda não há recurso implementado ali, e o Hub compila e roda sem a pasta |
| Site mexerica.app (páginas, páginas legais e blog) | repositório [mexerica-web](https://github.com/guilherme-vasques-ltda/mexerica-web) |
| Serviço gerenciado (nuvem e contas) | fechado; nada dele está neste repositório, e ainda não há serviço hospedado aberto ao público |

## Plugins do Hub

O núcleo compartilhado (registro e persistência) fica em `host/src/fork/plugins/core/`.
O WhatsApp fica em `host/src/fork/plugins/whatsapp/`. O Gerente de e-mail fica em `host/src/fork/plugins/mail_manager/`, junto da crate independente de leitura `mail-read/`.

## O que é público

- **mexerica-agents** (este repositório) é público, com licença Apache-2.0. A pasta `enterprise/` segue a Elastic License 2.0, a arte própria (em `brand/` e nas pastas de arte do app) tem direitos reservados e o código de terceiros mantém a própria licença.
- **mexerica-web** é público e guarda só o site.
- O **serviço gerenciado** é fechado. O app foi pensado para funcionar sem ele, no modo de dono local, com o estado e as regras no seu Hub (o Motor ainda usa a rede para falar com o provedor de modelo que você escolher). Algumas versões do app podem pedir login; veja as páginas de uso para o estado atual.
