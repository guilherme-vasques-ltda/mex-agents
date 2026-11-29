#!/usr/bin/env node
// Motor Mexerica — uma conversa por processo. Skills, memória e prompt vêm do
// harness do Hub (`set_system_prompt`), nunca de pastas nativas. As ferramentas
// também: o Hub declara a lista (`set_tools`), o motor só pede a chamada
// (`tool_request`) e espera o `tool_result`; ele NÃO executa nada e NÃO fala
// com servidor MCP (nenhum spawn, socket ou URL de MCP, nenhuma config nativa
// do Pi é lida). Protocolo: subconjunto do modo RPC do Pi (JSONL em
// stdin/stdout: comandos, respostas `{type:"response"}` e eventos do agente).
// A credencial chega SOMENTE pelo canal do cofre (fd 3, JSON-RPC
// `credential.read`/`credential.modify`); o AuthContext é vazio e o ambiente
// chega higienizado pelo Hub.
import { Agent, type AgentEvent } from "@earendil-works/pi-agent-core";
import { createModels, type AssistantMessageEvent, type ImageContent, type Model, type UserMessage } from "@earendil-works/pi-ai";
import { attachJsonlLineReader, serializeJsonLine } from "../vendor/pi-mono/packages/coding-agent/src/modes/rpc/jsonl.ts";
import { emptyAuthContext } from "./src/auth-context.ts";
import { identidadeDeCache } from "./src/cache.ts";
import { HubCredentialStore } from "./src/credentials.ts";
import { parseHistory } from "./src/history.ts";
import { batchOpen, boundInPlace, fitMessages } from "./src/limits.ts";
import { HubTools, parseToolSpecs } from "./src/hub-tools.ts";
import { OPCOES_DE_REPETICAO, orcamentoDoTurno } from "./src/retentativa.ts";
import { fauxAcesso, registerProviders, registrarProprio } from "./src/providers.ts";
import { comPrazoDeSilencio, semRedirecionar } from "./src/silencio.ts";
import { fetchGuardado } from "./src/destino.ts";
import {
	ehFornecedor,
	ehProprio,
	enderecoDoCofre,
	FORNECEDORES,
	fornecedorProprio,
	modeloDoFornecedor,
	modeloProprio,
	modeloProprioValido,
	modeloValido,
	testarAcesso,
	type Endereco,
} from "./src/fornecedores.ts";
import { VaultChannel } from "./src/vault-channel.ts";

type Command = { id?: string; type: string } & Record<string, unknown>;

// Eventos JSON completos têm chaves conhecidas mascaradas. Stderr pode
// fragmentar uma chave entre escritas: seu conteúdo é omitido integralmente.
const segredos = new Set<string>();
const saneado = (texto: string): string => {
	for (const segredo of segredos) texto = texto.split(segredo).join("***");
	for (const image of visual?.images ?? []) texto = texto.split(image.data).join("[imagem omitida]");
	return texto;
};
const write = (obj: unknown) => {
	process.stdout.write(saneado(serializeJsonLine(obj)));
};
const stderrWrite = process.stderr.write.bind(process.stderr) as (...args: unknown[]) => boolean;
process.stderr.write = ((_chunk: unknown, ...rest: unknown[]) =>
	stderrWrite("[diagnóstico omitido]\n", ...rest)) as typeof process.stderr.write;
const respond = (id: string | undefined, command: string, data?: object) =>
	write({ id, type: "response", command, success: true, ...(data === undefined ? {} : { data }) });
const fail = (id: string | undefined, command: string, error: string) =>
	write({ id, type: "response", command, success: false, error });

const channel = VaultChannel.open(); // falha fechado: sem fd 3 não há cofre
// A chave e as formas em que um erro do fornecedor pode repeti-la (escapada em JSON ou codificada em URL).
const credentials = new HubCredentialStore(channel, (key) => {
	const url = encodeURIComponent(key);
	for (const forma of [key, JSON.stringify(key).slice(1, -1), url, url.replace(/%[0-9A-F]{2}/g, (c) => c.toLowerCase())]) segredos.add(forma);
});
const models = createModels({ credentials, authContext: emptyAuthContext() });
const fauxHandle = registerProviders(models);

/** Identidade de cache da conversa, vinda do Hub junto com o modelo (ver `src/cache.ts`). */
let cache: string | undefined;
/** Orçamento de espera de repetição do turno em curso: um só, gasto por todas as chamadas dele. */
let orcamento = orcamentoDoTurno();
const hubTools = new HubTools(write);
// Um único fetch para todos os pedidos (o cliente da Anthropic é reaproveitado enquanto o fetch é o mesmo).
const fetchDoFornecedor = comPrazoDeSilencio(semRedirecionar);
/** «Testar acesso» é curto: 15 s sem resposta já é «sem resposta», e o teste inteiro não passa de 30 s. Os testes do
 * motor encurtam o prazo por MEXERICA_TESTE_PRAZO_MS; o Hub abre o motor com o ambiente limpo, sem ela. */
const prazoDeTeste = Number(process.env["MEXERICA_TESTE_PRAZO_MS"]) || 15_000;
const fetchDoTeste = comPrazoDeSilencio(semRedirecionar, prazoDeTeste);
const PRAZO_DO_TESTE_MS = prazoDeTeste * 2;
/** O endereço próprio desta conversa conecta só pelo portão de `destino.ts`. */
const fetchPorProvedor = new Map<string, typeof globalThis.fetch>();
let visual: { message: UserMessage; images: ImageContent[] } | undefined;
const agent = new Agent({
	// O pedido leva a identidade de cache da conversa e a política de repetição do motor; a rede é a do provedor.
	streamFn: (model, context, options) => {
		const current = visual;
		const outbound = current && model.input.includes("image") ? {
			...context,
			messages: context.messages.map((message) => message === current.message ? {
				...current.message,
				content: [
					...(typeof current.message.content === "string" ? [{ type: "text" as const, text: current.message.content }] : current.message.content),
					...current.images,
				],
			} : message),
		} : context;
		return models.streamSimple(model, outbound, {
			...options,
			...OPCOES_DE_REPETICAO,
			retryBudget: orcamento,
			sessionId: cache,
			fetch: fetchPorProvedor.get(model.provider) ?? fetchDoFornecedor,
		});
	},
	toolExecution: "parallel",
	// Os tetos da conversa valem em cada chamada ao provedor, também no meio de um turno gigante. O corte vale
	// também para a lista do próprio laço (ela é a mesma que chega aqui), que então não cresce sem limite.
	transformContext: async (messages) => {
		const fitted = fitMessages(messages);
		messages.splice(0, messages.length, ...fitted);
		return fitted;
	},
	// A lista do turno (`newMessages`, a que o `agent_end` leva) é limitada a cada volta do laço, junto com o contexto:
	// cada mensagem já entra dentro do teto (`boundInPlace` no `message_end`) e aqui sai a volta mais antiga que passar.
	finishTurn: ({ newMessages, context }) => {
		newMessages.splice(0, newMessages.length, ...fitMessages(newMessages));
		context.messages.splice(0, context.messages.length, ...fitMessages(context.messages));
	},
});

const stripPartial = (event: AssistantMessageEvent) => {
	if (!("partial" in event)) return event;
	const { partial: _partial, ...rest } = event;
	return rest;
};

agent.subscribe((event: AgentEvent) => {
	// A mensagem sai e fica no acumulador do laço já dentro do teto por mensagem (mesmo objeto).
	if (event.type === "message_start" || event.type === "message_end") boundInPlace(event.message);
	if (event.type === "message_update") {
		// Só o delta: `message` leva a mensagem inteira a cada evento e a
		// saída cresceria ao quadrado do tamanho da resposta.
		write({
			type: "message_update",
			assistantMessageEvent: stripPartial(event.assistantMessageEvent),
		});
		return;
	}
	// O `turn_end` do laço leva a mensagem e todos os resultados da volta (já entregues, um a um, nos `message_end`):
	// aqui vai sem a carga, para uma volta com muitas ferramentas não passar da linha que o Hub aceita.
	if (event.type === "turn_end") {
		write({ type: "turn_end" });
		return;
	}
	write(event);
	// O estado do processo também não passa dos tetos durante o turno, não só entre turnos. Com uma volta de
	// ferramentas aberta o corte espera: tirar a volta pela metade deixaria os resultados que ainda chegam sem a chamada.
	if (event.type === "message_end" && !batchOpen(agent.state.messages)) {
		agent.state.messages = fitMessages(agent.state.messages);
	}
});

/** A configuração do endereço próprio vem do cofre do Hub junto com a chave, e é conferida de novo aqui. */
async function enderecoProprio(provider: string): Promise<Endereco> {
	const credential = await credentials.read(provider);
	return enderecoDoCofre((credential as { endpoint?: unknown } | undefined)?.endpoint);
}

let streaming = false;
let model: Model<string> | undefined;

const handlers: Record<string, (command: Command) => Promise<void> | void> = {
	async prompt(command) {
		if (!model) throw new Error("nenhum modelo escolhido (set_model antes do prompt)");
		if (streaming || agent.state.isStreaming) throw new Error("já existe um turno em curso");
		const images: ImageContent[] = Array.isArray(command.images) ? command.images.slice(0, 3).flatMap((block) => {
			const data = block?.data;
			return block?.type === "image" && block.mimeType === "image/jpeg" &&
				typeof data === "string" && data.length <= 524288 && data.startsWith("/9j/") && /^[A-Za-z0-9+/]+={0,2}$/.test(data)
				? [{ type: "image" as const, mimeType: "image/jpeg", data }] : [];
		}) : [];
		const text = String(command.message ?? "");
		const message: UserMessage = {
			role: "user",
			content: [{ type: "text", text: images.length && !model.input.includes("image")
				? text + "\nO modelo selecionado não informou suporte a imagens. As prévias visuais não foram enviadas."
				: text }],
			timestamp: Date.now(),
		};
		respond(command.id, "prompt", { disposition: "started" });
		streaming = true;
		// O teto de espera de repetição vale para o turno inteiro, não para cada chamada dele.
		orcamento = orcamentoDoTurno();
		if (images.length && model.input.includes("image")) visual = { message, images };
		try {
			await agent.prompt(message);
		} catch (error) {
			write({ type: "error", error: error instanceof Error ? error.message : String(error) });
		} finally {
			visual = undefined;
			streaming = false;
			// O processo vivo também respeita os tetos entre turnos.
			agent.state.messages = fitMessages(agent.state.messages);
		}
	},
	async set_model(command) {
		const provider = String(command.provider);
		const modelId = String(command.modelId);
		// Os limites vêm do último «Testar acesso» (o Hub os guarda); sem eles, os padrões do fornecedor.
		const limite = (valor: unknown) => (Number.isSafeInteger(valor) && (valor as number) > 0 ? (valor as number) : undefined);
		const listado = { id: modelId, name: modelId, contextWindow: limite(command.contextWindow), maxTokens: limite(command.maxTokens) };
		let found: Model<string> | undefined;
		if (ehProprio(provider)) {
			const endereco = await enderecoProprio(provider);
			registrarProprio(models, provider, endereco);
			fetchPorProvedor.set(provider, comPrazoDeSilencio(fetchGuardado(endereco.local)));
			found = modeloProprio(provider, endereco, modelId, listado);
		} else {
			found = models.getModel(provider, modelId) ?? (ehFornecedor(provider) ? modeloDoFornecedor(provider, modelId, listado) : undefined);
		}
		if (!found) throw new Error(`modelo desconhecido: ${command.provider}/${command.modelId}`);
		// O Hub manda a identidade de cache desta conversa, da conta e do provedor a cada turno: ela substitui a
		// anterior, e o modelo recusado acima não chega a trocá-la.
		cache = identidadeDeCache(command.cacheKey);
		model = found;
		agent.state.model = found;
		respond(command.id, "set_model", { model: found });
	},
	get_state(command) {
		respond(command.id, "get_state", {
			model,
			isStreaming: streaming || agent.state.isStreaming,
			messageCount: agent.state.messages.length,
		});
	},
	new_session(command) {
		agent.abort();
		hubTools.failAll("sessão reiniciada");
		agent.state.messages = [];
		cache = undefined;
		orcamento = orcamentoDoTurno();
		respond(command.id, "new_session", { cancelled: true });
	},
	// «Testar acesso»: só lista os modelos que a chave do cofre enxerga. A resposta nunca leva corpo do fornecedor.
	async list_models(command) {
		const provider = String(command.provider);
		const faux = fauxHandle !== undefined && (provider === "faux" || provider === "faux2");
		if (!ehFornecedor(provider) && !ehProprio(provider) && !faux) throw new Error(`fornecedor desconhecido: ${provider}`);
		const credential = await credentials.read(provider);
		const key = (credential as { key?: unknown } | undefined)?.key;
		if (typeof key !== "string" || !key) return respond(command.id, "list_models", { ok: false, erro: "sem_chave" });
		if (faux) return respond(command.id, "list_models", fauxAcesso(provider, key, models.getModels(provider)));
		const prazo = AbortSignal.timeout(PRAZO_DO_TESTE_MS);
		if (ehProprio(provider)) {
			let endereco: Endereco;
			try {
				endereco = enderecoDoCofre((credential as { endpoint?: unknown }).endpoint);
			} catch {
				return respond(command.id, "list_models", { ok: false, erro: "destino_recusado" });
			}
			const fetch = comPrazoDeSilencio(fetchGuardado(endereco.local), prazoDeTeste);
			return respond(command.id, "list_models", await testarAcesso(fornecedorProprio(endereco), key, fetch, prazo, modeloProprioValido));
		}
		const id = provider as keyof typeof FORNECEDORES;
		respond(command.id, "list_models", await testarAcesso(FORNECEDORES[id], key, fetchDoTeste, prazo, (m) => modeloValido(id, m)));
	},
	get_available_models(command) {
		respond(command.id, "get_available_models", { models: models.getModels() });
	},
	set_system_prompt(command) {
		if (streaming || agent.state.isStreaming) throw new Error("set_system_prompt só vale fora de um turno");
		if (typeof command.prompt !== "string") throw new Error("set_system_prompt exige `prompt` texto");
		// O prompt de sistema é UM: a mensagem nova substitui a anterior (o Pi junta o texto de todas as mensagens de
		// sistema, então acrescentar uma segunda somaria os dois prompts ao pedido). A lista de ferramentas vive em
		// `state.tools`, fora da transcrição, e continua valendo.
		const conversa = agent.state.messages.filter((message) => message.role !== "system");
		agent.state.messages = [{ role: "system", content: command.prompt, timestamp: Date.now() }, ...conversa];
		respond(command.id, "set_system_prompt");
	},
	// Substitui a lista inteira; o Hub a manda antes do prompt, nunca durante o turno.
	set_tools(command) {
		if (streaming || agent.state.isStreaming) throw new Error("set_tools só vale fora de um turno");
		const specs = parseToolSpecs(command.tools);
		agent.state.tools = hubTools.toAgentTools(specs);
		respond(command.id, "set_tools", { count: specs.length });
	},
	// O Hub guarda a conversa; o processo novo (depois de cancelar, trocar de
	// provedor ou cair) a recebe aqui, depois do prompt de sistema e antes do prompt.
	restore_history(command) {
		if (streaming || agent.state.isStreaming) throw new Error("restore_history só vale fora de um turno");
		const history = fitMessages(parseHistory(command.messages));
		agent.state.messages = [...agent.state.messages.filter((message) => message.role === "system"), ...history];
		respond(command.id, "restore_history", { count: history.length });
	},
	tool_result(command) {
		const { callId, ok, output, error } = command as unknown as Record<string, unknown>;
		if (typeof callId !== "string" || typeof ok !== "boolean") throw new Error("tool_result inválido");
		hubTools.resolve({ callId, ok, output, error });
		respond(command.id, "tool_result");
	},
	abort(command) {
		agent.abort();
		hubTools.failAll("turno cancelado");
		respond(command.id, "abort");
	},
};

attachJsonlLineReader(process.stdin, (line) => {
	let command: Command;
	try {
		command = JSON.parse(line);
	} catch {
		return write({ type: "response", command: "parse", success: false, error: "linha não é JSON" });
	}
	const handle = handlers[command.type];
	if (!handle) return fail(command.id, command.type, `comando não suportado nesta fatia: ${command.type}`);
	Promise.resolve()
		.then(() => handle(command))
		.catch((error) => fail(command.id, command.type, error instanceof Error ? error.message : String(error)));
});

process.stdin.on("end", () => process.exit(0));
