# Artefatos do conector Microsoft

Em uma máquina de build com Node 24, npm, gzip e GNU tar (`gtar` no macOS), gere os artefatos
para o sistema e a arquitetura do Hub. Por exemplo, para um Hub de teste no Linux x64:

```sh
node packaging/softeria/build.mjs linux-x64 /caminho/do/hub/mcp-artifacts
```

O diretório `mcp-artifacts` fica ao lado do executável do Hub. Para um pacote macOS, o diretório
deve acompanhar o Hub em `Contents/Resources`; use `darwin-arm64` ou `darwin-x64` conforme a
arquitetura. Para um Hub universal, gere os dois runtimes no mesmo diretório. Inclua o arquivo
`.LICENSE` de cada runtime. As licenças do Softeria e de suas dependências acompanham o pacote.
Para o instalador do fluxo do dono local, gere os arquivos em
`apps/desktop/build/native/mcp-artifacts` antes de empacotar o app.

O gerador confere os hashes das fontes, instala só dependências de execução e não roda scripts de
instalação do npm. O executável Node é guardado em gzip para que a assinatura do pacote macOS não
mude seus bytes. O Hub confere os hashes do Node descompactado e do pacote antes de iniciar o
login Microsoft e verifica novamente os bytes que copia para iniciar o processo. Se algum
artefato estiver ausente ou não corresponder à fixação, o Hub recusa a operação.

O processo recebe uma chave temporária para uma ponte local do Hub, nunca o token Entra. A ponte
libera apenas um GET para a ferramenta e os argumentos aprovados pelo dono local; a listagem de
ferramentas não acessa o Graph. Páginas adicionais exigem nova chamada aprovada com o cursor;
expansões de relações não previstas na curadoria são recusadas.

Desconectar remove a conta do Hub e fecha a ponte. Isso não revoga o consentimento no Entra
nem desfaz uma requisição que já chegou ao Graph.
