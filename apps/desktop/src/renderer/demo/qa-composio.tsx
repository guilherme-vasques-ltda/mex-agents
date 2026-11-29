import './bridge'
import { createRoot } from 'react-dom/client'
import type { Entry } from '@shared/models'
import { composioSimulado } from './fake-composio'
import { ConexoesNuvem } from '../views/fork/mercado/fork-ConexaoNuvem'
import { Ficha } from '../views/fork/mercado/Ficha'
import { servico } from '../views/fork/mercado/dados-de-teste'
import { ChatRow } from '../views/thread/ChatRows'
import { idiomaPref } from '../lib/fork-i18n/estado'
import { appearancePrefs, startAppearance } from '../lib/appearance'
import '../styles/tokens.css'
import '../styles/fonts.css'
import '../styles/theme.css'
import '../views/marketplace/marketplace.css'
import '../views/fork/mercado/mercado.css'

const q = new URLSearchParams(location.search)
const simulado = composioSimulado(q.has('desligado') ? 'desligada' : q.has('expirado') ? 'expirada' : q.has('pendente') ? 'pendente' : 'ativa')
const ficha = servico('google-gerenciado', 'Google', { fonte: 'composio', tipos: [], emBreve: q.has('em-breve') ? 'Ainda não disponível' : null })
const entry: Entry = {
  id: 'proposta-google', conversationId: 'conversa-exemplo', botId: 'bot-exemplo', kind: 'notice',
  seq: 1, rev: 0, turn: 1, createdAt: 0, updatedAt: 0, data: { catalogProposal: { kind: 'connection', status: 'pending' } },
}
idiomaPref.set('pt-BR')
appearancePrefs.theme.set('light')
startAppearance()
document.body.style.cssText = 'margin:0;padding:24px;background:var(--canvas);'
createRoot(document.getElementById('root')!).render(<main style={{ maxWidth: 780 }}>
  <ConexoesNuvem.Provider value={(alvo) => {
    const confere = alvo.origem === 'catalogo' ? alvo.servico === ficha.id
      : alvo.card === entry.id && alvo.conversa === entry.conversationId
    return confere ? simulado : null
  }}>
    {q.has('conversa')
      ? <ChatRow chat={null} entry={entry} groupStart openTrace={() => {}} />
      : <Ficha servico={ficha} prazoDias={90} aoVoltar={() => {}} aoGerenciar={() => {}} />}
  </ConexoesNuvem.Provider>
</main>)
