---
type: operations
title: Empacotamento, instalação e atualização
description: Variantes do app desktop, instalação do Hub Linux com conta de motor separada, atualizações desativadas no fork, backup cifrado e driver de computador fixado por hash.
tags: [empacotamento, instalacao, linux, backup, atualizacao]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T03:22:14.857Z
sources:
  - id: openwiki-source-bd419873501c28f93dc23d21
    resource: repo://apps/desktop/package.json
  - id: openwiki-source-6e50f0abc60886e87e0c2bf4
    resource: repo://apps/desktop/tools/local-builder.cjs
  - id: openwiki-source-91d1d09f036ca1e6689d82d7
    resource: repo://apps/desktop/tools/open-builder.cjs
  - id: openwiki-source-efd66ac0365c1a04daa5e1dc
    resource: repo://docs/guides/app-mac-local.md
  - id: openwiki-source-99dd3333db104267f0c275ad
    resource: repo://docs/guides/app-mac-open.md
  - id: openwiki-source-16250fa705a0d33920e86bbf
    resource: repo://docs/guides/instalacao-hub-linux.md
  - id: openwiki-source-6af0c1fbf453eb0a6dcb7236
    resource: repo://host/src/atualizacao/mod.rs
  - id: openwiki-source-bb86719ce71c791d8cc66ad4
    resource: repo://host/src/update/mod.rs
  - id: openwiki-source-5b5cae5242bfcdde6772d781
    resource: repo://packaging/cua-driver/fetch.mjs
  - id: openwiki-source-6a8d7d7e835de4f06fcc7632
    resource: repo://packaging/hub-backup/README.md
generated: { by: "coding-agent", at: "2026-11-30T03:22:14.857Z" }
---

# Empacotamento, instalação e atualização

## Variantes do app

O app desktop é cliente do Hub: no build padrão do Mac não instala nem inicia o `donnabot-host`, conecta por túnel SSH ao Hub remoto e não se atualiza sozinho nem é notarizado sem conta de desenvolvedor. O build local (`dist:mac:local`) gera `Mexerica.app` com assinatura ad hoc, sem DMG, instalador ou zip de atualização; appId, esquema e pasta de dados continuam os do Donnabot por compatibilidade. Há variantes Dev e uma oficial, cada uma com sua configuração de builder. A variante Open tem pacote, esquema, porta (19524), pasta de dados e serviço de cofre próprios, inicia o Hub incluído no pacote sem instalar serviço nem conectar relay, e não lê credenciais de outros perfis.

O login oficial não exige relay. Para oferecer pareamento A2, o artefato precisa incluir os três campos públicos `cloudURL`, `deploymentId` e `manifestHash`; eles entram no hash compilado da configuração. Sem nenhum deles, o pacote válido só de login não oferece pareamento; com parte deles, a configuração é inválida. A validação local não comprova a configuração de uma distribuição publicada.

## Instalação do Hub no Linux

O Hub roda na sessão do usuário e os motores numa conta de sistema `donnabot-motor` com shell `nologin`. A etapa administrativa usa `sudo`: cria o grupo de trabalho, a home do motor (0700) e a raiz compartilhada (2770), instala o binário em `/opt/donnabot/bin` e o ajudante com capacidades `setuid`/`setgid` — o Hub nunca recebe capacidades. A unidade systemd é de usuário, com `UMask=0077` e `cleanup` no ajudante antes de iniciar e depois de parar; `NoNewPrivileges` não é usado porque bloquearia as capacidades. A instalação verifica requisitos do sistema e a capacidade de arquivo em `/opt`, e recusa configurações de outro Hub, links impróprios e contas incompatíveis. Reinstalar reaplica dono, modo e capacidades sem apagar dados; desinstalar remove unidade, ajudante e configuração, mantendo dados e binário por padrão.

Migrar uma instalação de teste para a definitiva exige comando administrativo, Hub respondendo e inventário somente leitura. Backup prévio vai para `/var/backups` com hashes SHA-256, sem seguir links nem copiar sockets, exceto o socket transitório exato do helper de tela. Periodicamente o dono tem 30 minutos para conferir app por SSH, bot, login, sentinela do cofre, anexos, identidade dos processos e negativos de token, banco e autoridade; se algo falhar, a volta verifica hashes antes de restaurar e preserva as mensagens posteriores à troca fora do banco antigo.

## Atualização

As atualizações estão desativadas na Mexerica: o Hub recusa `check`/`apply` e `set_automatic(true)`, e o código legado de autoatualização exige manifesto assinado antes de executar código novo, mas não se aplica aqui — para atualizar, recompila e reinstala. A atualização privilegiada do fork existe como maquinaria de verificação, transação por fase, reversão e retomada, com cluster de código separado em `host/src/atualizacao`.

## Backup do Hub

O backup cifrado usa a API Online Backup do SQLite para uma cópia consistente do banco e inclui bots, conversas, rotinas, memória e registros já cifrados do cofre, além de workspaces, anexos, skills e pastas de conversas de Space. Em modo de motor separado entram as raízes de trabalho configuradas, com caminhos de workspace em formatos fixados. Ficam fora credenciais e sessões (perfis dos motores, `.claude`, `.codex`, chaves, tokens, identidade do computador), binários, locks e logs; a sessão do WhatsApp não entra, então o restore exige reemparelhar números, e os logins dos motores precisam ser refeitos. O token administrativo é removido da cópia e um novo é gerado na primeira inicialização autorizada. O manifesto registra hashes, modos, links e contagens. O pacote é sensível porque workspaces e anexos podem conter segredos escritos por agentes: a higiene por nome é de melhor esforço, e o pacote deve ser protegido como dado sigiloso.

## Driver de computador

O driver de controle de computador é fixado por versão e SHA-256 em `driver.json`: `fetch.mjs` baixa o arquivo, confere o hash, guarda em cache e copia só os executáveis listados junto da licença. Atualizar o driver passa por mudar a fixação com os hashes da release.

## Lacunas

- Os scripts de backup não instalam nada sozinhos: a ativação depende das conferências e chaves provisionadas pelo administrador, que não vivem neste repositório.
- A proteção do pacote de backup contra segredos em conteúdo arbitrário é incompleta por construção; confira o manifesto e trate o arquivo como sigiloso.
