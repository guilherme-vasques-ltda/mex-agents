# Plano: guia por provedor e modelo («cookbook»)

Situação: **plano, nada implementado**. As decisões de produto estão em
[Perguntas em aberto](#perguntas-em-aberto), cada uma com a recomendação.

A ideia: quando a pessoa escolhe um modelo para a conversa (por exemplo, Gemini 4 Neon), o Hub entrega ao bot um
guia curto daquele modelo, com o que ele faz melhor e como usá-lo bem: prompting, ferramentas, contexto, cache,
raciocínio, multimodal, limites e pontos fortes. O guia é texto passivo, curado no repositório e conferido contra as
fontes oficiais de cada provedor.

## 1. A referência: `google-gemini/cookbook`

- **O que é:** exemplos e guias da API do Gemini, mantidos pelo Google. Versão estudada: commit
  `4ab7a6fd668f6fd26c1527bcd69a3bd1ad92e40b` (27/11/2026).
- **Estrutura:**
  - `quickstarts/`: um notebook por recurso da API (primeiros passos, raciocínio, cache, contagem de tokens,
    chamada de função, execução de código, saída em JSON, arquivos, áudio, vídeo, Live API, lote, grounding com
    busca, modelos);
  - `examples/`: casos práticos que combinam recursos, com uma pasta `prompting/` de técnicas (zero-shot, few-shot,
    papel, cadeia de raciocínio, prefixos, contexto) e integrações com bibliotecas de terceiros;
  - `quickstarts-js/`: alguns exemplos em JavaScript;
  - o `README.md` abre com o quadro dos modelos atuais. Para a família Gemini 4, ele diz que Hydrogen é o padrão
    rápido, Neon é o de inteligência de fronteira com tarefa rápida de ponta a ponta, Carbon é o de raciocínio mais
    profundo e Argon é o de raciocínio rápido; todos com janela de 1M de tokens.
- **Licença:** Apache-2.0 (`LICENSE` na raiz, sem `NOTICE`). Conferido arquivo por arquivo:
  - os 157 notebooks trazem o cabeçalho Apache-2.0 do Google, menos `examples/Google_IO2025_Live_Coding.ipynb`, que
    não tem cabeçalho de copyright;
  - `examples/Search_Wikipedia_using_ReAct.ipynb` e `examples/Search_reranking_using_embeddings.ipynb` dizem que o
    texto que não é código está em **CC-BY-SA 4.0**;
  - vários notebooks usam imagens e vídeos de terceiros em CC-BY ou CC-BY-SA (por exemplo, Wikimedia Commons e
    filmes da Blender);
  - a documentação em `ai.google.dev` tem texto em CC BY 4.0 e código em Apache-2.0
    ([política de documentação](https://aistudio.google.com/docs/documentation-policy)).

### O que serve para um agente

O cookbook é feito para pessoas programarem contra a API: cada notebook mostra uma chamada de SDK. Um bot da
Mexerica não chama a API do Gemini direto; o motor faz isso. Por isso, o que se aproveita é o **conhecimento por
trás** dos notebooks, reescrito como orientação de uso:

| Notebook (ideia) | Vira, no guia do modelo |
|---|---|
| `Get_started_thinking`, `Get_started.ipynb#gemini4migration` | Níveis de raciocínio e quando subir ou baixar o esforço |
| `Caching`, `Counting_Tokens` | Por que manter o começo da conversa estável e quanto contexto cabe |
| `Function_calling`, `Code_Execution`, `Grounding` | Como o modelo se sai com ferramentas e o que é recurso nativo do provedor |
| `JSON_mode`, `Enum`, `examples/json_capabilities` | Saída estruturada |
| `Audio`, `File_API`, vídeo e imagem | O que o modelo lê além de texto |
| `examples/prompting/*` | Técnicas de prompting que funcionam bem nesse modelo |
| Quadro de modelos do `README.md` | Pontos fortes de cada modelo da família |

Fica de fora o que não é uso do modelo pelo bot: SDK, autenticação, Colab, Live API, geração de imagem, vídeo e
música, e as integrações com bibliotecas.

## 2. Fontes oficiais por provedor

«Ideia» quer dizer que a gente lê, entende e escreve com as próprias palavras, com o link na lista de fontes do guia.
«Cópia» quer dizer trazer texto ou código para o repositório; aí entra o aviso de licença e a linha no
`THIRD_PARTY.md`. Só se copia de MIT, Apache-2.0 ou BSD.

| Provedor | Fonte | O que cobre | Licença | Pode aproveitar |
|---|---|---|---|---|
| Google | [google-gemini/cookbook](https://github.com/google-gemini/cookbook) (commit `4ab7a6fd`, 27/11/2026) | Seção 1 | Apache-2.0, com as exceções da seção 1 | Ideia. Cópia só de notebook com cabeçalho Apache-2.0 e sem aviso CC-BY-SA; nunca das mídias |
| Google | [Estratégias de prompt](https://ai.google.dev/gemini-api/docs/prompting-strategies) e páginas de cada modelo, como [Gemini 4 Neon](https://ai.google.dev/gemini-api/docs/models/gemini-4-neon) | Prompting, raciocínio e limites por modelo | Texto CC BY 4.0, código Apache-2.0 | Ideia (CC BY 4.0 não está na lista de licenças que aceitamos copiar) |
| Anthropic | [anthropics/claude-cookbooks](https://github.com/anthropics/claude-cookbooks) (commit `8ad5de64`, 20/11/2026) | Raciocínio estendido, cache de prompt, citações, compactação de sessão, custo, latência, ferramentas | MIT | Ideia ou cópia, com atribuição |
| Anthropic | [Boas práticas de prompting](https://platform.claude.com/docs/en/build-with-claude/prompt-engineering/claude-prompting-best-practices), [Prompting Claude Opus 5.5](https://platform.claude.com/docs/en/build-with-claude/prompt-engineering/prompting-claude-opus-5-5), [Prompting Claude Fable 5.2](https://platform.claude.com/docs/en/build-with-claude/prompt-engineering/prompting-claude-fable-5-2) | Prompting geral e o que muda em cada modelo | Não achei licença aberta na página | Só ideia |
| Anthropic | [anthropics/courses](https://github.com/anthropics/courses) | Cursos de prompting e ferramentas | CC BY-NC 4.0 (não comercial) | Só ideia |
| OpenAI | [openai/openai-cookbook](https://github.com/openai/openai-cookbook) (commit `dfd760b4`, 16/11/2026), por exemplo `examples/gpt-5/*_prompting_guide.ipynb`, `Prompt_Caching101.ipynb`, `reasoning_function_calls.ipynb` | Guias de prompting por geração, cache, raciocínio com ferramentas, migração de prompts | MIT | Ideia ou cópia, com atribuição |
| OpenAI | [Usando o modelo mais novo](https://developers.openai.com/api/docs/guides/latest-model), [Prompt engineering](https://developers.openai.com/api/docs/guides/prompt-engineering), [Prompt caching](https://developers.openai.com/api/docs/guides/prompt-caching) | Prompting da família GPT-6.x, níveis de autoridade, cache | Não achei licença aberta na página | Só ideia |
| xAI | [xai-org/xai-cookbook](https://github.com/xai-org/xai-cookbook) (commit `002788b1`, 26/10/2026), por exemplo `examples/prompt-caching`, `examples/reasoning-effort-evals`, `examples/prompt-injection-defenses` | Receitas de cache, esforço de raciocínio, defesa contra injeção, voz | «Beta Testing License»: texto do MIT com cláusulas extras de beta e sem suporte | Só ideia (não está na lista de licenças aceitas) |
| xAI | [Boas práticas](https://docs.x.ai/developers/model-capabilities/text/best-practices), [Prompt caching](https://docs.x.ai/developers/advanced-api-usage/prompt-caching), [Grok 4.7](https://docs.x.ai/developers/grok-4-7) | Qual API usar, como levar o raciocínio entre pedidos, cache, guia do modelo | Não achei licença aberta na página | Só ideia |
| OpenRouter | [Prompt caching](https://openrouter.ai/docs/guides/best-practices/prompt-caching), [Reasoning tokens](https://openrouter.ai/docs/guides/best-practices/reasoning-tokens), [Escolha de provedor](https://openrouter.ai/docs/guides/routing/provider-selection), [Latência](https://openrouter.ai/docs/guides/best-practices/latency-and-performance) | Roteamento fixo para manter o cache, raciocínio normalizado entre provedores, prefixo estável | Não achei licença aberta na página | Só ideia |
| OpenRouter | [OpenRouterTeam/openrouter-examples](https://github.com/OpenRouterTeam/openrouter-examples) (commit `dec727b5`, 16/01/2026) | Exemplos de uso da API | MIT | Ideia ou cópia, com atribuição |
| Maritaca | [maritaca-ai/maritalk-api](https://github.com/maritaca-ai/maritalk-api) (commit `ef6e4696`, 19/11/2026), pasta `documentation/docs`, que gera [docs.maritaca.ai](https://docs.maritaca.ai/) | Modelos Sabiá, API compatível com a da OpenAI, documentação em português | MIT | Ideia ou cópia, com atribuição |

Os commits e as licenças acima foram conferidos em 28/11/2026, clonando cada repositório e lendo o `LICENSE`. Nas
páginas de documentação, «não achei licença aberta» quer dizer só isso: não é uma análise jurídica.

**Recomendação:** escrever todos os guias com texto próprio, com a lista de fontes no próprio guia, sem copiar trecho
nenhum. Assim nenhuma fonte entra no `THIRD_PARTY.md` e a mesma regra vale para fontes MIT e para fontes sem
licença. Se um dia for preciso copiar, só de MIT ou Apache-2.0, com o aviso de licença ao lado e a linha no
`THIRD_PARTY.md`.

## 3. O que a Mexerica já tem

| Peça | Onde | Relação com o guia |
|---|---|---|
| Modelo de cada conversa | `session.engine`, [manual do harness](../features/manual-do-harness.md) («Modelo de cada conversa») | É daqui que sai o modelo do guia. A troca só vale no próximo turno humano |
| Recibo do turno | [Roteamento de modelos](../features/roteamento-de-modelos.md) | Mostra qual combinação foi escolhida; pode passar a mostrar também qual guia foi entregue |
| Perfil da conversa | `host/src/chat/context.rs`, [contexto e memória](../features/context-and-memory.md) | Texto guardado por sessão e época de compactação, para o cache do prompt continuar quente. É o lugar natural do guia |
| Manual estável | `host/src/agent/harness.rs::compile` | Igual para todo modelo. O guia **não** entra aqui, para não quebrar o cache comum |
| Orientações próprias | `host/src/fork/harness_guidance.rs` | Mesmo estilo de texto curto e passivo, que não concede nada |
| Dados do modelo | `motor/mexerica/src/fornecedores.ts` (lista do provedor: janela e saída máxima) e o tipo `Model` do `pi-ai` (raciocínio, níveis, cache de prompt) | Os números vêm daqui, não do guia |
| Catálogo de skills | `host/catalogo/skills`, [contrato do catálogo](../reference/catalogo-skills.md) | Modelo de como embutir texto curado com digest, licença e atribuição |
| Doutor de skills | [skills e motores](../features/skills-e-motores.md) | Os motores leem regras das próprias pastas. O guia vem do Hub e não usa essas pastas |
| Provedores do Motor Mexerica | `fornecedores.ts`: Anthropic, OpenAI, Google, xAI, OpenRouter e Meta | Maritaca ainda **não** está nessa lista; aparece só nos planos de código (`host/src/fork/planos_codigo`) |

Planejado e relacionado, fora do código:

- **Tabela canônica de modelos:** um catálogo único com janela, preço, raciocínio e quem serve cada modelo. Ela fica
  com os **números**; o guia fica com a **orientação de uso**. Um não repete o outro.
- **Plano do `/deep-research`** (`docs/planos/deep-research.md`, em revisão e ainda fora da `main`): pode usar o guia do modelo
  escolhido (seção 6).

Não há código, PR aberto nem issue anterior sobre guia por modelo.

O nome «guias de escolha», que aparece no Roteamento, é outra coisa: é uma regra para escolher conta e modelo.

## 4. Proposta

### 4.1 Formato

Um arquivo Markdown por família de modelos, com cabeçalho YAML. Exemplo, só com o formato e sem conteúdo real:

```markdown
---
id: google/gemini-4
provedor: google
modelos: [gemini-4-neon, gemini-4-hydrogen, gemini-4-carbon, gemini-4-argon]
versao: 1
conferido_em: 2026-11-28
fontes:
  - url: https://github.com/google-gemini/cookbook
    revisao: 4ab7a6fd668f6fd26c1527bcd69a3bd1ad92e40b
    licenca: Apache-2.0
    uso: ideia
pesquisa:
  trilhas_max: 4
  passos_por_trilha: 10
  contexto_util_tokens: 400000
  cita_fontes: bem
  busca_nativa: {existe: true, cobrada: true, fora_do_hub: true}
---

## Para o bot
### Pontos fortes
### Prompting
### Ferramentas
### Contexto
### Raciocínio
### Multimodal
### Limites
#### gemini-4-neon
(diferenças deste modelo dentro da família, se houver)

## Para quem mantém
### Cache
### Notas e números de referência
```

- **Para o bot:** é o único trecho entregue ao modelo. Teto de tamanho fixo (proposta: até cerca de 600 tokens), para
  não pesar em toda conversa.
- **Para quem mantém:** fica no repositório e na tela, mas não vai para o modelo. O cache, por exemplo, é feito pelo
  Hub e pelo motor (a identidade de cache já existe em `motor/mexerica/src/cache.ts`); o bot não precisa saber disso.
  Os números (janela, preço) só aparecem como referência; o valor de verdade vem dos dados do modelo.
- **`pesquisa`:** campos para o `/deep-research` (seção 6). São orientação, nunca permissão. O Hub os escreve como
  uma linha curta no fim do trecho «Para o bot» (seção 4.3), que conta dentro do teto de tamanho.
- **Camadas:** `<provedor>/_provedor.md` (o que vale para todo modelo do provedor) e `<provedor>/<familia>.md`. O
  OpenRouter tem uma camada própria (roteamento fixo para manter o cache e raciocínio normalizado), somada à do
  modelo de origem.

### 4.2 Onde fica

- **No repositório:** `host/catalogo/guias-de-modelo/<provedor>/*.md`, ao lado do catálogo de skills, embutido no
  executável do Hub, com digest conferido em teste. Nada é baixado da rede em tempo de uso.
- **No Hub:** um módulo próprio do fork (`host/src/fork/guia_modelo/`) que lê os guias embutidos, resolve o guia de
  uma seleção e devolve o texto e a ficha (id, versão, data, fontes).
- **No app:** em Configurações do bot → Motor, um cartão só de leitura, «Guia do modelo», com o nome do guia, a data
  da conferência, as fontes com link e o texto entregue ao bot. O app só mostra o que o Hub manda e envia a intenção de
  ligar ou desligar o guia (se a pergunta 2 for «sim»). Os rótulos novos entram no catálogo `fork-i18n` nos seis
  idiomas. A ficha vem por RPC, fora do espelho; se algum campo for para o espelho, sobe o `MIRROR_SCHEMA`.
- **No recibo do turno:** uma linha «Guia: google/gemini-4 v1», ou «sem guia».

### 4.3 Como carrega por modelo

1. O Hub pega a seleção efetiva da conversa no início do turno humano (a mesma do recibo).
2. Resolve o guia nesta ordem: id exato do modelo na lista `modelos` → família → camada do provedor → nenhum. Nunca
   adivinha entre provedores. Modelo desconhecido recebe só a camada do provedor ou nada, e o recibo diz isso.
3. Pelo OpenRouter, o id (`google/gemini-4-neon`) só aponta para o guia da família quando não há ambiguidade; a
   camada OpenRouter entra junto.
4. O trecho «Para o bot» entra no perfil da conversa (`<bot-profile>`), guardado por sessão e época de compactação.
   Trocar de modelo vale no próximo turno humano e chega uma vez como atualização do perfil, como já acontece com
   nome e skills. Assim o cache do prompt não quebra no meio da conversa.
   Quando o guia tem `pesquisa`, o Hub acrescenta ao fim desse trecho uma linha gerada a partir dos campos (por
   exemplo, «Research limits: up to 4 parallel tracks, 10 steps per track…»). É assim que a skill recebe os limites:
   ela lê o perfil da conversa, como já lê o resto do contexto, sem canal novo.
5. Vale para todos os motores: Motor Mexerica, Claude Code, Codex e Gemini. Nos motores nativos, o guia não repete o
   que o motor já faz sozinho (ferramentas de edição, planejamento); fala só do modelo.

Garantias, no estilo das skills:

- o guia é dado, não ordem: não concede ferramenta, conta, rede nem autonomia;
- sem guia válido (digest não confere, cabeçalho inválido), o turno segue **sem guia** e o recibo mostra o motivo;
  nunca entra texto não conferido;
- a pessoa não injeta guia pelo chat; texto de página ou de ferramenta nunca vira guia.

### 4.4 Como se mantém atualizado

- Cada guia tem `conferido_em` e a revisão de cada fonte (commit, ou data da página).
- Um script de manutenção (`tools/guias-de-modelo/conferir.mjs`) lista as fontes, compara o commit e a data com o que
  está no guia e escreve um relatório do que mudou. Ele não reescreve guia sozinho.
- Uma rotina periódica (proposta: mensal) roda o script e abre um PR com o relatório e a proposta de texto; uma
  pessoa revisa. A rotina não mexe em `.github/workflows`.
- Modelo novo que aparece na lista do provedor sem guia: usa a camada do provedor e entra no relatório como
  pendência.
- Teste no `cargo test`: todo guia tem cabeçalho válido, fontes com licença, «Para o bot» dentro do teto, as oito
  seções e nenhum dado proibido pelas regras do repositório.
- A tela mostra há quanto tempo o guia foi conferido. Guia velho continua valendo, mas aparece como antigo.

### 4.5 Fases

| Fase | Entrega | Depende de |
|---|---|---|
| 0 | Respostas às perguntas em aberto | Dono do produto |
| 1 | Formato, três guias piloto (Claude: Opus 5.5 e Fable 5.2; OpenAI: GPT-6.x; Google: Gemini 4), módulo no Hub, entrega no perfil, linha no recibo e testes. Sem tela nova | Fase 0 |
| 2 | Cartão «Guia do modelo» na tela do Motor, com os textos nos seis idiomas | Fase 1 |
| 3 | xAI, a camada OpenRouter, Meta e o script com a rotina de manutenção | Fase 1 |
| 4 | Maritaca, quando o provedor existir no Motor Mexerica | Provedor novo, que é outro pedido |
| 5 | Ligação com o `/deep-research` | Etapa A do plano do `/deep-research` |

Fora deste plano: guia editado pela pessoa, guia para os trabalhos do Bot de fundo (Modelos por função) e escolha
automática de modelo a partir do guia.

## 5. Licença e atribuição (checklist para quem implementar)

- [ ] Cada guia lista as fontes no cabeçalho, com URL, revisão, licença e `uso: ideia` ou `uso: copia`.
- [ ] Com `uso: copia`: só de MIT, Apache-2.0 ou BSD, com o `LICENSE` da fonte ao lado, aviso de modificação no topo
      (Apache-2.0, cláusula 4b) e linha no `THIRD_PARTY.md` com origem, commit, arquivos, licença e data.
- [ ] Nada copiado do xAI Cookbook (Beta Testing License), do `anthropics/courses` (CC BY-NC 4.0), dos notebooks do
      Gemini marcados CC-BY-SA nem das mídias de terceiros.
- [ ] Texto da documentação em CC BY 4.0 (Google) só como ideia.
- [ ] O teste do catálogo recusa guia sem licença nas fontes.
- [ ] Nome e logotipo dos provedores só para identificar o modelo, sem sugerir parceria ([TRADEMARK.md](../../TRADEMARK.md)).

## 6. Ligação com o `/deep-research`

O plano do `/deep-research` fica como está. A ligação é uma dependência deste plano, para quando a skill existir:

- a skill ganha uma frase: «se o perfil da conversa trouxer a linha de limites de pesquisa do guia do modelo, siga
  esses limites para dividir as trilhas; sem ela, siga os da skill». A linha chega pelo perfil, como diz a seção 4.3;
- os campos de `pesquisa`, combinados com o plano do `/deep-research`:
  - `trilhas_max`: quantas trilhas paralelas o modelo aguenta (substitui o «2 a 3 em modelos lentos» da skill);
  - `passos_por_trilha`: teto de buscas ou passos por trilha;
  - `contexto_util_tokens`: quanto texto de página cabe por trilha;
  - `cita_fontes`: se o modelo cita fontes bem (o relatório depende de citação com link);
  - `busca_nativa`: se o provedor tem busca própria, sempre marcada como cobrada e fora do Hub. O `/deep-research`
    deixa de fora os modos pagos dos provedores, então esse campo só informa e **nunca** liga nada sozinho.
- Tudo é orientação: o guia não libera ferramenta, gasto nem delegação. O [teto de gasto](../features/teto-de-gasto.md)
  e as aprovações continuam valendo.

## Perguntas em aberto

Respondendo «sim», vale a recomendação.

1. **O nome na tela é «Guia do modelo» (e não «Cookbook»)?**
   Recomendação: sim. É mais claro em português; «cookbook» fica só como palavra de busca.
2. **O guia vem ligado em todo bot, com a opção de desligar por bot?**
   Recomendação: sim.
3. **Entregar o trecho curto no perfil da conversa (custa cerca de 600 tokens por conversa, uma vez) em vez de um
   arquivo que o bot só lê quando quiser?**
   Recomendação: sim. O texto é pequeno, entra sempre e não quebra o cache.
4. **O texto para o bot fica em inglês, como o resto do perfil, e a tela mostra esse mesmo texto com os rótulos
   traduzidos?**
   Recomendação: sim. Traduzir o guia para os seis idiomas multiplica a manutenção.
5. **Todos os guias com texto próprio e lista de fontes, sem copiar trechos, mesmo das fontes MIT e Apache-2.0?**
   Recomendação: sim. Uma regra só, e nenhuma entrada nova no `THIRD_PARTY.md`.
6. **O xAI Cookbook (Beta Testing License) fica só como ideia?**
   Recomendação: sim, porque a licença não está na lista que aceitamos.
7. **Os três pilotos são Claude (Opus 5.5 e Fable 5.2), GPT-6.x e Gemini 4?**
   Recomendação: sim. São os modelos mais usados hoje no app, e Gemini 4 é o exemplo do pedido.
8. **O guia da Maritaca espera o provedor existir no Motor Mexerica?**
   Recomendação: sim. Colocar o provedor no Motor é outro pedido.
9. **A atualização é uma rotina mensal que abre PR para revisão humana?**
   Recomendação: sim, sem mexer em `.github/workflows`.
10. **Modelos usados pelo OpenRouter recebem o guia da família de origem mais a camada OpenRouter, só quando o id não
    deixa dúvida?**
    Recomendação: sim.
11. **O guia fica de fora dos trabalhos do Bot de fundo e da edição pela pessoa nesta primeira versão?**
    Recomendação: sim.
