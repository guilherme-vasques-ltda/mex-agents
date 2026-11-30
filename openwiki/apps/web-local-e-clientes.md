---
type: application
title: Web local e clientes móveis
description: Versão Web servida pelo próprio Hub em 127.0.0.1 com sessão HttpOnly e CSRF, e clientes móveis iOS/Android que falam com o Hub por conexão direta ou canal criptografado.
tags: [web, mobile, ios, android, session, csrf]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T03:22:14.857Z
sources:
  - id: openwiki-source-60d74d62a8d56d0ee34ffaeb
    resource: repo://apps/desktop/src/web/index.html
  - id: openwiki-source-f5feab3e4f8be7d42a89e478
    resource: repo://apps/desktop/src/web/local-hub.ts
  - id: openwiki-source-5f308c081e429e0a9e4920ee
    resource: repo://apps/desktop/src/web/platform.ts
  - id: openwiki-source-e677cde09317e5f21ab1f811
    resource: repo://docs/mobile/README.md
  - id: openwiki-source-3162d8c9ff7fba4000a1f3d8
    resource: repo://host/src/fork/web_local.rs
generated: { by: "coding-agent", at: "2026-11-30T03:22:14.857Z" }
---

# Web local e clientes móveis

Além do app Electron, a Mexerica entrega a mesma interface pelo navegador, servida pelo próprio Hub, e mantém clientes nativos para iOS e Android. A regra comum é que o Hub guarda estado e regra; esses clientes renderizam e enviam intenções.

## Web local

A versão Web é montada pelo Hub com `--web-dir` e atende sempre em `127.0.0.1`. Antes de abrir a porta, o diretório é validado: precisa existir, ser diretório real (não symlink), canônico, com `index.html` regular sem symlink. A resolução de cada arquivo caminha componente por componente e recusa symlink em qualquer nível, impedindo escapar da raiz servida.

O portão de acesso recebe o token local que o Hub gravou em arquivo. O login cria uma sessão apenas em memória: o Hub guarda o hash do identificador, devolve o CSRF ao cliente e instala um cookie `HttpOnly; SameSite=Strict`. A sessão tem validade absoluta de 12 h, expira por inatividade em 4 h e o Hub mantém no máximo 16 sessões; o login limita 10 falhas por minuto.

Toda requisição passa por uma guarda de origem antes das rotas: só loopback, `Host` exato (contra DNS rebinding), `Origin` quando presente e `Sec-Fetch-Site: same-origin`. As chamadas de API e os streams SSE levam o header `X-Mexerica-Csrf`; o Hub recusa sem ele e encerra streams abertos quando a sessão é revogada. O cliente do navegador guarda o CSRF e os metadados só em memória, nunca em `localStorage`, `sessionStorage` ou URL, e falha fechado quando não há sessão.

A página declara CSP estrita: `script-src 'self'` sem script inline, `connect-src 'self'` e `object-src 'none'`. O JavaScript do app e o portão entram por módulos da própria origem.

O que o navegador não tem vira indisponibilidade explícita, não simulação: o bridge da Web devolve o código `webUnavailable` para operações nativas ausentes (fala do sistema, agente de tela, cofre local) e usa stubs para tray e ilha. Download de arquivos compartilhados por bots funciona, com verificação de integridade antes de salvar.

## Clientes móveis

Há dois clientes nativos: iOS em SwiftUI e Android em Kotlin/Compose. Ambos conversam com os bots que rodam no Hub e preservam nomes de pacotes e do kit herdados do Codync (`CodyncKit`, `CodyncUI`, `com.codync.*`) para manter compatibilidade de protocolo.

- **iOS** exige macOS, Xcode 26+, XcodeGen e iOS 26+. O projeto Xcode é gerado a partir de `apps/mobile/project.yml` e não é versionado. O time de assinatura fica fora do repositório; `MEXERICA_SIGNING=free` usa App Groups e Keychain, e `full` exige perfis com Sign in with Apple e push.
- **Android** exige JDK 21, Android SDK 37 e Build Tools 37.0.0. O app e seus widgets usam conexão direta; autenticação em nuvem e pareamento exclusivo por relay não estão disponíveis, e a nuvem segue desativada mesmo com overrides locais.
- Os plists versionados em `apps/mobile/shared/Config/` ficam neutros. Configuração local entra por `main.local.plist`/`dev.local.plist`, ignorados pelo Git, e só pode conter valores públicos da instalação.

iOS e Android usam o mesmo fixture de vetores do relay que o Hub; mudar vetores, rótulos HKDF ou a assinatura `Codync-Sig` pode quebrar a compatibilidade.

## Lacunas

- Um artefato oficial do desktop pode buscar o Hub da conta para pedir pareamento A2 quando tem configuração completa de relay. Isso não habilita uma conexão de uso geral nem altera os caminhos da Web local ou dos clientes móveis.
- A configuração de conta, push e Clerk é exercida por builds e testes locais, mas o estado real desses serviços não é provado pelo código deste repositório.
