---
type: architecture
title: Persistência, revisão e migrações
description: O SQLite do Hub, a pasta de dados por ambiente, o esquema versionado e a revisão global que sincroniza clientes sem log de eventos separado.
tags: [persistencia, sqlite, revisao, migracao, sincronizacao]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T03:22:14.857Z
sources:
  - id: openwiki-source-25fb41fb7ddd9cc291d515cf
    resource: repo://host/src/api/events.rs
  - id: openwiki-source-ac945c331acf825d8dc475a5
    resource: repo://host/src/environment.rs
  - id: openwiki-source-d5bcd2872995d2e9803d205e
    resource: repo://host/src/fork/data_home.rs
  - id: openwiki-source-77ca331bf61e54164a6ce7cd
    resource: repo://host/src/service/mod.rs
  - id: openwiki-source-a5ed17d420cf8429d04a99b0
    resource: repo://host/src/store/entries.rs
  - id: openwiki-source-6ae55c16eed3e29df8c6f8ad
    resource: repo://host/src/store/mod.rs
  - id: openwiki-source-ffee7b19813270b262420686
    resource: repo://host/src/store/personal_database.rs
  - id: openwiki-source-beed7819eac5c449fd751a58
    resource: repo://host/src/store/schema.rs
  - id: openwiki-source-02a7a137a474ae1cdb1b47b1
    resource: repo://host/src/store/team.rs
generated: { by: "coding-agent", at: "2026-11-30T03:22:14.857Z" }
---

# Persistência, revisão e migrações

## Dono e forma

O Hub guarda estado, bots, conversas e dispositivos em um banco SQLite aberto na pasta de dados; `Store` concentra a conexão (num mutex observado) e as travas de equipe, conector e memória. As escritas sincronizadas de bots e entradas usam uma `rev` global monotônica na tabela `kv`: clientes sincronizam com `since: rev` e não precisam de log de eventos separado. As chamadas são síncronas; a única leitura em massa — o catch-up de um cliente novo — é limitada por bot, e a busca de histórico passa por `spawn_blocking`.

## Pasta de dados e ambientes

Main, Dev e Open têm pastas, portas, rótulos de serviço e cofre distintos (`.mexerica`, `.mexerica-dev`, `.mexerica-open`; 19422, 19423, 19524), e um ambiente nunca reusa recurso do outro. `MEXERICA_HOME` escolhe a pasta sem ler dados; `DONNABOT_HOME` e `CODYNC_HOME` são recusados. A abertura também rejeita pastas legadas ou do upstream mesmo por symlink, `..` ou outra grafia, e recusa as portas do Codync. É essa separação que impede uma instalação de reaproveitar acidentalmente o banco de outra.

## Esquema e migrações

`kv`, `bots` e `entries` são criados na abertura, com índices por `rev` e por bot; a versão fica em `kv.schema` (hoje 7). As migrações 3 a 7 trocam ingressos por chaves de dispositivo, integram threads aos chats, removem os divisores de sessão e tornam `clientNonce` único por conversa. A migração das threads dá `rev` novo às linhas que mudam de chat, preserva a revisão antiga em `contentRev` e não reenvia o rastro das rotinas; a de `clientNonce` conserva todas as linhas repetidas, guardando a chave antiga em `duplicateClientNonce`. Depois das migrações base rodam as de cada módulo — memória, computadores, guardas, sessões, Spaces, conectores e outras —, cada um responsável pelo próprio esquema. Pragmas: WAL e `secure_delete=ON` no legado; `synchronous=FULL` antes da primeira escrita no nascimento do banco, com verificação.

## Revisão global e sincronização

`next_rev` incrementa `rev` em `kv` na mesma transação da escrita, e bots e entradas recebem a revisão nova. `entries_since` devolve o que mudou depois de `since`; um cliente novo (`since == 0`) recebe só as entradas mais recentes por bot e pagina as antigas com `history`, com teto de 200 por bot no stream. `scoped_events_stream_at` monta o catch-up em ordem de `rev`, começa com `hello` trazendo a `rev` atual, host, Space e grupos, filtra por Space e audiência e segue com os eventos ao vivo; um evento perdido pede `resync`. Duplicatas são inofensivas porque o cliente faz upsert por id/rev. O vínculo interno do Composio não publica eventos nem incrementa a revisão global.

## Invariantes de escrita e integridade do arquivo

Leitura de estado durável distingue chave ausente de falha de leitura (`kv_read`). `kv_set_if_bot` grava só se o bot ainda existe, sob a mesma trava da exclusão, para um efeito atrasado não recriar dado de bot apagado. A identidade do arquivo do banco é capturada por dispositivo/inode e pelo handle efetivamente aberto (`SQLITE_FCNTL_HAS_MOVED`) e revalidada na ordem handle → stat → handle: uma troca de arquivo entre validação e leitura falha fechado. Um lock de host é mantido pelo daemon durante toda a vida dele; o sistema operacional libera o lock travado após uma queda.

## Lacunas

- Quantos Hubs uma conta tem e onde o serviço de conta registra isso vivem fora deste repositório. Aqui há apenas o banco local por pasta de dados e a identidade do computador; não há evidência no repo para afirmar como regra verificável "uma conta, um Hub".
