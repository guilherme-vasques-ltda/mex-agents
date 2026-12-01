---
type: architecture
title: Modelos, roteamento e consumo
description: Escolha fixa de modelo no Hub, checkpoint de roteamento no despacho do turno, leitura local de uso e teto de gasto fail-closed antes do envio do prompt.
tags: [modelos, roteamento, uso, custo, teto]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T03:22:14.857Z
sources:
  - id: openwiki-source-0d7279ac701540f9e87cf954
    resource: repo://docs/features/roteamento-de-modelos.md
  - id: openwiki-source-f7c657d89c21c93b16a27e12
    resource: repo://host/src/fork/custo/ledger.rs
  - id: openwiki-source-7cdabc25933d89f2991bb406
    resource: repo://host/src/fork/modelos_funcao/config.rs
  - id: openwiki-source-4df33fa0458f046bb16acc8a
    resource: repo://host/src/fork/modelos_funcao/mod.rs
  - id: openwiki-source-d4104cb07ea41d7505a76281
    resource: repo://host/src/fork/modelos_funcao/resolver.rs
  - id: openwiki-source-a5a3c34aa758d50b1c1dd3d3
    resource: repo://host/src/fork/roteamento/admission.rs
  - id: openwiki-source-6d81c0044e93785ffc915102
    resource: repo://host/src/fork/roteamento/mod.rs
  - id: openwiki-source-4f14f86f7bfe4997da165c26
    resource: repo://host/src/fork/roteamento/receipt.rs
  - id: openwiki-source-bab67173ddfec74f2d57de75
    resource: repo://host/src/fork/teto/mod.rs
  - id: openwiki-source-41c1223f9ae290fcb8d4ab1c
    resource: repo://host/src/usage.rs
generated: { by: "coding-agent", at: "2026-11-30T03:22:14.857Z" }
---

# Modelos, roteamento e consumo

Quando o bot fixa uma conta de motor, ela é lida do registro descrito em [Contas de motor](contas-de-motor.md). Sem conta fixada, uma sessão extra de bot do Pessoal escolhe uma conta do registro na edição Open; fora dela, um bot Codex do Pessoal fixa o login do Codex deste computador, se ele estiver conectado e a cópia selada se aplicar a ele.

## Escolha fixa e resolução local

A configuração de funções fica em `kv` (`fork.function-models.v1`) como um documento versionado: esquema fixo, revisão, autor da alteração e uma seleção por função. A leitura é estrita — campos desconhecidos, ids de conta ou modelo inválidos, revisão zero e funções faltando recusam o documento e preservam a seleção. A seleção fixa é conta, motor, modelo e opções; bot novo nasce com ela e sem reservas. A resolução local considera uma conta utilizável só se estiver conectada, com assinatura comprovada e sem API paga; a escolha automática pode trocar uma conta pedida inválida por outra no Space Pessoal, mas fora dele só a conta pedida vale. Os motivos de indisponibilidade são explícitos (conta ausente, desconectada, assinatura não comprovada, cota desconhecida, modelo incompatível), e a evidência de cota e capacidades vem do adaptador/Hub, nunca de payload da API ou do modelo. A tela mostra só a escolha fixa já funcional: escolha automática, reservas e guias aparecem sem controle. No Hub, as seleções de modelo por função já têm consumidores de fundo — consolidação de memória e nome de bot —, que resolvem conta e modelo a partir do documento salvo.

## Roteamento no despacho

O gravador de roteamento não decide nem autoriza: o consumidor é a admissão de Sessões, no encaixe do despacho. No `queued` → `sent`, na mesma transação do permit, o checkpoint é gravado em `donna_routing_checkpoints` com bot, Space, chat, sessão, token de execução e a combinação efetiva — seleção pedida e admitida, quem decidiu, motivo e os fatos que ficaram sem atestação. A gravação valida o documento com codec rígido, exige transação e é pré-imagem: não prova o que aconteceu depois. A leitura falha fechado — ausência, documento corrompido, chave divergente ou erro de banco não autorizam executar, repetir turno nem decidir de novo. Cada turno fica classificado como `routed` ou `notRouted` no registro de admissão, com motivo `preRoteamento` ou seleção não atestada; turnos e esperas anteriores ao gravador são marcados na migração de boot e retomam como antes. O recibo público, restrito ao dono, projeta só a combinação escolhida e o motivo, sem token, vínculo, carimbo ou marcadores da origem.

## Uso e limites locais

O Hub lê o uso de assinatura localmente, sem login adicional: Claude por statusline e CLI, Codex pelo limite global do CLI. A leitura roda a cada cinco minutos, janelas de mesmo id são substituídas e o resultado vai aos apps num evento `usage`; uma janela a partir de 90% é considerada "perto do limite". A variante Open não faz essa consulta. O que não pôde ser lido permanece desconhecido — nunca é tratado como "sem limite" ou como prova de cota.

## Teto de gasto

O teto trava trabalho autônomo e, opcionalmente, conversas do dono antes do envio do prompt, em estado fail-closed: qualquer teto ativo que não possa ser conferido por inteiro bloqueia o escopo coberto. Configuração em `donna.spend-ceiling.v1`, geração do estado observado e avisos em `kv`, esperas duráveis em `donna_ceiling_holds` (uma linha por trabalho, com ordem de chegada) e liberações em `donna_ceiling_releases`, tabela append-only por gatilhos. O período é o mês civil UTC por padrão ou o dia civil no fuso IANA do dono. A decisão que trava um envio acontece dentro da transação do permit; um turno já permitido e em execução não é interrompido. O ledger `donna_turn_usage` guarda, por bot/conta/modelo/sessão, tokens, valor e moeda, com índice por mês, sem reescrever o passado.

## Lacunas

- A cota real do provedor e a filiação da conta a outro Space ou pagador não são provadas neste repositório: o cadastro comprova contas do dono localmente, e a leitura de uso depende do que o CLI/statusline informa.
- O recibo registra a combinação pedida e admitida no envio; este repositório não prova qual modelo o motor executou por dentro nem o consumo efetivo daquele turno além do que o ledger registra.
- Controles automáticos (Auto, reservas executáveis, guia, rodízio e escolha manual por conversa) são intenção de produto documentada, não comportamento executável verificado no código desta entrega.
