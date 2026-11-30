# Licenças deste repositório

O repositório tem duas licenças, separadas por pasta:

| Onde | Licença | Em resumo |
|---|---|---|
| O código fora de `enterprise/` | [Apache License 2.0](LICENSE) | Livre para usar, mudar, redistribuir e usar em produção, inclusive comercialmente, mantendo os avisos de [NOTICE](NOTICE). |
| `enterprise/` | [Elastic License 2.0](enterprise/LICENSE) | Pode ler, testar e mudar. Não pode oferecer a terceiros como serviço hospedado com uma parte substancial dos recursos, nem contornar a chave de licença. Os recursos, quando publicados, só ligam com uma chave válida. |

## O que fica em cada parte

- **Apache-2.0 (núcleo):** o app completo de uma pessoa: Hub, app de desktop, Web local, clientes móveis,
  motor, bots, Tangas, times do usuário, Composio e chave própria de modelo. O código herdado do
  [Codync](https://github.com/leepokai/Codync) continua Apache-2.0, com a atribuição em [NOTICE](NOTICE).
- **`enterprise/` (organização):** login SSO da empresa, admin de uma organização com vários membros,
  assentos, auditoria, teto de gasto por organização e marca branca. Veja [enterprise/README.md](enterprise/README.md).

## Sem a pasta ou sem chave

O Hub compila e roda sem `enterprise/`. Sem a pasta, sem chave, com chave inválida ou vencida, ele roda a
edição aberta: nada some do app de uma pessoa e nenhum dado é apagado; só os recursos de organização
ficam desligados.

## Contribuições

Contribuição fora de `enterprise/` entra sob Apache-2.0, como diz o [CONTRIBUTING.md](CONTRIBUTING.md).
Contribuição dentro de `enterprise/` entra sob a Elastic License 2.0.

Fora do código, material de terceiros segue a própria licença, listada em [THIRD_PARTY.md](THIRD_PARTY.md). A arte segue
[brand/LICENCA-DA-ARTE.md](brand/LICENCA-DA-ARTE.md) e as marcas, [TRADEMARK.md](TRADEMARK.md).
Nenhum advogado leu este texto.
