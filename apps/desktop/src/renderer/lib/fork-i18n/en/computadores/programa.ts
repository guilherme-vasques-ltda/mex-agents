// app card for a program the executor on this computer is about to run. Full keys; docs/guides/idiomas.md.
import type { Traducao } from '../../index.ts'
import type { textos as fonte } from '../../pt-BR/computadores/programa.ts'

export const textos: Traducao<typeof fonte> = {
  'programaLocal.titulo': 'Run a program on this computer?',
  'programaLocal.pede': '{bot} asks to run “{programa}” on this computer.',
  'programaLocal.pedeSemBot': 'A bot asks to run “{programa}” on this computer.',
  'programaLocal.caminho': 'Program: {caminho}',
  'programaLocal.argumentos': 'Arguments:',
  'programaLocal.semArgumentos': 'No arguments.',
  'programaLocal.pasta': 'Working folder: {pasta}',
  'programaLocal.tempo': 'Time limit: {segundos} s',
  'programaLocal.motivo': 'Stated reason: {motivo}',
  'programaLocal.aviso': 'No shell: each argument reaches the program exactly as shown above. Allow only if you recognize this request.',
  'programaLocal.permitir': 'Allow this once',
  'programaLocal.negar': 'Deny',
}
