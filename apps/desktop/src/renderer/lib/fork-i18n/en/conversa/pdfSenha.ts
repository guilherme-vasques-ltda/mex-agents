import type { Traducao } from '../../index.ts'
import type { textos as fonte } from '../../pt-BR/conversa/pdfSenha.ts'

export const textos: Traducao<typeof fonte> = {
  'conversa.pdfSenha.titulo': 'Password-protected PDF',
  'conversa.pdfSenha.texto': 'This PDF is password-protected. Enter the password so the bot can read its text.',
  'conversa.pdfSenha.aviso': "With the password, the extracted text is kept without the PDF's protection, next to the attachment, and goes to the engine and the model when the attachment is used. The password is not kept.",
  'conversa.pdfSenha.campo': 'PDF password',
  'conversa.pdfSenha.abrir': 'Open',
  'conversa.pdfSenha.semSenha': 'Send without the password',
  'conversa.pdfSenha.errada': 'Wrong password. Try again.',
  'conversa.pdfSenha.limite': 'Too many attempts. Wait a few minutes and try again.',
  'conversa.pdfSenha.falhou': "Couldn't confirm the password with the Hub. The message wasn't sent.",
}
