// carte de l’app pour un programme que l’exécuteur de cet ordinateur va lancer. Clés complètes ; docs/guides/idiomas.md.
import type { Traducao } from '../../index.ts'
import type { textos as fonte } from '../../pt-BR/computadores/programa.ts'

export const textos: Traducao<typeof fonte> = {
  'programaLocal.titulo': 'Lancer un programme sur cet ordinateur ?',
  'programaLocal.pede': '{bot} demande à lancer « {programa} » sur cet ordinateur.',
  'programaLocal.pedeSemBot': 'Un bot demande à lancer « {programa} » sur cet ordinateur.',
  'programaLocal.caminho': 'Programme : {caminho}',
  'programaLocal.argumentos': 'Arguments :',
  'programaLocal.semArgumentos': 'Aucun argument.',
  'programaLocal.pasta': 'Dossier de travail : {pasta}',
  'programaLocal.tempo': 'Durée maximale : {segundos} s',
  'programaLocal.motivo': 'Motif indiqué : {motivo}',
  'programaLocal.aviso': 'Sans shell : chaque argument arrive au programme exactement comme ci-dessus. N’autorisez que si vous reconnaissez cette demande.',
  'programaLocal.permitir': 'Autoriser cette fois',
  'programaLocal.negar': 'Refuser',
}
