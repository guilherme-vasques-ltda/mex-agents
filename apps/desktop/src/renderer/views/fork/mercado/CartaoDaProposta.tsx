// O cartão de uma proposta do catálogo na conversa: mostra o que o Hub leu da ficha ou do pacote, a escolha dos bots
// (só o bot da conversa vem marcado) e envia ao Hub a aprovação ou a recusa do dono. Quem confere e cria é o Hub.
import { useState } from 'react'
import { isGroup, type Entry } from '@shared/models'
import { Button, Spinner } from '../../../components/Controls'
import { Icon } from '../../../components/Icon'
import { HStack, VStack } from '../../../components/Stack'
import { Text } from '../../../components/Text'
import { superficieIdioma, useIdioma, useT } from '../../../lib/fork-i18n/estado'
import { useStore } from '../../../store/context'
import { pluginsFor } from '../../marketplace/plugins'
import { ConfirmarLogin } from './ConfirmarLogin'
import { aprovarProposta, recusarProposta } from './estado'
import { EscolherBots, useEscolhasDeBots } from './EscolherBots'
import { Aviso, Erro, LogoServico, frasesDaRecusa } from './pecas'
import { botsParaLigar, recusaPedeNomes } from './regras.ts'
import type { PropostaDoCatalogo } from './tipos.ts'

export function CartaoDaProposta({ entry }: { entry: Entry }) {
  const store = useStore()
  const t = useT()
  const idioma = useIdioma()
  const proposta = entry.data.catalogProposal as unknown as PropostaDoCatalogo
  const tipos = proposta.tipos ?? []
  const [tipo, setTipo] = useState(() => (tipos.find((x) => x.recomendado) ?? tipos[0])?.id ?? null)
  const [aceite, setAceite] = useState(false)
  const [marcados, setMarcados] = useState<Set<string>>(() => new Set([proposta.botId]))
  const [nomes, setNomes] = useState<{ pede: boolean; nome: string; primeira: string }>({ pede: false, nome: '', primeira: '' })
  const [enviando, setEnviando] = useState(false)
  const [erro, setErro] = useState<unknown>(null)
  const escolhas = useEscolhasDeBots([...store.bots.values()].filter((b) => !isGroup(b)).map((b) => ({ id: b.id, name: b.name })))
  const pendente = proposta.status === 'pending'
  const conexao = proposta.kind === 'connection'
  const escolhido = conexao ? tipos.find((x) => x.id === tipo) : undefined
  const escrita = escolhido?.escrita === true
  const bots = botsParaLigar(marcados, escolhas)
  const podeAprovar = !enviando && bots.length > 0 && (!conexao || tipo !== null) && (!escrita || aceite)
  const login = proposta.login
  const contaId = proposta.result?.contaId
  const botsAprovados = (proposta.result?.bots ?? []).map((id) => store.bots.get(id)?.name ?? id)

  const entrar = async () => {
    if (!contaId) return
    setEnviando(true)
    setErro(null)
    try { await pluginsFor(store).signIn(contaId) } catch (e) { setErro(e) } finally { setEnviando(false) }
  }

  const responder = async (aprovar: boolean) => {
    setEnviando(true)
    setErro(null)
    try {
      if (!aprovar) await recusarProposta(store, { entryId: entry.id, revisao: entry.rev })
      else await aprovarProposta(store, {
        entryId: entry.id, revisao: entry.rev, bots,
        ...(conexao && tipo ? { tipo, aceitaCredencialComEscrita: escrita && aceite } : {}),
        ...(nomes.pede && nomes.nome.trim() ? { nome: nomes.nome.trim() } : {}),
        ...(nomes.pede && nomes.primeira.trim() ? { nomePrimeira: nomes.primeira.trim() } : {}),
      })
    } catch (e) {
      if (recusaPedeNomes(e)) setNomes((n) => ({ ...n, pede: true }))
      setErro(e)
    } finally {
      setEnviando(false)
    }
  }

  return (
    <VStack gap={12} className="request-card idioma-superficie" {...superficieIdioma(idioma)}>
      <HStack gap={14}>
        {conexao ? <LogoServico nome={proposta.title} /> : <span className="mercado-proposta-icone" aria-hidden><Icon name="book.pages" size={18} /></span>}
        <VStack gap={2} grow>
          <Text size="caption" weight="semibold" tone="secondary">{t(conexao ? 'mercado.proposta.conexao' : 'mercado.proposta.skill')}</Text>
          <Text size="body" weight="semibold" tone="text" truncate dir="auto">{proposta.title}</Text>
          {proposta.description ? <Text size="subheadline" tone="secondary" lines={2} title={proposta.description} dir="auto">{proposta.description}</Text> : null}
        </VStack>
        {pendente ? null : (
          <HStack as="span" gap={6} className="request-card-trailing request-card-status">
            {proposta.status === 'approved' ? <Icon name="checkmark" size={11} weight="semibold" /> : null}
            {t(proposta.status === 'approved' ? 'mercado.proposta.aprovada' : 'mercado.proposta.recusada')}
          </HStack>
        )}
      </HStack>
      {entry.data.text ? <Text size="callout" tone="text" as="div" dir="auto">{t('mercado.proposta.motivo', { motivo: String(entry.data.text) })}</Text> : null}
      {pendente ? (
        <VStack gap={10}>
          {conexao && proposta.aviso ? <Aviso>{proposta.aviso}</Aviso> : null}
          {conexao ? null : <Aviso>{t('mercado.proposta.skillSoTexto')}</Aviso>}
          {escolhido ? (
            <VStack gap={2}>
              <Text size="caption" tone="secondary" dir="auto">{t(escolhido.auth === 'chave' ? 'mercado.proposta.authChave' : 'mercado.proposta.authEntrar')}</Text>
              {escolhido.mantidoPor ? <Text size="caption" tone="secondary" dir="auto">{t('mercado.proposta.mantidoPor', { quem: escolhido.mantidoPor })}</Text> : null}
              {escolhido.permissoes?.length ? <Text size="caption" tone="secondary" dir="auto">{t('mercado.proposta.permissoes', { lista: escolhido.permissoes.join(', ') })}</Text> : null}
            </VStack>
          ) : null}
          {!conexao && (proposta.origem || proposta.licenca || proposta.requisitos?.length || proposta.revisao || proposta.arquivos?.length) ? (
            <VStack gap={2}>
              {proposta.revisao ? <Text size="caption" tone="secondary" dir="auto" title={proposta.revisao}>{t('mercado.proposta.revisao', { revisao: proposta.revisao.slice(0, 12) })}</Text> : null}
              {proposta.arquivos?.length ? <Text size="caption" tone="secondary" dir="auto">{t('mercado.proposta.arquivos', { lista: proposta.arquivos.map((a) => t('mercado.proposta.arquivo', { nome: a.path, kb: String(Math.max(1, Math.ceil(a.bytes / 1024))) })).join(', ') })}</Text> : null}
              {proposta.origem ? <Text size="caption" tone="secondary" dir="auto">{t('mercado.proposta.origem', { origem: proposta.origem })}</Text> : null}
              {proposta.licenca ? <Text size="caption" tone="secondary" dir="auto">{t('mercado.proposta.licenca', { licenca: proposta.licenca })}</Text> : null}
              {proposta.requisitos?.length ? <Text size="caption" tone="secondary" dir="auto">{t('mercado.proposta.requisitos', { lista: proposta.requisitos.join(', ') })}</Text> : null}
            </VStack>
          ) : null}
          {conexao && tipos.length > 1 ? (
            <div role="radiogroup" aria-label={t('mercado.proposta.jeito')} className="mercado-proposta-tipos">
              {tipos.map((x) => (
                <label key={x.id} className="mercado-bot">
                  <input type="radio" name={'tipo-' + entry.id} checked={tipo === x.id} disabled={enviando} onChange={() => { setTipo(x.id); setAceite(false) }} />
                  <Text size="body">{x.rotulo}</Text>
                </label>
              ))}
            </div>
          ) : null}
          {escrita ? (
            <VStack gap={6}>
              <Aviso alerta>{t('mercado.lib.filtro')}</Aviso>
              <label className="mercado-bot">
                <input type="checkbox" checked={aceite} disabled={enviando} onChange={() => setAceite(!aceite)} />
                <Text size="body">{t('mercado.proposta.aceiteEscrita')}</Text>
              </label>
            </VStack>
          ) : null}
          {nomes.pede ? (
            <VStack gap={6}>
              <input className="mercado-campo" aria-label={t('mercado.proposta.nomeDaNova')} placeholder={t('mercado.proposta.nomeDaNova')} value={nomes.nome} disabled={enviando} onChange={(e) => setNomes((n) => ({ ...n, nome: e.target.value }))} />
              <input className="mercado-campo" aria-label={t('mercado.proposta.nomeDaPrimeira')} placeholder={t('mercado.proposta.nomeDaPrimeira')} value={nomes.primeira} disabled={enviando} onChange={(e) => setNomes((n) => ({ ...n, primeira: e.target.value }))} />
            </VStack>
          ) : null}
          <VStack gap={4}>
            <Text size="callout" weight="semibold">{t('mercado.bots.titulo')}</Text>
            <Text size="caption" tone="secondary">{t('mercado.proposta.soOBot')}</Text>
          </VStack>
          <EscolherBots escolhas={escolhas} marcados={marcados} aoMudar={setMarcados} desabilitado={enviando} />
          {erro ? <Erro>{frasesDaRecusa(t, erro, nomes.nome)}</Erro> : null}
          <HStack gap={8}>
            {enviando ? <Spinner /> : null}
            <Button disabled={!podeAprovar} onClick={() => void responder(true)}>{t('mercado.proposta.aprovar')}</Button>
            <Button kind="secondary" disabled={enviando} onClick={() => void responder(false)}>{t('mercado.proposta.recusar')}</Button>
          </HStack>
        </VStack>
      ) : proposta.status === 'approved' && login?.estado === 'confirmar' && login.geracao ? (
        <ConfirmarLogin entryId={entry.id} revisao={entry.rev} geracao={login.geracao} servico={proposta.title} bots={botsAprovados} />
      ) : proposta.status === 'approved' && proposta.result?.proximoPasso === 'entrar' ? (
        <VStack gap={8}>
          <Text size="caption" tone="secondary">{t('mercado.proposta.proximoEntrar')}</Text>
          {erro ? <Erro>{frasesDaRecusa(t, erro)}</Erro> : null}
          <HStack gap={8}>
            {enviando ? <Spinner /> : null}
            <Button disabled={enviando || !contaId} onClick={() => void entrar()}>{t('mercado.proposta.entrar')}</Button>
          </HStack>
        </VStack>
      ) : proposta.status === 'approved' ? (
        <Text size="caption" tone="secondary">{t(proposta.result?.proximoPasso === 'chave' ? 'mercado.proposta.proximoChave' : proposta.result?.proximoPasso === 'pronto' ? 'mercado.proposta.conectada' : 'mercado.proposta.skillLigada')}</Text>
      ) : null}
    </VStack>
  )
}
