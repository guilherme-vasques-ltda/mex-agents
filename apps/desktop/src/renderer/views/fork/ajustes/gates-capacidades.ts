// Gates de Ajustes pelas capacidades do aparelho (shared/fork-capacidades.ts): o app Web/PWA não tem
// perfil da conta, "Abrir ao iniciar sessão", ícone do app, Computadores por SSH nem chaves do computador;
// e pelas capacidades que o Hub anuncia por Space (Ajustes: Pessoal sem o contrato não mostra o que soma Spaces).
// Sem DOM nem React: quem desenha só pergunta aqui, e nenhuma chave crua da ponte Web chega ao usuário.
import type { Capacidades } from '../../../../shared/fork-capacidades.ts'
import type { SpaceHello } from '../../../../shared/fork-space-hello.ts'
import { capacidadeSpace } from '../../../store/fork-space-contrato.ts'
import type { GrupoId } from './mapa.ts'

/** O bloco de perfil (nome, senha, contas ligadas, duas etapas) só existe com backend de conta no aparelho. */
export function mostraPerfilConta(cap: Pick<Capacidades, 'perfilConta'>, conta: { isSignedIn: boolean; isExitUnresolved: boolean; isSigningOut: boolean }): boolean {
  return cap.perfilConta && conta.isSignedIn && !conta.isExitUnresolved && !conta.isSigningOut
}

/** O que cada grupo e aba de Ajustes precisa do aparelho e do build; o que falta, a lista e a aba não mostram. */
export interface ContextoGates {
  cap: Pick<Capacidades, 'appIcon' | 'cofreLocal'>
  /** Mexerica Open (só o dono local): fora Voz e Acesso ao computador, de outra frente. */
  open: boolean
  /** Quantos Hubs gerenciados (Chaves de voz também vivem neles). */
  hubs: number
  /** `showsComputerAccess`: Acesso ao computador só com host local. */
  acessoAoComputador: boolean
  /** `showsAccountControls` (cloudAccess): o grupo Conta e assinatura só aparece com o que mostrar (nome, senha, Sair). */
  contaEAssinatura: boolean
}

/** Os grupos que a lista mostra. Conta e assinatura só quando há conta (cloudAccess), para ninguém ficar sem poder sair; os demais, sempre. */
export function grupoDisponivel(id: GrupoId, ctx: Pick<ContextoGates, 'contaEAssinatura'>): boolean {
  return id !== 'account' || ctx.contaEAssinatura
}

/** As abas de um grupo que este aparelho mostra: Ícone do app (nativo), Chaves (cofre ou Hub) e Acesso ao computador. */
export function abasVisiveis<A extends { id: string }>(grupo: GrupoId, abas: readonly A[] | undefined, ctx: Omit<ContextoGates, 'contaEAssinatura'>): readonly A[] | undefined {
  if (!abas) return abas
  const some = (aba: string) =>
    (grupo === 'appearance' && aba === 'icone' && !ctx.cap.appIcon)
    || (grupo === 'ai' && aba === 'chaves' && (ctx.open || (!ctx.cap.cofreLocal && ctx.hubs === 0)))
    || (grupo === 'ai' && aba === 'motores' && ctx.open)
    || (grupo === 'chat' && (aba === 'ouvir' || aba === 'vivo') && ctx.open)
    || (grupo === 'advanced' && aba === 'conversa' && ctx.open)
    || (grupo === 'bots' && aba === 'autonomia' && ctx.hubs === 0)
    || (grupo === 'computers' && aba === 'acesso' && (ctx.open || !ctx.acessoAoComputador))
  return abas.some((a) => some(a.id)) ? abas.filter((a) => !some(a.id)) : abas
}

/** Itens que SOMAM vários Spaces ou valem à parte dele enquanto o Hub não anuncia o contrato do Space (README, seção 4). */
export type ItemPorSpace = 'uso' | 'armazenamento' | 'contas' | 'memoriaPerfil' | 'delegacao' | 'historico'

const CAPACIDADE_DO_ITEM = {
  uso: 'spaceUsageContract', armazenamento: 'spaceStorageContract', contas: 'spaceEngineAccountsContract',
  memoriaPerfil: 'spaceMemoryProfileContract', delegacao: 'spaceDelegationContract', historico: 'spaceBackgroundContract',
} as const satisfies Record<ItemPorSpace, keyof SpaceHello>

/**
 * `completo`: o item inteiro, do Space ativo. `restrito`: só a parte que não soma Spaces (limites do plano, total do
 * computador, contas sem "em uso por"). `sem-capacidade`: nada dele, só o aviso (o Hub ainda não separa por Space).
 * Quem decide é a capacidade que o Hub anunciou (`capacidadeSpace`; ausente vale zero), nunca um filtro do cliente.
 */
export type Visao = 'completo' | 'restrito' | 'sem-capacidade'

export function visaoPorSpace(item: ItemPorSpace, hello: SpaceHello | null, pessoal: boolean): Visao {
  if (capacidadeSpace(hello, CAPACIDADE_DO_ITEM[item]) >= 1) return 'completo'
  switch (item) {
    // O Hub antigo ainda guarda isto numa só lista: só o Pessoal a lê (modo legado de fork-space-contrato.ts).
    case 'memoriaPerfil': case 'delegacao': return pessoal ? 'completo' : 'sem-capacidade'
    // O histórico de Últimos trabalhos soma todos os Spaces e não tem modo legado: sem o contrato, nenhum Space o lê.
    case 'historico': return 'sem-capacidade'
    // Soma todos os Spaces: no Pessoal some a parte somada (decisão do dono); fora dele fica como na main, sem perder informação.
    case 'uso': case 'armazenamento': case 'contas': return pessoal ? 'restrito' : 'completo'
  }
}
