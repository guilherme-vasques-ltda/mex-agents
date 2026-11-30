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
| App para iOS e Android | `apps/mobile/`, neste repositório |
| Lado do app do Composio | neste repositório |
| Esta documentação | `docs/`, neste repositório |
| Marca (nome, logos, ícones) | `brand/`, neste repositório, com direitos reservados |
| Site mexerica.app (páginas, páginas legais e blog) | repositório [mexerica-web](https://github.com/guilherme-vasques-ltda/mexerica-web) |
| Serviço gerenciado (nuvem e contas) | fechado, roda na nuvem da Mexerica; nada dele está aqui |

## O que é público

- **mexerica-agents** (este repositório) é público, com licença Apache-2.0. A pasta `brand/` tem direitos reservados.
- **mexerica-web** é público e guarda só o site.
- O **serviço gerenciado** é fechado. O app funciona sem ele: no modo de dono local, tudo roda no seu Hub.
