# ghfetch

[English](README.md) · **Español**

Un resumen rápido, al estilo Fastfetch, de tu perfil de GitHub y tu sistema, con tema Gruvbox oscuro. Escrito en Rust.

![ghfetch](docs/assets/preview.png)

## Características

- Avatar como imagen real en el terminal (kitty, sixel, iTerm2), con alternativa en texto a color.
- Información del sistema: SO, kernel, uptime, paquetes, shell, terminal, WM, CPU, GPU, memoria y disco.
- Estadísticas de GitHub (seguidores, repositorios, estrellas, lenguajes, fecha de alta) y tus repositorios destacados.
- Un comando aparte, `ghfetch contributions`, con el calendario de contribuciones completo, totales y rachas.
- Layout que se adapta al ancho del terminal, desde dos columnas junto al avatar hasta una sola columna. Cada columna mantiene su ancho natural, y los valores largos pasan a la línea siguiente en vez de cortarse.
- Iconos Nerd Font si hay una Nerd Font instalada; si no, solo etiquetas.
- Ejecución opcional en cada terminal interactivo nuevo (zsh, bash, fish).
- Funciona en Linux, Android (Termux), macOS, Windows y WSL, con alternativas en ASCII y sin color.
- Lee la información del sistema del kernel (`/proc`, `/sys`, propiedades de Android, APIs del SO) sin lanzar procesos. Los datos de GitHub se guardan en caché, y la caché se usa sin conexión.

## Sistemas operativos

| Plataforma | Arquitecturas | Estado |
|------------|---------------|--------|
| Linux (Arch, Debian, Ubuntu, Fedora y otras) | x86_64, aarch64 | Probado en hardware; CI |
| Android (Termux) | aarch64, armv7, x86_64 | Compila en CI; falta probarlo en un dispositivo |
| macOS 11+ | Apple Silicon, Intel | Compilado y probado en CI |
| Windows 10/11 | x86_64 | Compilado y probado en CI |
| WSL 1/2 | como Linux | Se detecta; no probado en un WSL real |
| FreeBSD | x86_64 | Compila (revisión de tipos en CI); no ejecutado |

"CI" significa que GitHub Actions compila la plataforma y ejecuta allí los tests. No significa que alguien haya revisado el dashboard a ojo en esa plataforma.

## Instalación

### Linux, macOS, WSL, BSD

```bash
git clone https://github.com/hustavojhon/ghfetch.git
cd ghfetch
bash install.sh
```

El instalador compila el binario en modo release y lo instala en `~/.local/bin` (crea la carpeta y avisa si no está en el `PATH`). Crea el archivo de configuración solo si no existe, opcionalmente guarda un token (permisos 600) y añade el hook de inicio, y nunca usa `sudo`. Para compilar hacen falta Rust estable y un compilador de C; si falta alguno, el instalador dice qué paquete instalar.

| Comando | Efecto |
|---------|--------|
| `bash install.sh --update` | Recompila y reemplaza el binario; conserva config, token y caché |
| `bash install.sh --yes --no-startup` | Instalación sin preguntas y sin hook en el shell |
| `bash uninstall.sh` | Quita el hook y el binario; conserva config y caché |
| `bash uninstall.sh --purge-config --purge-cache` | Además borra config, token y caché |

Instalación manual: `cargo install --locked --path .` (en `~/.cargo/bin`).

### Android (Termux)

En Termux:

```bash
pkg update
pkg install git rust clang
git clone https://github.com/hustavojhon/ghfetch.git
cd ghfetch
bash install.sh
```

El binario va a `$PREFIX/bin`, que siempre está en el `PATH`, y el hook de inicio a `~/.bashrc` (o al archivo de tu shell). No hacen falta paquetes extra de Termux: los datos de Android salen de las propiedades del sistema, no de `getprop`, `lshw` ni otras herramientas.

- Actualizar: `cd ghfetch && git pull && bash install.sh --update`
- Desinstalar: `bash uninstall.sh`
- Iconos: copia una Nerd Font a `~/.termux/font.ttf` y ejecuta `termux-reload-settings`. ghfetch lee el nombre de esa fuente y solo muestra iconos si es una Nerd Font.
- `termux-setup-storage` no es necesario. La fila de disco muestra la partición `/data`, donde están tu home de Termux y el almacenamiento compartido.

### Windows

Instala Rust con [rustup](https://rustup.rs) (también ofrece instalar las Visual Studio C++ Build Tools que necesita) y en PowerShell:

```powershell
cargo install --locked --git https://github.com/hustavojhon/ghfetch
```

Para ejecutarlo en cada ventana nueva de PowerShell, añade `ghfetch --startup` al archivo al que apunta `$PROFILE`. `--install-startup` solo gestiona zsh, bash y fish. Se desinstala con `cargo uninstall ghfetch`.

### Ubicación de la configuración y la caché

| Plataforma | Config (`config.toml`, `token`) | Caché |
|------------|---------------------------------|-------|
| Linux, Termux, WSL, BSD | `~/.config/ghfetch/` (`$XDG_CONFIG_HOME`) | `~/.cache/ghfetch/` (`$XDG_CACHE_HOME`) |
| macOS | `~/Library/Application Support/ghfetch/` | `~/Library/Caches/ghfetch/` |
| Windows | `%APPDATA%\ghfetch\` | `%LOCALAPPDATA%\ghfetch\` |

`ghfetch --doctor` muestra las rutas en uso.

## Uso

```bash
ghfetch                         # tu perfil (usuario detectado desde git o gh)
ghfetch -u torvalds             # otro usuario
ghfetch --image-protocol blocks # avatar en texto aunque haya soporte de imágenes
ghfetch --icons none            # etiquetas sin iconos
ghfetch --offline               # solo datos en caché
ghfetch --refresh               # ignora la caché
ghfetch --doctor                # qué se detectó y por qué
```

Otras opciones: `--no-avatar`, `--no-system`, `--no-header`, `--no-profile`, `--no-repos`, `-w/--avatar-width`, `--no-visuals`, `--ascii`, `--color auto|always|never`, `--clear-cache`. La lista completa está en `ghfetch --help`.

### Calendario de contribuciones

```bash
ghfetch contributions              # últimos 12 meses
ghfetch contributions --year 2024  # un año natural
ghfetch contributions -u torvalds  # otro usuario
```

![ghfetch contributions](docs/assets/contributions.png)

Muestra los meses y los días de la semana, cinco niveles de intensidad, el total, y la racha actual y la más larga. En terminales estrechos y en el móvil el año se divide en bloques apilados, así las celdas mantienen su tamaño; por debajo de 26 columnas indica el ancho mínimo. Usa la misma caché que el dashboard y acepta `--offline`, `--refresh`, `--color` y `-m/--max-weeks`. `--no-contributions` se sigue aceptando por compatibilidad con scripts antiguos, pero no tiene efecto.

### Ejecutar al abrir un terminal

```bash
ghfetch --install-startup        # shell actual; o zsh, bash, fish, all
ghfetch --disable-startup        # mantiene el hook, pero lo desactiva
ghfetch --uninstall-startup
```

Esto añade un bloque marcado a `~/.zshrc` o `~/.bashrc`, o crea `~/.config/fish/conf.d/ghfetch.fish`. Ejecutarlo otra vez no duplica el bloque. No se ejecuta en scripts, pipes, sesiones SSH, terminales de IDE, CI, shells anidados ni terminales menores de 40×10. Nunca espera a la red: muestra los datos en caché y los actualiza en segundo plano.

## Configuración

`config.toml` en la carpeta de configuración de arriba (o `--config`, `GHFETCH_CONFIG`). Todas las claves son opcionales; [`config.example.toml`](config.example.toml) las lista todas con comentarios, y `ghfetch --init-config` crea el archivo.

```toml
username = "octocat"

[display]
image_protocol = "auto"   # auto, kitty, sixel, iterm2, blocks, ascii
icons = "auto"            # auto, nerd, none
charset = "auto"          # auto, unicode, ascii
max_repos = 5
max_contrib_weeks = 53     # semanas en `ghfetch contributions`

[startup]
enabled = true
skip_ssh = true
skip_multiplexer = false
```

El token de GitHub es opcional. Sube el límite de la API y activa el calendario de contribuciones por GraphQL. ghfetch lo busca en este orden: `GITHUB_TOKEN`, `GH_TOKEN`, el archivo `token` junto a `config.toml`.

## Terminales compatibles

| Terminal | Avatar con `auto` | Colores |
|----------|-------------------|---------|
| kitty, Ghostty | imagen kitty graphics | truecolor |
| foot | imagen sixel | truecolor |
| Konsole ≥ 22.04 | imagen sixel (anteriores: texto) | truecolor |
| WezTerm, iTerm2 | imagen iTerm2 inline | truecolor |
| Alacritty, GNOME Terminal y otros terminales VTE, VS Code | texto con medios bloques | truecolor |
| Windows Terminal, consola de Windows (Windows 10+), ConEmu | texto con medios bloques | truecolor |
| Termux | texto con medios bloques | truecolor |
| Apple Terminal | texto con medios bloques | 256 colores |
| tmux, screen, zellij | texto con medios bloques | según `TERM`/`COLORTERM` |
| consola Linux (`TERM=linux`) | ASCII | 16 colores |
| terminales desconocidos | medios bloques o ASCII | según `COLORTERM`/`TERM` |

### Imágenes en el terminal

- Con `auto` solo se usa una imagen en los terminales marcados arriba, que la soportan de serie. En los demás, incluidos Windows Terminal, Termux y VTE (cuyas versiones más nuevas pueden mostrar sixel), ghfetch usa texto. Puedes forzar un protocolo con `--image-protocol kitty|sixel|iterm2`.
- ghfetch nunca consulta al terminal. Decide con las variables de entorno, el árbol de procesos y el tamaño de la ventana, así que no puede quedarse colgado ni deja entrada basura.
- Nunca se envían imágenes si la salida no es un terminal, con `TERM=dumb`, ni en una consola de Windows sin soporte VT. `auto` también usa texto dentro de multiplexores (necesitan passthrough) y con los colores desactivados. Sixel además necesita que el terminal informe el tamaño de celda en píxeles.
- Si una imagen no se puede codificar, el avatar pasa a texto.

### Alternativas de color e iconos

- Avatar: imagen → medios bloques truecolor → 256 → 16 colores → caracteres ASCII.
- Los colores siguen a `COLORTERM` y `TERM`. `NO_COLOR` los desactiva, igual que `TERM=dumb` y la salida que no es un terminal. `--color always` los fuerza.
- Caracteres: Unicode cuando el terminal es conocido o el locale (`LC_ALL`, `LC_CTYPE`, `LANG`) es UTF-8. Si no, ghfetch usa líneas, barras y un avatar en ASCII, como con `TERM=dumb`, la consola Linux y `LANG=C`. Se fuerza con `--ascii` o `charset`.
- Los iconos (`auto`) necesitan una Nerd Font, una sesión local y un terminal en la salida. Se desactivan con ASCII, en SSH, en la consola Linux, en pipes y en Windows, donde una fuente instalada no garantiza nada. `--icons nerd` los fuerza. En Termux se revisa `~/.termux/font.ttf`.
- Terminales estrechos: primero se quita el avatar y luego se apilan las columnas. Los valores que no caben junto a su etiqueta pasan debajo en vez de cortarse a mitad de palabra, y las barras de uso se convierten en porcentaje. Desde 20 columnas ninguna línea supera el ancho.

## Limitaciones por plataforma

- **Android/Termux:** la GPU, la resolución y el gestor de ventanas no están disponibles para las apps y no se muestran. El dispositivo, la versión de Android y el SoC salen de las propiedades del sistema.
- **Windows:** no se muestran GPU ni pantalla, y no se cuentan los paquetes de winget (sí los de scoop y choco). Los iconos requieren `icons = "nerd"`. La ejecución al inicio es manual (ver Instalación). Las consolas anteriores a Windows 10 reciben texto plano.
- **macOS:** en Macs Intel la GPU se obtiene con `system_profiler`, que es lento (corre en paralelo con la red). No se muestra la resolución.
- **WSL:** la fila del SO añade `(WSL1)`/`(WSL2)`. La GPU es el adaptador virtual que expone WSL.
- **BSD:** se cuentan los paquetes de OpenBSD y NetBSD; los de FreeBSD no (su base de datos es SQLite). No se muestran GPU ni resolución.
- **Fedora, Void:** el conteo de paquetes ejecuta `rpm -qa` / `xbps-query -l`, los únicos subprocesos en Linux.
- **Por debajo de 20 columnas** las líneas pueden partirse.

## Pruebas

`cargo test` ejecuta tests unitarios y tests de extremo a extremo del binario real: salida por pipe, `NO_COLOR`, `TERM=dumb`, locale ASCII, anchos desde 20 columnas, `PATH` vacío, sin `HOME` y un prefijo de Termux simulado. `bash tests/install_test.sh` prueba el instalador en homes temporales, incluidos Termux y una máquina sin Rust. CI ejecuta ambos en Linux, macOS y Windows, y compila para Android, musl, Linux ARM64 y FreeBSD. Los binarios de Android quedan como artefactos del workflow.

Falta probar a mano:

- Termux en un teléfono real: instalación, versión de Android, dispositivo y SoC, conteo de paquetes, fila de disco, una Nerd Font en `~/.termux/font.ttf`, el hook de inicio y los anchos en vertical y horizontal.
- Windows Terminal, PowerShell y la consola clásica en Windows 10 y 11, incluidos los colores y `--startup` desde `$PROFILE`.
- Terminal.app e iTerm2 (imagen) en macOS, en Apple Silicon e Intel.
- Imágenes en foot, Konsole, WezTerm y Ghostty, y en tmux con `--image-protocol`.
- WSL 1 y 2, y FreeBSD.

## Requisitos

- Linux, Android (Termux), macOS, Windows 10+ o WSL
- Rust estable y un compilador de C (para compilar)
- Opcional: una Nerd Font, para los iconos

## Licencia

MIT © [Gustavo Jhon](https://github.com/hustavojhon)
