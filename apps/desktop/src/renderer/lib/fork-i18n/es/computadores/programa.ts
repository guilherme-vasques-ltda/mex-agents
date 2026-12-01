// tarjeta de la app para un programa que el ejecutor de esta computadora va a correr. Claves completas; docs/guides/idiomas.md.
import type { Traducao } from '../../index.ts'
import type { textos as fonte } from '../../pt-BR/computadores/programa.ts'

export const textos: Traducao<typeof fonte> = {
  'programaLocal.titulo': '¿Ejecutar un programa en esta computadora?',
  'programaLocal.pede': '{bot} pide ejecutar «{programa}» en esta computadora.',
  'programaLocal.pedeSemBot': 'Un bot pide ejecutar «{programa}» en esta computadora.',
  'programaLocal.caminho': 'Programa: {caminho}',
  'programaLocal.argumentos': 'Argumentos:',
  'programaLocal.semArgumentos': 'Sin argumentos.',
  'programaLocal.pasta': 'Carpeta de trabajo: {pasta}',
  'programaLocal.tempo': 'Tiempo máximo: {segundos} s',
  'programaLocal.motivo': 'Motivo indicado: {motivo}',
  'programaLocal.aviso': 'Sin shell: cada argumento llega al programa exactamente como se muestra arriba. Permítelo solo si reconoces este pedido.',
  'programaLocal.permitir': 'Permitir esta vez',
  'programaLocal.negar': 'Denegar',
}
