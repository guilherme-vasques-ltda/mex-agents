# Regra de uso da arte própria da Mexerica

Este arquivo diz, para cada grupo de imagens da Mexerica, o que quem baixa o repositório pode e não pode fazer. A licença Apache-2.0 do
repositório cobre o **código**. Para a arte vale uma regra só, a abaixo.

**A partir do commit que fez esta mudança, a arte própria da Mexerica não é mais Apache-2.0.** Todo o resto do código continua Apache-2.0.

**Decisão do dono, 30/11/2026.** Toda a arte própria da Mexerica (imagens, ícones, mascote, personagens, Mexeriquinhas, avatares, fundos e logo) tem direitos reservados, sem exceção. Isso vale daqui para frente: não revoga o que quem baixou versões anteriores já recebeu sob a regra antiga.

**Titular:** © 2026 Guilherme Vasques Ltda. Todos os direitos reservados.

**Histórico (decisão de 19/11/2026, na parte das Mexeriquinhas e dos 19 ícones, substituída pela de 30/11/2026 acima).** Perguntado se os fundos de chat, os papéis de parede e os personagens ficam "só da Mexerica ou livres para
reuso", o dono escolheu "só da Mexerica" ("isso"). Sobre logo, mascote, símbolo e ícone do app ficarem reservados como marca e sobre as
Mexeriquinhas e os 20 ícones opcionais já estarem registrados como livres para reuso, respondeu "ISSO". (Na pasta há 19 opções com licença Apache-2.0 declarada na origem e o `padrao.png`, que segue a regra B.) Antes disso, em 19/11/2026, o dono
tinha liberado a arte própria para esta cópia ("sim, libera tudo, as artes são nossas, são minhas..." e "sim, volte. tudo.").

Em 27/11/2026 o dono aprovou a biblioteca de ícones de interface ("boa pode seguir"). Ela é desenho próprio da Mexerica, entra em
`brand/assets/icon/mexerica/` e segue a regra B, a da pasta `brand/assets/icon/`, como o `LEIA-ME.md` do próprio pacote já diz.

Este texto registra essas decisões em linguagem simples. Nenhum advogado o leu, e ele não é parecer jurídico.

## Regra única: direitos reservados, uso só dentro da Mexerica

**Regra por extensão.** Dentro das pastas abaixo, valem os direitos reservados para os arquivos de imagem e de arte (`.png`, `.webp`, `.svg`, `.icns`, `.icon`, `.jpg`, `.pdf` de logo e os textos que só descrevem a arte). Os arquivos de **código** (`.ts`, `.tsx`, `.css`, `.json` de dados e de configuração, `.html`) seguem Apache-2.0, como o resto do repositório. **Exceção:** tudo o que está em `brand/` e todo arquivo listado em `brand/ARTE-HASHES.tsv` é arte e fica reservado, qualquer que seja a extensão (por exemplo `brand/assets/icon/mexerica/manifesto.json`, com os mapeamentos e rótulos dos ícones).

Estes grupos **não** são licenciados sob Apache-2.0. A Mexerica
reserva os direitos que tiver sobre essas imagens e **não concede licença de reuso fora da Mexerica**. O titular que reserva esses direitos é o do rodapé do site, Guilherme Vasques Ltda. Os originais de 34 imagens se declaravam gerados por ferramenta de IA (ver "Procedência" abaixo); este texto não decide a titularidade de cada uma além disso. O uso permitido é **dentro
da Mexerica como distribuída**: ver, compilar e rodar o app com essas imagens. Não é permitido reusar, republicar ou incluir essas imagens em
outros produtos. O nome, a logo, o mascote e o ícone são tratados à parte, como marca reservada (ver [TRADEMARK.md](../TRADEMARK.md)). A
permissão pode ser ampliada depois, sem voltar atrás; o contrário não vale.

| Grupo | Caminhos | Arquivos |
| --- | --- | ---: |
| Fundos de chat e papéis de parede | `brand/assets/fundos-chat/`, `apps/desktop/src/renderer/assets/wallpapers/` | 128 |
| Personagens por papel | `brand/assets/personagens/` | 11 |
| Logo, mascote, símbolo, ícone do app, favicons e ícone da barra de menus | `brand/assets/logo/`, `apps/desktop/resources/icon.png`, `apps/desktop/resources/icon.svg`, `apps/desktop/resources/icon-tray.png`, `apps/desktop/resources/brand/Donnabot.icns`, `apps/desktop/resources/AppIcon.icon/`, `apps/desktop/resources/brand/`, `apps/desktop/resources/tray/`, `apps/desktop/src/renderer/assets/brand/`, `mintlify/logo-claro.svg`, `mintlify/logo-escuro.svg`, `mintlify/favicon.svg` (cópias dos arquivos de `brand/assets/logo/` para a documentação) | 139 |
| Variantes e fontes do ícone do app | `brand/assets/icon/` (fora `brand/assets/icon/mexerica/`) | 185 |
| Ícones de interface da Mexerica (159 SVGs, `manifesto.json`, `HASHES.tsv` e `LEIA-ME.md`); os desenhos também entram no app, nos botões | `brand/assets/icon/mexerica/` | 162 |
| Mexeriquinhas (pelúcia 3D, imagens e atlas), só as imagens | `apps/desktop/src/renderer/lib/mexeriquinhas/assets/` e as cópias para o iPhone, as 110 imagens WebP em `apps/mobile/ios/Kit/Sources/CodyncKit/Resources/Mexeriquinhas.xcassets/` (os `Contents.json` dessa pasta são código/dados e seguem Apache-2.0) | 595 + 110 |
| Ícones opcionais do app: as 19 opções e o `padrao.png` (ícone oficial reduzido) | `apps/desktop/resources/app-icons/` (`icone-01-*.png` a `icone-19-*.png` e `padrao.png`) | 20 |
| Avatares dos bots, só as imagens (o código da biblioteca segue Apache-2.0) | `apps/desktop/src/renderer/lib/donnabot-avatars/docs/preview-equipe.png` e qualquer outra imagem da pasta | 1 |

Os textos que descrevem os arquivos dentro dessas pastas (`LEIA-ME`, tabelas de medidas) seguem a regra da pasta em que estão. Alguns desses textos vêm do projeto de origem e citam caminhos que não estão nesta cópia (por exemplo `web/`, `docs/assets/brand/`, `docs/guides/marca.md`, `brand/propostas-icone-app/` e um branch de trabalho); são referências históricas, não arquivos distribuídos aqui.

## O que não entra em nenhuma regra

Marcas de terceiros não fazem parte da arte da Mexerica e não são cobertas por este arquivo: as logos dos serviços do catálogo de conectores,
os 43 ícones de agentes, o logotipo da Apple, `google.svg` e `computer-linux.svg`. Veja [THIRD_PARTY.md](../THIRD_PARTY.md).

## Procedência

`brand/ARTE-HASHES.tsv` lista cada arquivo com o grupo, a regra de uso (hoje sempre `reservada`; as linhas que diziam `apache-2.0` mudaram em 30/11/2026), se o original trazia credenciais C2PA, se o
arquivo foi alterado, e o SHA-256 e o tamanho da origem e do arquivo atual.

Os originais de 34 PNGs (os 20 fundos de chat, os 10 personagens e as 4 fontes originais do ícone) traziam credenciais de conteúdo C2PA assinadas pela
OpenAI e datadas de 07/11/2026, que diziam que foram geradas pelo ChatGPT (`gpt-image`). Por decisão do dono em 19/11/2026, esses 34 foram
recomprimidos sem perda para reduzir o peso, com os mesmos pixels; a recompressão removeu o bloco das credenciais, de modo que os arquivos atuais não a
carregam mais. Os originais intactos continuam no repositório de origem (revisão `d6a75dd0afb0bcddc917bcebcf7c8701085fc0f9`). O dono não informou a
ferramenta; este registro só repete o que as credenciais afirmavam. Não foram conferidos os termos de uso da ferramenta sobre titularidade ou uso
comercial das imagens geradas. Detalhes em [THIRD_PARTY.md](../THIRD_PARTY.md).
