# Instruções do OpenWiki

Este diretório é memória técnica para agentes de código. Não é a documentação do produto:
o site Mintlify em `docs/` continua sendo a documentação oficial para pessoas, e o
`AGENTS.md` continua sendo a regra do repositório. Esta wiki não substitui nenhum dos dois:
aponte para eles em vez de copiar o conteúdo.

## Como manter

- Depois de mudar código que uma Claim cita, rode `node tools/openwiki-evidencias.mjs`: ele recalcula as evidências sem modelo e sem rede e sai com 1 se alguma estiver velha. A CI roda essa mesma conferência (teste em `tools/ci-workflow.test.mjs`, passo "Ferramentas de CI") e reprova o PR que deixar evidência velha. Corrija o trecho citado, e o texto da página se o fato mudou, em vez de apagar a Claim.
- Não rode `openwiki --update` com modelo pago nem aceite o bloco ou o workflow que a ferramenta cria: a wiki é mantida à mão, com página e Claims juntas.
- A telemetria anônima do OpenWiki vem ligada por padrão. Se rodar a ferramenta, desligue com `OPENWIKI_TELEMETRY_DISABLED=1`: não há configuração dela no repositório, e o padrão está registrado em `docs/verification/openwiki-piloto.md`.

## Para que serve

Responder rápido, com prova, perguntas de engenharia: como o sistema funciona, onde mudar,
o que não pode quebrar e como testar. Toda afirmação material precisa de Claim com evidência
`repo://caminho/arquivo#Lx-Ly`. O que não tiver prova no código, nos testes ou nos documentos
do repositório entra em uma seção **Lacunas** da página, nunca como fato.

## Idioma e estilo

Português do Brasil, direto, sem repetir o que o código já diz. Nada de inventário arquivo por
arquivo: descreva sistemas, fluxos, invariantes e fronteiras.

## Prioridades

1. Modelo de domínio: conta, Hub, computadores, dispositivos, bots, Berga e Spaces.
2. Mapa dos sistemas e dos fluxos ponta a ponta: Hub em Rust, motor, app desktop, clientes
   móveis e empacotamento.
3. Onde mudar: persistência, API local, canal remoto, autorização e fronteiras de segurança.
4. Como verificar: testes e ambiente isolado.

Planeje entre 12 e 20 páginas.

## Página obrigatória: `openwiki/dominio/hubs-e-contas.md`

Separe o que o código prova do que é regra de produto, com Claim em cada fato verificável:

- O Berga é o bot principal e comandante do Hub: nasce com o Hub novo, é fixo como principal
  (`primaryBotId`) e coordena os outros bots.
- Uma conta tem **um** Hub. O Hub é a instalação que guarda o estado (banco, bots, conversas,
  dispositivos autorizados) e roda os motores.
- Vários computadores podem usar esse mesmo Hub. Eles **não** criam outro Hub. Descreva os
  caminhos suportados (app desktop por SSH, aparelho pareado, web local) com Claim no código.
- Um Space é outro contexto dentro do mesmo Hub (conectores e contas separados), nunca outro
  Hub.
- Liste, com Claim, os pontos em que dá para criar um Hub extra sem querer: instalar ou servir
  o host de novo, o app na variante Open com pasta própria, o app completo em outra máquina.
  Explique qual é o uso esperado e qual é o engano.
- Seção **Lacunas**: regra de produto que este repositório não prova, por exemplo o serviço de
  conta, que não vive aqui. Não invente evidência para preencher lacuna.
