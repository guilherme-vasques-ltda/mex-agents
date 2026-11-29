import { superficieIdioma, useIdioma, useT } from '../../../lib/fork-i18n/estado'
import '../contas-ia/contas-ia.css'

const ITENS = ['mcp_servers', 'hooks', 'notify'] as const

/** Só informa o que o Hub viu no config.toml do Codex; as aprovações continuam nas regras do Hub. */
export function ConfigDoCodex({ itens }: { itens: readonly string[] }) {
  const t = useT()
  const idioma = superficieIdioma(useIdioma())
  const vistos = ITENS.filter((item) => itens.includes(item))
  if (!vistos.length) return null
  return (
    <details className="conta-motor-codex" {...idioma}>
      <summary>{t('botSettings.codex.aviso')} <span className="plain-link small">{t('botSettings.codex.detalhes')}</span></summary>
      <p>{t('botSettings.codex.explicacao')}</p>
      <ul>{vistos.map((item) => <li key={item}>{t(`botSettings.codex.item.${item}`)}</li>)}</ul>
    </details>
  )
}
