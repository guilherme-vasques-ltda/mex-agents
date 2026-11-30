---
type: architecture
title: "Hub: arquitetura e processo"
description: Binário donnabot-host, subcomandos de serviço, Hub compartilhado, atores de bot, fan-out de eventos por revisão, desligamento com drenagem e modo Open.
tags: [hub, processo, atores, eventos, shutdown, open]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T03:22:14.857Z
sources:
  - id: openwiki-source-08a0cf389d4badf962bd0ad9
    resource: repo://host/src/agent/bot/queue.rs
  - id: openwiki-source-25fb41fb7ddd9cc291d515cf
    resource: repo://host/src/api/events.rs
  - id: openwiki-source-3ace8995c6ab234d85720486
    resource: repo://host/src/hub.rs
  - id: openwiki-source-be5d4294418806f7688f2a0f
    resource: repo://host/src/main.rs
  - id: openwiki-source-d0b41db9ab7d48adc3b28780
    resource: repo://host/src/open_hub.rs
generated: { by: "coding-agent", at: "2026-11-30T03:22:14.857Z" }
---

# Hub: arquitetura e processo

`donnabot-host` é o processo que guarda o estado, roda os motores e serve os apps. Ele tem subcomandos de operação — `serve`, `install`, `uninstall`, `stop`, `update`, `status`, `doctor`, `reset-token`, `tui`, `mcp`, entre outros — e um caminho de instalação isolada (`personal-link`) que não abre o Hub normal.

## Partida

`serve` valida o bind e o escopo, exige porta e pasta de dados próprias, toma o `host.lock` antes de qualquer acesso a dados, confere coordenação de atualização interrompida e recusa iniciar quando a candidata não é compatível. O modo de desktop privado exige `ThisMacOnly`, sem Web local, e usa socket Unix; a Web local só é aceita sem esse modo.

Depois de validar a porta e a pasta de dados, `serve` decide a edição (`host/src/fork/edicao/`): sem a pasta `enterprise/` no build, sem chave, com chave inválida ou vencida, fica a edição aberta, sem gravar nem apagar nada. Hoje não há chave pública no código, então é sempre a aberta.

O banco é aberto, o token é gravado, a identidade é carregada e só então nasce o `Hub`. O Hub chama `start()`, que classifica trabalho gravado antes do roteamento, reinicia bindings, garante o Pessoal, migra dados antigos, recupera trabalho interrompido e sobe rotinas, tarefas, analytics, WhatsApp e um ator por bot não apagado. Em seguida o servidor HTTP e o socket do desktop começam a atender.

## Hub compartilhado

`Hub` reúne store, identidade, token, portas, broadcast de eventos, atores de bot, runtime, uso, tela, termos de instalação, conexões remotas, cofre e estado de pareamento. O `Runtime` de cada bot guarda status, atividade, turno, sessão, fila inicial, perguntas pendentes e respostas recentes; `busy()` olha os status `Working`/`NeedsInput` e os terminais.

Os atores vivem em `bots: Mutex<HashMap<String, BotHandle>>`; cada `BotHandle` tem um canal de comandos e a tarefa Tokio. Encerrar o canal faz o ator sair do laço. O Hub nunca cria ator no modo Open.

## Eventos

A publicação usa `broadcast` de 1024 mensagens. `emit_lock` é mantido durante "mutar o store + publicar", para os eventos saírem na ordem de revisão. Entradas e bots publicam `{"type":"entry"|"bot","rev":...,...}`; quem abre SSE depois recebe `hello`, catch-up por revisão e depois o ao vivo. Se o leitor atrasar, o stream emite `resync` em vez de fingir continuidade.

## Desligamento

Ctrl-C, SIGTERM, EOF do socket privado ou fim do servidor levam ao `hub.shutdown()`. Ele revoga todas as credenciais da Ponte, para rotinas e memória, desliga WhatsApp, drena os atores enviando `Cmd::Shutdown` e espera até 5 s — depois continua esperando, sem cancelar turnos. O ator grava texto e ferramentas já recebidos, deixa pedidos do motor sem resposta e encerra o processo do agente. O Hub marca trabalho aberto como interrompido, espera as tarefas de memória (10 s de aviso, sem cancelar escritas), fecha a barreira de escrita e libera o keep-awake. Só então o processo sai.

## Modo Open

`mexerica-open-hub serve` exige porta fixa em loopback, layout de perfil próprio e `PATH` fixo; recusa variáveis de dados. Ele abre um store separado, marca os dados como Open, sobe o Hub e atende a API só pelo socket Unix, deixando o TCP sem rotas. A lista fechada `open_allows` recusa métodos fora das telas e ações permitidas, inclusive conexões de IA e MCP por comando local.
