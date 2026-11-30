// Ajustes: o estado único "o Hub deste Space ainda não tem isto" (P3 do parecer do #979): uma frase, em português simples,
// sem controles, sem "Hub", sem código de erro e sem dado de outro Space. Quem renderiza decide onde ele entra.
import { Icon } from '../../../components/Icon'
import { Text } from '../../../components/Text'
import { superficieIdioma, useIdioma, useT } from '../../../lib/fork-i18n/estado'

export function SemCapacidade() {
  const t = useT()
  const idioma = useIdioma()
  return (
    <p role="status" className="aj-sem-capacidade idioma-superficie" {...superficieIdioma(idioma)}>
      <Icon name="info.circle" size={16} />
      <Text tone="secondary" grow>{t('ajustes.semCapacidade')}</Text>
    </p>
  )
}
