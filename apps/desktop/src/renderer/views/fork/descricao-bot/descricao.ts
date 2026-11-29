import type { Bot } from '@shared/models'
import type { Tradutor } from '../../../lib/fork-i18n'

/**
 * O texto curto sobre o bot que a pessoa lê junto do nome: a frase fixa da principal ou a função (`title`).
 * Nunca `description`: num bot, ele é a instrução enviada ao motor e não pode aparecer na tela.
 */
export function descricaoDoBot(bot: Pick<Bot, 'id' | 'title'>, principalId: string | null, t: Tradutor): string {
  if (principalId !== null && bot.id === principalId) return t('conversa.mensagens.intro.principal')
  return bot.title?.trim() || ''
}
