// a conexão de contas sem sair da tela. O estado vazio do Bot de fundo e da Memória e o "Conectar outro
// motor" dos seletores abrem esta sheet ali mesmo, em vez de mandar a pessoa para Contas de IA. Reaproveita o fluxo
// de ContasDoHub (escolher, criar, conectar, chave) com a mesma ContasStore do Hub.
import { useState } from 'react'
import type { Engine, ManagedAccount } from '../../../../shared/fork-engine-accounts.ts'
import type { BotStore } from '../../../store/bot-store'
import { StoreContext, useStore } from '../../../store/context'
import { superficieIdioma, useIdioma } from '../../../lib/fork-i18n/estado'
import { FormSheet } from '../../marketplace/pieces'
import { AdicionarConexao } from './AdicionarConexao'
import { ChaveDeApi } from './ChaveDeApi'
import { ConectarConta } from './ConectarConta'
import { useContas } from './ContasDoHub'
import { NovaConta } from './NovaConta'

type Route =
  | { kind: 'pick' }
  | { kind: 'new'; engine?: Engine }
  | { kind: 'connect'; id: string }
  | { kind: 'key'; id: string }

export function ConectarInline({ host, engine, onClose }: {
  host: BotStore
  /** Motor já escolhido: entra direto na conta nova dele; ausente, a pessoa escolhe o plano. */
  engine?: Engine
  onClose: () => void
}) {
  return (
    <StoreContext.Provider value={host}>
      <FluxoConexao engine={engine} onClose={onClose} />
    </StoreContext.Provider>
  )
}

function FluxoConexao({ engine, onClose }: { engine?: Engine; onClose: () => void }) {
  const idioma = useIdioma()
  const store = useStore()
  const contas = useContas(store)
  const [route, setRoute] = useState<Route | null>(() => (engine ? { kind: 'new', engine } : { kind: 'pick' }))
  const routed = route && (route.kind === 'connect' || route.kind === 'key') ? contas.account(route.id) : null

  return (
    <FormSheet language={superficieIdioma(idioma)} open={route !== null && (route.kind === 'new' || route.kind === 'pick' || routed !== null)} onClose={onClose} width={560} height={580} fixed>
      {route?.kind === 'pick' ? (
        <AdicionarConexao contas={contas} onPlano={(e) => setRoute({ kind: 'new', engine: e })} onClose={onClose} />
      ) : route?.kind === 'new' ? (
        <NovaConta
          contas={contas}
          initialEngine={route.engine}
          onCreated={(account: ManagedAccount, kind) => setRoute(kind === 'api' ? { kind: 'key', id: account.id } : { kind: 'connect', id: account.id })}
          onClose={onClose}
        />
      ) : route?.kind === 'connect' && routed ? (
        <ConectarConta key={routed.id} contas={contas} account={routed} reconnect={false}
          onKey={() => { contas.learnKind(routed.id, 'api'); setRoute({ kind: 'key', id: routed.id }) }} onClose={onClose} />
      ) : route?.kind === 'key' && routed ? (
        <ChaveDeApi key={routed.id} contas={contas} account={routed} onClose={onClose} />
      ) : null}
    </FormSheet>
  )
}
