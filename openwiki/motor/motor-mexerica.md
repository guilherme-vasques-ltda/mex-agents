---
type: architecture
title: Motor Mexerica
description: Processo Node experimental baseado no Pi vendorizado que roda o laço do agente, fala JSONL com o Hub, pede ferramentas ao Hub e guarda a conversa em memória com limites e redação.
tags: [motor, pi, jsonl, ferramentas, retentativa]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T03:22:14.857Z
sources:
  - id: openwiki-source-f2b6aa66a17a7673b00dddd6
    resource: repo://docs/features/motor-mexerica.md
  - id: openwiki-source-488fb79bf3b7a5b941e06440
    resource: repo://motor/mexerica/rpc.ts
  - id: openwiki-source-aa3aba9136d2aedd4f755e89
    resource: repo://motor/mexerica/src/hub-tools.ts
  - id: openwiki-source-df7ac782240d396328469a5f
    resource: repo://motor/mexerica/src/limits.ts
  - id: openwiki-source-4d7d83bf23f21ef07d055634
    resource: repo://motor/mexerica/src/providers.ts
  - id: openwiki-source-871d537bea30005a0e91c4da
    resource: repo://motor/mexerica/src/retentativa.ts
generated: { by: "coding-agent", at: "2026-11-30T03:22:14.857Z" }
---

# Motor Mexerica

## O que é e onde roda

O Motor Mexerica é um processo Node separado que roda o laço de agente do Pi e conversa com o Hub por JSONL em stdin/stdout. É experimental e desligado: só entra no registro de motores quando o Hub sobe com `MEXERICA_MOTOR=1`, e no macOS o Hub recusa a abertura com `motor_macos_indisponivel` antes de abrir o processo ou seus servidores MCP. Um processo atende uma conversa; ele é descartável — cancelar o turno, trocar de provedor ou modelo, ou uma queda encerra o processo — e a conversa volta para um processo novo por `restore_history`.

## Fronteira com o Hub

Skills, memória e prompt vêm do harness do Hub por `set_system_prompt`, nunca de pastas nativas. As ferramentas também: o Hub declara a lista com `set_tools`, e o modelo só emite `tool_request` e espera o `tool_result`; o motor não executa nada, não abre processo, socket ou URL de MCP e não lê configuração nativa do Pi. A lista é validada por inteiro (falha fechado): nomes únicos, descrição e esquema dentro de limites, origem `hub` ou `connector`. A saída de uma ferramenta é truncada, e um resultado desconhecido ou repetido é recusado. A credencial chega só pelo canal do cofre (fd 3, `credential.read`/`credential.modify`), com `AuthContext` vazio e ambiente higienizado pelo Hub; chaves são mascaradas em eventos, e o stderr diagnóstico é omitido.

## Fornecedores

Os provedores são registrados por chave de API — Anthropic, OpenAI, Google, xAI e OpenRouter — com a chave vinda apenas do cofre, e nenhum modelo é fixo no processo: a lista vem do fornecedor e o modelo escolhido é montado a partir dela. Um provedor `faux` existe só para testes locais do Hub, sem credencial e sem rede. Pedidos usam um `fetch` único, sem redirecionamento, com prazo de silêncio; o endereço próprio de cada conversa só é conectado pelo portão de destino.

## Conversa guardada

O Hub guarda uma cópia em memória — nunca em disco nem em log — com texto de usuário, assistente, resultados e chamadas de ferramenta (id, nome, argumentos) e o mínimo necessário ao provedor; pensamento, detalhes, erros e imagens ficam fora. Tudo passa pela redação do Guard antes de ser guardado, inclusive argumentos de ferramenta, e a redação é de melhor esforço. A cópia é identificada por bot e identidade da conversa (Space, conta, revisão), tem teto de 64 conversas e 12 horas sem atividade, com limpeza a cada 10 minutos. A credencial do processo fica presa à geração lida do cofre no início do turno: se mudar, a leitura é falha fechado e a cópia sem proteção é descartada. Um resultado de ferramenta só é guardado para uma chamada aberta da última mensagem do assistente; uma volta interrompida ganha resultado de erro explícito dizendo que a ação pode ter sido executada.

Todos os tetos usam a mesma unidade: bytes UTF-8 do JSON na forma em que cruza a fronteira Hub–motor — 256 KiB por mensagem, 2 MiB pelo array e 2000 mensagens. Os limites valem na coleta do turno, na cópia e no processo vivo, inclusive no meio de um turno grande; uma chamada de ferramenta e seus resultados saem sempre juntos. Estourando, vai a volta mais antiga inteira.

## Nova tentativa e cache

O pedido só é repetido se o fornecedor o recusou antes de qualquer processamento ou stream, na mesma conta e rota: 408, 409 e 429, até duas repetições, com espera pedida limitada a 30 s e orçamento total de 60 s por turno. 400 (inclusive estouro de contexto), 401, 403, 404, 413, 422, qualquer 5xx e erro sem status nunca repetem, porque resposta parcial ou conexão caída não prova recusa. Cancelar durante a espera encerra sem chamada nova. A identidade de cache é um valor aleatório do Hub por conversa, conta e fornecedor, enviada ao provedor como identidade de sessão; trocar conta ou fornecedor cria outro valor. Nenhum modelo usa threads no servidor do fornecedor.

## Lacunas

- Restaurar a conversa não reexecuta ferramentas, mas também não garante que uma ação externa aconteça uma vez só: o modelo pode pedir de novo com nova decisão de permissão. Confira o estado do serviço antes de repetir.
- A redação da cópia é de melhor esforço: uma credencial composta só de dígitos e serializada como número pode passar sem ser detectada.
- A evidência de build para Windows prova que as referências compilam com o compilador C do Zig, não link, instalador nem execução real; o módulo de histórico só existe em Unix.
