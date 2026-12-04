# ghfetch

<p align="center">
  <img src="https://img.shields.io/badge/rust-stable-orange.svg" alt="Rust">
  <img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="License">
  <img src="https://img.shields.io/badge/theme-Gruvbox-green.svg" alt="Theme">
</p>

**ghfetch** es un *fetch* al estilo Fastfetch para tu perfil de GitHub y tu sistema, escrito en Rust y con estética **Gruvbox Dark**. Muestra tu avatar (como imagen real si el terminal lo permite), información del sistema, estadísticas de GitHub, tus repositorios destacados y el calendario de contribuciones. Puede ejecutarse solo cada vez que abres un terminal.

```
 ..........................   HustavoJhon · Gustavo Jhon
 ..........::::::..........   | Software Developer | AI & Automation Enthusiast | Linux & Open Source |
 ......::==++++++==-:......   Freelancer · https://hustavojhon.vercel.app/ · @hustavoJhon
 ....::=+***********+::....
 ....:+**#@%%#***#@@%*:....   System ───────────────────────────    GitHub ───────────────────────────
 ...:-+*#@@+::+*#@@+::::...   OS        Omarchy x86_64              Followers  27 · 6 following
 ...-+***#@*=-+**#@*=-+-...   Kernel    7.2.15-4-omarchy            Repos      20
 ...-******************-...   Uptime    4h 47m                      Stars      111
 ...-******************-...   Packages  950 (pacman)                Languages  Astro · Python · Rust
 ...-**++***++++***++**-...   Shell     bash                        Streak     27 days · best 34
 ...-+=::=++=::=++=-:=+-...   Terminal  claude                      Joined     Mar 2022
 ...:::..::::..::::...::...   WM        Hyprland
 ..........................   CPU       AMD Ryzen 5 3600 (12)       Repositories ─────────────────────
                              GPU       NVIDIA GeForce GTX 1050     sentri       ✶ 21  ● Rust
                                        Ti                          dotfiles     ✶ 12  ● Shell
                              Memory    6.9 GiB / 15.6 GiB (44%)    basic        ✶ 11  ● Rust
                              Disk (/)  133.3 GiB / 445.1 GiB       HustavoJhon  ✶  7  ● Python
                                                                    Csharp       ✶  6  ● C#

 Contributions ─────────────────────────────────────────────────
 3,052 contributions in the last year · streak 27d · best 34d
             Jun    Jul    Aug      Sep    Oct    Nov
     · · · ░ · ░ ▓ ░ ░ · ░ ░ ░ ▓ · · · · ░ · · · ░ ░ · · ░ ▒ █ ▓
 Mon · · ░ ░ ▒ ▓ █ ░ ░ ░ ▓ ░ ▒ ▒ · · · ▓ · · · · ░ ░ · · ▒ ▓ ▓ ░
     · · ░ ▒ ▒ ▒ ░ ▒ ░ ░ ░ ░ ░ ▒ · · · ░ ░ · · ░ · ▒ · · ░ █ ▒ ░
 Wed · · ░ · ▒ ▒ ░ ░ ░ ▒ ▒ ░ ░ ░ · · · · ░ · · · ░ ░ · · █ █ █ ▓
     · ░ ░ █ ░ ░ ▒ ░ · ░ ░ ▓ ░ ░ · · · ▒ · · ░ · · · ░ · █ ▒ ▓ ▒
 Fri · · ░ · ▒ ░ ░ ░ · ░ ▒ ▒ ░ ░ · · · ▒ · · ░ · · · · · █ ▒ █ ░
     · · ░ ▒ ░ ░ ░ ▒ · ▓ ░ ░ ▒ ░ · · · ▒ · · ░ · · ░ · · ▒ ▒ ▒
                                             Less · ░ ▒ ▓ █ More
```

> Salida real de `ghfetch -w 26` redirigida a un archivo (104 columnas). Al no ser un terminal, ghfetch quita los colores y usa el avatar ASCII. En un terminal interactivo verás los colores Gruvbox, el avatar como imagen o en bloques de color, barras de uso y un calendario de contribuciones con cuadros en verde.

---

## Características

- **Dashboard por bloques**: identidad (usuario, nombre, bio), sistema, GitHub, repositorios y contribuciones.
- **Layout adaptable**: dos columnas, una columna o sin avatar según el ancho; el calendario muestra las semanas que caben. Nada se trunca: los valores largos pasan a la línea siguiente dentro de su columna.
- **Avatar como imagen real** con los protocolos kitty, sixel e iTerm2; si el terminal no los soporta, bloques de color (truecolor → 256 → 16) y por último ASCII.
- **Calendario estilo GitHub** con los niveles de intensidad reales que publica GitHub, rachas calculadas a partir de los días reales y una leyenda de colores Gruvbox.
- **Estadísticas de GitHub**: seguidores, repos, gists, estrellas totales, lenguajes principales, racha y antigüedad. Todo sale de la API o de la caché; no hay valores estimados.
- **Inicio automático** en terminales interactivos nuevos (zsh, bash, fish), sin ejecutarse en scripts, IDE, SSH ni shells anidados.
- **Rápido**: la información del sistema se lee de `/proc` y `/sys` sin lanzar procesos, las peticiones de red van en paralelo y la caché sirve datos aunque estén caducados.

---

## Instalación

### Instalador (recomendado)

```bash
git clone https://github.com/hustavojhon/ghfetch.git
cd ghfetch
bash install.sh
```

El instalador:

1. Detecta la distribución (Arch y derivadas, como Omarchy, u otras) y comprueba que `cargo` exista. Si falta, indica cómo instalarlo; **nunca usa `sudo`**.
2. Compila en modo release cuando hace falta (binario ausente o código más nuevo).
3. Instala el binario en `~/.local/bin/ghfetch` de forma atómica: copia y luego renombra, así que no falla aunque otro terminal lo esté ejecutando.
4. Comprueba que `~/.local/bin` esté en tu `PATH`. Si no está, te dice qué línea añadir; no lo añade por su cuenta.
5. Crea `~/.config/ghfetch/config.toml` comentado, **solo si no existe**, con tu usuario detectado desde `git config github.user` o desde la configuración del GitHub CLI.
6. Ofrece guardar un token (opcional). Lo pide sin mostrarlo en pantalla y lo guarda aparte, en `~/.config/ghfetch/token` con permisos `600`, nunca en la configuración.
7. Instala el hook de inicio automático para tu shell (`$SHELL`).
8. Descarga los datos de GitHub para que el primer terminal ya los muestre completos.
9. Muestra un resumen: binario, config, token, shell, hook y terminal detectado.

Opciones:

| Opción | Efecto |
|--------|--------|
| `-y`, `--yes` | No pregunta nada; usa los valores por defecto (no pide token) |
| `--update` | Recompila y reemplaza el binario; no toca config, token ni caché |
| `--startup` / `--no-startup` | Instala o no el hook sin preguntar |
| `--shell zsh\|bash\|fish\|all` | Shell para el hook (por defecto `$SHELL`) |
| `--user NOMBRE` | Usuario de GitHub para la config nueva |
| `--bin-dir DIR` | Directorio de instalación (por defecto `~/.local/bin`) |
| `--binary RUTA` | Instala un binario ya compilado |
| `--no-prefetch` | No descarga datos tras instalar |

Para actualizar una instalación existente:

```bash
git pull
bash install.sh --update
```

### Requisitos

- Rust estable con `cargo` (en Arch: `sudo pacman -S --needed rust`, o `rustup`).
- Git, opcional, para detectar tu usuario.

### Manual

```bash
cargo build --release
install -Dm755 target/release/ghfetch ~/.local/bin/ghfetch
ghfetch --init-config -u TU_USUARIO
ghfetch --install-startup        # opcional
```

---

## Inicio automático

`ghfetch --install-startup` añade a tu shell un bloque claramente delimitado:

```bash
# >>> ghfetch startup >>>
# Added by ghfetch: shows it once in each new interactive terminal.
# Disable: `ghfetch --disable-startup` (or [startup] enabled = false)
# Remove:  `ghfetch --uninstall-startup`
if [[ $- == *i* ]] && [[ -x '/home/tu/.local/bin/ghfetch' ]]; then
  '/home/tu/.local/bin/ghfetch' --startup
  export GHFETCH_TTY="${TTY:-$(tty 2>/dev/null)}"
fi
# <<< ghfetch startup <<<
```

| Shell | Archivo |
|-------|---------|
| zsh | `$ZDOTDIR/.zshrc` o `~/.zshrc` |
| bash | `~/.bashrc` |
| fish | `~/.config/fish/conf.d/ghfetch.fish` (archivo propio; `config.fish` no se toca) |

- Es **idempotente**: ejecutarlo dos veces no duplica nada, y si el bloque ya existe se actualiza en su sitio.
- Fuera de los marcadores no se modifica nada. Si tu `.zshrc` es un enlace simbólico (stow, chezmoi…), se edita el archivo de destino y el enlace se conserva.
- `ghfetch --install-startup all` lo instala en los tres shells; `--install-startup fish` en uno concreto.

Todas las decisiones se toman en `ghfetch --startup`, así que se controlan desde la configuración:

```toml
[startup]
enabled = true            # false: el hook sigue ahí pero no hace nada
skip_ssh = true           # no mostrar en sesiones SSH
skip_multiplexer = false  # true: no mostrar en paneles de tmux / zellij / screen
once_per_shell = true     # no repetir en shells anidados ni al recargar el rc
```

`ghfetch --startup` **no se ejecuta** cuando:

- stdin o stdout no son un terminal: scripts, pipes, `ssh host cmd`, comandos automatizados;
- `TERM` es `dumb` o no está definido;
- es un terminal embebido: VS Code, JetBrains, Emacs, Vim/Neovim (`:terminal`), Zed;
- la variable `CI` está definida;
- es una sesión SSH (con `skip_ssh = true`) o un multiplexor (con `skip_multiplexer = true`);
- ya se mostró en este mismo terminal (`once_per_shell`): un `bash` dentro de `zsh` o un `source ~/.zshrc` no lo repiten, pero una pestaña o ventana nueva sí lo muestra;
- se ejecuta dentro de otro proceso de ghfetch;
- el terminal mide menos de 40×10.

En modo startup la red **nunca bloquea** la apertura del terminal: se muestra lo que hay en caché (aunque esté caducado) y, si algo falta o caducó, se lanza en segundo plano un `ghfetch --update-cache` desacoplado del terminal. Un archivo de bloqueo evita que varios terminales refresquen a la vez. Si la altura del terminal no da para todo, se omite el calendario.

Para activarlo o desactivarlo sin editar archivos:

```bash
ghfetch --disable-startup     # [startup] enabled = false (conserva tus comentarios)
ghfetch --enable-startup
ghfetch --uninstall-startup   # quita el bloque de todos los shells
```

---

## Desinstalación

```bash
bash uninstall.sh                               # quita el hook y el binario
bash uninstall.sh --purge-config --purge-cache  # además borra la config, el token y la caché
```

Por defecto **se conservan** la configuración, el token y la caché. Si el binario ya no existe, el desinstalador quita los bloques del hook igualmente, respetando los enlaces simbólicos y los permisos.

---

## Uso

```bash
ghfetch                          # tu perfil (usuario detectado automáticamente)
ghfetch -u torvalds              # otro usuario
ghfetch --image-protocol blocks  # avatar en bloques de color aunque haya soporte de imágenes
ghfetch --no-visuals             # sin barras de uso ni tira de colores
ghfetch --offline                # solo caché, sin red
ghfetch --refresh                # ignora la caché y vuelve a descargar
ghfetch --doctor                 # diagnóstico del terminal y del inicio automático
```

| Opción | Descripción |
|--------|-------------|
| `-u`, `--username` | Usuario de GitHub |
| `-c`, `--config` | Ruta del archivo de configuración |
| `--no-avatar`, `--no-system`, `--no-header`, `--no-profile`, `--no-repos`, `--no-contributions` | Ocultan cada bloque |
| `-w`, `--avatar-width N` | Ancho del avatar en celdas |
| `-m`, `--max-weeks N` | Máximo de semanas en el calendario |
| `--image-protocol P` | `auto`, `kitty`, `sixel`, `iterm2`, `blocks` o `ascii` |
| `--ascii-avatar`, `--color-256`, `--truecolor` | Fuerzan un avatar de texto con esa profundidad de color |
| `--nerd-font-icons` | Iconos Nerd Font delante de las etiquetas |
| `--no-visuals` | Oculta los elementos opcionales: barras de uso y tira de paleta (ghfetch no tiene animaciones) |
| `--color auto\|always\|never` | Cuándo usar colores (`auto`: solo si stdout es un terminal) |
| `--offline` / `--refresh` | Solo caché / forzar descarga |
| `--clear-cache` | Borra la caché de ghfetch |
| `--timing` | Imprime en stderr cuánto tardó |
| `--doctor` | Diagnóstico de compatibilidad |
| `--startup` | Modo hook de inicio (lo usa el bloque del shell) |
| `--install-startup [SHELL]` / `--uninstall-startup` | Gestiona el hook |
| `--enable-startup` / `--disable-startup` | Cambia `[startup] enabled` |
| `--init-config` | Crea la config comentada (nunca sobrescribe) |
| `-V`, `--version` | Versión |

---

## Configuración

`~/.config/ghfetch/config.toml` (o `--config` / `GHFETCH_CONFIG`). Todas las claves son opcionales. La referencia completa y comentada está en [`config.example.toml`](config.example.toml); `ghfetch --init-config` la copia con tu usuario.

```toml
username = "tu-usuario"

[display]
image_protocol = "auto"   # auto, kitty, sixel, iterm2, blocks, ascii
visuals = true
max_repos = 5
# system_fields = ["os", "kernel", "uptime", "packages", "shell", "terminal", "wm", "cpu", "gpu", "memory", "disk"]

[cache]
avatar_ttl_hours = 24
profile_ttl_hours = 1
contributions_ttl_hours = 2
```

Las configuraciones de versiones anteriores siguen funcionando: las claves que ya no se usan (como `icons.ghost`) se ignoran.

### Token y variables de entorno

El token es opcional: sin él, ghfetch obtiene los datos públicos y el calendario desde la página pública de contribuciones. Con token sube el límite de la API y el calendario se pide por GraphQL. Orden de búsqueda:

1. `GITHUB_TOKEN`
2. `GH_TOKEN`
3. `github_token` en la config (no recomendado)
4. `~/.config/ghfetch/token`. Se ignora, con un aviso, si otros usuarios pueden leerlo (`chmod 600`).

`ghfetch --doctor` indica de dónde salió el token, sin mostrarlo.

| Variable | Uso |
|----------|-----|
| `GHFETCH_USERNAME` | Usuario por defecto |
| `GHFETCH_CONFIG` | Ruta de la configuración |
| `NO_COLOR` | Desactiva los colores |
| `COLUMNS` | Ancho a usar cuando la salida no es un terminal |

---

## Imágenes en el terminal

Cuando el terminal lo soporta, el avatar se dibuja como imagen real. ghfetch reutiliza el avatar descargado (se pide a GitHub ya reducido, `s=400`), lo redimensiona exactamente a la caja de celdas que ocupará usando el tamaño real de celda (`TIOCGWINSZ`) y lo mantiene cuadrado: el espacio sobrante queda transparente en lugar de estirar la imagen. El resultado ya codificado se guarda en caché, así que los siguientes inicios no vuelven a decodificar ni a codificar.

### Compatibilidad real

| Terminal | kitty graphics | sixel | iTerm2 inline | `auto` usa |
|----------|:-:|:-:|:-:|---|
| kitty | ✔ | ✘ | ✘ | kitty |
| Ghostty | ✔ | ✘ | ✘ | kitty |
| foot | ✘ | ✔ | ✘ | sixel |
| WezTerm | opcional (`enable_kitty_graphics`) | ✔ | ✔ | iTerm2 |
| iTerm2 | ✘ | ✔ | ✔ | iTerm2 |
| Konsole ≥ 22.04 | parcial | ✔ | ✘ | sixel |
| **Alacritty** | ✘ | ✘ | ✘ | bloques truecolor |
| VS Code | ✘ | con `terminal.integrated.enableImages` | ídem | bloques (se puede forzar) |
| tmux / zellij / screen | requieren passthrough | | | bloques (se puede forzar) |

Diferencias importantes:

- **kitty y foot no comparten protocolo**: kitty no implementa sixel, y foot no implementa el protocolo gráfico de kitty.
- **Alacritty no muestra imágenes** (el soporte sixel solo existe en forks). Allí ghfetch usa bloques `▀` en truecolor, que con dos píxeles por celda se ven bastante bien.
- **sixel necesita el tamaño de celda en píxeles**. Si el terminal no lo informa, ghfetch no adivina: usa bloques de color para no deformar el avatar.

### Selección automática

```
imagen inline (kitty / sixel / iTerm2)
  → bloques truecolor → bloques 256 colores → bloques 16 colores → ASCII
```

- La detección es **pasiva**: variables de entorno (`TERM`, `TERM_PROGRAM`, `KITTY_WINDOW_ID`, …) y el árbol de procesos cuando `TERM` es genérico. ghfetch nunca envía consultas al terminal, así que no puede dejar respuestas basura en el prompt ni quedarse esperando.
- **Nunca** se emiten secuencias gráficas si stdout no es un terminal (pipes, archivos, `$(ghfetch)`), aunque se fuerce un protocolo.
- Las secuencias de kitty llevan `q=2`, así que el terminal no responde nada que pueda colarse en la entrada del shell.
- Mientras se escribe una imagen se bloquean Ctrl-C y Ctrl-Z, de modo que una interrupción no deja una secuencia a medias. La señal se atiende justo después.
- Limpieza: las imágenes se quedan en el historial como el resto del texto y desaparecen con él (`clear`, Ctrl-L o al salir del scrollback). En kitty no se reutilizan IDs de imagen, así que ejecutar ghfetch otra vez no borra los avatares anteriores del historial.

Puedes forzarlo con `--image-protocol kitty|sixel|iterm2|blocks|ascii` o con `image_protocol` en la config. `ghfetch --doctor` explica qué detectó y por qué eligió ese modo.

---

## Rendimiento

Medido en esta máquina (AMD Ryzen 5 3600, Omarchy/Arch, binario release): 20 ejecuciones, tiempo de reloj, mediana. Los tiempos con red dependen de tu conexión.

| Escenario | Antes | Ahora |
|-----------|-------|-------|
| Con caché, salida redirigida | ~116 ms | ~5 ms |
| `--startup` en un pseudo-terminal (descontando el arnés de medida) | — | ~6 ms |
| Primera ejecución, sin caché (red) | ~2,2 s | ~0,9 s |
| Memoria máxima (RSS) | — | ~12 MB |

Qué cambió:

- La información del sistema se lee de `/proc` y `/sys`, sin procesos hijo. Antes se lanzaban `pacman`, `dpkg`, `rpm`, `apk`, `xbps-query`, `nix-env`, `flatpak`, `snap`, `lspci`, `xrandr` y `wmctrl` en cada ejecución. La GPU se nombra con `pci.ids`, los paquetes se cuentan desde las bases de datos de cada gestor y el disco con `statvfs`.
- `sysinfo` solo refresca memoria y CPU, y se compila sin `rayon` ni módulos que no se usan.
- Perfil, repositorios, contribuciones y avatar se piden **en paralelo** mientras se lee el sistema, con timeouts de 3 s de conexión y 8 s en total. Si la red falla, se usa la caché aunque esté caducada.
- El usuario se detecta sin red: antes `gh auth status` validaba el token por internet y tardaba unos 600 ms.
- El avatar se descarga ya reducido, se cachea en crudo y también ya renderizado para cada tamaño y protocolo.
- Toda la salida se escribe de una vez; `ghfetch | head` no provoca un panic.

---

## Solución de problemas

**No aparece al abrir un terminal.** Ejecuta `ghfetch --doctor` y mira `startup hooks`, `startup enabled` y `startup here`: este último dice exactamente por qué se omitiría. Comprueba también que `~/.local/bin` esté en tu `PATH`.

**zsh con powerlevel10k avisa de "console output during zsh initialization".** Es el *instant prompt* de p10k. Añade `typeset -g POWERLEVEL9K_INSTANT_PROMPT=quiet` a tu `~/.p10k.zsh` o coloca el bloque de ghfetch antes de la línea del instant prompt.

**El avatar sale en bloques en lugar de imagen.** Mira `terminal`, `cell size` y `avatar renderer` en `--doctor`. Dentro de tmux, o si `TERM` se cambió a mano, la detección automática usa texto a propósito. Puedes forzar el protocolo con `--image-protocol`.

**La imagen se ve deformada o descolocada.** Tu terminal no informa el tamaño de celda (`cell size: unknown`). Usa `--image-protocol blocks` o fija `image_protocol = "blocks"`.

**"GitHub rate limit reached".** Configura un token (ver arriba). Sin token, la API permite 60 peticiones por hora y por IP; la caché hace que sea raro llegar al límite.

**Datos desactualizados.** `ghfetch --refresh`, o ajusta los `*_ttl_hours`. `ghfetch --clear-cache` borra todo lo cacheado.

**Quiero colores en un pipe** (por ejemplo `ghfetch | less -R`): usa `--color always`. Las imágenes nunca se envían a un pipe.

---

## Arquitectura

```
src/
├── main.rs           CLI y orquestación
├── config.rs         Configuración TOML, plantilla, token y conmutadores de [startup]
├── cache.rs          Caché en disco con TTL, lectura de datos caducados, escritura atómica y locks
├── github.rs         Cliente REST/GraphQL, parser HTML del calendario y política de caché/red
├── fetch.rs          Descargas en paralelo
├── system.rs         Información del sistema desde /proc, /sys y statvfs
├── process.rs        Árbol de procesos (shell padre, terminal)
├── terminal.rs       Capacidades del terminal y elección del protocolo de imagen
├── graphics.rs       Codificadores kitty, sixel (NeuQuant + RLE) e iTerm2
├── avatar.rs         Decodificación y avatar de texto (medio bloque / ASCII)
├── theme.rs          Paleta Gruvbox, profundidad de color, ancho visible y ajuste de líneas
├── renderer.rs       Layout adaptable por bloques
├── contributions.rs  Calendario de contribuciones y rachas
├── startup.rs        Reglas de exclusión del modo --startup y refresco en segundo plano
├── integration.rs    Bloque del hook para zsh, bash y fish
├── doctor.rs         --doctor
└── greeting.rs       Saludo opcional
```

## Desarrollo

```bash
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test
bash tests/install_test.sh     # instalador/desinstalador en un HOME temporal, sin red
```

---

## Licencia

MIT © [Gustavo Jhon](https://github.com/hustavojhon)
