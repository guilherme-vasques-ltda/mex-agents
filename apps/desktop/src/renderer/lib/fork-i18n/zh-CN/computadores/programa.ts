// 本机执行器即将运行的程序在应用中的确认卡片。完整键名；docs/guides/idiomas.md。
import type { Traducao } from '../../index.ts'
import type { textos as fonte } from '../../pt-BR/computadores/programa.ts'

export const textos: Traducao<typeof fonte> = {
  'programaLocal.titulo': '要在这台电脑上运行程序吗？',
  'programaLocal.pede': '{bot} 请求在这台电脑上运行“{programa}”。',
  'programaLocal.pedeSemBot': '有机器人请求在这台电脑上运行“{programa}”。',
  'programaLocal.caminho': '程序：{caminho}',
  'programaLocal.argumentos': '参数：',
  'programaLocal.semArgumentos': '没有参数。',
  'programaLocal.pasta': '工作文件夹：{pasta}',
  'programaLocal.tempo': '最长时间：{segundos} 秒',
  'programaLocal.motivo': '说明的原因：{motivo}',
  'programaLocal.aviso': '不经过 shell：每个参数都会原样传给程序，与上面显示的完全一致。只有在你认得这个请求时才允许。',
  'programaLocal.permitir': '仅允许这一次',
  'programaLocal.negar': '拒绝',
}
