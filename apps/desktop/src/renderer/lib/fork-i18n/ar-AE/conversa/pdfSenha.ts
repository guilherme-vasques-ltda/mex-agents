import type { Traducao } from '../../index.ts'
import type { textos as fonte } from '../../pt-BR/conversa/pdfSenha.ts'

export const textos: Traducao<typeof fonte> = {
  'conversa.pdfSenha.titulo': 'ملف PDF محمي بكلمة مرور',
  'conversa.pdfSenha.texto': 'ملف PDF هذا محمي بكلمة مرور. اكتب كلمة المرور ليقرأ البوت النص.',
  'conversa.pdfSenha.aviso': 'مع كلمة المرور، يُحفظ النص المستخرج بدون حماية ملف PDF بجانب المرفق، ويُرسل إلى المحرك والنموذج عند استخدام المرفق. لا تُحفظ كلمة المرور.',
  'conversa.pdfSenha.campo': 'كلمة مرور ملف PDF',
  'conversa.pdfSenha.abrir': 'فتح',
  'conversa.pdfSenha.semSenha': 'إرسال بدون كلمة المرور',
  'conversa.pdfSenha.errada': 'كلمة المرور غير صحيحة. حاول مرة أخرى.',
  'conversa.pdfSenha.limite': 'محاولات كثيرة جدًا. انتظر بضع دقائق ثم حاول مرة أخرى.',
  'conversa.pdfSenha.falhou': 'تعذر تأكيد كلمة المرور مع Hub. لم تُرسل الرسالة.',
}
