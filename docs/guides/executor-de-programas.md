# Programas no computador escolhido

O bot pode pedir para rodar, no seu computador, um programa de linha de comando que **você liberou ali**.
Quem roda é o executor do computador (`donnabot-host executor`), o mesmo da
[planilha no computador escolhido](executor-de-planilha). O Hub não aprova nada sozinho: cada execução
mostra um cartão no próprio computador e só roda se você permitir ali.

Funciona no macOS, no Linux e no Windows. Os testes automáticos cobrem as regras do pedido e a execução do
processo; o fluxo completo pelo cartão do app ainda não tem teste automático em cada sistema.

## Para quem usa

### 1. Libere o programa

No computador, com o executor já cadastrado no Hub (`enroll`), rode:

```sh
donnabot-host executor allow-program --program rg
```

`--program` aceita o caminho absoluto ou só o nome (procurado no `PATH`). Use `--name` para escolher o
nome pelo qual o bot pede o programa; o padrão é o nome do arquivo sem `.exe` (`rg.exe` vira `rg`). O executor mostra o caminho real e a
impressão digital (SHA-256) do arquivo e pede que você digite `LIBERAR`.

- Shells conhecidos (`sh`, `bash`, `zsh`, `cmd`, `powershell` e outros) não podem ser liberados; a conferência é pelo
  nome do arquivo.
- No Windows só entram arquivos `.exe`. Arquivos `.bat` e `.cmd` são recusados, porque passam pelo `cmd.exe`.
- Se o arquivo mudar (atualização, troca), a liberação deixa de valer até você liberar de novo.

Para retirar: `donnabot-host executor disallow-program --name rg`. O comando `status` lista o que está liberado.

### 2. Deixe o executor rodando

```sh
donnabot-host executor run
```

O executor anuncia ao Hub só os **nomes** dos programas liberados. Quando o bot pede um deles, você confirma
no próprio computador:

- **Mac, Windows ou Linux com interface gráfica:** deixe o app Mexerica aberto. Aparece uma janela do app com o
  programa (caminho completo), cada argumento, a pasta de trabalho e o tempo máximo. Clique em permitir para
  rodar só aquela execução. Negar, fechar a janela ou não responder no prazo nega. **Com o app fechado, o pedido
  é negado**, mesmo que o executor esteja num terminal.
- **Linux sem interface gráfica:** o cartão aparece no terminal do executor. Para permitir, digite `RODAR`
  seguido do código mostrado; qualquer outra resposta, ou nenhuma no prazo, nega. Sem terminal interativo (por
  exemplo, executor como serviço) e sem o app de desktop aberto, não há onde confirmar e todo pedido é negado.

O app só vê os pedidos do executor que usa a pasta de estado padrão (sem `--home`).

### O que o bot recebe

O código de saída, a saída padrão e a saída de erro, até 24 KiB juntas (com aviso quando corta). Essa saída é
marcada como conteúdo externo para o bot. Se o programa passar do tempo máximo (padrão 30 s, até 120 s), o
executor encerra o grupo de processos dele (o job object no Windows).

## Para quem desenvolve

### A ferramenta `run_program`

Definida em `host/src/computers/tools.json`. O Hub não tem lista fixa de programas: ele só aceita um
`program` que o computador escolhido anuncia em `capabilities.programs`.

```json
{
  "computer": "Notebook",
  "program": "rg",
  "args": ["-n", "TODO", "src"],
  "cwd": "/home/usuario/projeto",
  "timeoutSeconds": 30,
  "reason": "procurar pendências no projeto"
}
```

`cwd` é opcional (padrão: a pasta pessoal) e precisa ser absoluto e local: caminho de rede (`\\servidor\pasta`)
ou de dispositivo é recusado. Até 64 argumentos de até 4096 caracteres cada.
O resultado traz `exitCode`, `stdout`, `stderr`, `program` (nome, caminho e SHA-256), `cwd` e, quando
corta, `truncated`. Tempo esgotado volta com `code: "timeout"` e resultado desconhecido (`state: "unknown"`,
`outcome: "unknown_outcome"`), porque o programa pode ter feito parte do trabalho.

### O que o computador garante

O código fica em `host/src/computers/helper/programas/`.

- **Liberação local:** nome, caminho absoluto resolvido (sem links) e SHA-256 do binário, guardados no estado
  do executor. Antes da confirmação, o pedido é conferido só como texto: o nome tem de estar na lista liberada e
  a pasta de trabalho tem de ser absoluta, sem `..`, fora da rede e de caminhos de dispositivo (`\\servidor`,
  `\\?\`, `\\.\`) e, no Windows, numa unidade local. Só depois do sim do dono o executor abre a pasta e confere
  caminho e hash do programa, e de novo logo antes de rodar; qualquer diferença nega.
- **Aprovação por execução, fail-closed:** o executor grava o pedido em `aprovacoes/<chave>.pedido.json`, na
  pasta de estado dele (no macOS e no Linux, só o dono lê), com uma chave aleatória e um código de uso único. O app de desktop do mesmo
  computador, que regrava `aprovacoes/app.json` a cada segundo enquanto está aberto, mostra o cartão e grava
  `<chave>.resposta.json` com `decisao: "permitir"` ou `"negar"`. Só roda se chave e código baterem e a
  decisão for permitir; arquivo estranho ou grande demais nega. O terminal (`RODAR <código>`) só conta no
  Linux sem sessão gráfica (sem `DISPLAY` nem `WAYLAND_DISPLAY`); no macOS, no Windows e com sessão gráfica, app
  fechado nega. Negado, sem resposta no prazo, ou sem nenhum dos dois: nada roda.
- **Sem shell:** o processo é criado direto, com cada argumento como está. `;`, `$()`, `|`, `*` e
  aspas chegam literais ao programa.
- **Ambiente enxuto:** o ambiente do executor é apagado; ficam só variáveis de sistema como `PATH`, `HOME`,
  idioma e pasta temporária. Nada do Hub passa para o programa. A entrada padrão é vazia.
- **Árvore de processos:** grupo de processos próprio no macOS e no Linux, job object no Windows; no prazo,
  o executor encerra esse grupo ou job. Um descendente que saia do grupo (por exemplo, com `setsid`) não é
  alcançado.
- **Saída limitada:** 16 KiB de saída padrão e o resto até 24 KiB de erro; o executor continua lendo e
  descartando o excesso para o programa não travar.

## O que não está provado

- Os testes automáticos rodam no Linux. O código de Windows e de macOS compila, mas a execução nessas
  plataformas (job object, `.exe` real, Gatekeeper) não foi provada em computador físico.
- O cartão do app é uma janela nativa (a mesma API nos três sistemas), sem Touch ID. A troca de arquivos
  entre o app e o executor tem teste automático dos dois lados, mas a janela em si não foi aberta em teste
  automático.
- Qualquer programa do mesmo usuário pode escrever na pasta de estado do executor; a garantia é contra o Hub e
  a rede, não contra outro programa que já roda como você.
- O executor confere o binário liberado, não as bibliotecas ou arquivos que ele carrega depois de aberto.
