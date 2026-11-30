---
type: reference
title: API local e autorização
description: Rotas HTTP do Hub em loopback, token bearer do computador, tipos de chamador, tabela de acesso por método, SSE com catch-up e erros estáveis.
tags: [api, auth, loopback, sse, acesso]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T03:22:14.857Z
sources:
  - id: openwiki-source-c9c61237a04e5b494a7a69ad
    resource: repo://host/src/api/devices.rs
  - id: openwiki-source-25fb41fb7ddd9cc291d515cf
    resource: repo://host/src/api/events.rs
  - id: openwiki-source-959a9c9476aac9854a398edd
    resource: repo://host/src/api/http.rs
  - id: openwiki-source-b87e2751bf7786d5282a8787
    resource: repo://host/src/api/mod.rs
  - id: openwiki-source-594cae49481255715d2d3546
    resource: repo://host/src/fork/acesso_rpc/mod.rs
  - id: openwiki-source-7d23e25ee08f3f4a6f2c8f59
    resource: repo://host/src/fork/ponte_credencial.rs
  - id: openwiki-source-9b1f2790ecd56ed8bd9d3344
    resource: repo://host/src/fork/ponte_http.rs
  - id: openwiki-source-e1c89ce60bb840e11fdef76b
    resource: repo://host/src/fork/private_fs.rs
  - id: openwiki-source-be5d4294418806f7688f2a0f
    resource: repo://host/src/main.rs
generated: { by: "coding-agent", at: "2026-11-30T03:22:14.857Z" }
---

# API local e autorização

O Hub escuta em loopback por padrão e expõe `POST /api/{method}`, `GET /events` (SSE), `GET /term/{id}`, `GET /health`, além de rotas próprias de canal, OAuth e webhooks. O middleware `limitar_bearer` classifica a credencial antes das rotas, mas não substitui as guardas de cada fronteira. `serve --bind` aceita endereço externo; nesse caso o Hub avisa no log, e a autenticação bearer continua exigindo loopback.

## Identidade do chamador

`Caller` tem cinco formas: `Local` (loopback + token do computador), `Ponte` (credencial de ferramenta do bot), `Device` (aparelho autorizado no canal E2E, com escopos e autoridade), `Pairing` (canal aberto só para `pair`) e `Bootstrap`. A autenticação exige loopback canônico — `::ffff:127.0.0.1` conta — e, no ambiente Open, o par do socket Unix; qualquer outro par é recusado.

Com `Authorization: Bearer`, o Hub tenta primeiro a credencial da Ponte e depois compara o token local em tempo constante. Sem esse header, tenta a sessão da Web local. O token do computador é rotacionado, guardado no KV `token` e gravado no arquivo `token` com modo `0600`, através do `private_fs`.

## Tabela de acesso

Todo método roteado precisa de uma classe em `fork::acesso_rpc`; método sem classe é recusado para todos, inclusive o computador local, antes de ler argumentos. As classes são `LocalOnly`, `Ponte`, `OwnerDevices`, `Control`, `Screen`, `Proprio`, `Executor` e `Pairing`; `Pairing` e `Bootstrap` não passam por essa tabela e são sempre recusados por ela.

- `Local` acessa tudo menos `Executor`.
- A Ponte acessa só a classe `Ponte`, com conferência adicional de bot, binding, slot e contexto.
- `OwnerDevices` exige o escopo `owner.devices`; `Control`, `Screen` e `Proprio` exigem o escopo homônimo, salvo `Proprio`, que aceita qualquer aparelho autorizado.
- O aparelho `Executor` só acessa a classe `Executor`; qualquer aparelho com esse escopo em outra classe é recusado.
- O perfil Web Chat só acessa `Control` ou `Proprio` e apenas a allowlist `WEB_CHAT` (conversas, histórico, `send`, `hello`, `sessions`, `workspaceContext`).

A tabela é só a primeira porta: famílias como `engine_setup`, `control_tower` e `onde_roda` somam guardas próprias. Um teste lê os roteadores e reprova RPC nova sem classe.

## Ponte

A Ponte recebe um token `ponte_...` próprio, com hash SHA-256 em RAM, ligado a bot, slot e binding de sessão. Antes do despacho, o corpo não pode escolher outra identidade: `botId`, `sessionBinding` e `sessionSlot` divergentes dão `Forbidden`, e chamadas `*Call` exigem o binding explícito. Fechamento de sessão, troca de conta, exclusão do bot ou fim do processo revogam a credencial. A Ponte não abre SSE, terminais, canal E2E, webhook nem callback.

## SSE

`GET /events` aceita bearer local ou sessão Web; a sessão Web leva uma guarda que encerra o stream no logout, despejo ou expiração. O stream entrega um `hello` com `hostId`, `computerId`, revisão, uso, tela, grupos, Spaces, conversas e workspace, depois o catch-up das revisões posteriores a `since` (até 200 entradas por bot) e os eventos ao vivo. Clientes fazem upsert por `rev`; atraso no canal vira `{"type":"resync"}`. Eventos são filtrados pelo Space pedido, e `accessRequests`/`cloud` só vão para o computador local. `GET /term/{id}` segue o mesmo modelo, com output acumulado, ao vivo e `exit`.

## Saúde e erros

`GET /health` responde sem credencial apenas `ok`, versão, ambiente e `busy`. A identidade do Hub e do binário exige `nonce` e `proof` HMAC do token; prova inválida ou não-loopback é recusada, não rebaixada para a resposta anônima.

Falhas viram `error` com status HTTP e, quando o erro carrega código estável, um `code` aditivo; recusas anteriores ao despacho podem vir sem `code`. Nome desconhecido responde 404 (403 na Open); falta de permissão 403; conflito de revisão ou nuvem 409; JSON inválido 400; corpo grande 413. O corpo só é lido depois da classe do método, com limite de 4 MiB na Ponte e 5 MiB na rota de guarda.
