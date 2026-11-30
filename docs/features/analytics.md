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
- **Sempre:** as chaves de `NUNCA` saem de qualquer nível do
  evento; `$ip` vai como `0.0.0.0` e `$geoip_disable` ligado. A mensagem de um erro do app só
  passa se for um motivo curto do Electron.

O desktop leva `track` e `reportError` ao Hub (`AnalyticsQueue` e
`main/error-reports.ts`), sem SDK nem token próprio. iOS e site não enviam. No Android, o envio
exige ativação nas configurações e uma chave fornecida pelo build.

O [catálogo herdado](../reference/analytics-events.md) descreve os nomes originais; a Mexerica só
envia os que `permitido` libera.
