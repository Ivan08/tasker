<p align="center"><img src="assets/org.tasker.Tasker.svg" width="72" alt="Tasker"></p>

# Tasker para Linux

[Русский](README.md) · [English](README.en.md) · **Español**

[![Linux CI](https://github.com/Ivan08/tasker/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/Ivan08/tasker/actions/workflows/ci.yml) &nbsp; [Descargar Tasker 0.2.2](https://github.com/Ivan08/tasker/releases/download/v0.2.2/tasker) · [Versiones](https://github.com/Ivan08/tasker/releases) · [Pruebas y mediciones](docs/quality.es.md)

Identifica qué proceso consume recursos, observa cómo cambia la carga de cada dispositivo y descubre qué programa ocupa un puerto. Tasker se distribuye en **un único ejecutable de 4,11 MiB para Linux x86‑64**. Funciona con Wayland y X11 y ofrece un resumen en la terminal. La versión 0.2.2 está en ruso. La rama main también ofrece una interfaz en inglés.

![Vista general con gráficas de CPU, memoria, GPU, discos y red](docs/overview.png)

## Inicio rápido

Descarga [`tasker`](https://github.com/Ivan08/tasker/releases/download/v0.2.2/tasker), dale permiso de ejecución con `chmod +x tasker` y ejecuta `./tasker`. Para descargarlo y verificar la suma SHA‑256, ejecuta los siguientes comandos en un directorio vacío.

```sh
url=https://github.com/Ivan08/tasker/releases/download/v0.2.2
curl -fLO "$url/tasker" &&
curl -fLO "$url/SHA256SUMS" &&
sha256sum --check SHA256SUMS &&
chmod +x tasker &&
./tasker
```

Tasker intenta usar Wayland y después X11. Para una sesión SSH o un equipo sin entorno gráfico, ejecuta `./tasker --snapshot`. El programa toma dos muestras para calcular las tasas de transferencia. Usa `./tasker --portable` para evitar que se guarden el icono y el lanzador en tu perfil.

El ejecutable incluye la fuente, el motor de dibujo, la gestión del teclado, los clientes de los protocolos gráficos y musl. No hace falta instalar Rust, GTK, Qt, Xlib ni bibliotecas cliente de Wayland en el equipo de destino. La sesión de escritorio proporciona el servidor gráfico. Tasker lee `/proc`, `/sys`, netlink y las interfaces disponibles de los controladores. La monitorización no requiere comandos externos. Tasker no solicita privilegios de administrador.

## Procesos · Процессы

Haz clic en una fila para ver los valores actuales de CPU, RSS, lectura y escritura en disco, tráfico TCP, GPU y memoria de vídeo en el panel lateral. **Haz doble clic o pulsa `Enter`** para abrir seis gráficas del último minuto. Haz clic en «Сеть TCP» en el panel lateral para ver las conexiones del proceso seleccionado.

![Lista de procesos con las métricas de FFmpeg en el panel lateral](docs/processes.png)

- Alterna entre la lista, el árbol de procesos, la agrupación por aplicación o usuario y el mapa de distribución del uso de CPU o memoria.
- Ordena y fija filas, elige columnas y selecciona varios procesos. Al situar el puntero sobre la tabla, el orden se mantiene mientras se actualizan los valores. Puedes cambiar este comportamiento en el menú «⋯».
- El menú contextual permite cambiar el valor nice y la afinidad de CPU, suspender o reanudar la ejecución y finalizar un proceso o su árbol. Tasker pide confirmación. Para enviar señales necesitas compatibilidad con `pidfd_open` y permiso para controlar el proceso.

<details>
<summary><strong>Gráficas del proceso, hilos, archivos y módulos</strong></summary>

![FFmpeg codificando con la GPU y transmitiendo por TCP](docs/process.png)

Tasker identifica el proceso por su PID y su hora de inicio. El historial reciente de la tabla utiliza hasta 768 KiB. El diálogo se abre con las muestras disponibles. Si el proceso termina, los últimos valores se conservan hasta que cierres el diálogo. Si otro proceso reutiliza el PID, sus datos se mantienen separados.

Mientras el diálogo está abierto, Tasker mide el proceso seleccionado con el intervalo configurado. Con un intervalo de 1 s, la tabla del fondo se actualiza aproximadamente cada 4 s y al cerrar el diálogo. `F5` solicita una medición completa. Si activas la columna «Сеть TCP», la tabla se actualiza en cada medición.

Sitúa el puntero sobre una línea para consultar una muestra. `Ctrl+C` copia las métricas. Las pestañas General, Hilos, Archivos y Módulos comparten una captura de datos que se carga en segundo plano al abrir una de ellas por primera vez. Pulsa `F5` para actualizarla.

El uso de CPU del proceso se expresa como porcentaje de la capacidad total de todas las CPU lógicas. La memoria indica el RSS, por lo que varios procesos pueden incluir las mismas páginas compartidas. Las lecturas y escrituras se obtienen de `/proc/PID/io`. La flecha hacia abajo indica lectura o recepción, y la flecha hacia arriba, escritura o envío. Si la columna TCP está desactivada, la medición empieza al seleccionar el proceso. Para calcular la velocidad hacen falta dos muestras.

</details>

## Rendimiento · Производительность

«Все графики» reúne todos los dispositivos en una cuadrícula. En ventanas estrechas, busca el botón con cuatro cuadrados. Haz clic en una tarjeta para ver los detalles. Puedes desplazarte o buscar entre CPU lógicas y tiempo del núcleo del sistema, RAM, espacio de intercambio, GPU, discos, interfaces de red y baterías.

Las gráficas abarcan 60 segundos. Con un intervalo de 500 ms se obtienen hasta 120 muestras por minuto. Las cifras se actualizan al recibir cada muestra. Para que las líneas se desplacen con fluidez, Tasker muestra las curvas con un retraso de un intervalo de muestreo más 100 ms para la recopilación de datos. Esto también se aplica a las miniaturas y a las gráficas de cada proceso. Las interrupciones de más de seis segundos quedan visibles.

Con la ventana minimizada, el programa conserva el historial del sistema y del proceso seleccionado sin redibujar la ventana, con intervalos de al menos un segundo. La pausa detiene la recopilación de datos.

![Actividad de NVIDIA durante cargas consecutivas de NVENC y CUDA](docs/gpu.png)

<details>
<summary><strong>CPU, GPU, sensores y SMART</strong></summary>

- En la vista por núcleos, pulsa P o E en la leyenda para filtrar los núcleos de una CPU híbrida. Vuelve a pulsar para quitar el filtro. Las etiquetas aparecen cuando Linux publica ambas listas. Los sensores muestran temperaturas, frecuencias y potencia disponibles. Los identificadores físicos de [coretemp](https://docs.kernel.org/hwmon/coretemp.html) pueden diferir de los números de CPU lógica.
- Cada GPU tiene pestañas de resumen, sensores y procesos. Según el controlador, se muestran uso de GPU y VRAM, frecuencias, temperatura, potencia, codificación y descodificación de vídeo, ventilador y datos de PCIe. Haz clic en un cliente de la GPU para ir a su proceso.
- **NVIDIA**. Tasker lee la [telemetría RUSD](https://github.com/NVIDIA/open-gpu-kernel-modules/blob/595.112.07/src/common/sdk/nvidia/inc/class/cl00de.h) sin NVML ni `nvidia-smi`. La línea rosa representa el motor más ocupado y la azul, el porcentaje de VRAM en uso. NVENC puede estar activo aunque el motor gráfico esté inactivo. Tasker estima el uso de cada proceso a partir del último grupo de muestras del controlador. El valor puede repetirse si Tasker consulta los datos con más frecuencia de la que los actualiza el controlador. Se omiten los formatos desconocidos.
- **Intel y AMD**. Se utilizan sysfs, hwmon y [estadísticas DRM](https://docs.kernel.org/gpu/drm-usage-stats.html). En i915, «Вне RC6» mide el tiempo fuera del reposo profundo. «Макс. по DRM» indica la actividad del motor más ocupado entre los clientes visibles. Los búferes compartidos pueden contabilizarse varias veces. Las GPU integradas pueden usar la RAM del sistema.
- La tabla de procesos muestra el uso máximo disponible entre motores y tarjetas y suma la memoria de GPU. Se omiten las tarjetas con estado `suspended`. Se han probado físicamente Intel Iris Xe y NVIDIA GeForce RTX 3080 Ti Laptop con el controlador 595.112.07. Las pruebas de AMD utilizan datos simulados.
- Los datos SMART de NVMe se leen bajo demanda. El núcleo puede restringir el acceso al controlador. Las demás métricas del disco siguen disponibles de forma independiente.

</details>

## Conexiones · Подключения

Busca un puerto por número o usa `port:443`. El botón de la carpeta muestra la **ruta del ejecutable**. Haz doble clic en una conexión para ir a su proceso. La tabla incluye sockets locales TCP y UDP sobre IPv4 e IPv6, PID, direcciones, puertos, estados, colas y las estadísticas TCP disponibles. Puedes agrupar por aplicación, fijar filas y copiar campos desde el menú contextual.

![Sockets TCP y UDP de prueba con rutas de ejecutables en la interfaz local](docs/connections.png)

Tasker identifica los propietarios mediante los descriptores de archivo accesibles. El nombre de un nuevo propietario puede tardar en aparecer. Si varios procesos comparten el socket, se muestran las rutas disponibles. Una raya indica que falta el dato. Las velocidades TCP por proceso incluyen sockets con un solo propietario visible y contadores accesibles. Se excluye el tráfico UDP, y las conexiones breves pueden pasar entre dos mediciones.

Si netlink está restringido, Tasker utiliza `/proc/net` con menos métricas. Cerrar una conexión TCP establecida requiere compatibilidad con `SOCK_DESTROY` y el permiso `CAP_NET_ADMIN`.

## Controles

| Acción | Teclas |
| --- | --- |
| Abrir una sección o cambiar de sección | `Ctrl+1`, `Ctrl+2`, `Ctrl+3`, `Ctrl+4`, `Ctrl+Tab`, `Ctrl+Shift+Tab` |
| Buscar por nombre, PID, ruta o puerto | `Ctrl+F`, por ejemplo `pid:123` o `port:443`. Separa alternativas con `\|` |
| Pausar o reanudar, actualizar una vez | `Espacio`, `F5` |
| Seleccionar filas individuales o un intervalo | `Ctrl` o `Shift` y clic |
| Seleccionar todos los procesos visibles, copiar la selección | `Ctrl+A`, `Ctrl+C` |
| Abrir un proceso o ir al propietario del socket | `Enter` |
| Solicitar la finalización del proceso o el cierre de TCP | `Delete` |
| Cambiar de pestaña en el diálogo del proceso | `←`, `→` |
| Reducir, ampliar o restablecer la escala | `Ctrl+−`, `Ctrl++`, `Ctrl+0` |
| Ayuda, cerrar el diálogo o borrar la búsqueda, salir | `F1`, `Esc`, `Ctrl+Q` |

Haz clic en el logotipo, el título o un espacio libre de la barra superior para maximizar o restaurar la ventana. Arrastra la barra para moverla. Las filas fijadas se conservan durante la sesión.


### Novedades de la rama main

Pulsa el botón de ajustes junto a **⋯** o elige **⋯ → Settings**. El tema, los colores, el idioma y el intervalo cambian al instante. La ventana sigue abierta hasta que pulses Done o Esc. Al cerrar la ventana se guardan estas preferencias, la escala, el intervalo, el tamaño, las columnas, la visibilidad de la ruta y el orden de ambas tablas en `$XDG_CONFIG_HOME/tasker/settings` (normalmente `~/.config/tasker/settings`). Los argumentos tienen prioridad. Con `--portable` no se leen ni se guardan preferencias.

Abre **Services** (`Ctrl+4`). Cambia de pestaña con el ratón o con las flechas izquierda y derecha fuera del buscador.

**Cómo localizar un servicio con errores**

1. Elige **System services** o **User services** según quién inicie el servicio.
2. Selecciona **All states → Failed**. Para acotar la lista, pulsa `Ctrl+F` y escribe parte del nombre, del identificador de la unidad o de la ruta del ejecutable, por ejemplo `/usr/bin/`. La búsqueda ignora las mayúsculas y minúsculas.
3. Abre **Errors** para consultar los errores del servicio. Tras reiniciarlo, pulsa `F5`. Si desaparece de la lista filtrada, vuelve a **All states** para comprobar su nuevo estado.

Los recuentos tienen en cuenta la búsqueda. Las categorías se solapan porque **Active** incluye tanto **Running** (`active · running`) como **Active (exited)** (`active · exited`). Elige **Other states** para ver los servicios que se están iniciando (`activating`).

**Cómo localizar un programa de inicio desactivado**. En **Startup**, selecciona **Disabled** y busca por nombre, identificador o ruta. Si desactivaste la entrada en Tasker, puedes restaurarla para el próximo inicio de sesión.

Haz clic en la ruta para copiarla. Tasker muestra el programa de `Exec` o `ExecStart` sin argumentos. Puede aparecer un intérprete o un lanzador. Si la ruta no está disponible, aparece el nombre del programa o «—».

- **Procesos**. Busca con `cpu:>50`, `ram:>1G`, `user:root` o `state:zombie`. Los espacios combinan condiciones y `|` separa alternativas. CPU mide el porcentaje del sistema y RAM indica RSS con sufijos binarios.
- **Inicio automático**. Desactiva entradas XDG y revierte los cambios para el próximo inicio de sesión sin modificar archivos del sistema.
- **Servicios del sistema y del usuario**. Consulta los servicios cargados por systemd y hasta 60 errores recientes. Confirma el inicio, la parada o el reinicio y pulsa F5 para actualizar. Se utilizan `/usr/bin/systemctl` y `/usr/bin/journalctl` con tus permisos actuales.
- **Minimonitor**. Muestra CPU, RAM, GPU y red en una ventana independiente. Esc la cierra. Utiliza preferentemente X11 o XWayland para mantenerse encima de otras ventanas. Con `--mini --backend wayland` usa las reglas del escritorio.

```sh
./tasker --page services
./tasker --mini
./tasker --lang en --palette 1
./tasker --page performance --interval 500
./tasker --page connections --light --scale 1.25
./tasker --backend x11 --portable
./tasker --snapshot
./tasker --licenses
./tasker --help
```

Los valores de `--page` son `processes`, `performance`, `connections` y `services`. Elige un intervalo de 500, 1000, 2000 o 5000 ms, una escala entre 0.7 y 2.0 y un modo gráfico `auto`, `wayland` o `x11`.

## Compilación, instalación y actualización

Para compilar se necesitan Rust 1.95 o posterior con Cargo, el destino musl, GNU Make y herramientas habituales de Linux, como binutils. [Cargo.lock](Cargo.lock) fija las versiones de los paquetes. La [configuración de Cargo](.cargo/config.toml) selecciona `rust-lld`.

```sh
git clone https://github.com/Ivan08/tasker.git
cd tasker
rustup target add x86_64-unknown-linux-musl
make
make install
```

| Comando | Resultado |
| --- | --- |
| `make` o `make package` | Compila, verifica y prepara `dist/tasker` y `dist/SHA256SUMS` |
| `make build`, `make run`, `make snapshot` | Compila en modo release, abre la ventana o muestra un resumen |
| `make install` | Instala o actualiza en `~/.local` con lanzador e icono |
| `make install-bin` | Instala un `dist/tasker` ya compilado |
| `make uninstall` | Elimina el programa instalado, el lanzador y el icono |
| [`make codefactor`](CONTRIBUTING.md) | Analiza el código Rust y las pruebas en el equipo local |
| [`make hooks`](CONTRIBUTING.md) | Instala la comprobación local de Codefactor antes de enviar cambios directamente a `main` |
| `make bench-gui` | Mide el uso de CPU de la interfaz y del muestreo por separado en porcentajes de un núcleo, además de la memoria RSS. Repite la medición con el gráfico de CPU lleno y prueba el diálogo de proceso. Añade `WESTON=1` para incluir Wayland |
| `make clean` | Elimina los resultados de compilación, los informes locales y los archivos del paquete. Conserva la copia instalada |
| `make help` | Muestra todos los objetivos, incluidas las pruebas, la cobertura y las mediciones |

Tras actualizar el código, ejecuta de nuevo `make install`. Cargo recompila los componentes modificados. Los archivos idénticos conservan sus marcas de tiempo. El ejecutable nuevo sustituye al anterior de forma atómica y se usa a partir del siguiente inicio. Si `~/.local/bin` no está en `PATH`, ejecuta `~/.local/bin/tasker` o abre Tasker desde el menú de aplicaciones.

Para instalar para todos los usuarios ejecuta `make install PREFIX=/usr/local SUDO=sudo`. Solo la instalación de archivos requiere privilegios de administrador. Para desinstalar usa `make uninstall PREFIX=/usr/local SUDO=sudo`. Para preparar un paquete ejecuta `make install PREFIX=/usr DESTDIR="$PWD/stage"`.

<details>
<summary>Dónde se guarda el icono de la versión portátil</summary>

En X11 la ventana proporciona cinco tamaños de icono. En Wayland, Tasker utiliza [xdg-toplevel-icon-v1](https://wayland.app/protocols/xdg-toplevel-icon-v1). En GNOME y escritorios Wayland sin ese protocolo, un inicio normal puede crear la entrada oculta `applications/org.tasker.Tasker.desktop` y el icono `icons/hicolor/scalable/apps/org.tasker.Tasker.svg` en `$XDG_DATA_HOME` o `~/.local/share`. Se conservan los archivos personalizados. GNOME puede tardar unos segundos en actualizar el icono. La opción `--portable` desactiva la escritura de ambos archivos.

</details>

## Verificación de la versión

La versión **0.2.2** superó 70 pruebas habituales y 2 adicionales en QEMU. La cobertura de líneas local alcanzó el **85,49%**. El [informe de calidad](docs/quality.es.md) detalla el método, el tamaño, la suma SHA‑256, las mediciones de CPU y RSS, la estabilidad y las limitaciones. [GitHub Actions](https://github.com/Ivan08/tasker/actions) proporciona informes HTML y LCOV de los cambios verificados.

[Comunicar un error o sugerir un cambio](CONTRIBUTING.md) · [Informar de una vulnerabilidad](SECURITY.md)
