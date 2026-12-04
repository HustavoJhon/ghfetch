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
- Lee la información del sistema de `/proc` y `/sys` sin lanzar procesos. Los datos de GitHub se guardan en caché, y la caché se usa sin conexión.

## Instalación

```bash
git clone https://github.com/hustavojhon/ghfetch.git
cd ghfetch
bash install.sh
```

El instalador compila el binario en modo release y lo instala en `~/.local/bin`. Crea `~/.config/ghfetch/config.toml` solo si no existe. Opcionalmente guarda un token (en `~/.config/ghfetch/token`, permisos 600) y añade el hook de inicio. Nunca usa `sudo`.

| Comando | Efecto |
|---------|--------|
| `bash install.sh --update` | Recompila y reemplaza el binario; conserva config, token y caché |
| `bash install.sh --yes --no-startup` | Instalación sin preguntas y sin hook en el shell |
| `bash uninstall.sh` | Quita el hook y el binario; conserva config y caché |
| `bash uninstall.sh --purge-config --purge-cache` | Además borra config, token y caché |

Instalación manual: `cargo build --release && install -Dm755 target/release/ghfetch ~/.local/bin/ghfetch`.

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

Otras opciones: `--no-avatar`, `--no-system`, `--no-header`, `--no-profile`, `--no-repos`, `-w/--avatar-width`, `--no-visuals`, `--color auto|always|never`, `--clear-cache`. La lista completa está en `ghfetch --help`.

### Calendario de contribuciones

```bash
ghfetch contributions              # últimos 12 meses
ghfetch contributions --year 2024  # un año natural
ghfetch contributions -u torvalds  # otro usuario
```

![ghfetch contributions](docs/assets/contributions.png)

Muestra los meses y los días de la semana, cinco niveles de intensidad, el total, y la racha actual y la más larga. En terminales estrechos el año se divide en bloques apilados; por debajo de 26 columnas indica el ancho mínimo. Usa la misma caché que el dashboard y acepta `--offline`, `--refresh`, `--color` y `-m/--max-weeks`. `--no-contributions` se sigue aceptando por compatibilidad con scripts antiguos, pero no tiene efecto.

### Ejecutar al abrir un terminal

```bash
ghfetch --install-startup        # shell actual; o zsh, bash, fish, all
ghfetch --disable-startup        # mantiene el hook, pero lo desactiva
ghfetch --uninstall-startup
```

Esto añade un bloque marcado a `~/.zshrc` o `~/.bashrc`, o crea `~/.config/fish/conf.d/ghfetch.fish`. Ejecutarlo otra vez no duplica el bloque. No se ejecuta en scripts, pipes, sesiones SSH, terminales de IDE, CI, shells anidados ni terminales menores de 40×10. Nunca espera a la red: muestra los datos en caché y los actualiza en segundo plano.

## Configuración

`~/.config/ghfetch/config.toml` (o `--config`, `GHFETCH_CONFIG`). Todas las claves son opcionales; [`config.example.toml`](config.example.toml) las lista todas con comentarios, y `ghfetch --init-config` crea el archivo.

```toml
username = "octocat"

[display]
image_protocol = "auto"   # auto, kitty, sixel, iterm2, blocks, ascii
icons = "auto"            # auto, nerd, none
max_repos = 5
max_contrib_weeks = 53     # semanas en `ghfetch contributions`

[startup]
enabled = true
skip_ssh = true
skip_multiplexer = false
```

El token de GitHub es opcional. Sube el límite de la API y activa el calendario de contribuciones por GraphQL. ghfetch lo busca en este orden: `GITHUB_TOKEN`, `GH_TOKEN`, `~/.config/ghfetch/token`.

## Compatibilidad de terminales

| Terminal | Avatar con `auto` | También soporta |
|----------|-------------------|-----------------|
| kitty, Ghostty | kitty graphics | — |
| foot | sixel | — |
| Konsole ≥ 22.04 | sixel | — |
| WezTerm | iTerm2 inline | sixel |
| iTerm2 | iTerm2 inline | sixel |
| Alacritty | texto truecolor | ningún protocolo de imágenes |
| tmux, zellij, screen | texto | las imágenes requieren passthrough; se fuerzan con `--image-protocol` |

- Con `auto`, el orden de alternativas es imagen → truecolor → 256 → 16 colores → ASCII.
- La detección solo lee variables de entorno y el árbol de procesos; nunca envía consultas al terminal.
- Nunca se envían imágenes si la salida no es un terminal.
- Sixel necesita que el terminal informe el tamaño de celda en píxeles; si no lo hace, ghfetch usa texto.
- Los iconos usan los códigos de Nerd Fonts v3. En sesiones SSH, en la consola Linux y en terminales `dumb` se desactivan, salvo que se fuercen con `--icons nerd`.

## Requisitos

- Linux
- Rust estable (para compilar)
- Opcional: una Nerd Font, para los iconos

## Licencia

MIT © [Gustavo Jhon](https://github.com/hustavojhon)
