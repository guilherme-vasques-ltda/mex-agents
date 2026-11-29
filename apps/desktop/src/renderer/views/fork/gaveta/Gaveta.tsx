import { useEffect, useState } from 'react'
import type { Bot } from '@shared/models'
import { useT } from '../../../lib/fork-i18n/estado'
import { Icon } from '../../../components/Icon'
import { Spinner } from '../../../components/Controls'
import { cliqueNoX, itensDaGaveta, type EstadoResposta } from './itens'
import { sessionTitle } from '../sessoes/estado'
import type { ChatSessions } from '../sessoes/useChatSessions'
import './gaveta.css'

const dispensadas = new Set<string>()

const ROTULO = {
  working: 'conversa.avisos.gaveta.emCurso',
  done: 'conversa.avisos.gaveta.feita',
  failed: 'conversa.avisos.gaveta.falhou',
  stopped: 'conversa.avisos.gaveta.parada',
} as const satisfies Record<EstadoResposta, string>

export function Gaveta({ bots, chatId, openSession, sessions, onOpen, onStop }: {
  bots: readonly Bot[]
  chatId: string
  openSession: string | null
  sessions: ChatSessions
  onOpen: (session: string | null) => void
  onStop: (session: string | null) => void
}) {
  const t = useT()
  const [armado, setArmado] = useState<string | null>(null)
  const [, setVersao] = useState(0)
  const itens = itensDaGaveta(bots, chatId, openSession, dispensadas)
  useEffect(() => {
    if (!armado) return
    const solta = setTimeout(() => setArmado(null), 4000)
    return () => clearTimeout(solta)
  }, [armado])
  if (!itens.length) return null
  return (
    <ul className="gaveta-respostas" aria-label={t('conversa.avisos.gaveta.titulo')}>
      {itens.map((item) => {
        const extra = item.session === null ? null : [...sessions.open, ...sessions.archived].find((s) => s.id === item.session)
        const aba = item.session === null ? t('conversa.avisos.gaveta.principal') : extra ? sessionTitle(extra, t) : t('sessions.untitled')
        const pronto = armado === item.chave
        return (
          <li key={item.chave} className={`gaveta-item gaveta-${item.estado}`}>
            <button type="button" className="gaveta-abrir" onClick={() => onOpen(item.session)} aria-label={t('conversa.avisos.gaveta.abrir', { aba })}>
              {item.estado === 'working' ? <Spinner size={12} /> : <Icon name={item.estado === 'done' ? 'checkmark' : item.estado === 'failed' ? 'exclamationmark.triangle' : 'stop.fill'} size={12} />}
              <span className="gaveta-aba">{aba}</span>
              <span className="gaveta-estado">{t(ROTULO[item.estado])}</span>
            </button>
            <button type="button" className={`gaveta-x${pronto ? ' armado' : ''}`}
              aria-label={t(item.estado === 'working' ? (pronto ? 'conversa.avisos.gaveta.confirmarParar' : 'conversa.avisos.gaveta.parar') : 'conversa.avisos.gaveta.dispensar')}
              title={pronto ? t('conversa.avisos.gaveta.confirmarParar') : undefined}
              onClick={() => {
                if (item.estado !== 'working') {
                  dispensadas.add(item.chave)
                  setArmado(null)
                  setVersao((v) => v + 1)
                  return
                }
                const passo = cliqueNoX(armado, item.chave)
                setArmado(passo.armado)
                if (passo.agir) onStop(item.session)
              }}>
              <Icon name="xmark" size={10} />
            </button>
          </li>
        )
      })}
    </ul>
  )
}
