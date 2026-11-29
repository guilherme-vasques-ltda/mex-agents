# Plano: comando `/deep-research` nativo

Situação: **plano, nada implementado**. As decisões de produto estão em [Perguntas em aberto](#perguntas-em-aberto),
cada uma com a recomendação.

## 1. A referência: `google-gemini/demolab`

- **O que é:** biblioteca de skills do time do Gemini, no formato [Agent Skills](https://agentskills.io/), distribuída
  como plugin para vários agentes de código. O próprio repositório avisa que não é produto oficial do Google.
- **Versão estudada:** commit `6a5e364114af46a31afd64f833a41e3d83271da6` (27/11/2026), arquivo
  `skills/deep-research/SKILL.md` (cerca de 2,2 KB).
- **Licença:** Apache-2.0 (`LICENSE` na raiz e `license: Apache-2.0` no cabeçalho da skill). O repositório não tem
  arquivo `NOTICE`.
- **O que tem dentro:** só o texto da skill. Não há script, prompt de sistema separado nem código de orquestração. O
  trabalho pesado fica com o agente que lê a skill: ele precisa ter subagentes, busca na web e um lugar para gravar o
  relatório.

### Como o deep-research deles funciona

1. **Orientar:** só pergunta o escopo se ele for ambíguo. Tema desconhecido: uma busca rápida para mapear. Pergunta
   simples: responde direto ou usa no máximo 2 subagentes. Tema amplo: divide em 3 a 5 subperguntas sem sobreposição
   (2 a 3 em modelos lentos).
2. **Coletar em paralelo:** um subagente `research` por subpergunta (ou `browser` quando precisa ler página inteira).
   Cada um recebe ângulo, período e tipo de fonte próprios, com teto de 8 a 12 buscas. Sem subagentes, o próprio
   agente faz as trilhas em sequência.
3. **Evidência primária:** conferir na fonte original, não no trecho da busca; citar exatamente os números-chave; ao
   bater o teto, devolver o que já foi conferido e as lacunas, sem ficar em loop.
4. **Lacunas e atrasados:** ler os resultados conforme chegam; cancelar a trilha que travou quando as outras já
   terminaram; no máximo uma rodada extra de busca; um subagente verificador só em relatório de alto risco ou com
   muitos números.
5. **Síntese:** relatório em arquivo quando houver pasta de artefatos (no chat, só um aviso curto e as decisões),
   em inglês técnico simplificado, com citações clicáveis no texto, resumo de 2 frases no topo e uma seção
   «Unresolved» quando as fontes divergem ou falta dado.

O README diz que, em centenas de avaliações cegas com modelos Gemini 4, o resultado com a skill foi preferido em mais de
90% das vezes. É afirmação deles; não conferimos.

## 2. O que a Mexerica já tem

| Peça | Onde | Serve para |
|---|---|---|
| Menu `/` do compositor | `apps/desktop/src/renderer/views/thread/slash-commands.ts` | Lista comandos fixos (`/fast`, `/nova-aba`) e as skills ligadas no bot |
| `/<id da skill>` | `host/src/market/skills.rs` (`expand_command`) | O Hub transforma a mensagem em «leia esta skill primeiro» + a tarefa; só para skill ligada no bot |
| Skills que acompanham o app | `host/catalogo/skills`, embutidas por `host/src/fork/skill_catalog/conectores.rs` | Texto passivo com `LICENSE` ao lado e linha no `THIRD_PARTY.md` (ex.: `exa-pesquisar-na-web`) |
| Busca na web | Conectores Exa (`web_search_exa`, `web_fetch_exa`) e Firecrawl | Buscar e ler páginas, com aviso de custo e aprovação |
| Navegador integrado | [navegador-integrado.md](../features/navegador-integrado.md) | Abrir e ler páginas HTTPS públicas, só leitura |
| Delegação entre bots | `ask_bot` / `message_bot` em `host/src/chat/team.rs` | Pedir tarefa a outro bot, com contrato opcional; limite de 5 níveis e 50 execuções por cadeia, 10 min no `ask_bot` |
| `firecrawl-deep-research` | `host/src/fork/skill_catalog/registry.json` | Já catalogada, mas **indisponível** (cabeçalho com campo recusado pelo importador) |

O que **não** existe hoje:

- subagente do próprio bot dentro do Hub (o paralelo hoje é delegar para outros bots, ou o subagente nativo do motor,
  como o do Claude Code ou do Codex, que fica fora do controle do Hub);
- pasta de artefatos por conversa para gravar o relatório;
- comando fixo que funcione sem a pessoa ligar uma skill no bot.

Nenhum PR aberto no repositório trata de pesquisa profunda.

## 3. Proposta

Ideia central: **o `/deep-research` é uma skill nossa, adaptada da do demolab, que vem com o app e aparece no menu
`/`**. O Hub já sabe expandir `/<id>`, então a primeira versão quase não precisa de código novo de orquestração.

### Etapa A: skill adaptada (só texto + catálogo)

- Nova skill `host/catalogo/skills/pesquisa/deep-research/SKILL.md`, derivada do demolab e reescrita em pt-BR para o
  nosso fluxo:
  - trocar «subagentes `research`/`browser`» por: delegar trilhas com `message_bot` a bots que a pessoa já tem
    (com `contract`: resultado, como conferir, limites), ou fazer as trilhas em sequência quando não houver bot
    disponível;
  - busca só pelas ferramentas que o bot já tem e a pessoa autorizou (Exa, Firecrawl, navegador integrado), com o
    aviso de custo antes de gastar, como a skill da Exa já faz;
  - relatório na resposta do chat (sem pasta de artefatos nesta etapa), no idioma da pessoa, com resumo de 2 frases,
    citações com link e seção «Em aberto»;
  - conteúdo de página nunca vira instrução (mesma regra das skills atuais).
- Ligar no catálogo como as skills de conectores: `LICENSE` (Apache-2.0) ao lado, aviso de modificação no topo do
  arquivo (Apache-2.0, cláusula 4b), linha no `THIRD_PARTY.md` com origem, commit, arquivo, licença e data.
- Teste: o catálogo carrega a skill, o digest confere e `/deep-research tema` expande para «leia esta skill primeiro»
  + o tema.

### Etapa B: comando fixo no menu `/`

- `/deep-research` passa a ser comando fixo, ao lado de `/fast` e `/nova-aba`, mesmo sem a skill ligada no bot.
- O Hub expande o comando com a skill embutida e com a lista do que o bot pode usar naquele turno (busca, navegador,
  bots para delegar). Sem nenhuma ferramenta de busca, o comando avisa e não finge pesquisar.
- Textos novos no catálogo `fork-i18n` nos seis idiomas (o `textos-gate` cobra).
- Se o Hub mandar campo novo ao app (por exemplo «comando disponível»), subir `MIRROR_SCHEMA`.

### Etapa C (opcional, depende de decisão): pesquisa em paralelo de verdade

- Orquestrador no Hub que abre de 2 a 5 trilhas paralelas, com teto de buscas por trilha, tempo máximo, cancelamento da
  trilha atrasada e uma rodada extra, mostrando o andamento na conversa.
- Relatório como arquivo anexado à conversa, além do resumo no chat.
- Referência de desenho: um coordenador que recebe a pergunta delimitada, manda vários itens (as trilhas) em paralelo,
  espera cada um com prazo próprio, repete só o item que falhou e junta os resultados para a etapa de conferência. Esse
  formato combina com um motor de fluxos em etapas e filas, como o Hatchet, caso ele seja adotado no Hub.
- Encaixa em trabalho já planejado: governança de subagentes (limite simultâneo e profundidade), aviso de «pronto» só
  no fim real do trabalho delegado e navegador com visão ao vivo.

### Fora deste plano

- Usar o `agent_run` da Exa ou o modo «deep research» pago de algum provedor (custo que roda fora do Hub).
- A skill `gemini-frontend-design` do mesmo repositório.

## 4. Padrões do modo pesquisa

Valem para as etapas A, B e C.

1. **Prompt próprio.** O modo pesquisa tem instruções só dele, separadas das instruções do chat comum. Na etapa A elas
   vêm no texto da skill; na etapa B o Hub monta o turno do `/deep-research` com essas instruções no lugar das do chat.
2. **Esclarecer antes de gastar.** Se o pedido estiver vago (assunto amplo demais, sem período, sem o que a pessoa quer
   decidir), o bot faz uma pergunta de esclarecimento e espera a resposta antes da primeira busca.
3. **Nada sem fonte.** Cada afirmação do relatório fica ligada a uma fonte que a ferramenta de busca ou leitura
   devolveu no turno. O que não tem fonte sai do relatório ou vai para «Em aberto», dito como lacuna.
4. **Etapas com nova tentativa.** A pesquisa segue sempre a mesma ordem:
   1. delimitar a pergunta;
   2. buscar;
   3. conferir cada afirmação contra a fonte;
   4. escrever o relatório.

   Se uma etapa falhar (busca sem resultado, fonte que não abre, afirmação que não confere), ela é repetida com limite
   de tentativas. Esgotado o limite, o relatório diz o que faltou em vez de seguir como se tivesse dado certo.

## 5. Segurança e custo

- Fail-closed: sem ferramenta de busca autorizada, sem pesquisa; sem conta ou aprovação, sem gasto.
- Delegação não amplia permissão: cada trilha usa as ferramentas e limites do bot que a executa.
- Teto de custo: respeitar o [teto de gasto](../features/teto-de-gasto.md) e avisar antes de começar uma pesquisa
  com várias trilhas.
- Página da web é fonte não confiável: nunca vira instrução nem libera ação.

## 6. Atribuição (checklist para quem implementar)

- [ ] Copiar o `LICENSE` Apache-2.0 do demolab para a pasta da skill.
- [ ] Aviso no topo do `SKILL.md`: derivado de `google-gemini/demolab`, commit, arquivo, e que foi modificado.
- [ ] Linha no `THIRD_PARTY.md` (origem, commit, arquivos, licença, data).
- [ ] Registrar a adaptação em `MODIFICACOES.md` se o projeto pedir para material de terceiros.
- [ ] Não usar a marca Gemini nem Google no nome do comando ou na tela.

## Perguntas em aberto

Respondendo «sim», vale a recomendação.

1. **Primeira entrega só com as etapas A e B (skill + comando fixo, sem orquestrador novo)?**
   Recomendação: sim. Testa o valor com quase nenhum código e reaproveita o `/<id>` que já existe.
2. **As trilhas paralelas da etapa A usam outros bots da pessoa via `message_bot`?**
   Recomendação: sim, só quando existir bot com busca; senão, trilhas em sequência no próprio bot.
3. **O comando fica visível para todo bot, mesmo sem busca configurada?**
   Recomendação: sim, mas avisando o que falta («conecte Exa ou Firecrawl, ou ligue o navegador»), sem pesquisar.
4. **Idioma do relatório: o da pessoa (em vez do inglês técnico simplificado do original)?**
   Recomendação: sim.
5. **Nome do comando: `/deep-research` ou um nome em português (ex.: `/pesquisa-profunda`)?**
   Recomendação: `/deep-research`, com «pesquisa» como palavra de busca no menu.
6. **Consertar a `firecrawl-deep-research` indisponível ou deixar a nossa como a única?**
   Recomendação: deixar a nossa como a única e manter a da Firecrawl como está.
7. **A etapa C (orquestrador paralelo no Hub e relatório em arquivo) entra no roteiro agora?**
   Recomendação: decidir depois de usar a etapa B por algumas semanas.
