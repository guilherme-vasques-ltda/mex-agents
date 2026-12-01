# Planos de código pelo OpenCode (chave colada)

Um plano de código liga um modelo do OpenCode, que o Hub já conhece como motor de bot, com a chave que a pessoa cola.
Cada plano é um item do catálogo em `host/src/fork/planos_codigo/mod.rs`, e o método `planosCodigo` devolve os que este
Hub oferece. A tela «Adicionar conexão» do app não lê esse método: o grupo «Planos» dela lista os motores, e só as quatro
chaves de API (OpenAI, Anthropic, Google e OpenRouter) aparecem no app, no grupo «Chaves de API» (veja abaixo). Os
demais planos são configurados pelos métodos do Hub.

## Planos

| Plano | Provedor no OpenCode | Variável da chave | Lista de modelos |
|---|---|---|---|
| OpenCode Go | `opencode-go` | `OPENCODE_API_KEY` | `GET https://opencode.ai/inference/go/v1/models` com a chave |
| Kimi Code | `kimi-code-plan-global` | `KIMI_API_KEY` | nenhuma: lista curta da documentação, estado `acesso_nao_confirmado` |
| GLM Coding Plan | `zai-coding-plan` | `ZHIPU_API_KEY` | nenhuma: lista curta da documentação (GLM-5.3, GLM-5.3-Flash), estado `acesso_nao_confirmado` |
| OpenAI (chave de API) | `openai` | `OPENAI_API_KEY` | `GET https://api.openai.com/v1/models` com a chave |
| Anthropic (chave de API) | `anthropic` | `ANTHROPIC_API_KEY` | `GET https://api.anthropic.com/v1/models?limit=1000` com a chave |
| Google (chave de API) | `google` | `GOOGLE_GENERATIVE_AI_API_KEY` | `GET https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000` com a chave |
| OpenRouter (chave de API) | `openrouter` | `OPENROUTER_API_KEY` | `GET https://openrouter.ai/api/v1/models/user?limit=500` com a chave (a lista do usuário, que exige a chave) |
| Maritaca AI | `maritaca` | `MARITACA_API_KEY` | `GET https://chat.maritaca.ai/api/models` com a chave |

O OpenCode Go é feito para o OpenCode e outros agentes de código, para uso próprio da conta. O uso além do limite do plano
pode consumir o saldo da conta no OpenCode: o item traz o aviso `saldo_extra` para a tela mostrar.

O Kimi Code usa o endereço do exterior (`https://api.kimi.ai/coding/v1`), que o OpenCode já conhece. O fornecedor não
documenta uma lista de modelos para a chave, então o teste não faz chamada: a chave é guardada pelo formato e só a
primeira conversa confirma o acesso. O repasse encaminha ao Kimi só `chat/completions`, que é o que o OpenCode usa nesse
provedor. O endereço da China (`kimi-code-plan-cn`) não faz parte deste plano.

**Só em conversa.** O Kimi Code vale apenas para uso interativo da própria pessoa: rotinas, acordar de tarefa agendada,
avisos de comentário, pedidos de outros bots, canais e qualquer entrada que o Hub não tenha recebido de um chamador
local ou de um dispositivo pareado não recebem essa chave. O Hub recusa o turno antes de ler o cofre ou abrir o OpenCode
(`plano_so_conversa`), no ponto por onde todo turno de bot começa (`ensure_session`), com teste; a recusa não encerra
a sessão viva do dono. A regra fecha por padrão. O item traz `soConversa: true` e o aviso `so_conversa` para a tela.

**Compactação.** A compactação pedida pelo dono pela API de contexto, ou a que o Hub enfileira ao fim de um turno que
era a palavra dele, continua a conversa. A compactação feita com o dono ausente, ou enfileirada ao fim de um turno
automático (rotina, pedido, canal), é automática e não recebe a chave: o ator registra a origem do último turno que não
era compactação para decidir.

**Limite real.** O Hub distingue os turnos que ele mesmo cria dos que chegam pelo método `send`, e só estes podem ser
conversa (com as compactações da seção anterior, que seguem a origem do turno que as motivou): tarefas e avisos chegam
carimbados com `contentOrigin.hubOrigin`; rotina, delegação, canal e compactação automática são reconhecidos pelo
estado do turno, pelo autor da entrada ou pela falta de ingresso. Mas um chamador local ou um dispositivo
pareado com o token é aceito como o dono: o relatório de origem que o app envia é declarado pelo cliente e não vale como
prova. Um processo com o token local, ou um dispositivo pareado com escopo Controle, pode enviar uma mensagem que
conta como conversa e aciona o plano; não há prova da presença do dono. A regra impede o uso automático do Hub com a
chave; não impede quem já controla o Hub do dono.

**GLM Coding Plan: desligado.** O plano só vale nas ferramentas da lista oficial do fornecedor. O OpenCode está nela, mas
o Mexerica conduzindo o OpenCode não está escrito. Por isso o plano nasce desligado (`sob_consulta`): não aparece em
`planosCodigo`, `planoCodigoSalvar` e `planoCodigoTestar` respondem `plano_desligado`, o modelo `zai-coding-plan/...` não abre o
OpenCode, e os modelos não entram na escolha. Ligar o plano é uma decisão registrada no próprio Hub depois da resposta do
fornecedor (não há método para isso): enquanto ela não vem, a conexão não é oferecida a ninguém. O provedor
`zai-coding-plan` é o do plano de código; a chave de pagamento por uso (`zai`) é outra conexão e não faz parte deste plano.
Quando ligado, o repasse encaminha ao plano só `chat/completions` (`https://api.z.ai/api/coding/paas/v4`).

**Chaves de API da OpenAI, Anthropic, Google e OpenRouter.** Cada item traz o aviso `cobranca_por_uso`. Sem chave
guardada, o Hub não monta o perfil do plano e o modelo do fornecedor segue o caminho de sempre do OpenCode. Com chave
guardada, só vale o perfil isolado do plano, e qualquer falha nega a abertura. Isso vale para bots sem conta de motor
selecionada: com uma conta selecionada (`engine_account_id`), a abertura da sessão não consulta o plano. Cada fornecedor
recebe a chave no cabeçalho que espera: `Authorization: Bearer` (OpenAI, OpenRouter), `x-api-key` (Anthropic) ou
`x-goog-api-key` (Google), tanto no teste quanto no repasse. O repasse encaminha só `responses` e `chat/completions`
(OpenAI), `messages` (Anthropic), `models/*:generateContent` e `models/*:streamGenerateContent` (Google) e
`chat/completions` (OpenRouter).

No macOS, e no Linux com o Motor Mexerica desligado, os métodos de chave do app (`motorChaves`, `motorChaveTestar`,
`motorChaveSalvar`, `motorChaveRemover`) passam para estes quatro planos: a tela de chaves de API continua a mesma, mas
a chave vai para o plano do OpenCode do fornecedor, nunca para o Motor. Só esses quatro fornecedores são aceitos
(`fornecedor_invalido` para os outros). A tela ainda mostra a seção de endereço próprio, mas `motorChaves` devolve a
lista de endereços vazia e qualquer outro método de chave, inclusive salvar um endereço próprio, responde
`motor_desligado`. No Windows não há esse desvio: os métodos de chave respondem `motor_desligado`. O grupo «Chaves de
API» em «Adicionar conexão» aparece só no Hub deste computador, fora da edição Open, quando o Hub declara o Motor
Mexerica ou o OpenCode entre os motores.

**Maritaca AI.** O item traz o aviso `cobranca_por_uso`. O plano é marcado como personalizado (`personalizado`): o
perfil isolado declara o provedor `maritaca` como compatível com a OpenAI (`@ai-sdk/openai-compatible`), com os modelos
da última lista conferida pelo teste. A chave segue só pelo repasse, que encaminha apenas `chat/completions`
(`https://chat.maritaca.ai/api`). O endereço é fixo no catálogo e nunca vem do app. O OpenCode expande `{env:...}` e
`{file:...}` no texto da configuração, então um modelo cujo id tenha `{` ou `}` fica fora do perfil, e um nome com
`{` ou `}` é trocado pelo id.

## Métodos (só deste computador)

- `planosCodigo`: a lista de planos, com `configurada`, `programaInstalado`, os modelos do último teste e `avisos`.
- `planoCodigoTestar { plano, chave? }`: lê a lista de modelos. Não abre conversa e não gera custo.
- `planoCodigoSalvar { plano, chave }`: testa e só então grava a chave no cofre.
- `planoCodigoRemover { plano }`: apaga a chave, a lista de modelos e o perfil do plano.

O resultado do teste é `{ok: true, estado: "modelos_no_catalogo" | "acesso_nao_confirmado", modelos}` ou `{ok: false, erro, estado}`. `erro` usa os
mesmos códigos do teste das chaves de API (`chave_invalida`, `sem_permissao`, `limite`, `fornecedor_falhou`,
`sem_resposta`, `resposta_invalida`, `sem_chave`), escolhidos só pelo status HTTP: o corpo de um erro nunca é lido, porque o
fornecedor pode repetir a chave nele. `estado` é `recusada` (o fornecedor disse que a chave não vale) ou
`nao_verificado` (falha que não diz nada sobre a chave). Com `modelos_no_catalogo`, a lista de modelos prova que o
fornecedor respondeu à chave, não que há saldo ou permissão de conversar com cada modelo; com `acesso_nao_confirmado` a
lista é a da documentação e nada foi confirmado.

## Onde a chave vive

- A chave fica cifrada no cofre do Hub, no slot `plano-codigo/<plano>`. O Hub não a devolve ao app, nem a registra, nem a
  põe em mensagem de erro. O endereço do teste é fixo no catálogo (https, do fornecedor) e o pedido não aceita endereço; o
  redirecionamento não é seguido. Uma resposta de sucesso que repete a chave é recusada, não é devolvida nem guardada.
- O OpenCode não recebe a chave. O Hub mantém um repasse local (`host/src/fork/planos_codigo/repasse.rs`): um servidor
  só em loopback, em porta efêmera. A cada sessão o Hub cria um código aleatório (`mxs_…`) e o entrega ao OpenCode na
  variável do plano (`OPENCODE_API_KEY`, `KIMI_API_KEY`), junto com o endereço do repasse no lugar do endereço do fornecedor (`OPENCODE_CONFIG_CONTENT`).
  O repasse confere o código, troca-o pela chave guardada e encaminha o pedido ao endereço fixo do plano.
- O repasse só aceita o método e os caminhos que o fornecedor usa (uma tabela fixa por plano), nunca segue
  redirecionamento, limita tamanho e tempo de cada pedido (a vaga do teto de pedidos só volta no fim da resposta) e não
  responde a `OPTIONS`. Só atende `Host` igual a `127.0.0.1:<porta da sessão>` e recusa pedido com `Origin`: uma página
  da web ou um nome apontado para o loopback não chega ao código. Cabeçalhos e streaming passam sem alteração.
- O repasse recusa resposta que contenha a chave no corpo, nos cabeçalhos ou nos campos que «Testar acesso» guarda,
  inclusive partida entre dois pedaços, com escapes de JSON (`\uXXXX`, misturados ou não) ou em base64 (alfabeto padrão
  e de URL). Limite: uma chave partida em eventos separados do fluxo (o cliente junta os pedaços) ou escrita em outra
  codificação (hexadecimal, rot13, invertida) não é reconhecida; isto fecha o eco acidental e o disfarce comum, não um
  fornecedor que queira vazar a chave.
- Por isso a chave não está no ambiente do OpenCode, nem no de um servidor MCP filho, nem no de um comando de shell:
  eles só enxergam o código de sessão. Conferido com o OpenCode 1.19.6 de verdade e um fornecedor de mentira
  (`repasse_tests.rs`, teste marcado `ignored` porque precisa do programa instalado:
  `cargo test -- --ignored opencode_de_verdade`): as sondas leem só `OPENCODE_API_KEY` e contam as linhas do ambiente
  que contêm a chave (zero). A sonda do próprio processo do OpenCode lê `/proc` e só roda em Linux; nos outros sistemas
  a prova cobre o shell e o MCP filho. Outras versões precisam ser reconferidas.
- O código de sessão é mascarado (`mxs_[oculto]`) onde texto do motor sai do processo do Hub: cada texto e cada nome
  de campo do JSON já interpretado (escapes desfeitos, mensagens de erro inclusive), a linha de saída que não é JSON
  (só para o log de debug) e o texto de um segmento de conversa montado de
  vários pedaços (o fim que ainda pode ser o começo de um código fica retido até o próximo pedaço) e a saída de
  ferramentas. Limite: um código que o motor escreva de outro jeito que não o literal (por exemplo em base64) não é
  reconhecido; ele vale só enquanto o processo dura.
- Os planos de código só funcionam em Linux e macOS nesta versão: no Windows o salvamento e a abertura recusam com
  mensagem própria.
- O OpenCode do plano roda num perfil próprio (`engine_setup_root/planos/<plano>/home`: casa, configuração, dados,
  estado e cache só do plano), com a configuração de projeto desligada (`OPENCODE_DISABLE_PROJECT_CONFIG`). Um bot com
  comando próprio de execução não recebe o ambiente do plano: o lançamento falha. Sem chave, fora do Space pessoal ou
  no executor isolado, também falha: o Hub nunca cai no ambiente do dono.
- Trocar ou remover a chave de um plano é RECUSADO enquanto o plano tiver qualquer conversa viva ou abertura em
  curso («plano_em_uso: encerre as conversas deste plano e tente de novo»). A recusa é a confirmação: ela só aparece
  quando há gente usando o plano, e nada é encerrado por trás de quem pediu a troca. Chave, lista de modelos e perfil
  ficam intactos; quem encerrar as conversas (ou esperar a abertura em curso se resolver) troca na chamada seguinte.
- Abrir sessão nova durante a troca em andamento também é recusado («plano_em_troca»). A revisão do plano e a chave
  saem do mesmo retrato, lido sob a mesma trava que confere a troca: não existe intervalo em que uma abertura combine a
  revisão nova com a chave velha.
- O plano só é dado como livre quando a saída do processo do OpenCode é observada por quem é dono dele: a sessão do
  repasse é entregue ao processo e solta no fim do encerramento (`Acp::kill`, `kill_and_wait` ou a queda do processo),
  não antes. Sem guardar PID: a concessão viaja junto do processo, e a troca ou remoção nunca apaga nem reabre o perfil
  com o OpenCode antigo ainda rodando.
- O código de sessão morre com a sessão: quando a concessão sai de escopo (o processo do OpenCode sai), o código é
  revogado e os pedidos em andamento são cortados, também a leitura do corpo — e a revogação nunca se perde, fica
  marcada para quem chegar depois.
- O código vive no ambiente do processo, então vive com ele: quando a última conversa do processo fecha, o processo é
  encerrado (a próxima conversa abre outro, com outro código). Uma exceção: um processo mantido vivo por um comando de
  fundo da própria ferramenta (um servidor de desenvolvimento, por exemplo) segue até esse comando acabar.
- Limites: uma ferramenta que consiga roubar o código de sessão pode usar o plano enquanto o processo durar, só por
  este computador; o código não leva a chave. O repasse escuta em loopback numa porta TCP, que outros usuários do mesmo
  sistema conseguem alcançar, mas sem o código (que só está no ambiente do processo) não passam da porta. Um socket de
  domínio Unix, com a identidade do par, ficaria como passo seguinte.
- Os modelos do plano entram na escolha de modelo do OpenCode (`agentModels`), só no Space pessoal, e continuam
  disponíveis se o OpenCode não responde à descoberta dos próprios modelos.

## Mexerica Open

A versão Open recusa todos esses métodos (a lista fechada em `open_hub.rs`) e o cofre. Nada disso aparece nela.
