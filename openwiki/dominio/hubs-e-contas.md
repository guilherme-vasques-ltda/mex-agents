---
type: concept
title: Hubs e contas
description: O que o código prova sobre Hub, instalação, identidade, computadores, dispositivos, Berga e Spaces, e onde um Hub extra pode nascer por engano; separa regra de produto não comprovada em Lacunas.
tags: [hub, account, computers, devices, spaces, isolation]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T03:22:14.857Z
sources:
  - id: openwiki-source-e2adf4a6dcd52f98d715edf2
    resource: repo://apps/desktop/src/main/ssh-command.ts
  - id: openwiki-source-c92a0832792df17fa4ede0ed
    resource: repo://docs/guides/accounts-and-ssh.md
  - id: openwiki-source-99dd3333db104267f0c275ad
    resource: repo://docs/guides/app-mac-open.md
  - id: openwiki-source-5ecce77c9f6c6aad0892a195
    resource: repo://docs/guides/web-local.md
  - id: openwiki-source-5e3f1b4ea4b656f476aa27f5
    resource: repo://docs/reference/spaces.md
  - id: openwiki-source-c9c61237a04e5b494a7a69ad
    resource: repo://host/src/api/devices.rs
  - id: openwiki-source-ac945c331acf825d8dc475a5
    resource: repo://host/src/environment.rs
  - id: openwiki-source-d5bcd2872995d2e9803d205e
    resource: repo://host/src/fork/data_home.rs
  - id: openwiki-source-895df71fc57867c119ec5ccd
    resource: repo://host/src/fork/spaces/scope.rs
  - id: openwiki-source-3162d8c9ff7fba4000a1f3d8
    resource: repo://host/src/fork/web_local.rs
  - id: openwiki-source-b508a433ac35b28e885f74e1
    resource: repo://host/src/remote/identity.rs
  - id: openwiki-source-77ca331bf61e54164a6ce7cd
    resource: repo://host/src/service/mod.rs
  - id: openwiki-source-cc5791c81d379254c9897fba
    resource: repo://host/src/store/fork_donna.rs
generated: { by: "coding-agent", at: "2026-11-30T03:22:14.857Z" }
---

# Hubs e contas

Esta página separa o que o código prova do que é regra de produto. O Hub é a instalação que guarda o estado (banco, bots, conversas, dispositivos autorizados) e roda os motores. Cada instalação tem uma pasta de dados, uma porta e uma identidade próprias; o app, a Web local e os aparelhos pareados são formas de falar com esse Hub.

## O que o código prova

**Uma instalação, uma identidade.** O Hub abre o banco e o `identity.json` a partir de uma pasta de dados derivada do ambiente (`~/.mexerica`, `~/.mexerica-dev` ou `~/.mexerica-open`, salvo `MEXERICA_HOME`). O identificador do computador deriva da chave de assinatura Ed25519 guardada nessa pasta; copiar o banco não copia a identidade. Cada ambiente tem porta, serviço, esquema de URL e cofre próprios.

**O Berga nasce com o Hub novo.** Num banco sem bots, entradas nem `team.settings.v1`, o Hub cria o Berga como principal (`primaryBotId`), com base fixa e gestão de equipe. Num banco já usado, grava o marcador `preserved` e não cria outro.

**Computadores usam o mesmo Hub, não criam outro.** Os caminhos suportados apontam para um Hub existente:

- **App desktop por SSH:** o app abre um túnel `-L 127.0.0.1:<porta local>:127.0.0.1:<porta remota>` para o Host da outra máquina e fala com ele por loopback. É o mesmo Hub remoto, com a identidade dele.
- **Aparelho pareado:** o aparelho resgata um código de pareamento de uso único, mostrado no computador, e entra pelo canal criptografado. O código de 6 dígitos é outro fluxo: ele acompanha um pedido de acesso pela conta e é digitado à mão na folha de aprovação do Hub. No A2 do desktop oficial, o Hub liga a geração da chave do aparelho ao titular verificado pelo Clerk, sem alterar o vínculo entre o Hub e a conta, criar outro Hub ou dar acesso geral.
- **Web local:** o próprio Hub serve a interface na mesma origem `http://127.0.0.1:<porta>`; é a mesma instalação, não uma segunda cópia.

**Space é contexto, não Hub.** Spaces são contextos persistidos do mesmo dono. As RPCs contextuais do despacho geral carregam `hubId`, conferido contra o `host_id` do Hub antes de consultar o contexto; um ID de outro Space nunca redireciona a intenção. A [via dedicada do Composio](../hub/canal-remoto-e-pareamento.md#modo-de-atestado-do-composio-gerenciado) usa a identidade do handshake cifrado. Memória e conversas não atravessam Spaces. Um Space de trabalho pode ter seu próprio principal chamado Berga, mas continua dentro do mesmo Hub.

## Onde um Hub extra pode nascer

| Caminho | Uso esperado | Engano comum |
|---|---|---|
| Rodar `donnabot-host serve` de novo | Reabrir o Hub da mesma pasta; a reinstalação espera o processo antigo sair e recusa se ele ainda segura os dados | Apontar `MEXERICA_HOME` para outra pasta: isso cria outra identidade e outro estado, não reabre o Hub anterior |
| Build Open | Teste local isolado: o ambiente vem da compilação (`CODYNC_ENV=open`), com porta 19524, serviço e pasta `~/.mexerica-open` próprios | Esperar que o build Open compartilhe pasta, Berga ou dados com outra instalação; o ambiente não muda em execução e ele não importa configurações nem credenciais de outros perfis |
| Variante Dev | Desenvolvimento lado a lado, com pasta `~/.mexerica-dev` e porta 19423 | Tratar os dados de Dev como os do app principal |
| App completo em outra máquina | Conectar ao Hub que já existe, por SSH a partir do app; um Hub novo ali só quando o dono ainda não tem nenhum | Instalar o app completo esperando "entrar" no Hub existente, ou somar mais um Hub à mesma conta: ali nasce estado e identidade próprios |
| Conta em nuvem | Login e aprovação de dispositivo; a sessão não autoriza um computador sozinha | Presumir que a conta cria ou migra o Hub; o código deste repositório não contém o serviço de conta |

## Conta no Hub

Conta e Hub são coisas separadas no código. O desktop usa a API de conta, com token no `safeStorage` e OAuth no navegador do sistema, e essa sessão não autoriza um computador por si só: conta, dispositivo pareado e autorização para uma ação são condições distintas.

O vínculo entre a conta e o Hub existe como mecanismo, mas está desligado. Só um subcomando do binário, com o Hub parado, grava o vínculo, e nenhum RPC o faz; o interruptor que liberaria a gravação (`GRAVACAO_VINCULO_LIBERADA`) e o que negaria o acesso remoto num Hub sem vínculo (`NEGAR_REMOTO_SEM_VINCULO`) estão em `false`. Num Hub sem vínculo, nada muda para os aparelhos pareados. Identidade nunca vem do corpo do pedido: `userId`, `orgId` e `role` do corpo são ignorados.

## Lacunas

- **Uma conta tem um Hub.** Essa é a regra de produto pedida, mas o serviço de conta, o registro de computadores e a política de "um Hub por conta" vivem fora deste repositório. O código aqui prova instalações isoladas e aprovação de dispositivos, não o vínculo conta↔Hub no serviço.
- **Vários computadores no mesmo Hub sem criar outro.** O código prova os caminhos de SSH, pareamento e Web local, mas não prova uma política de migração ou consolidação de dados quando o usuário já criou um segundo Hub por engano.
- **Um app só.** Regra de produto: não existe "Open" e "não Open", só mudam os fluxos (dono local ou com conta), nunca as capacidades. O código ainda fixa o ambiente Open na compilação, e o guia do Open descreve uma versão só de texto; a regra não é provada aqui.
- **Qual é o uso esperado de cada variante** é descrito nos guias (`app-mac-open`, `web-local`, `instalacao-hub-linux`), não como invariante executável pelo Hub.
