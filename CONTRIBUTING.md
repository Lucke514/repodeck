# Colaborar en RepoDeck

## Compilar y probar

Lo que necesitas y los comandos están en [Desarrollo](docs/desarrollo.md). Lo que conviene pasar antes
de un PR está en [AGENTS.md](AGENTS.md#comprobar-un-cambio).

En Linux, las pruebas que dibujan la ventana necesitan una tarjeta de video, aunque sea simulada. En
Ubuntu basta con instalar `mesa-vulkan-drivers`.

## Idioma del repo

- Los nombres del código van en inglés.
- Los comentarios, la documentación y los commits van en español.
- Los textos de la interfaz van en `locales/es.json` y `locales/en.json`, con las mismas claves.
- El README y las guías de instalación, workspace y desarrollo están también en inglés (`README.en.md` y
  `docs/en/`). Se actualizan juntos.

## Capas

```
app  →  features  →  ui  →  services  →  core
```

Qué hay en cada carpeta y qué puede usar cada una: [docs/arquitectura.md](docs/arquitectura.md).

## El diseño va primero

Un cambio visual o de UX se dibuja y se aprueba antes de programarlo. Los pasos están en
[AGENTS.md](AGENTS.md#diseño). El enlace al diseño pide acceso.

## Commits

Tamaño, autoría y formato del mensaje: [AGENTS.md](AGENTS.md#commits).

## Agregar cosas

### Un idioma

Sigue los pasos de [Idiomas](docs/desarrollo.md#idiomas).

### Un tema

1. En `src/core/theme.rs`, agrega la variante al final de `Theme` y de `Theme::ALL` (los dos van en el
   mismo orden), sube el tamaño de `ALL` y agrega su nombre en `name()`. Si es claro, súmalo a
   `is_light()`.
2. En `src/ui/theme/palettes.rs`, agrega sus colores.
3. En `src/ui/theme.rs`, une la variante con su paleta en `Theme::colors()`.
4. En `packaging/temas.txt`, anota de dónde salen los colores, su licencia y los tonos que ajustaste.
5. En `tests/temas.rs`, súmalo al final de `THEMES` con el color de fondo de su terminal.
6. Nómbralo en [Temas](docs/inicio.md#temas) y corrige la cantidad de temas en los dos README.
7. Corre `cargo test`: una prueba revisa que los textos se lean bien en cada tema.

### Una pantalla

Sigue [Dónde va una pantalla nueva](docs/arquitectura.md#dónde-va-una-pantalla-nueva).

## Antes de abrir el PR

- Todo cambio que note quien usa la app se anota en [CHANGELOG.md](CHANGELOG.md), en «Sin publicar», cada punto en una sola
  línea: GitHub muestra los saltos en el texto de la versión.
- Fusionar en `main` publica la versión de `Cargo.toml` si todavía no existe. Los pasos están en
  [Publicar una versión](docs/actualizaciones.md#publicar-una-versión).

Para avisar de una vulnerabilidad, sigue [SECURITY.md](SECURITY.md).
