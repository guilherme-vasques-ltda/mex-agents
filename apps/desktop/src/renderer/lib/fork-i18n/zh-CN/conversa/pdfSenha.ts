import type { Traducao } from '../../index.ts'
import type { textos as fonte } from '../../pt-BR/conversa/pdfSenha.ts'

export const textos: Traducao<typeof fonte> = {
  'conversa.pdfSenha.titulo': '受密码保护的 PDF',
  'conversa.pdfSenha.texto': '此 PDF 受密码保护。输入密码，机器人才能读取文字。',
  'conversa.pdfSenha.aviso': '输入密码后，提取的文字会在附件旁保存，不再受 PDF 的保护，并在使用附件时发送给引擎和模型。密码不会被保存。',
  'conversa.pdfSenha.campo': 'PDF 密码',
  'conversa.pdfSenha.abrir': '打开',
  'conversa.pdfSenha.semSenha': '不输入密码直接发送',
  'conversa.pdfSenha.errada': '密码错误，请重试。',
  'conversa.pdfSenha.limite': '尝试次数过多。请等几分钟再试。',
  'conversa.pdfSenha.falhou': '无法与 Hub 确认密码。消息未发送。',
}
