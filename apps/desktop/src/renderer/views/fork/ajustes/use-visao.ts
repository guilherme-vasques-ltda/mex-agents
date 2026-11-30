// Ajustes: liga o gate puro (`visaoPorSpace`) ao Hub e ao Space ativo da página. "Pessoal" é o Space Pessoal do Hub, ou
// nenhum Space ativo (o Pessoal aberto). Sem filtro próprio do cliente: só a capacidade que o Hub anunciou decide.
import type { SpaceHello } from '../../../../shared/fork-space-hello.ts'
import { useApp } from '../../../store/context'
import { visaoPorSpace, type ItemPorSpace, type Visao } from './gates-capacidades'

export function useVisaoPorSpace(item: ItemPorSpace, host: { hello: SpaceHello | null; spaces?: { personalSpaceId: string } | null; computer?: { id: string } } | null): Visao {
  const ativo = useApp().spaceMirrors.active
  const pessoal = !ativo || (!!host?.computer && ativo.computerId !== host.computer.id) || ativo.spaceId === host?.spaces?.personalSpaceId
  return visaoPorSpace(item, host?.hello ?? null, pessoal)
}
