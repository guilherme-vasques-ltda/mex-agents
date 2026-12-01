---
type: architecture
title: Visão geral dos sistemas
description: Mapa dos componentes da Mexerica e o fluxo ponta a ponta entre clientes, Hub, motores e helpers, com as fronteiras de propriedade.
tags: [arquitetura, sistemas, fluxo, hub, clientes]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T03:22:14.857Z
sources:
  - id: openwiki-source-13b3d297eea3b9e2876d24fc
    resource: repo://docs/architecture/overview.md
  - id: openwiki-source-f2b6aa66a17a7673b00dddd6
    resource: repo://docs/features/motor-mexerica.md
  - id: openwiki-source-efd66ac0365c1a04daa5e1dc
    resource: repo://docs/guides/app-mac-local.md
  - id: openwiki-source-23775c3de52f3ab95a13cb8b
    resource: repo://README.md
generated: { by: "coding-agent", at: "2026-11-30T03:22:14.857Z" }
---

# Visão geral dos sistemas

## Divisão de responsabilidades

O Hub em Rust guarda o estado, as regras e roda os motores; app desktop, Web local e clientes móveis mostram conversas e enviam intenções; o Motor baseado no Pi vendorizado executa o laço do agente preso ao Hub. Regra de negócio, persistência, sessões, processos e acesso ao computador ficam no Hub — implementar duas vezes em clientes diferentes faria as cópias divergirem. Os clientes ficam com renderização, entrada, animação, estado só de interface e o que só o dispositivo pode fazer (microfone, cofre do sistema, notificações, túnel SSH, helper de fala, registro de tela). Quando falta um dado no Hub, a saída é um novo método ou evento do Hub, usado por todos os clients.

## Mapa de componentes

`host/` contém o Hub, a crate de memória e o catálogo de skills; `motor/` tem o Motor Mexerica e o Pi vendorizado; `apps/desktop/` tem o Electron/React/TypeScript, a Web local e as operações locais; `apps/screen-macos/` e `apps/screen-linux/` são os helpers de tela; `apps/mobile/` traz os clientes iOS e Android; `packaging/` reúne driver de computador, avisos de licença, ferramentas de atualização e backup; `docs/` é a documentação oficial; `enterprise/` define a licença (Elastic License 2.0) dos futuros recursos de organização, que ainda não existem ali (o código próprio fora dela é Apache-2.0; o código de terceiros e a arte seguem as próprias regras, ver `LICENSING.md`), e o Hub compila e roda sem ela. Não vivem aqui nuvem e relay hospedados, segredos de serviço nem contas pré-configuradas. Por padrão o app do Mac é só cliente do Hub: `forkFeatures.localHost` está desligado e o serviço do host não é criado. A chave de build `macLocalHub`, com a escolha "Neste Mac" do usuário, é o único caminho que faz o app instalar e iniciar um Hub local, e só no macOS.

## Caminhos de execução

O cliente fala com a API do Hub em loopback HTTP com eventos SSE; no desktop, o caminho passa por um túnel SSH até o Hub remoto, e a Web local usa o mesmo tipo de fronteira. O aparelho pareado usa canal criptografado de ponta a ponta; o Hub usa ACP sobre stdio para os agentes, grava no SQLite local e sela alertas para notificações. No fork não há serviço de nuvem no repositório: o que existe é o Hub instalado pelo operador, com o qual o app se conecta. O Motor Mexerica é experimental e desligado por padrão; a disponibilidade dos demais motores depende da plataforma e da configuração.

## Fluxo de um turno

Uma intenção do cliente chega à API local com chamador autenticado; despacho e conferência de chamador são compartilhados entre API e canal remoto. `hub.rs` coordena atores e publicação de eventos, enquanto `store/` persiste cada mutação com uma revisão global: o cliente faz catch-up por `rev` e segue os eventos, com `clientNonce` identificando reenvios. Cada bot tem seus turnos serializados e um ator que dona o processo ACP; o chat usa a sessão principal, cada canal de grupo responde em sessão própria e cada rotina tem sessão própria. Ferramentas pedidas pelo agente são executadas pelo Hub, com permissões e aprovações dele. A resposta volta como entradas no banco e evento para os clientes.

## Versões e estado real

Compatibilidade cliente/Hub usa versões mínimas mútuas (`minApp`/`minHost`), distintas da versão do protocolo de canal e da configuração de contas. A cópia ainda não tem versão publicada nem instalador público, e nenhuma conta vem pré-configurada. Fluxos locais de build e instalação não validam instaladores de distribuição nem conversa com conta real: use apenas dados fictícios.

## Onde está cada documentação

O `AGENTS.md` do repositório lista as pastas e aponta `openwiki/` como a memória técnica dos agentes e `docs/` como a documentação oficial. Leia o `AGENTS.md` primeiro pelas regras; use esta wiki para saber como o sistema funciona e onde mudar, e confira no código antes de afirmar.

## Lacunas

- O serviço de conta, a nuvem e o relay hospedados não estão neste repositório: apenas o Hub local e os clientes aqui presentes podem ser verificados por código.
- A regra de que uma conta tem um único Hub, e como os computadores se ligam a ele, não é provada por este código. A documentação de arquitetura descreve o desenho upstream, mas o fork não contém esses serviços.
- A disponibilidade real de motores em cada plataforma depende do que estiver instalado e testado na versão; não há aqui uma matriz verificável para todas elas.
