import './bridge'
import { useState } from 'react'
import { createRoot } from 'react-dom/client'
import type { Entry } from '@shared/models'
import { composioSimulado, substituicoesComposioSimulado } from './fake-composio'
import { ConexoesNuvem } from '../views/fork/mercado/fork-ConexaoNuvem'
import { ComposioPropriaOrigem } from '../views/fork/mercado/fork-ComposioPropria'
import type { ComposioPropria } from '../views/fork/mercado/api'
import type { HostClient } from '../client/host-client'
import { Ficha } from '../views/fork/mercado/Ficha'
import { Catalogo } from '../views/fork/mercado/Catalogo'
import type { Servico } from '../views/fork/mercado/tipos'
import { catalogo, servico, tipo } from '../views/fork/mercado/dados-de-teste'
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
const ficha = servico('google-gerenciado', 'Google', { fonte: 'composio', tipos: [], emBreve: q.has('em-breve') ? 'Ainda não disponível' : null, conferenciaVigente: !q.has('vencida') })
const microsoft = composioSimulado(q.has('desligado') ? 'desligada' : 'ativa', 'Microsoft')
const gmail = servico('gmail', 'Gmail', { fonte: 'mexerica', tipos: [tipo([], {
  tipo: 'oficial_app', auth: { modo: 'app_proprio', provedor: 'google', emissor: 'https://google.example.invalid', guia: [] },
})] })
const dados = { ...catalogo([
  ficha,
  servico('microsoft-gerenciado', 'Microsoft', { fonte: 'composio', tipos: [] }),
  gmail,
  servico('outlook', 'Outlook', { fonte: 'mexerica' }),
  servico('canva', 'Canva', { fonte: 'mexerica' }),
]), nuvem: { disponivel: !q.has('desligado') && !q.has('nuvem-indisponivel'), substituicoes: substituicoesComposioSimulado } }
const entry: Entry = {
  id: 'proposta-google', conversationId: 'conversa-exemplo', botId: 'bot-exemplo', kind: 'notice',
  seq: 1, rev: 0, turn: 1, createdAt: 0, updatedAt: 0, data: { catalogProposal: { kind: 'connection', status: 'pending' } },
}
const gerenciada: ComposioPropria = { spaceId: 'space-exemplo', modo: 'gerenciada', configurada: false, final: null, erro: null, apps: [] }
let propria: ComposioPropria = gerenciada
const clientePropria = { call: async (metodo: string, corpo: { chave?: string }) => {
  if (metodo === 'composioPropriaSalvar') {
    if (corpo.chave?.includes('revogada')) throw new Error('chave_recusada: recusada')
    propria = { ...gerenciada, modo: 'propria', configurada: true, final: corpo.chave?.slice(-4) ?? null,
      apps: [{ toolkit: 'gmail', nome: 'Gmail', ativas: 1, expiradas: 1 }, { toolkit: 'slack', nome: 'Slack', ativas: 2, expiradas: 0 }] }
  }
  if (metodo === 'composioPropriaRemover') propria = gerenciada
  return propria
} } as unknown as HostClient
idiomaPref.set('pt-BR')
appearancePrefs.theme.set('light')
startAppearance()
document.body.style.cssText = 'margin:0;padding:24px;background:var(--canvas);'
function DemoComposio() {
  const [aberta, abrir] = useState<Servico | null>(q.has('catalogo') ? null : ficha)
  return <main style={{ maxWidth: 780 }}>
    <ConexoesNuvem.Provider value={{
      conexao: (alvo) => {
        if (alvo.origem === 'conversa') return alvo.card === entry.id && alvo.conversa === entry.conversationId ? simulado : null
        return alvo.servico === ficha.id ? simulado : alvo.servico === 'microsoft-gerenciado' ? microsoft : null
      },
    }}>
      {q.has('conversa') ? <ChatRow chat={null} entry={entry} groupStart openTrace={() => {}} />
        : aberta ? <ComposioPropriaOrigem.Provider value={q.has('propria') ? { client: clientePropria, hubId: 'hub-demo' } : null}>
          <Ficha servico={aberta} prazoDias={90} aoVoltar={() => abrir(null)} aoGerenciar={() => {}} />
        </ComposioPropriaOrigem.Provider>
        : <Catalogo catalogo={dados} contas={[]} cofreTrancado={false} contasFalharam={false} appGoogle={null} aoTentar={() => {}} aoAbrir={abrir} aoAbrirGoogle={() => abrir(gmail)} />}
    </ConexoesNuvem.Provider>
  </main>
}

createRoot(document.getElementById('root')!).render(<DemoComposio />)
