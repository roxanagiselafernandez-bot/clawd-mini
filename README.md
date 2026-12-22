# clawd-mini

Clawd, la mascota de Claude Code, en pixel art: te muestra cómo va Claude en la sesión.

- **Arriba de la barra de chat**, animado, con lo que está haciendo (`Edit · archivo.ts`, herramientas usadas, tiempo del turno).
- **Flotando en tu escritorio** (Windows) cuando la app de Claude no está al frente: siempre arriba, se arrastra con el mouse y recuerda dónde lo dejaste. Clic derecho: "Mostrar siempre" o "Cerrar Clawd".

| Momento | Clawd |
|---|---|
| Pensando | mira arriba, salen burbujas |
| Edita o corre comandos | teclea en una notebook |
| Lee o busca | lupa en mano |
| Web | globo girando |
| Lanza subagentes | mini-Clawds saltando |
| Pregunta o pide permiso | cara confundida y un "?" |
| Respondiste | "¡Gracias!" con un corazón |
| Terminó | ojos felices, salta, estrellas |
| Error / frenado | ojos en X / "!" |
| Mucho rato sin nada | se duerme |

## Instalar

En la consola de Claude Code:

```
/plugin install clawd-mini --marketplace roxanagiselafernandez-bot/clawd-mini
```

Responde `y` para agregar el marketplace y elegí el alcance.

Desde una terminal:

```
claude plugin install clawd-mini --marketplace roxanagiselafernandez-bot/clawd-mini
```

En la app de escritorio, donde `/plugin` no corre: tocá **+** al lado del cuadro de chat, después **Plugins**, **Add marketplace** con `roxanagiselafernandez-bot/clawd-mini`, y **Add plugin**.

## Varias sesiones

Cada sesión tiene su propio Clawd, con el nombre de la sesión arriba. Si lo cerraste, escribí `/clawd-pet` (o `/clawd`) en esa conversación para volver a abrirlo. No le manda nada a Claude.

## Consumo

La ventana flotante es un ejecutable nativo en Rust (`bin/clawd-float.exe`, ~150 KB, solo Win32, sin dependencias en tiempo de ejecución):

- Se despierta con los cambios de ventana en primer plano (gancho de eventos de Windows, sin sondeo).
- Anima con un temporizador solo mientras se ve; escondida no usa CPU.
- Lee el estado de un JSON chico solo cuando cambia; el mod lo escribe solo cuando cambia lo que Clawd muestra.
- Medido: 0 ms de CPU en 10 s animando, ~15 MB de memoria en uso.

## Compilar la ventana

```
cd float
cargo test --release
cargo build --release
copy target\release\clawd-float.exe ..\bin\
```

`float/tests/frames.txt` sale de `hooks/sprite.ts`; el test `matches_typescript` comprueba que el dibujo de Rust y el del mod sean iguales cuadro por cuadro.

## Licencia

MIT
