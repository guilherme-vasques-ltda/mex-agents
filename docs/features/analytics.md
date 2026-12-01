# Telemetria na Mexerica

O Hub é o único que envia telemetria. A regra fica em `host/src/analytics/fork_telemetria.rs` e
o que ela coleta, em linguagem de usuário, em [Telemetria](../usuarios/telemetria.mdx).

- **Destino:** só existe com `POSTHOG_PROJECT_TOKEN` no ambiente do Hub ou no build
  (`option_env!`); `POSTHOG_HOST` é opcional e precisa ser `https`. Sem token, `capture` e
  `start` não fazem nada.
- **Conta:** sem `owner` no estado de nuvem (dono local), `capture` não enfileira nada e
  `flush` descarta a fila. O `distinct_id` é o hash do id da conta.
- **Modos:** `setAnalytics` grava `telemetria_completa` (`1` ou `0`); ausente vale completa.
  `permitido` decide evento a evento, num `match` sem braço genérico.
- **Mínima:** `$exception`, `call_failed`, `voice_call_failed` e `user_active`, cada um só com
  as próprias chaves e sem perfil de pessoa.
- **Sempre:** `fork_esquema::projetar` refaz cada evento com a lista fechada de chaves e
  formatos do evento e do modo, na captura e de novo antes do envio; `$ip` vai como `0.0.0.0`
  e `$geoip_disable` ligado. Um `$exception` leva só o tipo (de `TIPOS`, senão `Other`), o
  mecanismo e o motivo do Electron; sem pilha, arquivo, função ou mensagem.
- **Atividade:** o último uso fica por conta (`telemetria_ultimo_uso:<hash>`), e `capture`
  calcula o `active` de `user_active` para a conta ligada naquela hora.

O desktop leva `track` e `reportError` ao Hub (`AnalyticsQueue` e
`main/error-reports.ts`), sem SDK nem token próprio. iOS, Android e site não enviam nada por conta
própria.

O [catálogo herdado](../reference/analytics-events.md) descreve os nomes originais; a Mexerica só
envia os que `permitido` libera.
