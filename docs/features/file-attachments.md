# Anexos — Mexerica

Files travel in both directions: users attach inputs, and bots explicitly share generated outputs.

- Composer: the **+** button left of the message box. iPhone: a menu with Photos (sent as JPEG) and
  Files (plus Paste when the clipboard has an image); desktop: an open panel. Files and images can
  also be dropped on the box or pasted: ⌘V / Ctrl+V on the desktop takes a copied image or file
  (`apps/desktop/src/renderer/views/thread/Composer.tsx`); on the iPhone through Paste in the
  + menu.
  HEIC/TIFF/BMP become JPEG (`OutgoingFile.prepared`, `Thread/Attachments.swift`). Picked files show as chips above
  the text and can be removed; a message can be files only. Group chats take files too: they're
  kept in the group's uploads folder and listed to each member under the message. Up to 100 MB per file.
  No desktop da Mexerica, a colagem captura os arquivos durante o evento, prefere os arquivos nativos e usa os capturados se a leitura nativa estiver vazia ou falhar. Arquivos ilegíveis, inclusive pastas, são ignorados individualmente; os demais mantêm ordem e bytes. Os anexos continuam removíveis e não são enviados automaticamente. A leitura nativa real depende da plataforma. Texto de arquivos é conteúdo externo, não autoridade. Os anexos do rascunho acompanham a troca de conversa no desktop: ao voltar, continuam na conversa de origem, isolados por conta, computador e espaço. Remover um anexo ou enviar a mensagem limpa esse anexo do rascunho; voltar à conversa não o envia novamente. Esses arquivos ficam apenas na memória deste processo e não são recuperados ao encerrar o app. Excluir a conversa ou descartar o contexto da conta/computador também limpa os anexos pendentes.

- Upload: `upload {botId, uploadId, name, offset, data (base64), done}`, 384 KiB per call so each
  stays under the channel's 1 MiB message limit. A repeated chunk is accepted (retry); anything out
  of order is refused. Then `send {…, attachments: [uploadId]}`; the text may be empty.
- Storage (`host/src/chat/uploads.rs`): `<workspace>/uploads/<uploadId>/<name>` for a personal
  workspace (so reading needs no extra approval), otherwise
  `~/.codync/bots/<bot>/uploads/<uploadId>/<name>`. Only UUID ids and plain file names are accepted.
- The agent gets the message text plus an "Attached files" list of absolute paths and reads them with
  its own tools (Claude and Codex read images too). The entry keeps `attachments: [{id, name, size}]`
  for display.
- Files don't go through the relay mailbox: while the computer is offline, a message with files
  waits in the composer's send button (disabled) instead. A failed send keeps its files on the device
  for Resend until the app quits.
- Chat: images show as pictures (tap for full size), other files as cards. Other devices fetch a
  sent file with `readUpload {botId, uploadId, offset}` (384 KiB chunks) and cache it; the sender
  caches its own copy at upload.
- Desktop da Mexerica: ao clicar na miniatura de uma imagem enviada, a prévia mostra a imagem inteira, preservando a proporção. Imagens grandes encolhem para caber abaixo do título, inclusive ao redimensionar a janela; imagens pequenas mantêm seu tamanho natural. A folha continua em 720 × 560, limitada pela janela, com título e fechar acessíveis.
- Terminal UI: dragging a file onto the terminal pastes its path, which becomes an attachment (⌫ on
  an empty draft removes the last one); sent files show as `▤ name size` lines. It uploads with the
  same `upload` chunks.
- A files-only message previews in the roster as its file names.

## Como o Hub prepara o anexo

Quando o upload termina, o Hub prepara o anexo num processo isolado, com limite de tempo, memória e tamanho. O resultado fica em `.mexerica-prepared.json`, na pasta do upload. O prompt do motor leva esse material preparado.

- **Formato pelo conteúdo.** O leitor é escolhido primeiro pelos primeiros bytes do arquivo. Quando eles não indicam um formato binário conhecido, uma extensão conhecida decide o leitor: um CSV salvo como `.txt` é lido como texto, e o mesmo conteúdo salvo como `.csv` é lido como tabela. PDF, imagens (PNG, JPEG, GIF, WebP), vídeo (MP4/MOV), Word (.docx), Excel (.xlsx/.xls) e CSV têm leitor próprio. Qualquer outro arquivo cujo conteúdo seja texto (`.json`, `.log`, `.py`, `.html`, sem extensão…) é lido como texto. Quando o leitor difere da extensão, o bot vê `lido_como`.
- **Cobertura exata.** A prévia tem até 24 KiB por anexo, e o bot sabe exatamente qual parte foi lida. No PDF, por exemplo, `páginas 1 a 7 de 30; fora da prévia: 8 a 30`. No texto e no CSV, `linhas 1 a 412 de 5000`. Uma página de PDF cujo texto não pode ser extraído fica marcada como não lida, e as outras continuam.
- **Motivo da falha.** Quando o preparo não funciona, o bot recebe o motivo e o explica ao usuário: `protegido_por_senha`, `senha_incorreta`, `corrompido`, `grande_demais`, `tempo_esgotado`, `memoria`, `fila_cheia`, `formato_nao_suportado`, `texto_ilegivel`, `previa_nao_confirmada`, `falha_interna` ou `sem_previa`. Quando a leitura dá certo, os códigos são `lido`, `parcial`, `paginas_nao_lidas` ou `sem_texto`.
- **PDF com senha.** Quando o PDF pede senha, o Hub responde ao upload com `needsPassword: true` e o app abre um campo de senha antes de enviar a mensagem. O app manda a senha pelo método RPC `unlockUpload` (`botId`, `uploadId`, `password`, até 256 bytes), e o Hub prepara o PDF de novo. A resposta é `{code, needsPassword}`: com a senha certa, a prévia é regravada com o texto; com a errada, o código é `senha_incorreta` e a prévia anterior fica. A senha só vai ao processo de preparo, apagada da memória depois do uso, e não fica no disco, no log, no prompt nem na resposta. São no máximo 5 tentativas a cada 10 minutos por anexo; esse limite fica na memória do Hub e recomeça quando ele reinicia. O texto extraído fica em `.mexerica-prepared.json` sem a proteção do PDF, com o mesmo acesso do anexo, e vai ao motor e ao modelo quando o anexo é usado. O PDF com senha, lido ou ainda trancado, é apagado quando nenhuma mensagem o cita mais: ao excluir a conversa extra, o bot, o grupo ou o espaço; um anexo ainda citado em outra conversa fica. O `/clear` recusa limpar mensagens com anexo. A gravação do texto lido e essas exclusões passam pela mesma barreira, então um desbloqueio que termina depois da exclusão não deixa o texto no disco. Se a resposta do `unlockUpload` se perde, o app não envia a mensagem e mostra o erro. Uma varredura roda quando o Hub abre e a cada 5 minutos: ela apaga o texto lido que nenhuma mensagem cita há mais de 1 hora, então, com o Hub aberto, ele fica no disco no máximo cerca de 65 minutos; com o Hub fechado, sai na próxima abertura. O Hub guarda no banco a pasta de cada texto lido antes de gravá-lo, e a varredura percorre essa lista, então o texto também sai quando a pasta de uploads do bot muda; se o Hub não consegue registrar a pasta, o desbloqueio falha e o PDF continua trancado, e um desbloqueio que termina depois da troca de pasta é recusado. Uma pasta só sai da lista depois que a varredura confirma que ela não tem mais texto lido. O id do anexo é comparado em minúsculas, então uma mensagem que cita o id em maiúsculas protege o anexo do mesmo jeito. A varredura roda em segundo plano e pode atrasar se o Hub estiver ocupado. A mesma varredura passa também pela pasta de um bot excluído e apaga o texto lido que sobrou ali. O `send` confere os anexos e grava a mensagem sem que a varredura apague nada nesse meio; se o texto lido já tinha sido apagado, o `send` é recusado e nada é enviado; no app, a mensagem fica como não enviada, e o Tentar de novo manda o arquivo outra vez.
- **Recibo.** A cada envio ao motor, o Hub registra em `.mexerica-recibo.json`, na pasta do upload, o formato (só de uma lista fixa de extensões; as outras aparecem como `outro`), como o arquivo foi lido, o motivo, a cobertura e quantos bytes da prévia foram enviados. Ficam os 20 envios mais recentes. O recibo não guarda o conteúdo nem o nome do arquivo, e o log do Hub registra o mesmo resumo. Os dois arquivos somem junto com a pasta do anexo.

### PDF com senha, no app

Quando você anexa um PDF protegido por senha, o app abre um campo para digitar a senha antes de enviar a mensagem:

- Com a senha certa, o bot recebe o texto do PDF na mesma mensagem.
- Com a senha errada, o campo avisa e você pode tentar de novo, até 5 vezes a cada 10 minutos.
- Em **Enviar sem a senha**, a mensagem segue e o bot recebe o motivo `protegido_por_senha`.
- Se o app não recebe a resposta do Hub (a conexão caiu, demorou demais ou o Hub reiniciou), a mensagem não é enviada e o app mostra o erro. Envie de novo para tentar outra vez.

A senha não fica guardada e não vai para o bot nem para o modelo. O texto lido fica junto do anexo, sem a proteção do PDF, e vai para o modelo quando o anexo é usado. Ele é apagado quando nenhuma mensagem cita mais o anexo, por exemplo ao excluir a conversa extra, o bot, o grupo ou o espaço.

## Files from a bot

In its own chat, a bot calls the built-in chat MCP tool
`send_file {path, name?}`. Paths may be absolute or relative to its working directory.
The optional name is a display filename without folders. Any regular file type is
accepted, including binary, hidden, extensionless and empty files, up to 100 MiB.
Directories and special files are refused. Group, routine and delegated turns cannot
publish files.

Before sharing, the host masks exact matches of values saved in local vault logins
in plain UTF-8 text with a fixed marker that does not identify any login, and
replaces a matching display filename. A binary with a
matching value is refused. This does not resolve values from external vaults or
detect transformed values.

The host writes a snapshot into `~/.codync/bots/<bot>/files/<fileId>` and records
its byte size and SHA-256 before publishing a final agent entry with
`files: [{id, name, size, sha256}]`. Copying runs outside the bot actor; Stop,
reconfiguration, timeout and turn completion cancel unpublished copies. A success
response means the file message is already saved. Check the conversation before
retrying an interrupted publication, to avoid duplicate messages.

Snapshots remain available after the original is edited, removed, or its workspace
changes, and after a host restart. Storage follows the host data directory rather
than the bot working directory. Generated files are separate from input uploads;
`attachments` and `readUpload` retain their existing meaning. Older clients show
the entry's filename/size text fallback. No version or compatibility floor changes.

The authenticated `readFile {entryId, fileId, offset}` API requires a nonnegative
integer offset within the saved size and a file belonging to that final agent entry
in an undeleted bot's own chat. Existing caller permissions apply: paired
clients need Control access. It returns `{data: <base64>, size}` in chunks of at most
384 KiB over loopback, SSH, direct encrypted and relay transports.

Updated clients show a filename, size, file icon and download action. File extension
only selects the icon; it never restricts saving or changes bytes. Desktop uses its
native Save dialog, iPhone hands the verified temporary file to the native share
sheet (including Save to Files), and the terminal's selected-message `f` action saves
to Downloads without replacing existing files. Progress and errors appear alongside
the action; cancel stops further reads, discards late responses and removes partial
files. Retry starts from zero. Account/computer retirement cancels its transfers.
Downloads use bounded memory and check size and SHA-256 before save/export.

This feature adds no previews, inline viewers, folder packaging, background transfers,
persistent resume, Android or Watch UI. Existing bots do not publish workspace files
automatically: they must call `send_file`.
