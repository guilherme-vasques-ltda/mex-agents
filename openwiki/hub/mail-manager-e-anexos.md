---
type: system
title: Mail Manager e anexos
description: Permissões de e-mail por caixa e participante validadas no Hub, e a limpeza de anexos lidos com senha que nenhuma mensagem chegou a citar.
tags: [mail, permissoes, anexos, limpeza]
---

# Mail Manager e anexos

## Mail Manager

O Mail Manager decide, no Hub e a cada operação, o que cada participante pode fazer numa caixa. São três permissões independentes: `View` (lista, busca, prévia, corpo, anexos e aviso de mensagem nova), `Send` (escrever novo; responder no fio exige também `View`) e `Delete` (mover para a lixeira com uma referência já obtida; não existe apagar de vez). Tudo é negado até alguém conceder, e administrar a caixa (conectar, conceder, revogar) não dá leitura. Revogar vale para a próxima operação, e repetir um efeito com a mesma chave não o repete.

As mensagens e os anexos são citados por referências opacas (`MessageRef`, `AttachmentRef`) emitidas pelo Hub e presas à caixa. A referência não carrega autoridade: quem a usa passa de novo pela permissão da caixa.

Neste recorte não há transporte real de e-mail: as operações falam com um `MailBackend`, e os testes usam caixas e identidades fictícias. O participante pode ser um bot ou uma pessoa, mas o Hub ainda não tem identidade de pessoa, então toda concessão a pessoa é recusada. Autorizar a operação não substitui a aprovação de cada efeito externo, que fica com quem ligar o transporte.

## Anexos lidos com senha e limpeza

Quando o app lê um anexo com senha, a prévia fica guardada até uma mensagem a citar. Se nenhuma mensagem citar essa prévia por mais de uma hora (`UNSENT_TTL`), o envio é tratado como abortado, por exemplo porque a resposta do `unlockUpload` se perdeu. Uma varredura apaga o texto lido dessas prévias nas raízes de todos os bots e nas pastas do inventário; ela roda na partida e a cada cinco minutos com o Hub aberto, então a prévia sem mensagem some em até uma hora mais cinco minutos.

A varredura e o envio não se atropelam: o `send` confere os anexos e grava a mensagem que os cita sob a trava de leitura, e a varredura escolhe e apaga sob a trava de escrita. Assim ela nunca apaga um anexo entre a conferência e a gravação da mensagem.

## Lacunas

- Nenhum transporte real de e-mail está ligado neste repositório; só o contrato de permissões é provado.
- O texto que o app mostra ao usuário sobre prévia expirada não está coberto aqui.
