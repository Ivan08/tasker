# Tasker 0.2.2 · verificación de la versión

[Proyecto](../README.es.md) · [Русский](quality.md) · [English](quality.en.md) · **Español**

El 27 de diciembre de 2026 se superaron **72 pruebas distintas** en Linux x86‑64. La batería habitual incluyó 70 pruebas. Las dos adicionales se ejecutaron en una máquina virtual aislada. También se verificaron localmente la instalación, la actualización en uso, la portabilidad, los modos gráficos y la interacción repetida con un intervalo de 500 ms.

[Registro de pruebas](reports/tests.txt) · [Cobertura por archivo](reports/coverage.txt) · [60 ciclos](reports/stability.csv) · [X11](reports/bench-x11.csv) · [Wayland](reports/bench-wayland.csv) · [Tiempo de muestreo](reports/sampling.txt)

## Compilación

| Elemento | Resultado |
| --- | --- |
| Ejecutable | [tasker](https://github.com/Ivan08/tasker/releases/download/v0.2.2/tasker), 4 305 736 bytes, 4,11 MiB |
| Formato | ELF64 x86‑64, PIE estático, sin `INTERP` ni `NEEDED` |
| Herramientas | Rust 1.99.1, LLVM 23.1.1, `x86_64-unknown-linux-musl`, `rust-lld` |
| Perfil | Release, LTO ligero, una unidad de generación de código, sin símbolos |
| Equipo | Ubuntu 26.04.1, Linux 7.0.0-56-generic, Core i9‑12900H, 20 CPU lógicas, 62,5 GiB de RAM |

El archivo publicado tiene la siguiente suma SHA‑256.

```text
39d12a046f81b080eee061c727eafebf096e9ccc98b0c7f3e9d91e75ead5e993  tasker
```

Descarga [SHA256SUMS](https://github.com/Ivan08/tasker/releases/download/v0.2.2/SHA256SUMS) en el mismo directorio y ejecuta `sha256sum --check SHA256SUMS`. El compilador, sus opciones y el entorno de compilación pueden cambiar el resultado.

## Pruebas y cobertura

| Conjunto | Superadas | Alcance |
| --- | ---: | --- |
| Biblioteca | 33 | Datos de Linux, CPU, GPU, sockets, historial, filtros, agrupación y ordenación |
| Aplicación | 31 | Dibujo a nivel de píxel, búferes, desplazamiento, clics, menús, confirmaciones, reutilización de PID y cambios de dispositivo |
| Terminal | 2 | Versión, ayuda, licencias, resumen sin sesión gráfica, argumentos incorrectos y ausencia de pantalla |
| Linux | 4 | Proceso hijo propio, sockets TCP y UDP locales, muestreo selectivo y rutas de los propietarios |
| Solo QEMU | 2 | Cierre de la conexión de prueba seleccionada con IPv4 e IPv6 y lectura de SMART en un dispositivo NVMe temporal |

Las pruebas habituales se superaron en los perfiles debug y release. QEMU repitió las cuatro pruebas de Linux y ejecutó otras dos. El sistema invitado contó con dos CPU virtuales, 640 MiB de RAM, una imagen de disco temporal de 256 MiB y únicamente la interfaz de bucle local. No tuvo acceso a los discos ni a las interfaces de red del anfitrión. Las comprobaciones de `cargo fmt` y Clippy con `-D warnings` se superaron.

La **cobertura de líneas alcanzó el 85,49%**. Se ejecutaron 11 092 de las 12 975 líneas instrumentadas y 915 de las 1 051 funciones. La cobertura de regiones de LLVM fue del 85,62%. No se midió la cobertura de ramas.

| Código | Cobertura de líneas |
| --- | ---: |
| Recopilación de datos y acciones en Linux | 90,69% |
| Interfaz, eventos y gráficas | 87,24% |
| Historial y modelos de vista | 84,23% |
| Punto de entrada, actualización y operaciones en segundo plano | 79,56% |
| Protocolos gráficos e icono | 67,79% |

La medición local con `cargo-llvm-cov 0.8.5` combinó pruebas de la biblioteca y del ejecutable, pruebas de integración, procesos de terminal y tres sesiones gráficas. Se excluyeron los archivos y directorios de pruebas independientes. LLVM aplica sus reglas habituales a los módulos de prueba incluidos en el código. Los porcentajes no incluyen las ejecuciones en QEMU. La cobertura en CI puede variar según el equipo, los permisos y los tiempos.

## Estabilidad e instalación

En Xvfb se completaron **60 ciclos en 1 125,78 s** con un intervalo de 500 ms. El guion buscó Tasker por PID, abrió los detalles y la ayuda, cambió de pestaña, alternó la cuadrícula, las rutas y la pausa, cambió el tamaño de la ventana y la ocultó y restauró. Tasker terminó normalmente con `Ctrl+Q`. No se observaron cierres inesperados.

El RSS medido al final de cada ciclo alcanzó un máximo de 11,96 MiB y terminó en 11,58 MiB. El número de descriptores de archivo osciló entre 870 y 941, incluida la caché limitada de archivos de estadísticas de procesos. La interacción continua utilizó de media el 18,00% de una CPU lógica. La prueba larga se realizó antes del último ajuste de las rutas del compilador en 0.2.2. Las comprobaciones gráficas y las mediciones por página se repitieron con el binario definitivo. Esta prueba no permite descartar fallos poco frecuentes o fugas lentas de memoria.

También se comprobaron X11 con y sin MIT-SHM, Wayland en Weston 14.0.2 y `--snapshot` en un sistema invitado mínimo. Al actualizar 0.2.1 a 0.2.2 con la ventana abierta, el proceso anterior conservó su ejecutable. La reinstalación mantuvo los archivos idénticos y sus marcas de tiempo. Se probaron `DESTDIR`, rutas con espacios y signos de porcentaje, el lanzador, la protección frente a enlaces simbólicos, la desinstalación repetida y la limpieza en un directorio aparte.

## CPU y memoria

Se usaron una ventana de 1360×850, un intervalo de 1 s, 3 s de calentamiento y unos 30 s por página. X11 funcionó sobre Xvfb y Wayland sobre Weston dentro de Xvfb. El uso de CPU incluye solo Tasker. Se calculó dividiendo la variación de los ciclos de reloj de proceso de `/proc/PID/stat` por `CLK_TCK` y el tiempo transcurrido. El 100% representa una CPU lógica. El RSS se leyó en `smaps_rollup` al final de cada intervalo e incluye los búferes de ventana mapeados. Un 0,00% indica que el contador no detectó un aumento con su resolución disponible.

| Página | CPU X11 | RSS X11, MiB | CPU Wayland | RSS Wayland, MiB |
| --- | ---: | ---: | ---: | ---: |
| Procesos | 4,26% | 10,42 | 4,40% | 14,91 |
| Rendimiento, CPU | 2,23% | 10,81 | 2,23% | 15,27 |
| Todas las gráficas | 3,83% | 10,66 | 4,13% | 15,14 |
| Conexiones | 8,16% | 10,23 | 7,56% | 14,71 |
| En pausa | 0,00% | 10,12 | 0,00% | 14,61 |

El portátil limitaba su frecuencia durante las mediciones. Las lecturas puntuales rondaron los 0,3–0,5 GHz y se alcanzaron 96 °C. Los resultados describen esta ejecución. Para comparar versiones conviene mantener las mismas condiciones de alimentación, temperatura y número de procesos.

`make bench` mide la recopilación de datos sin dibujar la interfaz. Con 596 procesos, la mediana de 15 muestras tras el primer acceso fue de 17,64 ms para la lista de procesos sin datos de GPU, 21,81 ms con GPU y 21,27 ms para las conexiones. El [registro](reports/sampling.txt) muestra la primera medición por separado.

<details>
<summary>Mediciones anteriores y continuidad de las gráficas</summary>

En el mismo portátil, con la versión 0.2.1, un intervalo de 1 s y un filtro por PID de Python, el [panel lateral](process-values.png) consumió un 0,85% de una CPU y 9,66 MiB en X11, y un 0,87% y 15,64 MiB en Wayland durante 12 s. El [diálogo del proceso](process.png) utilizó un 1,03% y 10,21 MiB en X11, y un 1,05% y 16,29 MiB en Wayland durante 14 s. Con FFmpeg codificando en la GPU y transmitiendo por TCP local a intervalos de 500 ms, los valores en X11 fueron del 1,62% y 10,21 MiB en 16 s y del 2,18% y 11,77 MiB en 48 s, respectivamente.

La comparación 0.1.0 → 0.2.0 incluyó unos 580 procesos, un intervalo de 1 s, un calentamiento de 2,2 s y 26 s por página. Se sumaron los tiempos de los hilos de Tasker a partir de `schedstat`. La ventana X11 medía 1360×850 y la de Wayland, 1440×940.

| Página | CPU X11 | RSS X11, MiB | CPU Wayland | RSS Wayland, MiB |
| --- | ---: | ---: | ---: | ---: |
| Procesos con GPU | 1,19 → 0,84% | 9,10 → 9,93 | 1,19 → 0,91% | 15,16 → 16,02 |
| CPU | 0,50 → 0,38% | 9,11 → 10,02 | 0,49 → 0,49% | 15,19 → 16,13 |
| NVIDIA | 1,18 → 0,33% | 9,36 → 9,83 | 1,18 → 0,38% | 15,36 → 15,85 |
| Conexiones | 2,05 → 1,05% | 9,43 → 9,99 | 2,21 → 1,25% | 15,46 → 15,99 |

Con 16 gráficas de sensores a intervalos de 500 ms, el uso de CPU en 25 s bajó del 2,04% al 0,96% y el RSS pasó de 9,15 a 10,99 MiB. Con la ventana minimizada, la versión 0.2.0 conservó el historial con un 0,18% de una CPU. La versión 0.1.0 dejó de tomar muestras y usó el 0,01%. Tras ocultar la ventana durante 25 s, cada gráfica de [0.1.0](sensors-before.png) presentaba un hueco de 88 píxeles. En [0.2.0](sensors.png) todas las líneas se mantuvieron continuas.

</details>

## Cómo repetir las pruebas

```sh
rustup component add rustfmt clippy llvm-tools-preview
cargo install cargo-llvm-cov --version 0.8.5 --locked
make check
make test-release
make package test-install
make smoke WESTON=1
make coverage WESTON=1
make stability CYCLES=60 DELAY=1.5
make bench-gui WESTON=1 DURATION=30
make bench
```

- Las pruebas gráficas requieren Xvfb, `xvfb-run`, `xauth`, `xdotool`, `xwininfo` y GNU coreutils en el equipo de desarrollo. `WESTON=1` añade Weston con el modo X11 y el entorno kiosk. Sin herramientas gráficas, usa `make coverage GUI=0`. Se cubrirán menos líneas.
- Los informes locales se guardan en `target/reports/`. Abre `html/index.html` para ver la cobertura. [CI](https://github.com/Ivan08/tasker/actions/workflows/ci.yml) conserva durante 14 días los resultados de la prueba breve de estabilidad, HTML, LCOV y el ejecutable.
- `make test-vm KERNEL=/path/to/vmlinuz` requiere QEMU x86‑64, BusyBox estático, jq, cpio, gzip, kmod, herramientas para descomprimir módulos y una imagen legible del mismo núcleo que los módulos del equipo. El [guion](../scripts/vm-check.sh) crea el sistema invitado y elimina su disco temporal. Las pruebas marcadas con `--ignored` están destinadas a ese entorno.

## Limitaciones

Se probaron físicamente Intel Iris Xe y NVIDIA GeForce RTX 3080 Ti Laptop con el controlador 595.112.07. Para AMD se usan datos simulados de sysfs y DRM. Las métricas disponibles dependen del núcleo, los permisos y los controladores. Esta versión no incluye una compilación ARM.

`cargo-audit 0.23.0` no encontró avisos de vulnerabilidades asociados a las versiones de `Cargo.lock` en la [base de RustSec del 27 de diciembre](https://github.com/RustSec/advisory-db/commit/3efcfee55d810116c8a14adfd04077b56cf006b0). Una advertencia informativa, [RUSTSEC-2026-0192](https://rustsec.org/advisories/RUSTSEC-2026-0192.html), indica que `ttf-parser 0.25.1` ha dejado de mantenerse. Se utiliza de forma indirecta para leer la fuente incorporada. La auditoría solo cubre los avisos publicados.
