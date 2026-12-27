# Участие в проекте · Contributing · Cómo colaborar

[Русский](README.md) · [English](README.en.md) · [Español](README.es.md)

## Сообщить о проблеме

Откройте [обращение](https://github.com/Ivan08/tasker/issues/new/choose). Приложите вывод `tasker --version`, версию ядра, тип сеанса и короткие шаги для повторения. Для графиков укажите интервал и время, когда возник разрыв. Для GPU укажите модель и версию драйвера.

Скрывайте имена пользователей, пути, IP, командные строки и личные данные на скриншотах. `--snapshot` содержит сведения о процессах. Для уязвимостей используйте [закрытый канал](SECURITY.md).

Перед изменением прочитайте [отчёт и методику](docs/quality.md). Запустите `make check` и добавьте тест, который воспроизводит исправленную ошибку. Для изменений интерфейса проверьте узкое окно и обычный размер, X11 и Wayland. Для оптимизаций приложите сопоставимые замеры до и после. Сохраните возможность запускать приложение одним файлом.

## Report an issue

[Open an issue](https://github.com/Ivan08/tasker/issues/new/choose) with `tasker --version`, the kernel version, session type and short reproduction steps. For chart gaps include the sampling interval and timing. For GPU problems include the model and driver version.

Redact usernames, paths, IPs, command lines and personal details in screenshots. `--snapshot` includes process information. Report vulnerabilities [privately](SECURITY.md).

Review the [test methods](docs/quality.en.md), run `make check` and add a regression test for bug fixes. Check narrow and regular windows on X11 and Wayland for UI changes. Include comparable before and after measurements for optimizations. Keep the one-file runtime.

## Informar de un problema

[Abre una incidencia](https://github.com/Ivan08/tasker/issues/new/choose) con la salida de `tasker --version`, la versión del núcleo, el tipo de sesión y los pasos para reproducir el problema. Si hay huecos en las gráficas, indica el intervalo de muestreo y cuándo aparecen. Para errores de GPU, incluye el modelo y la versión del controlador.

Oculta usuarios, rutas, direcciones IP, líneas de comandos y datos personales en las capturas. `--snapshot` incluye información sobre procesos. Comunica las vulnerabilidades [en privado](SECURITY.md).

Consulta la [metodología de pruebas](docs/quality.es.md), ejecuta `make check` y añade una prueba de regresión cuando corrijas un error. Comprueba los cambios de interfaz en ventanas estrechas y normales con X11 y Wayland. Acompaña las optimizaciones de mediciones comparables antes y después. Conserva la ejecución desde un único archivo.
