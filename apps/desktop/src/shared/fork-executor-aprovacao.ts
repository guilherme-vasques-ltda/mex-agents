import { posix, win32 } from 'node:path'

/**
 * Contrato com o executor de referência do Hub (`donnabot-host executor`, host/src/computers/helper/programas): o
 * executor grava `<chave>.pedido.json` na pasta `aprovacoes` do estado dele e só roda o programa se encontrar
 * `<chave>.resposta.json` com a mesma chave, o mesmo código e `decisao: "permitir"`. O app regrava `app.json` a cada
 * segundo para o executor saber que há um cartão disponível. Vale só para a pasta de estado padrão do executor.
 */
export interface PedidoDePrograma {
  chave: string
  codigo: string
  programa: string
  caminho: string
  argumentos: string[]
  pasta: string
  tempoMaximoS: number
  bot: string | null
  motivo: string | null
  expiraEm: number
}

export const LIMITE_DO_PEDIDO = 2 * 1024 * 1024
const CHAVE = /^[0-9a-f]{16}$/

/** A pasta `aprovacoes` do executor na pasta de dados do sistema (a mesma de `dirs::data_dir()` no Rust). */
export function pastaDeAprovacoes(plataforma: string, env: Record<string, string | undefined>, casa: string): string | null {
  if (plataforma === 'win32') return env.APPDATA ? win32.join(env.APPDATA, 'Mexerica', 'executor', 'aprovacoes') : null
  if (plataforma === 'darwin') return posix.join(casa, 'Library', 'Application Support', 'Mexerica', 'executor', 'aprovacoes')
  const dados = env.XDG_DATA_HOME && posix.isAbsolute(env.XDG_DATA_HOME) ? env.XDG_DATA_HOME : posix.join(casa, '.local', 'share')
  return posix.join(dados, 'Mexerica', 'executor', 'aprovacoes')
}

export function chaveDoArquivo(nome: string): string | null {
  const m = /^([0-9a-f]{16})\.pedido\.json$/.exec(nome)
  return m ? m[1] : null
}

const texto = (v: unknown, max: number): v is string => typeof v === 'string' && v.length > 0 && v.length <= max

/** Pedido malformado ou vencido não vira cartão: o executor nega sozinho quando o prazo acaba. */
export function lerPedido(conteudo: string, agora: number): PedidoDePrograma | null {
  let v: Record<string, unknown>
  try {
    const bruto: unknown = JSON.parse(conteudo)
    if (!bruto || typeof bruto !== 'object' || Array.isArray(bruto)) return null
    v = bruto as Record<string, unknown>
  } catch {
    return null
  }
  const argumentos = v.argumentos
  if (v.versao !== 1 || typeof v.chave !== 'string' || !CHAVE.test(v.chave) || !texto(v.codigo, 16)) return null
  if (!texto(v.programa, 64) || !texto(v.caminho, 4096) || !texto(v.pasta, 4096)) return null
  if (!Array.isArray(argumentos) || argumentos.length > 64 || !argumentos.every((a) => typeof a === 'string' && [...a].length <= 4096)) return null
  if (typeof v.tempoMaximoS !== 'number' || typeof v.expiraEm !== 'number' || v.expiraEm <= agora) return null
  return {
    chave: v.chave, codigo: v.codigo, programa: v.programa, caminho: v.caminho, argumentos: argumentos as string[], pasta: v.pasta,
    tempoMaximoS: v.tempoMaximoS, expiraEm: v.expiraEm,
    bot: texto(v.bot, 200) ? v.bot : null,
    motivo: texto(v.motivo, 300) ? v.motivo : null,
  }
}

/** Caracteres de controle e de direção aparecem escapados: um argumento não reescreve nem esconde o resto do cartão. */
export function mostravel(valor: string): string {
  return valor.replace(/[\u0000-\u001f\u007f-\u009f\u00ad\u034f\u061c\u180e\u200b-\u200f\u202a-\u202e\u2060-\u2069\ufeff]/g, (c) => `\\u{${c.codePointAt(0)!.toString(16)}}`)
}

export function resposta(pedido: PedidoDePrograma, permitir: boolean): string {
  return JSON.stringify({ chave: pedido.chave, codigo: pedido.codigo, decisao: permitir ? 'permitir' : 'negar' })
}
