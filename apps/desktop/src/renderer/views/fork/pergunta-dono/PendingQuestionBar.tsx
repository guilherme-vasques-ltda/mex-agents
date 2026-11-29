import { useT } from '../../../lib/fork-i18n/estado'
import type { Bot } from '@shared/models'
import { pendingQuestionsFor } from '@shared/fork-owner-question'
import { Icon } from '../../../components/Icon'
import './owner-question.css'

export function PendingQuestionBar({ askers, chatId, sessionId, onAnswer }: { askers: readonly Bot[]; chatId: string; sessionId: string | null; onAnswer: () => void }) {
  const t = useT()
  const pending = pendingQuestionsFor(askers, chatId, sessionId)
  if (!pending.length) return null
  return (
    <div className="pending-question-bar" role="status">
      <Icon name="text.bubble" size={14} className="pending-question-mark" />
      <span className="pending-question-text">
        <strong>{t('conversa.avisos.perguntaPendente.titulo', { bot: pending[0].asker.name })}</strong>
        <span className="pending-question-excerpt">{pending[0].question.text}</span>
      </span>
      {pending.length > 1 ? <span className="pending-question-more">{t('conversa.avisos.perguntaPendente.mais', { n: pending.length - 1 })}</span> : null}
      <button type="button" className="pending-question-answer" onClick={onAnswer}>{t('conversa.avisos.perguntaPendente.responder')}</button>
    </div>
  )
}
