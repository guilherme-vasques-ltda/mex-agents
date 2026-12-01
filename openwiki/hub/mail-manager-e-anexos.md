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

## Desbloqueio com senha (`unlockUpload`)

O app envia a senha de um PDF pendente ao Hub pelo RPC `unlockUpload`, com `botId`, `uploadId` e `password`, e recebe `{code, needsPassword}`. A senha é zerada ao sair do escopo e não vai ao motor, ao modelo, ao log nem ao disco.

Antes de ler o arquivo, o RPC confere que o bot está vivo, que `uploadId` é um UUID e que a autoridade de quem chamou vale naquele momento. Só um anexo com senha pendente é aceito, e cada upload tem no máximo 5 tentativas a cada 10 minutos. A contagem fica na memória do processo: um reinício a zera, então ela não barra força bruta durável.

Se o PDF abre, o Hub grava a prévia desbloqueada com `save_unlocked`, marcada com `unlocked: true`. A gravação segura a mesma barreira da exclusão de bot e só aceita a pasta que é a raiz de uploads do bot. Se a senha não abre o PDF (o código não é `lido`, `parcial`, `paginas_nao_lidas` nem `sem_texto`), nada é gravado e a resposta é `needsPassword: true`.

A limpeza tem dois caminhos. Ao apagar uma sessão, `forget_unlocked` apaga os PDFs desbloqueados ou ainda trancados que a sessão citava e que nenhuma outra mensagem cita mais. Ao apagar um bot sem contexto, a pasta de uploads dele sai do disco depois do commit da exclusão. Cada prévia desbloqueada tem um registro no `kv` com a raiz do bot, para a varredura achar a prévia mesmo depois de a raiz mudar ou o bot sair.

## Preparação de anexos

O Hub prepara o anexo antes de o modelo vê-lo, num processo separado (`__prepare-attachment`, o próprio executável do Hub), e grava o resultado ao lado do arquivo (`.mexerica-prepared.json`). Aceita pdf, docx, xlsx, xls, csv, md, txt, png, jpg, jpeg, gif, webp, mp4, mov e m4v, com entrada de até 24 MiB por arquivo. Num PDF, o texto sai por página; a página que falhou fica marcada como não lida, e a página sem texto (escaneada) é renderizada como imagem quando dá, com a cobertura dita em palavras (páginas lidas, cortadas, sem texto, em imagem, fora da prévia). Quando o usuário informa a senha do PDF, as páginas sem texto não são renderizadas. Um vídeo só pode gerar quadros de prévia quando a faixa é H.264 (`avc1`) e não é fragmentada, e ainda assim a lista pode sair vazia se o vídeo passar dos limites ou falhar na decodificação; nos outros casos a prévia traz só a duração e o tamanho.

Na hora de montar o turno, o Hub junta no prompt, no total, até 3 quadros JPEG (até 3 por anexo, mas o limite global é 3), tirados dos anexos das mensagens de usuário nas entradas daquele turno, na mesma conversa e aba (no máximo 8 anexos olhados), cada um com a etiqueta `nome: rótulo` e marcado como dado externo, não instrução; um quadro só entra se a prévia gravada ainda confere com o anexo. Se o motor não informou suporte a imagens, os quadros não vão e o prompt diz isso. A orientação fixa ao modelo manda usar o material preparado, não rodar comandos para ler o original e tratar o conteúdo do anexo como dado.
## Lacunas

- Nenhum transporte real de e-mail está ligado neste repositório; só o contrato de permissões é provado.
- O texto que o app mostra ao usuário sobre prévia expirada não está coberto aqui.
- A remoção da pasta de uploads de um grupo não tem caminho próprio provado: a exclusão de grupo não foi lida neste recorte, e `chat/group.rs` só lê a raiz para montar o prompt.
