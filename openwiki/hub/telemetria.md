---
type: system
title: Telemetria
description: O que o Hub envia ao PostHog em cada modo, o esquema fechado dos eventos, os erros só por categoria e a atividade por conta.
tags: [telemetria, posthog, privacidade, erros]
---

# Telemetria

A regra da telemetria fica no Hub; o app de desktop só leva os eventos e o interruptor. Sem conta ligada ao Hub, `capture` não enfileira nada, nem erro nem atividade. Com conta, o evento sai identificado só pelo hash do id da conta.

## Modos

No modo mínimo saem só os erros (`$exception`, `call_failed`, `voice_call_failed`) e `user_active`; os demais eventos exigem o modo completo. A decisão é um `match` sem braço genérico, então um evento novo obriga a escolher o modo.

## Erros

Um `$exception` é refeito só com categorias de listas fechadas: o tipo (os tipos padrão do JavaScript e os da plataforma, senão `Other`), o mecanismo e o motivo do Electron. Nome de arquivo, de função ou de classe, a mensagem e a pilha não saem em nenhum modo.

## Atividade

O último uso (mensagem enviada ou turno terminado) é guardado por conta, com o hash da conta na chave. O `active` de `user_active` é calculado pelo Hub para a conta ligada naquela hora, então o uso de uma conta não marca outra como ativa e o valor mandado pelo chamador é ignorado.

## Lacunas

- O que o usuário vê e como desliga está em `docs/usuarios/telemetria.mdx`; esta página cobre só a regra no Hub.
