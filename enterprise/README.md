# enterprise/

Recursos de **organização** da Mexerica, sob a [Elastic License 2.0](LICENSE) (texto oficial, sem
alteração). O resto do repositório é Apache-2.0; veja [LICENSING.md](../LICENSING.md).

## O que mora aqui

Recursos de empresa, ligados um a um pela chave de licença:

| id | Recurso |
|---|---|
| `sso` | Login SSO da empresa |
| `admin` | Admin de uma organização com vários membros |
| `assentos` | Assentos |
| `auditoria` | Auditoria |
| `teto_organizacao` | Teto de gasto por organização |
| `marca_branca` | Marca branca |

Os recursos ainda não estão publicados: esta pasta só define a licença. O que é de uma pessoa
(bots, Tangas, times do usuário, Composio, chave própria) fica fora daqui, em Apache-2.0.

## Chave de licença

Quando a chave pública for publicada, o Hub vai verificar a chave offline, por assinatura Ed25519,
e só ligar o recurso que a chave lista e enquanto ela não vence. Hoje ele recusa qualquer chave. Sem a pasta, sem chave ou com chave inválida ou vencida, o Hub roda a edição
aberta, sem perder dados. A chave vai na variável `MEXERICA_LICENSE_KEY` ou no arquivo
`license.key` da pasta de dados do Hub.

Ler, compilar e testar o código desta pasta não pede chave. Para usar em produção, peça uma chave
pelo `support@mexerica.app`. Ainda não há chaves emitidas.

Licenciante: os titulares da Mexerica.
