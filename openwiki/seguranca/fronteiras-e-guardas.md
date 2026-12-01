---
type: architecture
title: Fronteiras de segurança e guardas
description: Autoridade original reconferida no Hub, classes de chamador, ponte de credenciais, procedência observada pelo Guard, separação renderer/processo principal e regras de segredos.
tags: [seguranca, autoridade, fail-closed, guardas, segredos]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T03:22:14.857Z
sources:
  - id: openwiki-source-8037e2358a2c4f9b2c722a11
    resource: repo://AGENTS.md
  - id: openwiki-source-b6d04b56edad9816df0d0720
    resource: repo://apps/desktop/src/main/fork-cofre-seguro/janela.ts
  - id: openwiki-source-cf0c8b7d28877843f84abe28
    resource: repo://host/src/fork/autoridade/mod.rs
  - id: openwiki-source-7d23e25ee08f3f4a6f2c8f59
    resource: repo://host/src/fork/ponte_credencial.rs
  - id: openwiki-source-b937d64b6df8583002a6190f
    resource: repo://host/src/fork/sandbox/mod.rs
  - id: openwiki-source-ea59bf3d5a55502322fb5a6f
    resource: repo://host/src/guard_hub/intencao.rs
  - id: openwiki-source-bbe5aa0fdb6813c7c0f8dd64
    resource: repo://host/src/guard_hub/mod.rs
  - id: openwiki-source-8d63742848769e19761f3023
    resource: repo://host/src/guard_hub/origem.rs
  - id: openwiki-source-3a44815832a872f4778f822b
    resource: repo://SECURITY.md
  - id: openwiki-source-8279c7cf5ffce07fd96505a7
    resource: repo://host/src/fork/shell_do_mac.rs
  - id: openwiki-source-97048fc28493c2b436ef08ef
    resource: repo://host/src/agent/bot/turn.rs
generated: { by: "coding-agent", at: "2026-11-30T03:22:14.857Z" }
---

# Fronteiras de segurança e guardas

## Premissa

Sem autoridade ou prova, o código nega: ausência de sinal não é permissão, e condição insegura é erro explícito. Conta, dispositivo pareado e autorização para uma ação são condições distintas — acesso autenticado não é autorização genérica. Rede, relays, dispositivos não autorizados, conteúdo externo e prompts são fontes não confiáveis e não concedem a autoridade do dono nem do Hub. Quem acessa o usuário do sistema que executa o Hub alcança seus arquivos e processos: não há isolamento forte entre bots ou pessoas que rodam com o mesmo usuário.

## Chamador e autoridade original

A autoridade é capturada na autenticação, na mesma transação em que o dispositivo é lido, e não vem de argumentos da ação: ela guarda chave do transporte, origem, escopo, concessão, prazo, dono, geração e época de sincronização. A leitura é estrita — origem corrompida não vira outra identidade, e dispositivo revogado, prazo vencido, geração divergente ou mudança de dono encerram a autoridade. O pedido carrega uma cópia presa à época do workspace e à geração admitida. Antes de cada efeito ou saída, a autoridade é reconferida dentro da transação que grava (`with_db`); um efeito atrasado não se reaplica se o aparelho foi revogado ou a configuração mudou. A classe da origem é imutável: a autoridade de contas pertence a um sujeito e domínio, e a classificação não é escolhida pelo corpo da chamada.

## Ponte de credenciais

A ponte tem identidade própria, não é `Control` e não prova presença humana. A credencial é privada e não serializável: o Hub guarda só hash e identificadores (bot, slot, binding, contextos), e a autenticação compara em tempo constante e resolve o vínculo no banco. Revogar bot ou slot retira a credencial, e fechar sessão, trocar conta ou excluir o bot revoga o binding. Antes de qualquer despacho, a conferência obriga o corpo a bater com o bot e a sessão da credencial — o corpo nunca escolhe a identidade.

## Guard e procedência

O Guard Hub só observa e declara procedência: não emite permissões nem grants. A origem relatada pelo app é validada por esquema, revisão, UUIDs, canal, interação e segmentos em unidades UTF-16; metadados inválidos ou ausentes viram `unknown` sem bloquear o envio. A narrativa de "humano", "aprovado", canal ou dispositivo nunca prova identidade, e o ingresso vem do chamador autenticado, nunca do corpo. Um pacote de intenção registrado não é grant de autorização.

## App e segredos

No app, o renderer não faz I/O de sistema nem aplica regra de negócio: renderiza estado, guarda estado de interface (inclusive o espelho do Hub em `localStorage`) e envia intenções. Privilégio de sistema fica só no processo principal do Electron, atrás de IPC tipado e preload estreito; janelas sensíveis usam `sandbox`, `contextIsolation` e `nodeIntegration: false`. Segredos nunca entram no repositório, em logs ou em capturas: o que sai são projeções sem segredo, com exceções mínimas definidas em `.gitleaks.toml`. Falhas devem ser relatadas em canal privado, sem issue pública com dados sensíveis. O contrato de sandbox do Hub tem provedor local e executor bwrap no Linux, mas ainda sem consumidor no Hub.

## Shell do Mac

Quando o Hub é o do próprio Mac do dono, o turno de uma conversa principal do bot recebe um aviso no prompt: o shell e os arquivos do motor são os deste Mac, com o usuário do dono, e o computador não é outro computador do Hub. O aviso diz que os comandos rodam no sandbox do motor, que a pasta de trabalho segue direto e que rede, pastas de fora e outros apps pedem escalonamento, que o dono aprova ou recusa num cartão a cada pedido. O aviso não é montado quando o bot roda com contexto de execução próprio, como nas conversas adicionais, nem em qualquer outro Hub (o texto é vazio). O aviso só orienta o modelo; o repositório prova o texto e quando ele é enviado, não o isolamento do sandbox do motor nem o cartão de aprovação em si.

## Programas no computador do dono

O executor do computador (`donnabot-host executor`) roda, sem shell, só programas que o dono liberou ali: a liberação guarda nome, caminho absoluto resolvido e SHA-256, e o pedido do Hub só escolhe um nome dessa lista, argumentos e pasta; caminho ou hash diferente do liberado nega. Antes da confirmação o executor só confere o pedido como texto (nome na lista, pasta absoluta, sem `..`, fora da rede e de caminhos de dispositivo, unidade local no Windows); a pasta e o hash só são consultados no disco depois do sim. Shells conhecidos não podem ser liberados (a conferência é pelo nome do executável). As liberações ficam em `programas.json`, fora do `auth.json`, para que a versão anterior não as descarte ao regravar o `auth.json`. Cada execução pede a confirmação local do dono: o executor grava o pedido em `aprovacoes/` no estado dele, o app de desktop aberto (que regrava `aprovacoes/app.json` a cada segundo e só olha a pasta de estado padrão, sem `--home`) grava `<chave>.visto.json` e mostra o cartão nativo e grava a resposta, que só aprova com a mesma chave aleatória, o mesmo código e `decisao: "permitir"`; o código digitado no terminal do executor só vale no Linux quando o ambiente do executor não tem `DISPLAY` nem `WAYLAND_DISPLAY`; no macOS, no Windows e com sessão gráfica, app fechado nega; negado ou sem resposta no prazo, nada roda. O processo nasce com ambiente apagado (só variáveis de sistema), entrada vazia e grupo de processos próprio (job object no Windows); no prazo, o executor encerra esse grupo ou job, e um descendente que saia do grupo não é alcançado. Guia: `docs/guides/executor-de-programas.md`.

## Lacunas

- Este repositório não prova a identidade humana por trás de um gesto no app, nem a filiação de uma conta a um pagador: autoridade de transporte e aprovação de efeito são coisas diferentes, e a segunda depende de regras e cartões próprios.
- O que o modelo faz dentro da permissão que recebeu não é tratado como falha de segurança aqui: executar o aprovado é o trabalho da ferramenta.
- O módulo de sandbox não é usado por bot, rotina ou ferramenta nesta entrega; sua existência não é uma garantia de isolamento.
