# Infraestrutura e Tecnologias — AVIFnim Viewer

> Documento de referência da arquitetura, stack, empacotamento, CI/CD e segurança do
> **AVIFnim Viewer**. Atualizado em 2026-12-16. Versão do app: **0.1.2**; build de
> referência: **f711982** (13/12/2026).

## 1. Visão geral

O AVIFnim Viewer é um visualizador **gratuito e open source (MIT)** de imagens animadas
**AVIF, WebP e GIF**, de stills/sequências **PPM/PNM** e de **sequências numeradas PNG/JPG**,
disponível para **Windows, Linux e macOS**.

É um aplicativo **desktop local**, sem conta, sem telemetria e sem rede em operação normal.
O objetivo é ser leve e focado: abrir, animar e navegar imagens que os visualizadores nativos
nem sempre animam (por exemplo, AVIF no Fotos do Windows), com prefetch, zoom/pan, associações
opt-in e um fallback próprio para AVIF quando o webview do sistema não tem decoder.

O projeto também inclui um **funil discreto** para o AVIFnim pago (conversor separado): modal
após a 5ª visualização e banner contextual em GIF/WebP. O código do conversor **não** faz parte
deste repositório.

## 2. Stack em resumo

| Camada | Tecnologia |
|---|---|
| Shell desktop | **Tauri 2** (Rust + webview do sistema) |
| Backend | **Rust** (edição 2021, MSRV 1.88), `serde`/`serde_json`, `base64`, `image`, `rfd`, `open`, `tauri-plugin-single-instance` |
| Frontend | **HTML5 + CSS3 + JavaScript puro**, sem bundler; API global do Tauri (`withGlobalTauri`) |
| Webview | **WebView2** (Windows), **WebKitGTK 4.1** (Linux), **WKWebView** (macOS) |
| Decode AVIF — Linux | **libavif** + **dav1d** (CPU, link estático via `libavif-sys`, feature `codec-dav1d`) |
| Decode AVIF — Windows/macOS | webview nativo; fallback `avif-rust` (Rust puro, MIT) |
| Decode PPM/PNM | Rust puro com `image` (PNG/PNM); sem FFmpeg |
| Windows | instalador **NSIS** (current user), executável **portátil** e **MSIX** para Microsoft Store |
| Linux | pacote **.deb** (MIME types no `.desktop`, scripts `postinst`/`postremove`) |
| macOS | **DMG universal** (Intel + Apple Silicon) com LaunchServices e `CFBundleDocumentTypes` |
| Build/CI | **GitHub Actions**, Node.js 20 (CLI Tauri), Rust stable, `cargo fmt`, `clippy`, testes |
| Segurança | CSP restritiva, allowlist de URLs, validação de caminho/extensão, caps de tamanho, CodeQL, gitleaks, audit/deny, SBOM CycloneDX |
| Licença | **MIT** (app); avisos de terceiros em `THIRD_PARTY_NOTICES.md` |

Dependências específicas por plataforma (`src-tauri/Cargo.toml`):

- **Windows:** `avif-rust`, `winreg`
- **macOS:** `avif-rust`, `core-foundation-sys`
- **Linux:** `libavif-sys` com `codec-dav1d`, compilando libavif + dav1d estaticamente

## 3. Arquitetura

```text
┌─────────────────────────────────────────────────────────────────────┐
│                         AVIFnim Viewer (Tauri 2)                    │
│                                                                     │
│  ┌──────────────────────────────┐      IPC (invoke / Channel)        │
│  │ Frontend: src/               │◄──────────────────────────────────┤
│  │ HTML + CSS + JS (sem bundler)│                                   │
│  │ - viewer, zoom/pan, fullscreen│                                  │
│  │ - sequências, prefetch UI     │                                  │
│  │ - i18n PT-BR/EN-US            │                                  │
│  │ - About, settings, promo      │                                  │
│  │ - canvas: fallback AVIF Linux │                                  │
│  │ - modo textura (Tab)          │                                  │
│  └──────────────┬───────────────┘                                   │
│                 │                                                    │
│  ┌──────────────▼─────────────────────────────────────────────────┐ │
│  │ Backend Rust — src-tauri/src/                                  │ │
│  │ lib.rs        comandos, janela, allowlist, app_info, build    │ │
│  │ pnm.rs        decode PPM/PNM → PNG                            │ │
│  │ cache.rs      LRU de bytes para prefetch                       │ │
│  │ config.rs     settings.json no app data                        │ │
│  │ assoc.rs      associações opt-in (Windows, HKCU)               │ │
│  │ avif_native.rs  Linux: libavif/dav1d + streaming RGBA          │ │
│  │ avif_fallback.rs Windows/macOS: avif-rust → PNG data URLs      │ │
│  │ macos_ls.rs   LaunchServices / default handler no macOS        │ │
│  └──────────────┬─────────────────────────────────────────────────┘ │
│                 │                                                    │
│  ┌──────────────▼─────────────────────────────────────────────────┐ │
│  │ Webview do sistema                                             │ │
│  │ WebView2 / WebKitGTK / WKWebView                               │ │
│  │ - exibe AVIF/WebP/GIF nativos; renderiza UI; compõe na GPU     │ │
│  │ - Linux: WebKitGTK sem AVIF → canvas recebe frames do backend  │ │
│  └────────────────────────────────────────────────────────────────┘ │
└─────────────────────────────────────────────────────────────────────┘
```

O frontend é servido embutido no binário (`frontendDist: "../src"`). O backend expõe comandos
Tauri para abrir/escolher arquivos, listar irmãos da pasta, prefetch, cache, configurações,
associações, URLs e o fallback AVIF. O webview cuida da renderização final e da composição na GPU.

## 4. Frontend

- **Sem framework/bundler:** arquivos em `src/index.html`, `src/styles.css` e `src/main.js`.
  O CLI do Tauri só empacota os assets.
- **Estado central** em `state` (`main.js`): imagem atual, irmãos, índice, zoom/pan, fit/100%,
  sequência, cache de frames, autoplay, tema, i18n, modal aberto, modo textura etc.
- **Visualizador:**
  - `#viewer-img` para imagens nativas (AVIF/WebP/GIF/PNG/JPG/PPM);
  - `#avif-canvas` para o fallback AVIF do Linux (frames RGBA crus);
  - `#texture-preview` para o modo textura (Tab), que repete a imagem no viewport inteiro.
  - **Zoom/pan:** fit, 100%, fullscreen, roda do mouse e arrasto. O pan é permitido quando a
    imagem em modo real ultrapassa o viewport, inclusive em 100% (não só em zoom >100%).
  - **Modo textura:** `Tab` liga/desliga; `Esc` também sai. Texturas pequenas repetem 1:1;
    imagens grandes são reduzidas para mostrar pelo menos ~2 tiles por eixo. Frames animados
    atualizam o padrão; ao navegar para outra imagem o modo é encerrado.
- **Sequências:** detecção automática por nome numerado; reprodução em loop a 30/60 fps,
  com barra de sequência e autoplay.
- **i18n:** dicionários `pt` e `en-US` em `main.js`, aplicados via `data-i18n`. O About mostra
  o build stamp (`versão | commit - data`).
- **Recursos de UI:** checkerboard de transparência, fundos, tema claro/escuro, menu de contexto
  próprio, informações do arquivo, configurações, tela cheia, copiar imagem/caminho,
  "abrir com", arrastar e soltar e associações de arquivo.

## 5. Backend Rust

| Módulo | Responsabilidade |
|---|---|
| `lib.rs` | Comandos Tauri (`load_image`, `list_siblings`, `prefetch`, `app_info`, `open_url`, `decode_avif_fallback`, `start_avif_stream`/`stop_avif_stream`, associações etc.), allowlist de URLs, validação de caminho/extensão, janela única e integração da UI. |
| `pnm.rs` | Decodificação PPM/PNM (P1–P6, 8/16-bit) para PNG, com caps de segurança. |
| `cache.rs` | Cache LRU de bytes usado pelo prefetch bidirecional. |
| `config.rs` | Leitura/gravação de `settings.json` no diretório de dados do app. |
| `assoc.rs` | Associações opt-in no Windows (`HKCU`), sem alterar padrões silenciosamente. |
| `avif_native.rs` | **Linux:** decode AVIF com libavif + dav1d (still/animado), streaming de frames RGBA via canal binário do Tauri e loop de animação. |
| `avif_fallback.rs` | **Windows/macOS:** fallback AVIF com `avif-rust` (PNG data URLs), usado apenas quando o `<img>` do webview falha. |
| `macos_ls.rs` | `UTTypeCreatePreferredIdentifierForTag` + `LSSetDefaultRoleHandlerForContentType` para o botão de padrão no macOS. |
| `build.rs` | Embute commit curto e data do Git no binário (build stamp do About); fallback para `dev`/`unknown`. |

### Build stamp

`build.rs` executa `git rev-parse --short HEAD` e `git log -1 --format=%cs`, grava
`AVIFNIM_BUILD_COMMIT` e `AVIFNIM_BUILD_DATE`, e `app_info` os expõe ao frontend. O About mostra,
por exemplo:

```text
0.1.2 | f711982 - 2026-12-13
```

Isso identifica a build instalada sem depender do hash do artefato. Variáveis de ambiente
`AVIFNIM_BUILD_COMMIT` e `AVIFNIM_BUILD_DATE` podem sobrescrever os valores (CI/tarball).

## 6. Pipeline de mídia

### 6.1 Caminho nativo (WebView)

WebView2, WebKitGTK e WKWebView exibem AVIF/WebP/GIF/PNG/JPG via `<img>`. A GPU do sistema é
usada pelo webview para composição, zoom e renderização; o decode de imagens é feito pelo
decoder do próprio webview (CPU, com aceleração específica do navegador/SO quando disponível).

Se o `<img>` falha em um AVIF, o frontend chama o fallback da plataforma.

### 6.2 Linux — libavif + dav1d + streaming

No Linux, o WebKitGTK do Mint não decodifica AVIF (nem still nem animado). O caminho é:

```text
AVIF
  → libavif (parser/container) + dav1d (AV1, CPU)
  → RGBA por frame
  → canal binário do Tauri (InvokeResponseBody::Raw)
  → canvas 2D (putImageData)
```

- **Pacotes estáticos:** `libavif` e `dav1d` são compilados via `libavif-sys` com
  `default-features = false, features = ["codec-dav1d"]`; não há dependência de runtime extra
  no `.deb` nem FFmpeg/GPL. O CI instala `cmake`, `meson`, `ninja-build`, `nasm` e `pkg-config`.
- **Cabeçalho do frame (28 bytes):** magic `AVF1`, largura, altura, duração (ms), índice,
  total de frames e flags (`animated`) em little-endian, seguido dos pixels RGBA.
- **Streaming:** `start_avif_stream` cria um thread que decodifica e envia frames pelo
  `Channel`; `stop_avif_stream` cancela ao navegar. O canvas desenha o primeiro frame assim que
  chega e vai recebendo os próximos.
- **Pacing:** o próximo frame é decodificado **antes** da espera; o sleep desconta o tempo de
  decode (deadline absoluto), evitando o efeito de slow motion. A duração usa
  `imageTiming.duration` e, quando necessário, `durationInTimescales / timescale`.
- **Limites:** 100 MPix por frame; o limite artificial de 300 frames foi removido. O fallback
  PNG legado mantém teto de 384 MB de PNG acumulado.
- **Loop:** a animação reinicia no fim, até a troca de imagem ou cancelamento.

### 6.3 Windows e macOS — fallback `avif-rust`

O webview normalmente já decodifica AVIF nesses sistemas. Se o `<img>` falhar, o backend decodifica
com `avif-rust` (Rust puro) e devolve PNGs em data URLs para o player; o frontend usa `<img>` e o
player de sequência. O teto de PNGs acumulados é 384 MB.

### 6.4 PPM/PNM e sequências

- **PPM/PNM:** leitura e conversão para PNG em Rust puro (`image`), com validação de cabeçalho,
  dimensões e limite de 100 MPix; arquivo de entrada limitado a 256 MB.
- **Sequências PNG/JPG:** o frontend detecta o padrão numérico no nome, carrega os irmãos via
  backend e alterna os frames a 30/60 fps; o prefetch usa cache LRU e janela configurável.
- **Prefetch:** `list_siblings` + `prefetch` mantêm bytes dos vizinhos em cache, com teto de
  memória configurável (padrão 128 MB).

### 6.5 Build stamp no About

O About exibe versão do app, commit curto e data do commit do build. A versão do **pacote MSIX**
pode ser diferente da versão do app (por exemplo, `0.1.3.0` vs. `0.1.2`), pois a Store exige
versionamento próprio e revision `0`.

## 7. Segurança e privacidade

- **Local-first:** sem conta, sem telemetria e sem chamadas de rede no uso normal; o app só abre
  URLs oficiais por ação explícita do usuário.
- **CSP restritiva** em `src-tauri/tauri.conf.json`: `default-src 'self'`, `img-src 'self' data: blob:`,
  `script-src 'self'`, `object-src 'none'`, `frame-src 'none'`, `form-action 'none'`, entre outras.
- **Allowlist de URLs:** `open_url` só aceita links oficiais do projeto, página de compra do
  AVIFnim, PayPal de doação e o e-mail do autor; o navegador é aberto de forma destacada
  (`open::that_detached`).
- **Validação de arquivos:** extensões permitidas, existência do arquivo, limite de 256 MB,
  100 MPix no parse/decodificação e caps de PNG no fallback.
- **Associações opt-in:** no Windows NSIS, o usuário escolhe formatos; o app não silencia
  padrões do sistema. No MSIX, as associações são declaradas no manifesto e o padrão é escolhido
  pelo usuário em Aplicativos padrão.
- **MSIX `runFullTrust`:** necessário por ser app desktop Win32/Tauri com WebView2 e acesso a
  arquivos escolhidos pelo usuário; requer aprovação da Store (não é privilégio de administrador).
- **Supply chain:** dependências de Actions pinadas por SHA, Dependabot, `npm audit`, `cargo audit`,
  `cargo deny` (advisories + licenças), SBOM CycloneDX, CodeQL (JavaScript) e gitleaks.
- **Sem FFmpeg/GPL no Viewer:** o app não carrega FFmpeg; PPM/PNM usa `image`, e o fallback AVIF
  do Linux usa libavif/dav1d. O conversor pago AVIFnim é produto separado.

## 8. Empacotamento e distribuição

### 8.1 Windows — NSIS e portátil

- **NSIS (`installMode: currentUser`):** instalador por usuário, com seletor de idioma
  (Português BR/English), página de associações opt-in (desmarcadas por padrão) e hooks em
  `src-tauri/windows/nsis-hooks.nsh`.
- **Uninstall:** remove o atalho do Desktop pelo nome exato (mesmo se o alvo antigo não existir),
  remove associações criadas pelo app e limpa as chaves de desinstalação em **HKCU e HKLM**,
  inclusive entradas órfãs. O `installer.nsi` é um template customizado do Tauri.
- **Portátil:** executável em `src-tauri/target/release/avifnim-viewer.exe`, copiado para
  `dist/...-unpacked/`; não tem instalador nem uninstaller.
- **MSIX:** ver seção 8.2.

### 8.2 MSIX / Microsoft Store

- **Pacote separado** do NSIS; não instale os dois juntos na mesma máquina.
- **Identidade:** `EversonMayer.AVIFnimViewer`, Publisher
  `CN=1D858FBC-162E-499E-A62D-E5B3D2AA6774`, PublisherDisplayName `Everson Mayer`; PFN e SID são
  derivados pelo Windows. O `Store ID` e o deep link são metadados do Partner Center, não do app.
- **Manifesto:** `Windows.FullTrustApplication` + `runFullTrust`, logos e **fileTypeAssociation**
  para `.avif`, `.webp`, `.gif`, `.ppm`, `.pgm`, `.pbm` e `.pnm`. O app aparece em “Abrir com” e
  Aplicativos padrão, mas a escolha do padrão é do usuário.
- **Versão:** o MSIX usa quatro partes. A Store exige **revision 0**: `0.1.2.1` é inválido;
  `0.1.3.0` é válido. O script `scripts/build-msix.ps1` aceita `-Version` e gera
  `dist/AVIFnim.Viewer_<display>_x64.msix` (nome de exibição com 3 partes).
- **Build:** `scripts/build-msix.ps1` usa `npx tauri build --no-bundle`, `makeappx.exe`,
  `signtool.exe` (quando há certificado) e valida o XML do manifesto. O workflow `msix.yml`
  recebe a versão por input e gera artefato **sem assinatura**; para teste local é preciso
  assinar e confiar no certificado (o Publisher do certificado deve bater com o manifesto).
- **Estado atual:** o MSIX `0.1.3.0` (build `6ccca00`) é a versão válida para a Store, porém
  anterior ao pan em 100% e ao modo textura; a próxima versão para a Store com esses recursos é
  **0.1.4.0** (revision 0). O About do app continua exibindo a versão do app (0.1.2) e o build
  stamp do commit.
- **runFullTrust:** a Store exige aprovação da capability restrita; o formulário deve explicar que
  o app é Win32/Tauri, abre arquivos escolhidos pelo usuário, usa WebView2 e roda como usuário
  comum, sem elevação, serviços ou background.

### 8.3 Linux — `.deb`

- Build Tauri `--bundles deb --config src-tauri/tauri.linux.conf.json`; arquivo final
  `avifnim-viewer_<versão>_amd64.deb` (nome normalizado por `scripts/fix-deb-package-name.sh`).
- **MIME types** no `.desktop` para AVIF, WebP, GIF e PPM/PNM; o gerenciador de arquivos mostra
  “Abrir com”. O app não altera o padrão.
- **postinst:** cria atalho `avifnim-viewer.desktop` na área de trabalho do usuário (via
  `SUDO_USER`/`PKEXEC_UID`, `xdg-user-dir` com fallback) e marca como confiável com `gio`.
- **postremove:** em `remove`/`purge`, percorre usuários humanos (`getent passwd`, UID ≥ 1000) e
  remove o atalho de `~/Desktop` e do `XDG_DESKTOP_DIR`, funcionando também na desinstalação pela
  interface gráfica; em `upgrade` não remove.
- **Descrição:** short/long description do `.deb` fixas em **inglês** via
  `tauri.linux.conf.json`; o CI valida com `dpkg-deb -f`.
- **Runtime:** WebKitGTK 4.1 + GTK 3; o fallback AVIF é estático (libavif/dav1d) e não adiciona
  dependências extras. Requer Ubuntu 22.04+ / Mint compatível no build.

### 8.4 macOS — DMG

- Build universal (Intel + Apple Silicon), DMG com fundo 660×400 e posições de ícones definidas em
  `tauri.conf.json`.
- `CFBundleDocumentTypes` em `tauri.macos.conf.json` e `macos_ls.rs` para o botão de definir padrão.
- Abertura de arquivo via Finder/Apple Event antes do frontend carregar: `pending_open` é consumido
  por `initial_arg`.
- Sem notarização/assinatura nesta versão; distribuição manual via DMG. Não há instalador nem
  atalho de Desktop.

### 8.5 Artefatos locais

`dist/` guarda os binários gerados localmente (não versionados no git) e o `README.md` com
tamanhos, hashes e commits correspondentes; `dist/SHA256SUMS.txt` reúne os hashes. Os workflows
também publicam artefatos no GitHub Actions e o `release.yml` anexa assets, checksums e SBOM a
releases.

## 9. CI/CD — GitHub Actions

| Workflow | Disparo | O que faz |
|---|---|---|
| `ci.yml` | push / PR | `cargo fmt --check`, `cargo test`, build debug sem bundle, `cargo clippy -D warnings`; `installer-test` compila NSIS e testa associações opt-in + uninstall; supply chain com `npm audit`, `cargo audit`, `cargo deny`, SBOM CycloneDX. |
| `platforms.yml` | `workflow_dispatch` | Linux `.deb` (testes nativos do AVIF, build, normalização do nome, verificação da descrição em inglês, upload) + smoke test de runtime com Xvfb; macOS `.dmg` universal. |
| `msix.yml` | `workflow_dispatch` com input `version` (padrão `0.1.3.0`) | Build MSIX x64 no Windows com `scripts/build-msix.ps1 -Version`, pacote sem assinatura, upload do artefato `windows-msix`. |
| `release.yml` | push / `workflow_dispatch` | Build/upload do release Windows via `tauri-action`; gera SBOM CycloneDX e `SHA256SUMS.txt` e anexa à release; job de testes. |
| `codeql.yml` | push / PR / schedule / dispatch | Análise CodeQL do JavaScript (frontend). |
| `gitleaks.yml` | push / PR / schedule / dispatch | Varredura de segredos no histórico completo. |

Os binários MSIX e Linux/macOS ficam como artefatos do Actions; o envio ao Partner Center é
manual, com o MSIX gerado para a versão de pacote desejada.

## 10. Estrutura do repositório

```text
src/                         frontend HTML/CSS/JS (index.html, styles.css, main.js, assets/)
src-tauri/
  src/lib.rs                 backend e comandos Tauri
  src/pnm.rs                 PPM/PNM -> PNG
  src/cache.rs               cache LRU do prefetch
  src/config.rs              settings
  src/assoc.rs               associações Windows
  src/avif_native.rs         fallback AVIF Linux (libavif + dav1d + stream)
  src/avif_fallback.rs       fallback AVIF Windows/macOS (avif-rust + PNG)
  src/macos_ls.rs            LaunchServices
  build.rs                   build stamp do About
  windows/installer.nsi      template NSIS customizado
  windows/nsis-hooks.nsh     hooks NSIS (associações opt-in)
  linux/postinst.sh          atalho Linux na instalação
  linux/postremove.sh        limpeza do atalho Linux
  tauri.conf.json            config base, CSP, bundle, janela
  tauri.linux.conf.json      MIME types e descrição .deb em inglês
  tauri.macos.conf.json      CFBundleDocumentTypes
  Cargo.toml / Cargo.lock
msix/                        AppxManifest.xml e assets do pacote Store
scripts/                     build-msix.ps1, build.ps1, test-installer.ps1, collect-dist.ps1 etc.
.github/workflows/           CI, platforms, msix, release, codeql, gitleaks
tests/assets/                amostras AVIF/WebP/GIF/PNM/sequências
store-assets/                textos, screenshots e páginas de privacidade/suporte
docs/                        BUILD, QA, MSIX, RELEASING, PROJECT_STATUS, este documento
dist/                        artefatos locais + README/checksums (binários não versionados)
prd-avifnim-viewer.md        PRD do produto
```

## 11. Requisitos de build

| Ambiente | Requisitos |
|---|---|
| **Windows** | Rust stable (MSVC), Visual Studio Build Tools (C++), Windows SDK (`makeappx`/`signtool` para MSIX), Node.js 20, WebView2 Runtime. NSIS é gerado pelo CLI Tauri. |
| **Linux** | Rust stable, Node.js 20, WebKitGTK 4.1 dev, GTK 3 dev, `librsvg2-dev`, `build-essential`, `cmake`, `meson`, `ninja-build`, `nasm`, `pkg-config`, `patchelf` (para o fallback AVIF nativo). |
| **macOS** | Rust stable, Xcode Command Line Tools, Node.js 20; build universal no CI (`macos-latest`). |
| **CI** | GitHub Actions pinadas por SHA, toolchain Rust stable, Node 20, cache de Cargo/npm. |

Comandos frequentes:

```bash
npm ci
npm run dev                # desenvolvimento
npx tauri build            # Windows: NSIS (config base)
npx tauri build --debug --no-bundle
cargo test --manifest-path src-tauri/Cargo.toml
cargo fmt --all --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml -- -D warnings
```

MSIX (Windows SDK): `powershell -ExecutionPolicy Bypass -File scripts/build-msix.ps1 -Version 0.1.4.0`.

## 12. Testes e qualidade

- **Testes unitários Rust:** parse/decode PPM/PNM, cache LRU, ordenação natural, allowlist de
  URLs, build stamp e testes nativos do AVIF no Linux (`anim.avif` com 8 frames, `still.avif` e
  streaming de frames RGBA).
- **Teste de instalador NSIS:** `scripts/test-installer.ps1` instala silenciosamente, verifica
  associações opt-in e desinstala; verifica limpeza de atalho/registro.
- **Smoke test Linux:** instala o `.deb` e abre o app sob Xvfb no CI.
- **Qualidade de código:** `cargo fmt --check`, `cargo clippy -D warnings`, CodeQL (JS), gitleaks.
- **Supply chain:** `npm audit`, `cargo audit`, `cargo deny` (advisories + licenças), SBOM
  CycloneDX no CI e na release.
- **Benchmarks:** `scripts/bench-startup.ps1`; histórico no `docs/PROJECT_STATUS.md` e ADRs.

## 13. Limitações e decisões atuais

- **AVIF no Linux:** depende do fallback nativo porque o WebKitGTK do Mint não traz decoder AVIF.
  O decode é CPU (dav1d); não há aceleração por GPU nesse caminho.
- **`runFullTrust`:** o MSIX é full-trust (app desktop), portanto a Store exige aprovação da
  capability restrita; o pacote local sem assinatura não instala até ser assinado com certificado
  confiável.
- **Assinatura:** NSIS e MSIX são gerados sem assinatura de código nesta fase; macOS sem
  notarização. SmartScreen/avisos do sistema podem aparecer.
- **Store:** o revision do pacote deve ser 0; o MSIX `0.1.3.0` atual antecede pan/textura. Para
  publicar esses recursos, gerar `0.1.4.0` (ou superior com revision 0) e enviar o novo MSIX.
- **GIF/WebP/AVIF e associações:** o app não altera padrões do sistema silenciosamente; o usuário
  escolhe “Abrir com”/Aplicativos padrão.
- **Mesma máquina:** não instalar NSIS e MSIX simultaneamente; são pacotes separados para o
  mesmo app.
- **Windows/macOS fallback AVIF:** `avif-rust` é usado apenas quando o webview falha; o caminho
  Linux é o único que sempre usa o decoder nativo.
- **Build stamp:** mostra o último commit do Git e a data do commit; builds com alterações não
  commitadas continuam exibindo o commit anterior (não há sufixo `dirty`).

## 14. Licenciamento e produtos relacionados

- **AVIFnim Viewer:** MIT (`LICENSE`). Avisos de dependências em `THIRD_PARTY_NOTICES.md`.
- **Terceiros principais:** Tauri (MIT/Apache-2.0), Rust crates, libavif (BSD-2-Clause), dav1d
  (BSD-2-Clause), `avif-rust` (MIT) e `image` (MIT/Apache-2.0); ver o arquivo de avisos.
- **AVIFnim (conversor pago):** produto proprietário separado; o executável usa FFmpeg (GPL) e
  Electron (MIT), mas **esse código não é incluído neste repositório nem no Viewer**. A página
  `eula.html` do site pertence ao conversor, não ao Viewer.
- **Sem FFmpeg/GPL no Viewer:** o pipeline de imagem do visualizador é Rust/libavif/dav1d.

## 15. Referências

- [README do projeto](../README.md)
- [Build](../docs/BUILD.md), [QA](../docs/QA.md), [Releasing](../docs/RELEASING.md)
- [MSIX / Microsoft Store](../docs/MSIX.md)
- [Status do projeto](../docs/PROJECT_STATUS.md)
- [Política de segurança](../SECURITY.md), [avisos de terceiros](../THIRD_PARTY_NOTICES.md)
- [Artefatos locais e hashes](../dist/README.md)
