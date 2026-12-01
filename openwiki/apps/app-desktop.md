---
type: "Referência"
title: "App de desktop"
openwiki_generated: true
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T03:22:14.857Z
sources:
  - id: openwiki-source-bdf9ccdc5b2ab50612744e00
    resource: repo://apps/desktop/src/main/host-proxy.ts
  - id: openwiki-source-d8b7af11bcd20ba0b6a23722
    resource: repo://apps/desktop/src/main/index.ts
  - id: openwiki-source-ccd9d00cfb9ff1c50fc4a5d9
    resource: repo://apps/desktop/src/renderer/store/bot-mirror.ts
  - id: openwiki-source-91a0483dc090ddbe73000366
    resource: repo://apps/desktop/src/renderer/store/bot-sync.ts
  - id: openwiki-source-563abb63bb8d990e752b2f28
    resource: repo://apps/desktop/src/shared/fork-mirror-cache.ts
  - id: openwiki-source-5545e0cb0b8a8fb3f15d3460
    resource: repo://docs/architecture/desktop-app.md
generated: { by: "coding-agent", at: "2026-11-30T03:22:14.857Z" }
---


# App de desktop

O app de desktop é um único projeto Electron em `apps/desktop/` para macOS, Linux e Windows. O renderer guarda o estado da interface; o processo principal fica com o ciclo de vida do Hub, o acesso HTTP/SSE ao loopback e as operações que só o sistema operacional permite. A janela fechada é escondida, não destruída, para que a bandeja continue com os dados.

## Fronteiras de processo

O desenho separa três camadas:

- **Processo principal** (`src/main/`): controla o serviço do Hub, faz o proxy HTTP e SSE para o loopback, assina a conta, fala com a nuvem, atualiza o app, abre túneis SSH, registra o agente de tela, a fala no dispositivo, os retornos de login e a ilha do notch.
- **Preload** (`src/preload/`): expõe `window.codync` com tipos em `src/shared/ipc.ts`; é a única ponte entre renderer e sistema.
- **Renderer** (`src/renderer/`): `BotStore`, componentes e telas; consome eventos e manda intenções.

As janelas são criadas com `sandbox: true` e `contextIsolation: true`, e o preload é o único código que toca o Node/Electron.

## Ponte com o Hub

O renderer não fala HTTP diretamente com o Hub: o processo principal faz `host:call` e mantém o stream `host:stream` para o SSE. Antes de qualquer chamada, a URL precisa ser loopback (`127.0.0.1`, `localhost` ou `::1`); fora disso, a chamada é recusada com erro de host inalcançável. O stream usa SSE com timeout ocioso de 45 s e agrupa eventos no mesmo trecho numa única mensagem IPC, para o store aplicar o lote inteiro de uma vez.

A prova do token e a credencial viajam pela mesma conexão, o que evita troca de listener entre as duas etapas. O Hub não tem CORS, porque é uma API de loopback para apps locais.

## Espelho e cache

`BotMirror` representa o espelho de um computador (bots, transcrições, seletores e cache local); `BotSync` é a metade de link, que consome o stream de eventos com *catch-up* desde `rev` e depois ao vivo.

O cache em disco usa `MIRROR_SCHEMA`, incrementado quando o Hub passa a mandar um campo novo que um app antigo descartaria. O *stamp* combina schema, versão do app e versão do Hub; `isCurrentMirrorSchema` decide se o cache gravado ainda vale. Um cache de schema anterior não é tratado como atual: `cachedBots` degrada o runtime para "Estado indisponível" até o Hub responder, preservando perfil, prévia e não lidas. Essa é a regra do repositório para campo novo do Hub: incrementar o schema em `apps/desktop/src/shared/fork-mirror-cache.ts`.

## Operações locais do dispositivo

Ficam no processo principal, por IPC tipado e preload estreito:

- instalação, início, parada e reinício do serviço do Hub (`host-controller.ts`);
- túneis SSH com OpenSSH do sistema, verificação de `known_hosts` e reconexão (`ssh.ts`);
- login de conta e retorno por deep link (`account.ts`, `auth.ts`);
- nuvem e chave de dispositivo (`cloud.ts`), atualizações (`updates.ts`);
- captura de tela e agente de tela (`screen.ts`), fala no dispositivo (`speech.ts`), ilha (`island.ts`);
- aprovação local do executor de programas (`fork-executor-aprovacao.ts`, iniciada por `iniciarAprovacoesDoExecutor`): sem IPC nem renderer, o processo principal lê `aprovacoes/*.pedido.json` na pasta de estado padrão do executor, regrava `app.json` a cada segundo, grava `<chave>.visto.json`, mostra o diálogo nativo e grava a decisão em `<chave>.resposta.json`.

O renderer só recebe o resultado. Permissões de mídia e abertura de links são filtradas por origem: navegação para fora só aceita `http:`, `https:` e `mailto:`, popups são negados e a única exceção de sistema é o IPC `app:openSettings` com endereços fixos.

## Lacunas

- O app oficial com a configuração completa de relay pode buscar o Hub da conta, inclusive após um vínculo anterior, e pedir pareamento A2. Se a busca trouxer mais de um Hub, o app recusa o resultado. Com as duas raízes fixadas, o Main implementa consulta e confirmação de inscrição no Composio sem abrir conversa ou tela do Hub. Após o aceite e antes de assinar, grava uma marca durável por conta e implantação. A retomada só consulta: encerra a pendência com prova de inscrição ativa para o mesmo vínculo, chave do Hub e geração ou, mesmo sem chave pareada, com comprovante de retirada para o resumo e a geração da marca. A retirada não inscreve o Hub. Falta provar o fluxo conjunto com o DMG, chaveiro, relay, Hub e Worker.
- O Main define a função interna de vínculo por Space do Composio. Ela exige o Mac oficial, a inscrição ativa e o mesmo pareamento A2 usado no relay. A sessão Clerk vai só ao Worker por HTTPS nas chamadas de atestado e vínculo, sem IPC nem acesso pelo renderer. A função ainda não tem chamador no app.
- A distribuição e o pipeline de publicação herdados foram removidos; o guia diz que atualização por release exige configuração e validação próprias da Mexerica. O código do app não prova um canal de atualização pronto para produção.
- A compatibilidade do app com plataformas Apple além do que for testado em cada versão é declarada como não prometida no README, não como fato verificado pelo código.
