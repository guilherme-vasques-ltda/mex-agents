import type { Traducao } from '../../index.ts'
import type { textos as fonte } from '../../pt-BR/conversa/pdfSenha.ts'

export const textos: Traducao<typeof fonte> = {
  'conversa.pdfSenha.titulo': 'PDF con contraseña',
  'conversa.pdfSenha.texto': 'Este PDF está protegido con contraseña. Escribe la contraseña para que el bot lea el texto.',
  'conversa.pdfSenha.aviso': 'Con la contraseña, el texto extraído se guarda sin la protección del PDF, junto al adjunto, y va al motor y al modelo cuando se usa el adjunto. La contraseña no se guarda.',
  'conversa.pdfSenha.campo': 'Contraseña del PDF',
  'conversa.pdfSenha.abrir': 'Abrir',
  'conversa.pdfSenha.semSenha': 'Enviar sin la contraseña',
  'conversa.pdfSenha.errada': 'Contraseña incorrecta. Inténtalo de nuevo.',
  'conversa.pdfSenha.limite': 'Demasiados intentos. Espera unos minutos e inténtalo de nuevo.',
  'conversa.pdfSenha.falhou': 'No se pudo confirmar la contraseña con el Hub. El mensaje no se envió.',
}
