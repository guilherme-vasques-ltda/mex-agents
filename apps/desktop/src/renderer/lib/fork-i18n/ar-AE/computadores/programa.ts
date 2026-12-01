// بطاقة التطبيق لبرنامج سيشغّله المنفّذ على هذا الكمبيوتر. مفاتيح كاملة؛ docs/guides/idiomas.md.
import type { Traducao } from '../../index.ts'
import type { textos as fonte } from '../../pt-BR/computadores/programa.ts'

export const textos: Traducao<typeof fonte> = {
  'programaLocal.titulo': 'تشغيل برنامج على هذا الكمبيوتر؟',
  'programaLocal.pede': 'يطلب {bot} تشغيل «{programa}» على هذا الكمبيوتر.',
  'programaLocal.pedeSemBot': 'يطلب بوت تشغيل «{programa}» على هذا الكمبيوتر.',
  'programaLocal.caminho': 'البرنامج: {caminho}',
  'programaLocal.argumentos': 'الوسائط:',
  'programaLocal.semArgumentos': 'بلا وسائط.',
  'programaLocal.pasta': 'مجلد العمل: {pasta}',
  'programaLocal.tempo': 'المدة القصوى: {segundos} ث',
  'programaLocal.motivo': 'السبب المذكور: {motivo}',
  'programaLocal.aviso': 'بلا shell: يصل كل وسيط إلى البرنامج تمامًا كما يظهر أعلاه. اسمح فقط إذا كنت تعرف هذا الطلب.',
  'programaLocal.permitir': 'السماح هذه المرة',
  'programaLocal.negar': 'رفض',
}
