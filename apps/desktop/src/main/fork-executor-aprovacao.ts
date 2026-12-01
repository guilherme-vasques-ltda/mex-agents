import { lstat, open, readdir, rename, unlink, writeFile } from 'node:fs/promises'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { app, dialog } from 'electron'
import { traduzir } from '../renderer/lib/fork-i18n/index.ts'
import { chaveDoArquivo, LIMITE_DO_PEDIDO, lerPedido, mostravel, pastaDeAprovacoes, resposta, type PedidoDePrograma } from '../shared/fork-executor-aprovacao'
import { idiomaDoApp } from './fork-idioma'

async function gravar(caminho: string, conteudo: string) {
  const temporario = `${caminho}.tmp-${process.pid}-${Date.now()}`
  try {
    await writeFile(temporario, conteudo, { flag: 'wx', mode: 0o600 })
    await rename(temporario, caminho)
  } catch (erro) {
    await unlink(temporario).catch(() => undefined)
    throw erro
  }
}

async function ler(caminho: string): Promise<string | null> {
  const info = await lstat(caminho)
  if (!info.isFile() || info.size > LIMITE_DO_PEDIDO) return null
  const arquivo = await open(caminho, 'r')
  try {
    return await arquivo.readFile('utf8')
  } finally {
    await arquivo.close()
  }
}

async function perguntar(pedido: PedidoDePrograma, sinal: AbortSignal): Promise<boolean | null> {
  const idioma = idiomaDoApp()
  const linhas = [
    traduzir(idioma, 'programaLocal.caminho', { caminho: mostravel(pedido.caminho) }),
    pedido.argumentos.length ? traduzir(idioma, 'programaLocal.argumentos') : traduzir(idioma, 'programaLocal.semArgumentos'),
    ...pedido.argumentos.map((a, i) => `  [${i + 1}] «${mostravel(a)}»`),
    traduzir(idioma, 'programaLocal.pasta', { pasta: mostravel(pedido.pasta) }),
    traduzir(idioma, 'programaLocal.tempo', { segundos: pedido.tempoMaximoS }),
    ...(pedido.motivo ? [traduzir(idioma, 'programaLocal.motivo', { motivo: mostravel(pedido.motivo) })] : []),
    '',
    traduzir(idioma, 'programaLocal.aviso'),
  ]
  const programa = mostravel(pedido.programa)
  if (process.platform === 'darwin') app.focus({ steal: true })
  const { response } = await dialog.showMessageBox({
    type: 'warning', signal: sinal, noLink: true, defaultId: 0, cancelId: 0,
    title: traduzir(idioma, 'programaLocal.titulo'),
    message: pedido.bot
      ? traduzir(idioma, 'programaLocal.pede', { bot: mostravel(pedido.bot), programa })
      : traduzir(idioma, 'programaLocal.pedeSemBot', { programa }),
    detail: linhas.join('\n'),
    buttons: [traduzir(idioma, 'programaLocal.negar'), traduzir(idioma, 'programaLocal.permitir')],
  })
  return sinal.aborted ? null : response === 1
}

/**
 * Mostra, como cartão nativo do app, cada pedido do executor deste computador para rodar um programa liberado, e
 * grava a resposta do dono. Sem a pasta do executor, não faz nada. Devolve como parar.
 */
export function iniciarAprovacoesDoExecutor(): () => void {
  const pasta = pastaDeAprovacoes(process.platform, process.env, homedir())
  const abertos = new Map<string, AbortController>()
  let ocupado = false
  const ciclo = async () => {
    if (!pasta || ocupado) return
    ocupado = true
    try {
      let nomes: string[]
      try {
        nomes = await readdir(pasta)
      } catch {
        return
      }
      await gravar(join(pasta, 'app.json'), JSON.stringify({ pid: process.pid, em: Date.now() })).catch(() => undefined)
      for (const [chave, controle] of abertos) {
        if (!nomes.includes(`${chave}.pedido.json`)) {
          controle.abort()
          abertos.delete(chave)
        }
      }
      for (const nome of nomes) {
        const chave = chaveDoArquivo(nome)
        if (!chave || abertos.has(chave)) continue
        const pedido = lerPedido((await ler(join(pasta, nome)).catch(() => null)) ?? '', Date.now())
        if (!pedido || pedido.chave !== chave) continue
        const controle = new AbortController()
        abertos.set(chave, controle)
        const prazo = setTimeout(() => controle.abort(), pedido.expiraEm - Date.now())
        void gravar(join(pasta, `${chave}.visto.json`), '{}')
          .then(() => perguntar(pedido, controle.signal))
          .then((permitir) => permitir === null ? undefined : gravar(join(pasta, `${chave}.resposta.json`), resposta(pedido, permitir)))
          .catch(() => undefined)
          .finally(() => clearTimeout(prazo))
      }
    } finally {
      ocupado = false
    }
  }
  const relogio = setInterval(() => void ciclo(), 1000)
  void ciclo()
  return () => {
    clearInterval(relogio)
    for (const controle of abertos.values()) controle.abort()
    abertos.clear()
  }
}
