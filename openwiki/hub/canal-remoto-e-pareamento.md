---
type: architecture
title: Canal remoto, pareamento e dispositivos
description: Identidade Ed25519/X25519 do Hub, handshake assinado, quadros ChaCha20-Poly1305, pareamento por código descartável, concessões e revogação de aparelhos.
tags: [remote, channel, pairing, devices, crypto]
verified:
  - by: openwiki/0.9.0
    at: 2026-11-30T03:22:14.857Z
sources:
  - id: openwiki-source-c9c61237a04e5b494a7a69ad
    resource: repo://host/src/api/devices.rs
  - id: openwiki-source-3ace8995c6ab234d85720486
    resource: repo://host/src/hub.rs
  - id: openwiki-source-9f68c4ac6b044d77de409dc9
    resource: repo://host/src/remote/channel.rs
  - id: openwiki-source-c0e76d64a8b2c2b5cd8e2663
    resource: repo://host/src/remote/crypto.rs
  - id: openwiki-source-b508a433ac35b28e885f74e1
    resource: repo://host/src/remote/identity.rs
  - id: openwiki-source-98e0c446d041237b5bd37430
    resource: repo://host/src/store/devices.rs
generated: { by: "coding-agent", at: "2026-11-30T03:22:14.857Z" }
---

# Canal remoto, pareamento e dispositivos

## Identidade do computador

A identidade de longo prazo mora em `identity.json`, fora do banco e com modo `0600`: uma chave Ed25519 de assinatura e uma X25519 de caixa. O ID do computador é `base64url(SHA-256(chave pública Ed25519)[0..16])`. Arquivo danificado é erro, nunca identidade nova; apagar o arquivo equivale a virar outro computador e exige parear os telefones de novo.

## Handshake e quadros

O canal é E2E. O aparelho manda `hello` assinado com efêmera X25519; o Hub responde `welcome` assinado com Ed25519, usando o hash do transcript como salt HKDF e derivando chaves separadas por direção. O X25519 recusa chave pública de ordem baixa. Os quadros são ChaCha20-Poly1305 com contador e AAD, fatiados em blocos de até 256 KiB; contador fora de ordem ou tag inválida fecha com erro de protocolo, e o canal é renovado antes de 2^32 quadros.

Depois do `welcome`, cada pedido volta a conferir o aparelho antes de executar; mudanças na tabela de dispositivos e fim de concessão também reavaliam o canal. Um aparelho revogado é fechado imediatamente.

### Modo restrito de inscrição

Um aparelho pareado com controle, ou com escopo de sessão A2 pelo relay, pode pedir `composioEnrollmentIdentity` na primeira mensagem cifrada a um Hub vinculado. A resposta traz o `hostId` para `sessionAuthenticate`, que exige o mesmo identificador e prova de posse do canal. O compromisso do A2 oficial é distinto do legado: só após conferir a revelação o Hub pode aprovar o pedido, gravando apenas o escopo de sessão A2. O desktop compara o código antes de gravar o pin; a sessão prova a mesma chave e o grant desse recibo ao Hub. A transação associa o titular verificado à geração vigente, sem conceder acesso geral. No A2 oficial, desafio e confirmação só entram pelo canal dedicado via relay, com sessão do titular, prova de posse, `workspaceEpoch` e contexto administrativo assinado. O caminho com controle continua limitado à sessão, ao desafio e à confirmação. Outros métodos, assinaturas e cancelamentos fecham o canal.

O app oficial para Mac envia o envelope do Worker nas duas chamadas A2. A configuração administrativa do Hub fica fora desse envelope; a confirmação nativa precede as assinaturas, e a inscrição não aumenta o escopo do aparelho. Quando há uma marca local de confirmação pendente, a retomada consulta apenas o Worker e não abre outro canal A2. O app implementa a consulta do comprovante de retirada para o resumo e a geração exatos da marca, mesmo sem a chave pareada. Os testes de canal, confirmação e consulta são separados; o ensaio de ponta a ponta no Mac oficial com Worker ainda falta.

### Modo de atestado do Composio gerenciado

`composioExecutionChallenge`, `composioExecutionAuthorize` e `composioExecutionBindSpace` ficam fora do despacho geral e da inscrição. A primeira mensagem, com apenas o Space local, abre o modo somente pelo relay com concessão A2, chave pareada e vínculo pessoal. A segunda consome o desafio e confere o atestado de canal do Worker antes de devolver uma prova assinada com identificador novo e prazo para a rota de vínculo. O consumo desse identificador por HTTPS faz parte do contrato externo do Worker. A terceira confere o atestado do Space para essa prova, grava a associação e fecha a conexão. O Hub reconfere a época capturada pelo canal nas três fases. Qualquer outro método ou mensagem com assinatura, cancelamento ou prova de posse é erro de protocolo. A via não emite sessão nem credencial e não executa ferramentas.

## Autorização de aparelho

`authorize` distingue dispositivo local de dispositivo de conta. Local continua valendo enquanto não for revogado; aparelho de conta só vale enquanto a nuvem confirmou o estado na conexão atual e a concessão (`lease_until`) não venceu. Uma origem pessoal já possuída não é readmissão de uso: cai em `LeaseExpired`. Posse de workspace bloqueado vira `Revoked`.

Os escopos são `control`, `screen`, `webChat`, `executor` e `owner.devices`. A tabela de RPC traduz cada escopo em classes de acesso; o perfil Web Chat é ainda restrito a uma allowlist.

## Pareamento

O código de pareamento é 16 bytes aleatórios em base64url, mostrado no computador, válido por 10 minutos, com no máximo cinco códigos vivos; o mais antigo cai. O resgate é de uso único e compara em tempo constante com todos os códigos vivos. As tentativas são limitadas a 3 por minuto por origem e 10 por minuto no total.

O canal de pareamento aceita exatamente um `pair`, responde e fecha com `4100`. O pedido exige nome de até 100 caracteres e plataforma `ios`, `macos` ou `android` — `web` só com sessão vinculada —, além do código. O aparelho pareado por QR nasce `local`; sem sessão de nuvem recebe `Control` e `Screen`. A Web recebe só `WebChat`, com concessão de 24 horas, e a reconexão revalida o formato exato dessa concessão.

O cadastro do executor de um computador (`redeem` em `host/src/computers/pairing.rs`) é outro caminho: exige nome de até 100 caracteres e plataforma `macos`, `linux` ou `windows`, e recusa uma chave já cadastrada.

Sem código vivo, o Hub recusa com `PairingClosed` antes de qualquer criptografia. Código expirado, assinatura ruim, versão incompatível e excesso de tentativas têm códigos de recusa e de fechamento próprios; o app mostra uma mensagem fixa para cada um. O código de confirmação de seis dígitos (SAS) é derivado das chaves e nonces e pode ser conferido nas duas telas.

## Revogação

`revokeDevice` é uma ação local com escopo `owner.devices` quando vem de aparelho. Revogar remove o aparelho e seus tickets, mantém a chave bloqueada, sobe o epoch do workspace, encerra streams e canais abertos e avisa os demais canais. Parear a mesma chave de novo atualiza o registro.
