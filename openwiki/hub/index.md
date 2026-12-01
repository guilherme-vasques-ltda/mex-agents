# Arquivos

- [API local e autorização](api-local-e-autorizacao.md) - Rotas HTTP do Hub em loopback, token bearer do computador, tipos de chamador, tabela de acesso por método, SSE com catch-up e erros estáveis.
- [Hub: arquitetura e processo](arquitetura-e-processo.md) - Binário donnabot-host, subcomandos de serviço, Hub compartilhado, atores de bot, fan-out de eventos por revisão, desligamento com drenagem e modo Open.
- [Canal remoto, pareamento e dispositivos](canal-remoto-e-pareamento.md) - Identidade Ed25519/X25519 do Hub, handshake assinado, quadros ChaCha20-Poly1305, pareamento por código descartável, concessões e revogação de aparelhos.
- [Composio](composio.md) - Retirada da integração antiga, catálogo de nuvem desligado, serviços que o Composio substituiria e métodos de inscrição.
- [Contas de motor](contas-de-motor.md) - Registro das contas de Claude, Codex e Grok, leitura pelo app, sondagem nativa do Codex, cópia selada do login e escolha de motor por conversa.
- [Conectores, MCP e catálogo de skills](conectores-mcp-e-skills.md) - Servidores MCP e conectores com credenciais no cofre, escopo por bot e Space, skills de catálogo fixado com recibo de integridade e servidores internos do Hub.
- [Execução de conversas e turnos](execucao-de-conversas.md) - Um ator por bot, fila serial de turnos, sessões ACP retomáveis, lotes de mensagens, canais de grupo, cartões de permissão e resultados de rotina.
- [Mail Manager e anexos](mail-manager-e-anexos.md) - Permissões de e-mail por caixa, referências opacas e limpeza de anexos lidos com senha que nenhuma mensagem citou.
- [Memória dos bots](memoria.md) - Duas camadas de memória em SQLite, escopo por bot e Space, abertura com teto e ranking, checks e redação, notas longas, compactação e recibos.
- [Persistência, revisão e migrações](persistencia-e-revisao.md) - O SQLite do Hub, a pasta de dados por ambiente, o esquema versionado e a revisão global que sincroniza clientes sem log de eventos separado.
- [Modelos, roteamento e consumo](roteamento-e-consumo.md) - Escolha fixa de modelo no Hub, checkpoint de roteamento no despacho do turno, leitura local de uso e teto de gasto fail-closed antes do envio do prompt.
- [Rotinas, agenda e heartbeat](rotinas-e-heartbeat.md) - Criação e execução de rotinas no Hub, gatilhos e agendador, desfecho por report_routine_result, entrega de webhook e checagem silenciosa de heartbeat.
- [Sessões por bot](sessoes-por-bot.md) - Catálogo de sessões, sessão principal, título e admissão do turno na transação do permit.
- [Telemetria](telemetria.md) - O que o Hub envia ao PostHog em cada modo, erros só por categoria e atividade por conta.
