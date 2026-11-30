// Modified from Codync v2.20.3 (Apache-2.0, github.com/leepokai/Codync); see MODIFICACOES.md.
import { Fragment, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { AtalhoBerga } from '../fork/atalho-berga/AtalhoBerga'
import { AtualizacaoAjuste } from '../fork/atualizacao/AtualizacaoAjuste'
import { IdiomaAjuste } from '../fork/idioma/IdiomaAjuste'
import type { Screen } from '@shared/analytics'
import { forkFeatures, showsAccountControls, showsComputerAccess } from '@shared/fork-features'
import { islandLabel } from '@shared/island'
import { Button, CardForm, CardSection, ChoicePicker, IconButton, ProgressBar, Switch, TabChoice, ValueRow } from '../../components/Controls'
import { Icon } from '../../components/Icon'
import { HStack, IconSlot } from '../../components/Stack'
import { Text } from '../../components/Text'
import { useModel } from '../../lib/observable'
import { useScreenViewed } from '../../store/analytics'
import { useApp } from '../../store/context'
import { UpdateButton, useUpdates } from '../UpdateButton'
import { ComputersView } from './ComputersView'
import { EstadoPaginas, type EstadoGuardado } from './estado-pagina'
import { errorText, isMac } from './parts'
import { ComputerAccessView } from '../computer-access/ComputerAccessView'
import { ContasIaPage } from '../fork/contas-ia/ContasIaPage'
import { VozPage } from '../fork/voz/VozPage'
import { LugaresPage } from '../fork/onde-roda/LugaresPage'
import { FormSheet } from '../marketplace/pieces'
import { AnalyticsSheet } from './AnalyticsSheet'
import { AppearanceSettings } from './AppearanceSettings'
import { SidebarSettings } from './SidebarSettings'
import { ConversaSettings } from '../fork/conversa/ConversaSettings'
import { AccountSettingsCard } from '../fork/account/AccountSettingsCard'
import { BotDeFundoPage } from '../fork/bot-de-fundo/BotDeFundoPage'
import { MemoriaPage } from '../fork/memoria-ajustes/MemoriaPage'
import { CustoUso } from '../fork/custo/CustoUso'
import { abaDoUso } from '../fork/custo/modelo'
import type { BotStore, TeamSettings } from '../../store/bot-store'
import { abasDe, nomeDoSpaceAtivo, type GrupoId, type SettingsPage } from '../fork/ajustes/tela'
import { GRUPOS, GRUPO_AVANCADO, escopoDe, grupoDe, type Escopo } from '../fork/ajustes/mapa'
import { RodapeCurto } from '../fork/ajustes/RodapeCurto'
import { ModoUsoAjuste } from '../fork/ajustes/ModoUsoAjuste'
import { AUTONOMIA_COMPLETO, AUTONOMIA_RESUMO } from '../fork/ajustes/textos'
import { ArmazenamentoPage, EspacoUsado } from '../fork/armazenamento/ArmazenamentoPage'
import { DelegacaoPage } from '../fork/delegacao/DelegacaoPage'
import { AtividadePage } from '../fork/atividade/AtividadePage'
import { superficieIdioma, useIdioma, useT } from '../../lib/fork-i18n/estado'
import { IconeApp } from '../fork/icone-app/IconeApp'
import { formatarData, type ChaveTexto } from '../../lib/fork-i18n/index.ts'
import { semParametros, Superficie } from './rotulo'
import { ltr } from '@shared/bidi'
import { capacidades } from '@shared/fork-capacidades'
import { abasVisiveis, grupoDisponivel, type ContextoGates } from '../fork/ajustes/gates-capacidades'

import { NuncaFazerPagina } from '../fork/nunca-fazer/NuncaFazer'
import { InstrucoesPage } from '../fork/instrucoes/InstrucoesPage'
export type { SettingsPage }

// Ajustes: a lista lateral tem 8 grupos e Avançado (fork/ajustes/mapa.ts); cada grupo tem abas, que antes eram páginas.
// TRAD-1 (D164/D165); D454 (fatia 4): a lateral de Ajustes no idioma escolhido, pelo catálogo (`ajustes.*`).
const thisComputer: ChaveTexto = isMac ? 'ajustes.grupo.esteMac' : 'ajustes.grupo.esteComputador'

/** Each group's tab as `screen_viewed` names it; Computer access, Voice, Accounts and Workplaces report themselves. */
function telaVista(grupo: GrupoId, aba: string | null): Screen | null {
  switch (grupo) {
    case 'computers': return aba === 'acesso' ? null : 'computers'
    case 'ai': return aba === 'uso' ? 'usage' : null
    case 'chat': return aba === 'conversa' ? 'settings' : null
    default: return 'settings'
  }
}

interface Props {
  grupo: GrupoId
  aba: string | null
  /** O sub-seletor do Uso. */
  sub: string | null
  /** Celular: a lista de grupos aberta, sem página (o CSS só a usa em tela estreita). */
  lista: boolean
  onGrupo: (grupo: GrupoId) => void
  onAba: (aba: string) => void
  onSub: (sub: string) => void
  /** Os links entre páginas, pelos ids antigos (`voice`, `activity`...). */
  onIr: (page: SettingsPage | GrupoId, aba?: string) => void
}

/**
 * The chat window's Settings: groups in a sidebar, ChatGPT's settings layout. ajustes-tela-01: the body of the
 * Ajustes screen (fork/ajustes/AjustesTela), which owns the group and tab; groups with several parts show tabs above
 * the page, and only the page scrolls.
 */
export function SettingsView({ grupo: requested, aba: abaPedida, sub, lista, onGrupo, onAba, onSub, onIr }: Props) {
  const app = useApp()
  const cap = capacidades(window.codync)
  // Gates do aparelho e do build: o que ele não tem, a lista e as abas não mostram (cortados caem em Geral).
  const open = window.codync.appScheme === 'mexerica-open'
  const gates: ContextoGates = { cap, open, hubs: app.managedStores.length, acessoAoComputador: showsComputerAccess(app.host.state), contaEAssinatura: !open && showsAccountControls() }
  const shown = GRUPOS.filter((g) => grupoDisponivel(g.id, gates))
  const grupo = shown.some((g) => g.id === requested) ? requested : 'general'
  const t = useT()
  const idioma = useIdioma()
  const tx = semParametros(t)
  const current = grupoDe(grupo)
  const abas = abasVisiveis(grupo, abasDe[grupo], gates)
  // Uma aba que este aparelho não mostra (ex.: Chaves na Web) cai na primeira, nunca numa página vazia.
  const aba = abas ? (abas.some((a) => a.id === abaPedida) ? abaPedida : abas[0]!.id) : null
  // O cabeçalho do chip é o Space ativo; "Pessoal" só quando nenhum Space está aberto.
  const ativo = app.spaceMirrors.active
  const nomeDoSpace = nomeDoSpaceAtivo(ativo, ativo ? app.spaceMirrors.root(ativo.computerId)?.spaces?.spaces : undefined)
  const computador = (app.selectedStore ?? app.local)?.hostName
  const escopo = (e: Escopo) => {
    switch (e) {
      case 'conta': return t('ajustes.escopo.conta')
      case 'space': return t('ajustes.escopo.space', { nome: nomeDoSpace ?? t('ajustes.grupo.pessoal') })
      case 'aparelho': return t('ajustes.escopo.aparelho')
      case 'computador': return computador ? t('ajustes.escopo.computador', { nome: computador }) : tx(thisComputer)
    }
  }
  // Só a página ativa fica montada: trocar de página desmonta a anterior, e o DOM de Ajustes não cresce com as
  // visitadas. A aba de cada grupo já fica na AjustesTela. O scroll fica aqui, porque a página sai do DOM e
  // Chromium só o guardava enquanto ela ficava escondida; ao montar, volta à posição que tinha.
  // Rascunhos e escolhas das páginas (estado-pagina.ts): o mapa vive enquanto Ajustes está aberto.
  const [guardado] = useState<EstadoGuardado>(() => new Map())
  const rolagens = useRef<Partial<Record<string, number>>>({})
  const paginaRef = useRef<HTMLDivElement>(null)
  const pagina = `${grupo}/${aba ?? ''}`
  useLayoutEffect(() => { if (paginaRef.current) paginaRef.current.scrollTop = rolagens.current[pagina] ?? 0 }, [pagina])
  const abaAtual = abas?.find((a) => a.id === aba)
  useScreenViewed(telaVista(grupo, aba))
  const nomeDe = (g: (typeof GRUPOS)[number]) => tx(g.curta ?? g.chave)
  return (
    <div className={`settings${grupo === 'appearance' && aba !== 'icone' ? ' settings-appearance' : ''}`} data-lista={lista ? 'sim' : undefined}>
      <nav className="settings-sidebar idioma-superficie" {...superficieIdioma(idioma)} aria-label={t('ajustes.paginas')}>
        {shown.map((item) => (
          <Fragment key={item.id}>
            {item.id === GRUPO_AVANCADO ? <div className="settings-sep" role="separator" /> : null}
            <button className={`settings-item ${item.id === grupo ? 'selected' : ''}`} aria-current={item.id === grupo ? 'page' : undefined} onClick={() => onGrupo(item.id)}>
              <IconSlot width={18} tone="secondary">
                <Icon name={item.icon} size={13} />
              </IconSlot>
              <Text truncate grow>{nomeDe(item)}</Text>
              {item.id === 'computers' && app.approvals.length > 0 ? (
                <Text size="caption" weight="semibold" tone="secondary">{app.approvals.length}</Text>
              ) : null}
              <Icon name="chevron.right" size={10} weight="semibold" className="settings-item-seta" />
            </button>
          </Fragment>
        ))}
      </nav>
      <section className="settings-main" aria-labelledby="settings-title">
        <div className="settings-head idioma-superficie" {...superficieIdioma(idioma)}>
          <div className="settings-head-linha">
            <h2 id="settings-title" className="settings-title">{tx(current.chave)}</h2>
            <span className="settings-escopo">{escopo(escopoDe(current, aba))}</span>
          </div>
          {abas && abas.length > 1 && aba ? <TabChoice label={t('ajustes.partesDe', { pagina: tx(current.chave) })} selection={aba} options={abas.map((a) => ({ id: a.id, label: tx(a.chave) }))} onChange={onAba} /> : null}
        </div>
        <div key={pagina} ref={paginaRef} className="settings-page" role={abas && abas.length > 1 ? 'tabpanel' : undefined} aria-label={abaAtual && abas && abas.length > 1 ? tx(abaAtual.chave) : undefined} onScroll={(e) => { rolagens.current[pagina] = e.currentTarget.scrollTop }}>
          <EstadoPaginas.Provider value={guardado}>
            <PageContent grupo={grupo} aba={aba} sub={sub} onSub={onSub} onIr={onIr} rolar={(id) => paginaRef.current?.querySelector(`#${id}`)?.scrollIntoView({ block: 'start', behavior: window.matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' })} />
          </EstadoPaginas.Provider>
        </div>
      </section>
    </div>
  )
}

function PageContent({ grupo, aba, sub, onSub, onIr, rolar }: { grupo: GrupoId; aba: string | null; sub: string | null; onSub: (sub: string) => void; onIr: Props['onIr']; rolar: (id: string) => void }) {
  const app = useApp()
  const t = useT()
  const open = window.codync.appScheme === 'mexerica-open'
  switch (`${grupo}/${aba ?? ''}`) {
    case 'account/':
      return <CardForm><AccountSettingsCard /></CardForm>
    case 'general/':
      return <GeneralSettings />
    case 'appearance/tema':
      return <AppearanceSettings />
    case 'appearance/barra':
      return <SidebarSettings />
    case 'appearance/icone':
      return <IconeApp />
    case 'chat/conversa':
      return <ConversaSettings />
    case 'chat/ouvir':
    case 'chat/vivo':
      return <VozPage reserva={app.selectedStore} aba={aba as 'ouvir' | 'vivo'} />
    case 'bots/autonomia':
      return <AutonomiaPage />
    case 'bots/memoria':
      return <MemoriaPage />
    case 'bots/nunca':
      return <NuncaFazerPagina />
    case 'bots/instrucoes':
      return <InstrucoesPage />
    case 'ai/contas':
    case 'ai/motores':
      return <ContasIaPage aba={open ? null : (aba as 'contas' | 'motores')} />
    case 'ai/uso':
      return (
        <CardForm>
          <CustoUso aba={abaDoUso(sub)} onAba={onSub} />
        </CardForm>
      )
    case 'ai/chaves':
      return <VozPage reserva={app.selectedStore} aba="chaves" />
    case 'computers/computadores':
      return <ComputersView />
    case 'computers/acesso':
      return <ComputerAccessView />
    case 'help/':
      return <AjudaESobre />
    // Avançado: o que era página própria vira seção da aba; a ordem é a do desenho (README, seção 2).
    case 'advanced/bots':
      return (
        <div className="aj-pilha">
          <section aria-labelledby="aj-delegacao"><h3 id="aj-delegacao" className="aj-secao-titulo">{t('delegacao.pagina')}</h3><DelegacaoPage /></section>
          <section aria-labelledby="aj-trabalhos-automaticos"><h3 id="aj-trabalhos-automaticos" className="aj-secao-titulo">{t('ajustes.pagina.botDeFundo')}</h3><BotDeFundoPage openVoice={open ? undefined : () => onIr('voice')} openActivity={() => rolar('aj-ultimos-trabalhos')} /></section>
          <section aria-labelledby="aj-ultimos-trabalhos"><h3 id="aj-ultimos-trabalhos" className="aj-secao-titulo">{t('ajustes.pagina.atividade')}</h3><AtividadePage openBackground={() => rolar('aj-trabalhos-automaticos')} /></section>
        </div>
      )
    case 'advanced/conversa':
      return <ConversaSettings parte="avancada" />
    case 'advanced/aparencia':
      return <SidebarSettings parte="cores" />
    case 'advanced/computador':
      return (
        <div className="aj-pilha">
          <section aria-labelledby="aj-lugares"><h3 id="aj-lugares" className="aj-secao-titulo">{t('ajustes.pagina.lugares')}</h3><LugaresPage /></section>
          <ComputersView parte="ssh" />
          <section aria-labelledby="aj-armazenamento"><h3 id="aj-armazenamento" className="aj-secao-titulo">{t('ajustes.pagina.armazenamento')}</h3><ArmazenamentoPage /></section>
        </div>
      )
    default:
      return null
  }
}

/** Account, window and app preferences. */
export function GeneralSettings() {
  const t = useT()
  const cap = capacidades(window.codync)
  const open = window.codync.appScheme === 'mexerica-open'
  const [showInDock, setShowInDock] = useState(true)
  // A página monta a cada visita: lê estas chaves ao abrir, porque a bandeja também as muda.
  useEffect(() => { if (cap.dock) void window.codync.app.showInDock().then(setShowInDock) }, [cap.dock])
  const [launchAtLogin, setLaunchAtLogin] = useState(false)
  useEffect(() => { if (cap.launchAtLogin) void window.codync.app.launchAtLogin().then(setLaunchAtLogin) }, [cap.launchAtLogin])
  const [island, setIsland] = useState(false)
  const islandSupported = window.codync.island.supported
  useEffect(() => { if (islandSupported) void window.codync.island.enabled().then(setIsland) }, [islandSupported])

  return (
    <CardForm>
      <ModoUsoAjuste />
      <IdiomaAjuste />
      <Superficie>
      {!open && <AtalhoBerga />}
      {cap.dock || islandSupported || cap.launchAtLogin ? <CardSection title={t('ajustes.geral.sistema')}>
        {cap.dock ? <Switch on={showInDock} onChange={(on) => void window.codync.app.setShowInDock(on).then(setShowInDock)}>{t('ajustes.geral.dock')}</Switch> : null}
        {islandSupported ? (
          <Switch on={island} onChange={(on) => void window.codync.island.setEnabled(on).then(setIsland)}>
            {t(islandLabel(window.codync.platform))}
          </Switch>
        ) : null}
        {cap.launchAtLogin ? (
          <Switch on={launchAtLogin} onChange={(on) => void window.codync.app.setLaunchAtLogin(on).then(setLaunchAtLogin)}>
            {t('ajustes.geral.aoIniciar')}
          </Switch>
        ) : null}
      </CardSection> : null}
      </Superficie>
      <AtualizacaoAjuste />
    </CardForm>
  )
}

/** Ajuda e sobre: a versão do app (só leitura) e o espaço usado; Atualizações e Privacidade só com o recurso ligado. */
function AjudaESobre() {
  const app = useApp()
  const t = useT()
  const open = window.codync.appScheme === 'mexerica-open'
  const store = app.selectedStore ?? app.local
  return (
    <CardForm>
      {forkFeatures.updates ? <UpdateSettings /> : (
        <Superficie>
          <CardSection title={t('marca.ajustes.secaoApp')}>
            <ValueRow label={t('ajustes.atualizacoes.versao')}><span className="bidi-isolado" dir="ltr">{window.codync.appVersion}</span></ValueRow>
          </CardSection>
        </Superficie>
      )}
      {store ? <Superficie><EspacoUsado source={store} /></Superficie> : null}
      {!open && forkFeatures.analytics && <PrivacySettings />}
    </CardForm>
  )
}

/** Como os bots agem > Autonomia: um cartão, o do computador do Space ativo (antes um por computador). */
function AutonomiaPage() {
  const app = useApp()
  const computerId = app.spaceMirrors.active?.computerId ?? app.selectedStore?.computer.id
  const store = computerId ? app.managedStores.find((s) => s.computer.id === computerId) : app.managedStores[0]
  return <CardForm>{store ? <TeamAutonomy key={store.computer.id} store={store} /> : null}</CardForm>
}

/** A autonomia geral é uma escolha do usuário no host, inclusive por túnel SSH. */
function TeamAutonomy({ store: source }: { store: BotStore }) {
  const store = useModel(source)
  const t = useT()
  const idioma = useIdioma()
  const online = store.connection.kind === 'online'
  const [permission, setPermission] = useState<TeamSettings['permission']>()
  const [changing, setChanging] = useState(false)
  const [error, setError] = useState<string | null>(null)
  useEffect(() => {
    let live = true
    setPermission(undefined)
    if (online) void store.teamSettings()
      .then((settings) => { if (live) { setPermission(settings.permission); setError(null) } })
      .catch((e: unknown) => { if (live) setError(errorText(e)) })
    return () => { live = false }
  }, [store, online])
  return (
    <Superficie>
    <CardSection title={t('ajustes.autonomia.titulo')} footer={<RodapeCurto resumo={t(AUTONOMIA_RESUMO)} completo={t(AUTONOMIA_COMPLETO)} />}>
      <ValueRow label={t('ajustes.autonomia.gerenciar')}>
        <ChoicePicker language={superficieIdioma(idioma)}
          selection={permission ?? 'ask'}
          options={[{ id: 'ask', label: t('ajustes.autonomia.pedir') }, { id: 'auto', label: t('ajustes.autonomia.liberar') }]}
          disabled={!online || changing || permission === undefined}
          onChange={(value) => {
            setChanging(true)
            setError(null)
            void store.setTeamSettings({ permission: value })
              .then((settings) => setPermission(settings.permission))
              .catch((e: unknown) => setError(errorText(e)))
              .finally(() => setChanging(false))
          }}
        />
      </ValueRow>
      {error ? <Text size="footnote" tone="danger" dir="auto">{error}</Text> : null}
    </CardSection>
    </Superficie>
  )
}

/** Product analytics on this computer's host; only the computer itself may change it. */
function PrivacySettings() {
  const app = useApp()
  const local = useModel(app.local)
  const running = local !== null && local.connection.kind === 'online'
  const [about, setAbout] = useState(false)
  const t = useT()
  const idioma = useIdioma()
  const setShared = (on: boolean) => void local?.setAnalytics(on).catch((e: unknown) => app.setError(errorText(e)))
  return (
    <Superficie>
      <CardSection title={t('ajustes.privacidade.titulo')} footer={t('ajustes.privacidade.rodape')}>
        <HStack gap={4}>
          <span className={running ? undefined : 'settings-off'}>{t('ajustes.privacidade.compartilhar')}</span>
          <IconButton title={t('ajustes.privacidade.sobre')} icon="info.circle" onClick={() => setAbout(true)} />
          <Switch on={local?.analytics === true} onChange={setShared} disabled={!running} label={t('ajustes.privacidade.compartilhar')} className="settings-privacy-switch" />
        </HStack>
      </CardSection>
      <FormSheet language={superficieIdioma(idioma)} open={about} onClose={() => setAbout(false)}>
        <AnalyticsSheet />
      </FormSheet>
    </Superficie>
  )
}

/** The app's update check and preferences, the same as the menu bar's Updates menu. */
function UpdateSettings() {
  const updates = useUpdates()
  const t = useT()
  const idioma = useIdioma()
  if (!updates || !forkFeatures.updates) return null
  const footer = updates.supported ? null : t('ajustes.atualizacoes.soRelease')
  const lastChecked = updates.lastCheck
    ? t('ajustes.atualizacoes.ultima', { quando: formatarData(idioma, updates.lastCheck, { dateStyle: 'medium', timeStyle: 'short' }) })
    : null
  return (
    <CardForm>
      <Superficie>
      <CardSection title={t('marca.ajustes.secaoApp')} footer={footer}>
        {[
          <ValueRow key="version" label={t('ajustes.atualizacoes.versao')} detail={lastChecked}>
            <HStack as="span" gap={10}>
              <span className="bidi-isolado" dir="ltr">{window.codync.appVersion}</span>
              <UpdateButton updates={updates} />
            </HStack>
          </ValueRow>,
          ...(updates.downloadPercent !== null
            ? [
                <div key="progress" className="settings-row settings-appear">
                  <ProgressBar value={updates.downloadPercent / 100} label={t('marca.atualizar.baixando', { versao: ltr(updates.availableVersion ?? '') })} />
                </div>,
              ]
            : []),
          <Switch key="check" on={updates.autoCheck} onChange={(on) => window.codync.updates.setAutoCheck(on)} disabled={!updates.supported}>
            {t('ajustes.atualizacoes.verificar')}
          </Switch>,
          <Switch key="download" on={updates.autoDownload} onChange={(on) => window.codync.updates.setAutoDownload(on)} disabled={!updates.supported}>
            {t('ajustes.atualizacoes.baixar')}
          </Switch>,
          ...(updates.error
            ? [
                <div key="error" className="settings-row settings-appear">
                  <Text tone="attention" grow dir="auto">{updates.error}</Text>
                  <Button kind="secondary" onClick={() => window.codync.updates.check()} disabled={updates.checking}>
                    {t('ajustes.atualizacoes.tentar')}
                  </Button>
                </div>,
              ]
            : []),
        ]}
      </CardSection>
      </Superficie>
    </CardForm>
  )
}
