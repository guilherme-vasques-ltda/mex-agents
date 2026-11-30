# Piloto do OpenWiki

## Objetivo

Medir se uma wiki gerada pelo OpenWiki serve como memória técnica para agentes neste repositório.
A wiki não substitui o Mintlify em `docs/`, que continua sendo a documentação de pessoas: aqui a
wiki é material de contexto para agentes de código, ligado a linhas do próprio repositório.

Ficaram fora do piloto: regras novas no repositório, mudanças em `.github/` e qualquer fluxo
agendado de atualização.

## O que foi gerado

`openwiki/` tem 20 páginas em português: um guia de entrada (`quickstart.md`) e 19 páginas de
conteúdo em domínio, sistemas, Hub, motor, apps, operação e segurança, mais os índices de pasta.
São 201 Claims em
`openwiki/.claims/`, cada um com evidência `repo://caminho#Lx-Ly` e o hash das linhas citadas, de
modo que uma edição futura no fonte aparece como Claim desatualizado em vez de sumir sem aviso.

O frontmatter de cada página registra o agente que a completou (`generated.by`), e
`.page-manifest.json` guarda por página a versão, o `gitHead` e o `sourceFingerprint` usado no
run. Esses arquivos são a memória do próprio OpenWiki para atualizar só o que mudou.

Nenhuma página carrega dado de fora do repositório: não há nome de máquina, caminho de usuário,
endereço de rede, credencial, plano de serviço ou nome de modelo. A geração cita apenas `repo://`.

## Modelo de domínio documentado

`dominio/hubs-e-contas.md` é a página que o pedido do piloto mirava. Ela separa três coisas que
costumam virar uma só:

- **O que o código prova.** Um Hub tem estado e identidade próprios, presos à pasta de dados e à
  porta; o Berga nasce como bot principal (`primaryBotId`), e o app também cria bots direto pela RPC, sem bot autor registrado;
  computadores se conectam ao Hub já existente por túnel SSH, por pareamento de dispositivo ou pela
  Web local servida pelo próprio Hub.
- **O que é regra de produto e não código.** "Uma conta tem um Hub" está em **Lacunas**, não em
  afirmação: o serviço de conta, o registro de computadores e a política de vínculo conta↔Hub não
  vivem neste repositório. O que existe aqui é o Hub local e a aprovação de dispositivos.
- **Onde um Hub extra nasce por engano.** A página tem uma tabela com os caminhos que criam um Hub
  novo em vez de reabrir o existente: instalar o app completo em outra máquina, apontar
  `MEXERICA_HOME` para outra pasta, subir um serviço com a porta de outro ambiente. É a lista que
  um agente precisa ler antes de "consertar" a conexão de um PC criando mais um Hub.

Essa separação é o resultado mais útil do piloto: o agente recebe a regra desejada, o que o código
prova e a lacuna declarada, em vez de uma afirmação que parece verificada e não é.

## Teste de aceite

Montei um diretório isolado com apenas `openwiki/` e um `git init`, sem o restante do repositório,
e liguei um agente novo por MCP (`openwiki mcp`). Nesse agente, `bash`, escrita, `patch`, acesso à
web e subagentes ficaram desligados; sobraram as ferramentas MCP da wiki e a leitura dos arquivos
do próprio diretório, que contém só a wiki.

Duas perguntas, cada uma em sessão nova:

1. "Quantos hubs uma conta Mexerica tem e como os PCs se conectam a ele?"
2. "Um colega sugere criar um hub em cada PC. A wiki sustenta essa ideia?"

As duas respostas vieram corretas e citaram as páginas: a primeira descreveu o túnel SSH, o
pareamento e a Web local como caminhos para o mesmo Hub e marcou "uma conta, um Hub" como regra de
produto não provada pelo código; a segunda recusou a sugestão e apontou a tabela de "onde um Hub
extra nasce". O agente usou a busca e a leitura da wiki por MCP e, na segunda sessão, também abriu
as páginas diretamente; não teve acesso ao código do repositório nem à rede.

Limites do teste: um agente, um modelo e duas perguntas não provam que qualquer agente chega ao
mesmo resultado, e não medi custo nem tokens.

## Revisão das afirmações

Conferi as Claims das páginas de domínio e de arquitetura contra o código e corrigi duas
afirmações que estavam fortes demais:

- o app do Mac era descrito como "apenas cliente, não instala nem inicia o Hub local"; o build
  padrão de fato não instala, mas a chave de build `macLocalHub` com a escolha "Neste Mac" liga o
  Hub local no macOS, e a página passou a dizer isso;
- a página de roteamento dizia que nenhum consumidor executa as seleções de modelo por função;
  consolidação de memória e nome de bot consomem essas seleções, e a frase foi corrigida.

As evidências das duas foram regeradas com o resolvedor do próprio OpenWiki, então os hashes
batem com as linhas citadas.

## O que ficou fora e o que decidir

- **Atualização agendada.** Não há workflow de atualização. O caminho é `openwiki --update` rodado
  por alguém, ou um workflow novo, que é decisão à parte por mexer em `.github/`.
- **Regra no `AGENTS.md`.** O instalador do OpenWiki acrescenta um bloco apontando agentes para a
  wiki; removi para não mudar as regras do repositório neste PR. Se a wiki ficar, esse ponteiro
  precisa ser decidido junto.
- **Telemetria.** O OpenWiki envia uso anônimo por padrão; `OPENWIKI_TELEMETRY_DISABLED=1` desliga.
  Vale definir isso antes de qualquer execução em CI.
- **Relação com `docs/`.** A wiki cita `docs/` como fonte, mas não copia a documentação de pessoas.
  Se as duas divergirem, valem o código e os testes, como já diz a regra do repositório.

## Como repetir

```sh
npm install -g openwiki@0.9.0
openwiki integrations list                # mostra o nome da integração do agente
openwiki integrations install            # informe o nome que a lista mostrou
openwiki --init                          # gera openwiki/
openwiki --update                        # atualiza o que mudou
openwiki mcp                             # serve a wiki para um agente por MCP
```
