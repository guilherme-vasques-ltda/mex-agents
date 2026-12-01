---
type: system
title: Composio
description: O que o Hub faz hoje com o Composio: a retirada da integração antiga, o catálogo de nuvem ainda desligado, a lista de serviços que ele substituiria e os métodos de inscrição.
tags: [composio, conectores, google, microsoft, migracao]
---

# Composio

Esta página descreve o que o código prova hoje. A regra de produto (Google e Microsoft passam 100% pelo Composio, com os conectores próprios congelados) aparece em **Lacunas**, porque o repositório só prova parte dela. O conector próprio de Microsoft que ainda existe no código está descrito na seção seguinte.

## A integração antiga foi retirada

Na partida, o Hub roda uma migração única que apaga só o registro `composio` do cofre, tira dos bots os conectores `composio-<app>-ca_<conta>` e grava um aviso para o dono. Tudo acontece numa transação, com uma marca de conclusão: se o processo cair no meio, a próxima partida repete a migração inteira. Nenhum valor secreto é lido nem escrito em log, e um MCP comum chamado `composio-mcp` não casa com o padrão e continua ligado.

## O catálogo de nuvem está desligado

O catálogo do Composio fala com um worker por uma interface (`Worker`). Hoje o Hub passa o `WorkerDesligado`, que sempre responde indisponível: o catálogo sai com `disponivel: false` e nenhuma substituição. O aviso da retirada diz o mesmo ao dono: a conexão pelo catálogo ainda não está disponível.

Quando houver worker, o catálogo declara que o toolkit `googlesuper` substitui os conectores próprios `gmail`, `google-agenda`, `google-drive`, `google-docs` e `google-planilhas`, e que `microsoft` substitui `outlook` e `microsoft-365`. A substituição só vale para um serviço gerenciado da fonte `composio` que esteja conectável, com conferência vigente e sem marca de "em breve".

## O conector próprio de Microsoft continua no código

O código do conector próprio de Microsoft (`microsoft_graph.rs`, com as fichas `outlook` e `microsoft-365`) segue no repositório. A ficha usa um app próprio com login por código de dispositivo, e todos os escopos declarados são de leitura (`Mail.Read`, `Calendars.Read`, `Files.Read`, `Tasks.Read`, `Contacts.Read`, `Chat.Read`, `Sites.Read.All`). A ponte local que fala com o Microsoft Graph só aceita o método GET e recusa o resto, e a requisição que ela faz ao Graph também é GET.

O catálogo só lista as fichas `outlook` e `microsoft-365` quando o pedido é do dono local, num Hub Open em Linux ou macOS com o artefato da Microsoft instalado. Remover o conector também revoga as sessões abertas da ponte.

## Inscrição do dispositivo

A inscrição usa dois métodos, `composioEnrollmentChallenge` e `composioEnrollmentConfirm`. Na via de controle, o despacho da API os entrega a `composio_nuvem::inscricao::call` depois da checagem de permissão do dispositivo, e os dois constam da lista de métodos de `acesso_rpc`. A janela de uma inscrição é de 120 segundos.

O [modo restrito do canal remoto](canal-remoto-e-pareamento.md#modo-restrito-de-inscrição) é iniciado na primeira mensagem cifrada. O pareamento A2 não inscreve o Hub. O app implementa a inscrição com o Worker após verificação administrativa e confirmação do titular no Mac. O Hub recebe o envelope v2 apenas no canal dedicado A2 via relay, sem passar pelo despacho geral. Exige `MEXERICA_COMPOSIO_ENROLLMENT_CONTEXT`, assinado e configurado separadamente, e confere o contexto na transação de consumo do nonce. A prova conjunta com o Mac oficial e o Worker ainda está pendente; a reinscrição só altera o registro do Composio, não o vínculo da conta.

O contrato do serviço gerenciado exige um registro de inscrição por titular e unicidade da chave do Hub. A persistência desse contrato é externa ao repositório. O Hub distingue `Inscricao::Criacao` de `Inscricao::Reinscricao { geracao_revogada }`: uma reinscrição só pode assinar o desafio para a geração revogada exata da configuração, que integra o transcrito assinado. O consumo de cada desafio é durável antes da assinatura.

Antes da assinatura no app, a confirmação nativa exige uma marca persistente por conta e implantação. Na retomada do mesmo perfil, só a consulta ao Worker pode encerrar a pendência: pela inscrição ativa para o mesmo vínculo, chave do Hub e geração esperada, ou pelo comprovante de retirada para o resumo e a geração exatos da marca. A retirada usa a sessão do titular na implantação fixada, sem chave pareada, e o app reconfere a marca antes de removê-la. Se a janela deixar de receber a resposta durante a remoção já autorizada, a próxima consulta elegível na mesma sessão pode ver a retirada concluída. Nenhuma das consultas reenvia assinatura ou abre o canal A2.

## Atestado do canal e vínculo por Space

O Hub tem um modo de canal separado da inscrição e do despacho geral. Ele confere a prova `channel` do Worker contra o contexto administrativo, a concessão A2, o vínculo pessoal, a geração esperada e o desafio do Space local. A chave opaca do Space é calculada no Hub com a chave de inscrição existente. Após conferir o canal, o Hub assina uma prova com identificador novo e prazo para o vínculo, sem Space remoto ou concessão de escrita. O Main do Mac oficial apresenta as provas ao Worker usando a chave pareada e Clerk só por HTTPS; a função ainda não tem chamador. O Hub confere o atestado `space` no canal original, revalida autoridade, época e existência do Space e grava a associação em transação. As duas pontas são exclusivas, e só o mesmo vínculo pode ser confirmado de novo. A exclusão do Space remove a associação local. Na abertura do banco, o Hub limpa também vínculos cujo Space já não existe. Não há repetição automática em timeout, nem sessão, credencial ou execução.

## Chave própria por Space

O módulo `composio_propria` atende quatro métodos do app: `composioPropria`, `composioPropriaSalvar`, `composioPropriaRemover` e `composioPropriaConectar`. A chave fica selada no cofre, num registro por Space. A rota do Space é `Gerenciada` só quando não há chave guardada: com chave guardada e cofre trancado ou ilegível, a resposta é o erro `cofre_trancado`, nunca a conta gerenciada. A lista de conexões lida vale por 60 segundos. A exclusão do Space apaga a chave e a geração na mesma transação, e o cliente HTTP não segue redirect.

No Hub sem conta, os quatro métodos ficam só para o dono local.

## Ferramentas do Composio nos bots

O método `composioPropriaConectar` recebe um app (`gmail`, por exemplo). Ele exige a chave própria do Space, confere que o app tem uma única conexão ativa no Composio e cria no Space uma conta de conectores do serviço `composio`, de tipo `composio.propria`, que guarda o app. Se a conta já existe, devolve a mesma.

Essa conta abre uma sessão MCP servida pelo próprio Hub (transporte `hub`), sem processo nem URL de fora. A sessão passa pela mesma mediação das outras contas do catálogo: filtro por bot, cartão de aprovação e Guard. A lista e a execução das ferramentas vêm de uma interface (`Fonte`) com `listar`, `conexao` (só lê a conta ativa do app) e `executar`. Hoje só existe a implementação da chave própria. Sem chave no Space, a conta dá erro `composio_sem_chave` e não volta para a conta gerenciada. A chave entra na lista de segredos que a mediação apaga da resposta. A lista de ferramentas vai até 56 KiB e o resultado até 30 KiB, para caber no quadro de 64 KiB do Guard. Antes de listar ou executar, a sessão espera a trava da chave e confere que a chave do Space ainda é a mesma com que abriu. Numa chamada, a aprovação (prazo, revogação, uso único e os mesmos argumentos) é conferida de novo depois da trava e da leitura da conta ativa, logo antes do envio; se mudou, a chamada é negada e nada chega ao Composio.

## Lacunas

- **Conectores de Google e Microsoft.** O código prova a lista de substituições e que o worker está desligado; não prova que os fluxos próprios de Google e Microsoft estão bloqueados. Para a Microsoft, o código não mostra trava nem bandeira que desligue o conector próprio, e o repositório não prova como o congelamento é aplicado: o conector aparece no catálogo nas condições da seção anterior, e todos os escopos declarados são de leitura. Para o Google, esta página não descreve o conector próprio.
- **Conexão pelo catálogo.** Sem worker, nenhum serviço é conectado por aqui; o que o worker real fará não está neste repositório.
